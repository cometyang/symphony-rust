mod api;
mod config;
mod models;
mod orchestrator;
mod persistence;
mod tracker;
mod workspace;

use anyhow::Result;
use orchestrator::Orchestrator;
use std::sync::Arc;
use tokio::signal;
use tracing::info;

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    let workflow_path = std::env::args()
        .skip_while(|a| a != "--workflow")
        .nth(1)
        .unwrap_or_else(|| "./WORKFLOW.md".to_string());

    let (cfg, prompt) = config::Config::from_workflow(&workflow_path)?;
    let orchestrator = Arc::new(Orchestrator::new(cfg.clone(), prompt).await?);

    let orch_task = {
        let orch = orchestrator.clone();
        tokio::spawn(async move { orch.run_forever().await })
    };

    let api_task = if let Some(port) = cfg.server_port {
        let addr = format!("{}:{}", cfg.server_host, port);
        let orch = orchestrator.clone();
        Some(tokio::spawn(async move {
            if let Err(e) = api::serve(addr, orch).await {
                tracing::error!("api server error: {e:?}");
            }
        }))
    } else {
        None
    };

    info!("symphony-rust started");
    signal::ctrl_c().await?;
    info!("shutdown signal received");

    orch_task.abort();
    if let Some(t) = api_task {
        t.abort();
    }

    Ok(())
}
