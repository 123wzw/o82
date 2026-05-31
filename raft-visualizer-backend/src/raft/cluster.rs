use super::node::RaftNode;
use super::types::*;
use log::info;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::sync::mpsc::{self, Receiver, Sender};
use uuid::Uuid;

pub struct RaftCluster {
    nodes: HashMap<Uuid, RaftNode>,
    event_sender: Sender<RaftEvent>,
    event_receiver: Option<Receiver<RaftEvent>>,
    event_log: Vec<TimedEvent>,
    split_brain_events: Vec<SplitBrainDetected>,
    last_split_brain_check: u128,
    start_time: u128,
}

impl RaftCluster {
    pub fn new() -> Self {
        let (event_sender, event_receiver) = mpsc::channel(1000);
        let start_time = current_timestamp();

        Self {
            nodes: HashMap::new(),
            event_sender,
            event_receiver: Some(event_receiver),
            event_log: Vec::new(),
            split_brain_events: Vec::new(),
            last_split_brain_check: 0,
            start_time,
        }
    }

    pub fn add_node(&mut self) -> Uuid {
        let id = Uuid::new_v4();
        let node = RaftNode::new(id, self.event_sender.clone());
        self.nodes.insert(id, node);
        self.update_peers();
        id
    }

    pub fn remove_node(&mut self, id: Uuid) {
        self.nodes.remove(&id);
        self.update_peers();
    }

    fn update_peers(&mut self) {
        let node_ids: Vec<Uuid> = self.nodes.keys().cloned().collect();
        for node in self.nodes.values_mut() {
            let peers: Vec<Uuid> = node_ids.iter().filter(|&&id| id != node.id).cloned().collect();
            node.set_peers(peers);
        }
    }

    pub fn get_node(&self, id: Uuid) -> Option<&RaftNode> {
        self.nodes.get(&id)
    }

    pub fn get_node_mut(&mut self, id: Uuid) -> Option<&mut RaftNode> {
        self.nodes.get_mut(&id)
    }

    pub fn get_all_nodes(&self) -> Vec<&RaftNode> {
        self.nodes.values().collect()
    }

    pub fn get_all_node_ids(&self) -> Vec<Uuid> {
        self.nodes.keys().cloned().collect()
    }

    pub fn take_event_receiver(&mut self) -> Option<Receiver<RaftEvent>> {
        self.event_receiver.take()
    }

    pub fn get_event_sender(&self) -> Sender<RaftEvent> {
        self.event_sender.clone()
    }

    pub fn record_event(&mut self, event: RaftEvent) {
        let timestamp = current_timestamp();
        self.event_log.push(TimedEvent {
            timestamp,
            event: event.clone(),
        });

        if self.event_log.len() > 10000 {
            self.event_log.drain(0..1000);
        }
    }

    pub fn get_event_log(&self, since: Option<u128>) -> &[TimedEvent] {
        if let Some(since_ts) = since {
            let idx = self.event_log.partition_point(|e| e.timestamp < since_ts);
            &self.event_log[idx..]
        } else {
            &self.event_log
        }
    }

    pub fn get_split_brain_events(&self) -> &[SplitBrainDetected] {
        &self.split_brain_events
    }

    pub fn get_start_time(&self) -> u128 {
        self.start_time
    }

    pub fn check_split_brain(&mut self) -> Option<SplitBrainDetected> {
        let now = current_timestamp();
        
        if now - self.last_split_brain_check < 500 {
            return None;
        }
        self.last_split_brain_check = now;

        let leaders: Vec<(Uuid, u64)> = self
            .nodes
            .iter()
            .filter(|(_, node)| node.state.role == NodeRole::Leader)
            .map(|(id, node)| (*id, node.state.term))
            .collect();

        if leaders.len() > 1 {
            let max_term = leaders.iter().map(|(_, t)| *t).max().unwrap_or(0);
            let split_brain = SplitBrainDetected {
                timestamp: now,
                leaders: leaders.iter().map(|(id, _)| *id).collect(),
                term: max_term,
            };

            self.split_brain_events.push(split_brain.clone());

            if self.split_brain_events.len() > 100 {
                self.split_brain_events.remove(0);
            }

            Some(split_brain)
        } else {
            None
        }
    }

    pub async fn broadcast_heartbeat(&mut self) {
        let leaders: Vec<Uuid> = self
            .nodes
            .iter()
            .filter(|(_, node)| node.state.role == NodeRole::Leader)
            .map(|(id, _)| *id)
            .collect();

        for leader_id in leaders {
            let term = self.nodes[&leader_id].state.term;
            let commit_index = self.nodes[&leader_id].state.commit_index;
            let node_ids: Vec<Uuid> = self.nodes.keys().cloned().collect();

            for follower_id in node_ids {
                if follower_id == leader_id {
                    continue;
                }

                let next_idx = self.nodes[&leader_id].next_index[&follower_id];
                let prev_log_index = next_idx - 1;
                let prev_log_term = if prev_log_index > 0 {
                    self.nodes[&leader_id]
                        .state
                        .log
                        .get((prev_log_index - 1) as usize)
                        .map(|e| e.term)
                        .unwrap_or(0)
                } else {
                    0
                };

                let entries: Vec<LogEntry> = self.nodes[&leader_id]
                    .state
                    .log
                    .iter()
                    .skip((next_idx - 1) as usize)
                    .cloned()
                    .collect();

                let req = AppendEntriesRequest {
                    term,
                    leader_id,
                    prev_log_index,
                    prev_log_term,
                    entries,
                    leader_commit: commit_index,
                };

                let resp = self
                    .nodes
                    .get_mut(&follower_id)
                    .unwrap()
                    .append_entries(req.clone())
                    .await;

                if resp.success {
                    let leader = self.nodes.get_mut(&leader_id).unwrap();
                    leader.match_index.insert(follower_id, resp.match_index);
                    leader.next_index.insert(follower_id, resp.match_index + 1);
                    self.update_commit_index(leader_id).await;
                } else {
                    let leader = self.nodes.get_mut(&leader_id).unwrap();
                    let current_next = leader.next_index[&follower_id];
                    if current_next > 1 {
                        leader.next_index.insert(follower_id, current_next - 1);
                    }
                }
            }
        }

        if let Some(split_brain) = self.check_split_brain() {
            let _ = self
                .event_sender
                .send(RaftEvent::SplitBrainDetected {
                    leaders: split_brain.leaders.clone(),
                    term: split_brain.term,
                })
                .await;
        }
    }

    async fn update_commit_index(&mut self, leader_id: Uuid) {
        let leader = self.nodes.get(&leader_id).unwrap();
        let mut match_indices: Vec<u64> = leader.match_index.values().cloned().collect();
        match_indices.push(leader.state.log.len() as u64);
        match_indices.sort();

        let majority = (self.nodes.len() / 2) + 1;
        let new_commit_index = match_indices[match_indices.len() - majority];

        if new_commit_index > leader.state.commit_index {
            let leader = self.nodes.get_mut(&leader_id).unwrap();
            leader.state.commit_index = new_commit_index;
            leader
                .event_sender
                .send(RaftEvent::CommitUpdated {
                    node_id: leader_id,
                    commit_index: new_commit_index,
                })
                .await
                .ok();
        }
    }

    pub async fn start_election(&mut self, candidate_id: Uuid) {
        if !self.nodes.contains_key(&candidate_id) {
            return;
        }

        self.nodes
            .get_mut(&candidate_id)
            .unwrap()
            .become_candidate()
            .await;

        let term = self.nodes[&candidate_id].state.term;
        let (last_log_index, last_log_term) =
            self.nodes[&candidate_id].get_last_log_info();

        let mut votes = 1;
        let node_ids: Vec<Uuid> = self.nodes.keys().cloned().collect();

        for voter_id in node_ids {
            if voter_id == candidate_id {
                continue;
            }

            let req = RequestVoteRequest {
                term,
                candidate_id,
                last_log_index,
                last_log_term,
            };

            let resp = self
                .nodes
                .get_mut(&voter_id)
                .unwrap()
                .request_vote(req)
                .await;

            if resp.vote_granted {
                votes += 1;
            }
        }

        let majority = (self.nodes.len() / 2) + 1;
        if votes >= majority {
            self.nodes
                .get_mut(&candidate_id)
                .unwrap()
                .become_leader()
                .await;
        }
    }

    pub async fn add_command(&mut self, command: String) -> Option<u64> {
        let leader_id = self
            .nodes
            .iter()
            .find(|(_, node)| node.state.role == NodeRole::Leader)
            .map(|(id, _)| *id);

        if let Some(leader_id) = leader_id {
            let index = self
                .nodes
                .get_mut(&leader_id)
                .unwrap()
                .add_log_entry(command)
                .await;
            Some(index)
        } else {
            None
        }
    }

    pub fn reset_election_timer(&mut self, node_id: Uuid) {
        if let Some(node) = self.nodes.get_mut(&node_id) {
            node.reset_election_timeout();
        }
    }

    pub fn simulate_network_partition(&mut self, partition: Vec<Uuid>) {
        for node_id in &partition {
            if let Some(node) = self.nodes.get_mut(node_id) {
                let other_peers: Vec<Uuid> = partition
                    .iter()
                    .filter(|&&id| id != *node_id)
                    .cloned()
                    .collect();
                node.set_peers(other_peers);
            }
        }

        let others: Vec<Uuid> = self
            .nodes
            .keys()
            .filter(|id| !partition.contains(id))
            .cloned()
            .collect();

        for node_id in &others {
            if let Some(node) = self.nodes.get_mut(node_id) {
                let other_peers: Vec<Uuid> = others
                    .iter()
                    .filter(|&&id| id != *node_id)
                    .cloned()
                    .collect();
                node.set_peers(other_peers);
            }
        }
    }

    pub fn heal_network_partition(&mut self) {
        self.update_peers();
    }
}
