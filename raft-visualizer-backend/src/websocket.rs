use crate::raft::*;
use futures::stream::SplitSink;
use futures::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::{Mutex, mpsc::Receiver};
use warp::ws::{Message, WebSocket};
use warp::Filter;
use uuid::Uuid;

type Clients = Arc<std::sync::Mutex<HashMap<Uuid, SplitSink<WebSocket, Message>>>>;

#[derive(Debug, Serialize, Deserialize)]
pub struct ClientMessage {
    pub action: String,
    pub data: Option<serde_json::Value>,
}

#[derive(Debug, Serialize)]
pub struct ServerMessage {
    pub event_type: String,
    pub data: serde_json::Value,
}

pub async fn run_ws_server(
    cluster: Arc<Mutex<RaftCluster>>,
    mut event_receiver: Receiver<RaftEvent>,
) {
    let clients: Clients = Arc::new(std::sync::Mutex::new(HashMap::new()));

    let clients_clone = clients.clone();
    let cluster_clone = cluster.clone();

    tokio::spawn(async move {
        let mut batch: Vec<RaftEvent> = Vec::with_capacity(32);
        let mut flush_interval = tokio::time::interval(std::time::Duration::from_millis(50));

        loop {
            tokio::select! {
                maybe_event = event_receiver.recv() => {
                    if let Some(event) = maybe_event {
                        {
                            let mut guard = cluster_clone.lock().await;
                            guard.record_event(event.clone());
                        }
                        batch.push(event);
                        if batch.len() >= 16 {
                            broadcast_batch(&clients_clone, &batch).await;
                            batch.clear();
                        }
                    }
                }
                _ = flush_interval.tick() => {
                    if !batch.is_empty() {
                        broadcast_batch(&clients_clone, &batch).await;
                        batch.clear();
                    }
                }
            }
        }
    });

    let ws_route = warp::path("ws")
        .and(warp::ws())
        .and(with_clients(clients.clone()))
        .and(with_cluster(cluster.clone()))
        .map(|ws: warp::ws::Ws, clients, cluster| {
            ws.on_upgrade(move |socket| handle_connection(socket, clients, cluster))
        });

    let state_route = warp::path("api")
        .and(warp::path("state"))
        .and(warp::get())
        .and(with_cluster(cluster.clone()))
        .and_then(get_cluster_state);

    let events_route = warp::path("api")
        .and(warp::path("events"))
        .and(warp::get())
        .and(warp::query::<HashMap<String, String>>())
        .and(with_cluster(cluster.clone()))
        .and_then(get_events);

    let timeline_route = warp::path("api")
        .and(warp::path("timeline"))
        .and(warp::get())
        .and(with_cluster(cluster.clone()))
        .and_then(get_timeline_info);

    let command_route = warp::path("api")
        .and(warp::path("command"))
        .and(warp::post())
        .and(warp::body::json())
        .and(with_cluster(cluster.clone()))
        .and_then(add_command);

    let add_node_route = warp::path("api")
        .and(warp::path("add-node"))
        .and(warp::post())
        .and(with_cluster(cluster.clone()))
        .and_then(add_node);

    let partition_route = warp::path("api")
        .and(warp::path("partition"))
        .and(warp::post())
        .and(warp::body::json())
        .and(with_cluster(cluster.clone()))
        .and_then(simulate_partition);

    let heal_partition_route = warp::path("api")
        .and(warp::path("heal-partition"))
        .and(warp::post())
        .and(with_cluster(cluster.clone()))
        .and_then(heal_partition);

    let split_brain_route = warp::path("api")
        .and(warp::path("split-brain"))
        .and(warp::get())
        .and(with_cluster(cluster.clone()))
        .and_then(get_split_brain_events);

    let cors = warp::cors()
        .allow_any_origin()
        .allow_headers(vec!["Content-Type"])
        .allow_methods(vec!["GET", "POST", "DELETE", "OPTIONS"]);

    let routes = ws_route
        .or(state_route)
        .or(events_route)
        .or(timeline_route)
        .or(command_route)
        .or(add_node_route)
        .or(partition_route)
        .or(heal_partition_route)
        .or(split_brain_route)
        .with(cors);

    println!("WebSocket server running on ws://localhost:8080/ws");
    warp::serve(routes).run(([127, 0, 0, 1], 8080)).await;
}

fn with_clients(
    clients: Clients,
) -> impl Filter<Extract = (Clients,), Error = std::convert::Infallible> + Clone {
    warp::any().map(move || clients.clone())
}

fn with_cluster(
    cluster: Arc<Mutex<RaftCluster>>,
) -> impl Filter<Extract = (Arc<Mutex<RaftCluster>>,), Error = std::convert::Infallible> + Clone {
    warp::any().map(move || cluster.clone())
}

async fn handle_connection(ws: WebSocket, clients: Clients, cluster: Arc<Mutex<RaftCluster>>) {
    let (ws_tx, mut ws_rx) = ws.split();
    let client_id = Uuid::new_v4();

    {
        let mut guard = clients.lock().unwrap();
        guard.insert(client_id, ws_tx);
    }
    println!("New client connected: {}", client_id);

    let (initial_state, start_time) = {
        let guard = cluster.lock().await;
        let nodes: Vec<NodeState> = guard
            .get_all_nodes()
            .iter()
            .map(|n| n.state.clone())
            .collect();
        let start_time = guard.get_start_time();
        (serde_json::json!({ "nodes": nodes }), start_time)
    };

    send_to_client(&clients, client_id, "initial_state", initial_state).await;
    send_to_client(
        &clients,
        client_id,
        "timeline_info",
        serde_json::json!({ "start_time": start_time }),
    )
    .await;

    while let Some(result) = ws_rx.next().await {
        match result {
            Ok(msg) => {
                if msg.is_text() {
                    if let Ok(text) = msg.to_str() {
                        if let Ok(client_msg) = serde_json::from_str::<ClientMessage>(text) {
                            handle_client_message(client_msg, &cluster).await;
                        }
                    }
                }
            }
            Err(e) => {
                eprintln!("WebSocket error: {}", e);
                break;
            }
        }
    }

    {
        let mut guard = clients.lock().unwrap();
        guard.remove(&client_id);
    }
    println!("Client disconnected: {}", client_id);
}

async fn handle_client_message(
    msg: ClientMessage,
    cluster: &Arc<Mutex<RaftCluster>>,
) {
    match msg.action.as_str() {
        "add_command" => {
            if let Some(data) = msg.data {
                if let Some(command) = data.get("command").and_then(|v| v.as_str()) {
                    let mut guard = cluster.lock().await;
                    guard.add_command(command.to_string()).await;
                }
            }
        }
        "add_node" => {
            let mut guard = cluster.lock().await;
            guard.add_node();
        }
        "simulate_partition" => {
            if let Some(data) = msg.data {
                if let Some(partition) = data.get("partition").and_then(|v| v.as_array()) {
                    let node_ids: Vec<Uuid> = partition
                        .iter()
                        .filter_map(|v| v.as_str().and_then(|s| Uuid::parse_str(s).ok()))
                        .collect();
                    let mut guard = cluster.lock().await;
                    guard.simulate_network_partition(node_ids);
                }
            }
        }
        "heal_partition" => {
            let mut guard = cluster.lock().await;
            guard.heal_network_partition();
        }
        _ => {}
    }
}

async fn broadcast_batch(clients: &Clients, batch: &[RaftEvent]) {
    let messages: Vec<String> = batch
        .iter()
        .filter_map(|event| {
            let (event_type, data) = match event {
                RaftEvent::StateChanged { node_id, old_role, new_role, term } => (
                    "state_changed",
                    serde_json::json!({ "node_id": node_id, "old_role": old_role, "new_role": new_role, "term": term }),
                ),
                RaftEvent::LogAppended { node_id, entry } => (
                    "log_appended",
                    serde_json::json!({ "node_id": node_id, "entry": entry }),
                ),
                RaftEvent::LeaderElected { term, leader_id } => (
                    "leader_elected",
                    serde_json::json!({ "term": term, "leader_id": leader_id }),
                ),
                RaftEvent::VoteRequested { candidate_id, term } => (
                    "vote_requested",
                    serde_json::json!({ "candidate_id": candidate_id, "term": term }),
                ),
                RaftEvent::VoteGranted { voter_id, candidate_id, term } => (
                    "vote_granted",
                    serde_json::json!({ "voter_id": voter_id, "candidate_id": candidate_id, "term": term }),
                ),
                RaftEvent::Heartbeat { leader_id, term } => (
                    "heartbeat",
                    serde_json::json!({ "leader_id": leader_id, "term": term }),
                ),
                RaftEvent::CommitUpdated { node_id, commit_index } => (
                    "commit_updated",
                    serde_json::json!({ "node_id": node_id, "commit_index": commit_index }),
                ),
                RaftEvent::SplitBrainDetected { leaders, term } => (
                    "split_brain_detected",
                    serde_json::json!({ "leaders": leaders, "term": term }),
                ),
            };
            serde_json::to_string(&ServerMessage { event_type: event_type.to_string(), data }).ok()
        })
        .collect();

    if messages.is_empty() {
        return;
    }

    let client_ids: Vec<Uuid> = {
        let guard = clients.lock().unwrap();
        guard.keys().cloned().collect()
    };

    for msg in &messages {
        let mut failed = Vec::new();
        {
            let mut guard = clients.lock().unwrap();
            for &id in &client_ids {
                if let Some(tx) = guard.get_mut(&id) {
                    if tx.send(Message::text(msg.clone())).await.is_err() {
                        failed.push(id);
                    }
                }
            }
        }
        if !failed.is_empty() {
            let mut guard = clients.lock().unwrap();
            for id in failed {
                guard.remove(&id);
            }
        }
    }
}

async fn send_to_client(clients: &Clients, client_id: Uuid, event_type: &str, data: serde_json::Value) {
    let message = serde_json::to_string(&ServerMessage {
        event_type: event_type.to_string(),
        data,
    })
    .unwrap();

    let mut guard = clients.lock().unwrap();
    if let Some(tx) = guard.get_mut(&client_id) {
        let _ = tx.send(Message::text(message)).await;
    }
}

async fn get_cluster_state(
    cluster: Arc<Mutex<RaftCluster>>,
) -> Result<impl warp::Reply, warp::Rejection> {
    let guard = cluster.lock().await;
    let nodes: Vec<NodeState> = guard
        .get_all_nodes()
        .iter()
        .map(|n| n.state.clone())
        .collect();

    Ok(warp::reply::json(&serde_json::json!({ "nodes": nodes })))
}

async fn get_events(
    query: HashMap<String, String>,
    cluster: Arc<Mutex<RaftCluster>>,
) -> Result<impl warp::Reply, warp::Rejection> {
    let guard = cluster.lock().await;
    let since = query.get("since").and_then(|s| s.parse::<u128>().ok());
    let events = guard.get_event_log(since);

    Ok(warp::reply::json(&serde_json::json!({
        "events": events,
        "total": events.len()
    })))
}

async fn get_timeline_info(
    cluster: Arc<Mutex<RaftCluster>>,
) -> Result<impl warp::Reply, warp::Rejection> {
    let guard = cluster.lock().await;
    let start_time = guard.get_start_time();
    let events = guard.get_event_log(None);
    let end_time = events.last().map(|e| e.timestamp).unwrap_or(start_time);

    Ok(warp::reply::json(&serde_json::json!({
        "start_time": start_time,
        "end_time": end_time,
        "event_count": events.len(),
        "duration_ms": end_time - start_time
    })))
}

async fn add_command(
    body: serde_json::Value,
    cluster: Arc<Mutex<RaftCluster>>,
) -> Result<impl warp::Reply, warp::Rejection> {
    let command = body.get("command").and_then(|v| v.as_str()).unwrap_or("");
    let mut guard = cluster.lock().await;
    let result = guard.add_command(command.to_string()).await;

    Ok(warp::reply::json(&serde_json::json!({ "success": result.is_some() })))
}

async fn add_node(
    cluster: Arc<Mutex<RaftCluster>>,
) -> Result<impl warp::Reply, warp::Rejection> {
    let mut guard = cluster.lock().await;
    let node_id = guard.add_node();
    Ok(warp::reply::json(&serde_json::json!({ "node_id": node_id })))
}

async fn simulate_partition(
    body: serde_json::Value,
    cluster: Arc<Mutex<RaftCluster>>,
) -> Result<impl warp::Reply, warp::Rejection> {
    if let Some(partition) = body.get("partition").and_then(|v| v.as_array()) {
        let node_ids: Vec<Uuid> = partition
            .iter()
            .filter_map(|v| v.as_str().and_then(|s| Uuid::parse_str(s).ok()))
            .collect();
        let mut guard = cluster.lock().await;
        guard.simulate_network_partition(node_ids.clone());
        Ok(warp::reply::json(&serde_json::json!({
            "success": true,
            "partition": node_ids
        })))
    } else {
        Ok(warp::reply::json(&serde_json::json!({
            "success": false,
            "error": "Invalid partition format"
        })))
    }
}

async fn heal_partition(
    cluster: Arc<Mutex<RaftCluster>>,
) -> Result<impl warp::Reply, warp::Rejection> {
    let mut guard = cluster.lock().await;
    guard.heal_network_partition();
    Ok(warp::reply::json(&serde_json::json!({ "success": true })))
}

async fn get_split_brain_events(
    cluster: Arc<Mutex<RaftCluster>>,
) -> Result<impl warp::Reply, warp::Rejection> {
    let guard = cluster.lock().await;
    let events = guard.get_split_brain_events();
    Ok(warp::reply::json(&serde_json::json!({ "events": events })))
}
