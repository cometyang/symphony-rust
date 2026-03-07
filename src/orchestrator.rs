use anyhow::Result;
use chrono::Utc;
use serde_json::json;
use std::{collections::HashSet, sync::Arc, time::Duration};
use tokio::{process::Command, sync::RwLock, time::sleep};

use crate::{config::Config, models::{Issue, RunRecord, RuntimeState}, persistence::StateStore, tracker::{LinearTracker, Tracker}, workspace::WorkspaceManager};

pub struct Orchestrator {
    pub cfg: Config,
    pub prompt_template: String,
    pub state: Arc<RwLock<RuntimeState>>,
    pub store: StateStore,
    tracker: Tracker,
    workspace: WorkspaceManager,
}

impl Orchestrator {
    pub async fn new(cfg: Config, prompt_template: String) -> Result<Self> {
        let tracker = if cfg.tracker_kind == "memory" {
            Tracker::Memory
        } else {
            let key = cfg.linear_api_key.clone().ok_or_else(|| anyhow::anyhow!("missing LINEAR_API_KEY"))?;
            Tracker::Linear(LinearTracker::new(cfg.linear_endpoint.clone(), key, cfg.linear_project_slug.clone(), cfg.active_states.clone()))
        };

        Ok(Self {
            store: StateStore::new(&cfg.state_db_path).await?,
            workspace: WorkspaceManager::new(cfg.workspace_root.clone())?,
            cfg,
            prompt_template,
            state: Arc::new(RwLock::new(RuntimeState::default())),
            tracker,
        })
    }

    pub async fn run_forever(self: Arc<Self>) {
        loop {
            if let Err(e) = self.tick().await {
                tracing::error!("tick error: {e:?}");
            }
            sleep(Duration::from_millis(self.cfg.poll_interval_ms)).await;
        }
    }

    async fn tick(self: &Arc<Self>) -> Result<()> {
        let mut issues = self.tracker.fetch_candidate_issues().await?;
        let hook_ids = self.store.drain_webhooks(100).await?;
        for ident in hook_ids {
            if let Some(i) = self.tracker.fetch_issue_by_identifier(&ident).await? {
                issues.push(i);
            }
        }

        // dedupe by id
        let mut seen = HashSet::new();
        issues.retain(|i| seen.insert(i.id.clone()));
        issues.sort_by_key(|i| (i.priority.unwrap_or(9999), i.identifier.clone()));

        let mut st = self.state.write().await;
        let running_len = st.running.len();
        let slots = self.cfg.max_concurrent_agents.saturating_sub(running_len);
        if slots == 0 {
            return Ok(());
        }

        let now = Utc::now().timestamp_millis() as f64 / 1000.0;
        let mut dispatched = 0usize;

        for issue in issues {
            if dispatched >= slots { break; }
            if st.running.contains(&issue.id) || st.completed.contains(&issue.id) { continue; }
            if let Some(ts) = st.retry_schedule_unix.get(&issue.id) {
                if *ts > now { continue; }
            }
            st.running.insert(issue.id.clone());
            dispatched += 1;

            let me = Arc::clone(self);
            tokio::spawn(async move {
                let _ = me.run_issue(issue).await;
            });
        }

        Ok(())
    }

    async fn run_issue(self: Arc<Self>, issue: Issue) -> Result<()> {
        let (ws, _) = self.workspace.ensure_for_issue(&issue.identifier)?;
        let attempt = {
            let st = self.state.read().await;
            *st.retry_attempts.get(&issue.id).unwrap_or(&0)
        };

        let prompt = self.prompt_template
            .replace("{{ issue.identifier }}", &issue.identifier)
            .replace("{{ issue.title }}", &issue.title)
            .replace("{{ issue.description }}", issue.description.as_deref().unwrap_or(""));

        let result = self.exec_agent(&ws.to_string_lossy(), &prompt).await;

        let mut st = self.state.write().await;
        match result {
            Ok(meta) => {
                st.completed.insert(issue.id.clone());
                let rec = RunRecord {
                    issue_id: issue.id.clone(),
                    identifier: issue.identifier.clone(),
                    status: "done".into(),
                    attempt,
                    workspace: ws.to_string_lossy().to_string(),
                    error: None,
                    meta,
                    created_at: Utc::now().timestamp_millis() as f64 / 1000.0,
                };
                self.store.record_run(&rec).await?;
            }
            Err(e) => {
                let next = st.retry_attempts.get(&issue.id).copied().unwrap_or(0) + 1;
                st.retry_attempts.insert(issue.id.clone(), next);
                let delay = ((2u64.pow(next as u32)) * 10).min(self.cfg.max_retry_backoff_ms / 1000);
                st.retry_schedule_unix.insert(issue.id.clone(), Utc::now().timestamp_millis() as f64 / 1000.0 + delay as f64);

                let rec = RunRecord {
                    issue_id: issue.id.clone(),
                    identifier: issue.identifier.clone(),
                    status: "failed".into(),
                    attempt,
                    workspace: ws.to_string_lossy().to_string(),
                    error: Some(e.to_string()),
                    meta: json!({}),
                    created_at: Utc::now().timestamp_millis() as f64 / 1000.0,
                };
                self.store.record_run(&rec).await?;
            }
        }
        st.running.remove(&issue.id);
        Ok(())
    }

    async fn exec_agent(&self, workspace: &str, prompt: &str) -> Result<serde_json::Value> {
        let cmd = format!("{} <<'__PROMPT__'\n{}\n__PROMPT__", self.cfg.codex_command, prompt);
        let output = Command::new("sh")
            .arg("-lc")
            .arg(cmd)
            .current_dir(workspace)
            .output()
            .await?;

        if !output.status.success() {
            return Err(anyhow::anyhow!("agent failed: {}", String::from_utf8_lossy(&output.stdout)));
        }

        Ok(json!({
            "status": output.status.code(),
            "stdout": String::from_utf8_lossy(&output.stdout).to_string()
        }))
    }

    pub async fn snapshot(&self) -> serde_json::Value {
        let st = self.state.read().await;
        json!({
            "running": st.running,
            "completed": st.completed,
            "retry_attempts": st.retry_attempts
        })
    }
}
