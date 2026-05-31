mod raft;
mod websocket;

use raft::*;
use std::sync::Arc;
use tokio::sync::Mutex;
use tokio::time::{self, Duration};

#[tokio::main]
async fn main() {
    env_logger::init();

    let cluster = Arc::new(Mutex::new(RaftCluster::new()));

    {
        let mut guard = cluster.lock().await;
        for _ in 0..5 {
            guard.add_node();
        }
    }

    let event_receiver = {
        let mut guard = cluster.lock().await;
        guard.take_event_receiver().unwrap()
    };

    let cluster_clone = cluster.clone();
    tokio::spawn(async move {
        let mut heartbeat_interval = time::interval(Duration::from_millis(100));
        let mut election_timers: std::collections::HashMap<uuid::Uuid, u64> =
            std::collections::HashMap::new();

        loop {
            heartbeat_interval.tick().await;

            {
                let mut guard = cluster_clone.lock().await;
                guard.broadcast_heartbeat().await;
            }

            let snapshot = {
                let guard = cluster_clone.lock().await;
                let node_ids = guard.get_all_node_ids();
                let has_leader = guard
                    .get_all_nodes()
                    .iter()
                    .any(|n| n.state.role == NodeRole::Leader);

                let mut snapshot = Vec::new();
                for node_id in &node_ids {
                    if let Some(node) = guard.get_node(*node_id) {
                        snapshot.push((*node_id, node.election_timeout, node.state.role));
                    }
                }
                (snapshot, has_leader)
            };

            for (node_id, timeout, role) in snapshot.0.iter() {
                let timer = election_timers.entry(*node_id).or_insert(*timeout);

                if *role == NodeRole::Leader {
                    *timer = *timeout;
                } else {
                    *timer = timer.saturating_sub(100);
                    if *timer == 0 {
                        if !snapshot.1 {
                            let mut guard = cluster_clone.lock().await;
                            guard.start_election(*node_id).await;
                            if let Some(node) = guard.get_node_mut(*node_id) {
                                node.reset_election_timeout();
                                *timer = node.election_timeout;
                            }
                        } else {
                            let mut guard = cluster_clone.lock().await;
                            if let Some(node) = guard.get_node_mut(*node_id) {
                                node.reset_election_timeout();
                                *timer = node.election_timeout;
                            }
                        }
                    }
                }
            }
        }
    });

    let cluster_clone = cluster.clone();
    tokio::spawn(async move {
        let mut command_interval = time::interval(Duration::from_secs(3));
        let mut counter = 0;

        loop {
            command_interval.tick().await;
            counter += 1;
            let command = format!("cmd_{}", counter);
            let mut guard = cluster_clone.lock().await;
            guard.add_command(command).await;
        }
    });

    websocket::run_ws_server(cluster, event_receiver).await;
}
