use super::types::*;
use log::info;
use rand::Rng;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::mpsc;
use uuid::Uuid;

pub struct RaftNode {
    pub id: Uuid,
    pub state: NodeState,
    pub event_sender: mpsc::Sender<RaftEvent>,
    pub election_timeout: u64,
    pub heartbeat_interval: u64,
    pub next_index: HashMap<Uuid, u64>,
    pub match_index: HashMap<Uuid, u64>,
    pub peers: Vec<Uuid>,
}

impl RaftNode {
    pub fn new(id: Uuid, event_sender: mpsc::Sender<RaftEvent>) -> Self {
        let mut rng = rand::thread_rng();
        let election_timeout = rng.gen_range(150..300);

        Self {
            id,
            state: NodeState {
                id,
                role: NodeRole::Follower,
                term: 0,
                voted_for: None,
                log: vec![],
                commit_index: 0,
                last_applied: 0,
                leader_id: None,
            },
            event_sender,
            election_timeout,
            heartbeat_interval: 50,
            next_index: HashMap::new(),
            match_index: HashMap::new(),
            peers: vec![],
        }
    }

    pub fn set_peers(&mut self, peers: Vec<Uuid>) {
        self.peers = peers.clone();
        for peer in &peers {
            self.next_index.insert(*peer, 1);
            self.match_index.insert(*peer, 0);
        }
    }

    pub async fn become_candidate(&mut self) {
        let old_role = self.state.role;
        self.state.role = NodeRole::Candidate;
        self.state.term += 1;
        self.state.voted_for = Some(self.id);

        info!(
            "Node {} became Candidate in term {}",
            self.id, self.state.term
        );

        self.send_event(RaftEvent::StateChanged {
            node_id: self.id,
            old_role,
            new_role: NodeRole::Candidate,
            term: self.state.term,
        })
        .await;

        self.send_event(RaftEvent::VoteRequested {
            candidate_id: self.id,
            term: self.state.term,
        })
        .await;
    }

    pub async fn become_leader(&mut self) {
        let old_role = self.state.role;
        self.state.role = NodeRole::Leader;
        self.state.leader_id = Some(self.id);

        for peer in &self.peers {
            self.next_index.insert(*peer, self.state.log.len() as u64 + 1);
            self.match_index.insert(*peer, 0);
        }

        info!(
            "Node {} became Leader in term {}",
            self.id, self.state.term
        );

        self.send_event(RaftEvent::StateChanged {
            node_id: self.id,
            old_role,
            new_role: NodeRole::Leader,
            term: self.state.term,
        })
        .await;

        self.send_event(RaftEvent::LeaderElected {
            term: self.state.term,
            leader_id: self.id,
        })
        .await;
    }

    pub async fn become_follower(&mut self, term: u64, leader_id: Option<Uuid>) {
        let old_role = self.state.role;
        self.state.role = NodeRole::Follower;
        self.state.term = term;
        self.state.voted_for = None;
        self.state.leader_id = leader_id;

        info!(
            "Node {} became Follower in term {}, leader: {:?}",
            self.id, self.state.term, leader_id
        );

        self.send_event(RaftEvent::StateChanged {
            node_id: self.id,
            old_role,
            new_role: NodeRole::Follower,
            term: self.state.term,
        })
        .await;
    }

    pub async fn request_vote(
        &mut self,
        req: RequestVoteRequest,
    ) -> RequestVoteResponse {
        if req.term < self.state.term {
            return RequestVoteResponse {
                term: self.state.term,
                vote_granted: false,
            };
        }

        if req.term > self.state.term {
            self.become_follower(req.term, None).await;
        }

        let last_log_index = self.state.log.len() as u64;
        let last_log_term = self.state.log.last().map(|e| e.term).unwrap_or(0);

        let log_ok = req.last_log_term > last_log_term
            || (req.last_log_term == last_log_term && req.last_log_index >= last_log_index);

        let vote_granted = log_ok
            && (self.state.voted_for.is_none() || self.state.voted_for == Some(req.candidate_id));

        if vote_granted {
            self.state.voted_for = Some(req.candidate_id);
            info!(
                "Node {} granted vote to {} in term {}",
                self.id, req.candidate_id, self.state.term
            );

            self.send_event(RaftEvent::VoteGranted {
                voter_id: self.id,
                candidate_id: req.candidate_id,
                term: self.state.term,
            })
            .await;
        }

        RequestVoteResponse {
            term: self.state.term,
            vote_granted,
        }
    }

    pub async fn append_entries(
        &mut self,
        req: AppendEntriesRequest,
    ) -> AppendEntriesResponse {
        if req.term < self.state.term {
            return AppendEntriesResponse {
                term: self.state.term,
                success: false,
                match_index: self.state.log.len() as u64,
            };
        }

        if req.term > self.state.term || self.state.role != NodeRole::Follower {
            self.become_follower(req.term, Some(req.leader_id)).await;
        }

        self.state.leader_id = Some(req.leader_id);

        if req.entries.is_empty() {
            self.send_event(RaftEvent::Heartbeat {
                leader_id: req.leader_id,
                term: req.term,
            })
            .await;

            if req.leader_commit > self.state.commit_index {
                self.state.commit_index = std::cmp::min(
                    req.leader_commit,
                    self.state.log.len() as u64,
                );
                self.send_event(RaftEvent::CommitUpdated {
                    node_id: self.id,
                    commit_index: self.state.commit_index,
                })
                .await;
            }

            return AppendEntriesResponse {
                term: self.state.term,
                success: true,
                match_index: self.state.log.len() as u64,
            };
        }

        let prev_index_ok = req.prev_log_index == 0
            || (req.prev_log_index <= self.state.log.len() as u64
                && self
                    .state
                    .log
                    .get((req.prev_log_index - 1) as usize)
                    .map(|e| e.term)
                    == Some(req.prev_log_term));

        if !prev_index_ok {
            return AppendEntriesResponse {
                term: self.state.term,
                success: false,
                match_index: self.state.log.len() as u64,
            };
        }

        let mut index = req.prev_log_index;
        for entry in &req.entries {
            if index < self.state.log.len() as u64 {
                if self.state.log[index as usize].term != entry.term {
                    self.state.log.truncate(index as usize);
                    self.state.log.push(entry.clone());
                    self.send_event(RaftEvent::LogAppended {
                        node_id: self.id,
                        entry: entry.clone(),
                    })
                    .await;
                }
            } else {
                self.state.log.push(entry.clone());
                self.send_event(RaftEvent::LogAppended {
                    node_id: self.id,
                    entry: entry.clone(),
                })
                .await;
            }
            index += 1;
        }

        if req.leader_commit > self.state.commit_index {
            self.state.commit_index = std::cmp::min(
                req.leader_commit,
                self.state.log.len() as u64,
            );
            self.send_event(RaftEvent::CommitUpdated {
                node_id: self.id,
                commit_index: self.state.commit_index,
            })
            .await;
        }

        AppendEntriesResponse {
            term: self.state.term,
            success: true,
            match_index: self.state.log.len() as u64,
        }
    }

    pub async fn add_log_entry(&mut self, command: String) -> u64 {
        let index = self.state.log.len() as u64 + 1;
        let entry = LogEntry {
            index,
            term: self.state.term,
            command,
        };
        self.state.log.push(entry.clone());

        self.send_event(RaftEvent::LogAppended {
            node_id: self.id,
            entry,
        })
        .await;

        index
    }

    pub fn get_last_log_info(&self) -> (u64, u64) {
        match self.state.log.last() {
            Some(entry) => (entry.index, entry.term),
            None => (0, 0),
        }
    }

    async fn send_event(&self, event: RaftEvent) {
        let _ = self.event_sender.send(event).await;
    }

    pub fn reset_election_timeout(&mut self) {
        let mut rng = rand::thread_rng();
        self.election_timeout = rng.gen_range(150..300);
    }
}
