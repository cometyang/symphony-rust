use anyhow::Result;
use axum::{extract::State, routing::{get, post}, Json, Router};
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;

use crate::orchestrator::Orchestrator;

#[derive(Clone)]
struct AppState {
    orch: Arc<Orchestrator>,
}

#[derive(Debug, Deserialize)]
struct WebhookReq {
    issue_identifier: String,
    source: Option<String>,
    payload: Option<serde_json::Value>,
}

pub async fn serve(addr: String, orch: Arc<Orchestrator>) -> Result<()> {
    let state = AppState { orch };
    let app = Router::new()
        .route("/health", get(health))
        .route("/state", get(state_handler))
        .route("/webhook/linear", post(webhook_linear))
        .with_state(state);

    let listener = tokio::net::TcpListener::bind(&addr).await?;
    tracing::info!("api listening on {addr}");
    axum::serve(listener, app).await?;
    Ok(())
}

async fn health() -> Json<serde_json::Value> {
    Json(json!({"status":"ok"}))
}

async fn state_handler(State(s): State<AppState>) -> Json<serde_json::Value> {
    let runtime = s.orch.snapshot().await;
    let recent_runs = s.orch.store.recent_runs(30).await.unwrap_or_default();
    Json(json!({"runtime": runtime, "recent_runs": recent_runs}))
}

async fn webhook_linear(State(s): State<AppState>, Json(body): Json<WebhookReq>) -> Json<serde_json::Value> {
    let source = body.source.unwrap_or_else(|| "linear".to_string());
    let payload = body.payload.unwrap_or_else(|| json!({}));
    let _ = s.orch.store.enqueue_webhook(&source, &body.issue_identifier, payload).await;
    Json(json!({"queued": true, "issue_identifier": body.issue_identifier}))
}
