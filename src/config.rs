use anyhow::{anyhow, Result};
use serde::Deserialize;
use std::{fs, path::PathBuf};

#[derive(Debug, Clone)]
pub struct Config {
    pub tracker_kind: String,
    pub linear_endpoint: String,
    pub linear_api_key: Option<String>,
    pub linear_project_slug: Option<String>,
    pub active_states: Vec<String>,
    pub poll_interval_ms: u64,
    pub workspace_root: String,
    pub max_concurrent_agents: usize,
    pub max_turns: usize,
    pub max_retry_backoff_ms: u64,
    pub codex_command: String,
    pub state_db_path: String,
    pub server_host: String,
    pub server_port: Option<u16>,
}

#[derive(Debug, Deserialize, Default)]
struct WorkflowRaw {
    tracker: Option<TrackerRaw>,
    polling: Option<PollingRaw>,
    workspace: Option<WorkspaceRaw>,
    agent: Option<AgentRaw>,
    codex: Option<CodexRaw>,
    state: Option<StateRaw>,
    server: Option<ServerRaw>,
}

#[derive(Debug, Deserialize, Default)]
struct TrackerRaw {
    kind: Option<String>,
    endpoint: Option<String>,
    api_key: Option<String>,
    project_slug: Option<String>,
    active_states: Option<Vec<String>>,
}
#[derive(Debug, Deserialize, Default)]
struct PollingRaw { interval_ms: Option<u64> }
#[derive(Debug, Deserialize, Default)]
struct WorkspaceRaw { root: Option<String> }
#[derive(Debug, Deserialize, Default)]
struct AgentRaw { max_concurrent_agents: Option<usize>, max_turns: Option<usize>, max_retry_backoff_ms: Option<u64> }
#[derive(Debug, Deserialize, Default)]
struct CodexRaw { command: Option<String> }
#[derive(Debug, Deserialize, Default)]
struct StateRaw { db_path: Option<String> }
#[derive(Debug, Deserialize, Default)]
struct ServerRaw { host: Option<String>, port: Option<u16> }

impl Config {
    pub fn from_workflow(path: &str) -> Result<(Self, String)> {
        let txt = fs::read_to_string(path)?;
        let (raw, prompt) = parse_frontmatter(&txt)?;

        let tracker = raw.tracker.unwrap_or_default();
        let polling = raw.polling.unwrap_or_default();
        let workspace = raw.workspace.unwrap_or_default();
        let agent = raw.agent.unwrap_or_default();
        let codex = raw.codex.unwrap_or_default();
        let state = raw.state.unwrap_or_default();
        let server = raw.server.unwrap_or_default();

        let cfg = Config {
            tracker_kind: tracker.kind.unwrap_or_else(|| "linear".to_string()),
            linear_endpoint: tracker.endpoint.unwrap_or_else(|| "https://api.linear.app/graphql".to_string()),
            linear_api_key: env_or(tracker.api_key, "LINEAR_API_KEY"),
            linear_project_slug: tracker.project_slug,
            active_states: tracker.active_states.unwrap_or_else(|| vec!["Todo".into(), "In Progress".into()]),
            poll_interval_ms: polling.interval_ms.unwrap_or(30_000),
            workspace_root: expand_path(workspace.root.unwrap_or_else(|| "/tmp/symphony_rust_workspaces".into())),
            max_concurrent_agents: agent.max_concurrent_agents.unwrap_or(10),
            max_turns: agent.max_turns.unwrap_or(20),
            max_retry_backoff_ms: agent.max_retry_backoff_ms.unwrap_or(300_000),
            codex_command: codex.command.unwrap_or_else(|| "codex app-server".into()),
            state_db_path: expand_path(state.db_path.unwrap_or_else(|| "./.symphony_rust.db".into())),
            server_host: server.host.unwrap_or_else(|| "127.0.0.1".into()),
            server_port: server.port,
        };

        Ok((cfg, prompt))
    }
}

fn parse_frontmatter(txt: &str) -> Result<(WorkflowRaw, String)> {
    if !txt.starts_with("---\n") {
        return Ok((WorkflowRaw::default(), txt.trim().to_string()));
    }
    let rest = &txt[4..];
    let split_idx = rest.find("\n---\n").ok_or_else(|| anyhow!("invalid frontmatter"))?;
    let yaml = &rest[..split_idx];
    let body = &rest[(split_idx + 5)..];
    let raw: WorkflowRaw = serde_yaml::from_str(yaml)?;
    Ok((raw, body.trim().to_string()))
}

fn env_or(val: Option<String>, env: &str) -> Option<String> {
    if let Some(v) = val {
        if let Some(k) = v.strip_prefix('$') {
            return std::env::var(k).ok();
        }
        return Some(v);
    }
    std::env::var(env).ok()
}

fn expand_path(p: String) -> String {
    let p = p.replace("~", &std::env::var("HOME").unwrap_or_default());
    let pb = PathBuf::from(p);
    pb.canonicalize().unwrap_or(pb).to_string_lossy().to_string()
}
