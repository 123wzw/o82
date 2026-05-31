use serde::{Deserialize, Serialize};
use std::fmt;
use std::time::SystemTime;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NodeRole {
    Follower,
    Candidate,
    Leader,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimedEvent {
    pub timestamp: u128,
    pub event: RaftEvent,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SplitBrainDetected {
    pub timestamp: u128,
    pub leaders: Vec<Uuid>,
    pub term: u64,
}

pub fn current_timestamp() -> u128 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

impl fmt::Display for NodeRole {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NodeRole::Follower => write!(f, "Follower"),
            NodeRole::Candidate => write!(f, "Candidate"),
            NodeRole::Leader => write!(f, "Leader"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogEntry {
    pub index: u64,
    pub term: u64,
    pub command: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodeState {
    pub id: Uuid,
    pub role: NodeRole,
    pub term: u64,
    pub voted_for: Option<Uuid>,
    pub log: Vec<LogEntry>,
    pub commit_index: u64,
    pub last_applied: u64,
    pub leader_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum RaftEvent {
    StateChanged {
        node_id: Uuid,
        old_role: NodeRole,
        new_role: NodeRole,
        term: u64,
    },
    LogAppended {
        node_id: Uuid,
        entry: LogEntry,
    },
    LeaderElected {
        term: u64,
        leader_id: Uuid,
    },
    VoteRequested {
        candidate_id: Uuid,
        term: u64,
    },
    VoteGranted {
        voter_id: Uuid,
        candidate_id: Uuid,
        term: u64,
    },
    Heartbeat {
        leader_id: Uuid,
        term: u64,
    },
    CommitUpdated {
        node_id: Uuid,
        commit_index: u64,
    },
    SplitBrainDetected {
        leaders: Vec<Uuid>,
        term: u64,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppendEntriesRequest {
    pub term: u64,
    pub leader_id: Uuid,
    pub prev_log_index: u64,
    pub prev_log_term: u64,
    pub entries: Vec<LogEntry>,
    pub leader_commit: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppendEntriesResponse {
    pub term: u64,
    pub success: bool,
    pub match_index: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RequestVoteRequest {
    pub term: u64,
    pub candidate_id: Uuid,
    pub last_log_index: u64,
    pub last_log_term: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RequestVoteResponse {
    pub term: u64,
    pub vote_granted: bool,
}
