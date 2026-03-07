use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Issue {
    pub id: String,
    pub identifier: String,
    pub title: String,
    pub description: Option<String>,
    pub state: String,
    pub priority: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunRecord {
    pub issue_id: String,
    pub identifier: String,
    pub status: String,
    pub attempt: i32,
    pub workspace: String,
    pub error: Option<String>,
    pub meta: serde_json::Value,
    pub created_at: f64,
}

#[derive(Debug, Default)]
pub struct RuntimeState {
    pub running: HashSet<String>,
    pub completed: HashSet<String>,
    pub retry_attempts: HashMap<String, i32>,
    pub retry_schedule_unix: HashMap<String, f64>,
}
