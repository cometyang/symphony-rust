use anyhow::Result;
use chrono::Utc;
use serde_json::Value;
use sqlx::{sqlite::SqlitePoolOptions, Pool, Sqlite};

use crate::models::RunRecord;

#[derive(Clone)]
pub struct StateStore {
    pub pool: Pool<Sqlite>,
}

impl StateStore {
    pub async fn new(db_path: &str) -> Result<Self> {
        let url = format!("sqlite://{}", db_path);
        let pool = SqlitePoolOptions::new().max_connections(5).connect(&url).await?;
        let s = Self { pool };
        s.init().await?;
        Ok(s)
    }

    async fn init(&self) -> Result<()> {
        sqlx::query("CREATE TABLE IF NOT EXISTS runs(id INTEGER PRIMARY KEY AUTOINCREMENT, issue_id TEXT, identifier TEXT, status TEXT, attempt INTEGER, workspace TEXT, error TEXT, meta_json TEXT, created_at REAL)").execute(&self.pool).await?;
        sqlx::query("CREATE TABLE IF NOT EXISTS webhook_queue(id INTEGER PRIMARY KEY AUTOINCREMENT, source TEXT, issue_identifier TEXT, payload_json TEXT, created_at REAL)").execute(&self.pool).await?;
        Ok(())
    }

    pub async fn record_run(&self, r: &RunRecord) -> Result<()> {
        sqlx::query("INSERT INTO runs(issue_id,identifier,status,attempt,workspace,error,meta_json,created_at) VALUES(?,?,?,?,?,?,?,?)")
            .bind(&r.issue_id)
            .bind(&r.identifier)
            .bind(&r.status)
            .bind(r.attempt)
            .bind(&r.workspace)
            .bind(&r.error)
            .bind(r.meta.to_string())
            .bind(r.created_at)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn enqueue_webhook(&self, source: &str, identifier: &str, payload: Value) -> Result<()> {
        sqlx::query("INSERT INTO webhook_queue(source,issue_identifier,payload_json,created_at) VALUES(?,?,?,?)")
            .bind(source)
            .bind(identifier)
            .bind(payload.to_string())
            .bind(Utc::now().timestamp_millis() as f64 / 1000.0)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    pub async fn drain_webhooks(&self, limit: i64) -> Result<Vec<String>> {
        let rows = sqlx::query_as::<_, (i64, String)>("SELECT id, issue_identifier FROM webhook_queue ORDER BY id ASC LIMIT ?")
            .bind(limit)
            .fetch_all(&self.pool)
            .await?;
        if rows.is_empty() {
            return Ok(vec![]);
        }
        for (id, _) in &rows {
            sqlx::query("DELETE FROM webhook_queue WHERE id=?").bind(*id).execute(&self.pool).await?;
        }
        Ok(rows.into_iter().map(|(_, s)| s).collect())
    }

    pub async fn recent_runs(&self, limit: i64) -> Result<Vec<RunRecord>> {
        let rows = sqlx::query_as::<_, (String, String, String, i32, String, Option<String>, String, f64)>(
            "SELECT issue_id,identifier,status,attempt,workspace,error,meta_json,created_at FROM runs ORDER BY id DESC LIMIT ?",
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;

        let mut out = vec![];
        for r in rows {
            out.push(RunRecord {
                issue_id: r.0,
                identifier: r.1,
                status: r.2,
                attempt: r.3,
                workspace: r.4,
                error: r.5,
                meta: serde_json::from_str(&r.6).unwrap_or(Value::Null),
                created_at: r.7,
            });
        }
        Ok(out)
    }
}
