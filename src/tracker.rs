use anyhow::{anyhow, Result};
use reqwest::Client;
use serde_json::json;

use crate::models::Issue;

#[derive(Clone)]
pub enum Tracker {
    Memory,
    Linear(LinearTracker),
}

#[derive(Clone)]
pub struct LinearTracker {
    endpoint: String,
    api_key: String,
    project_slug: Option<String>,
    active_states: Vec<String>,
    client: Client,
}

impl LinearTracker {
    pub fn new(endpoint: String, api_key: String, project_slug: Option<String>, active_states: Vec<String>) -> Self {
        Self { endpoint, api_key, project_slug, active_states, client: Client::new() }
    }

    pub async fn fetch_candidate_issues(&self) -> Result<Vec<Issue>> {
        let query = r#"query($states:[String!],$projectSlug:String){issues(filter:{state:{name:{in:$states}},project:{slug:{eq:$projectSlug}}},first:50){nodes{id identifier title description priority state{name}}}}"#;
        let payload = json!({"query": query, "variables": {"states": self.active_states, "projectSlug": self.project_slug}});
        let v = self.graphql(payload).await?;
        parse_nodes(v)
    }

    pub async fn fetch_issue_by_identifier(&self, identifier: &str) -> Result<Option<Issue>> {
        let query = r#"query($identifier:String!){issue(identifier:$identifier){id identifier title description priority state{name}}}"#;
        let v = self.graphql(json!({"query":query,"variables":{"identifier":identifier}})).await?;
        let issue = v.pointer("/data/issue").cloned().unwrap_or(serde_json::Value::Null);
        if issue.is_null() { return Ok(None); }
        Ok(Some(parse_issue(&issue)?))
    }

    async fn graphql(&self, payload: serde_json::Value) -> Result<serde_json::Value> {
        let resp = self.client.post(&self.endpoint).header("Authorization", &self.api_key).json(&payload).send().await?;
        let status = resp.status();
        let v: serde_json::Value = resp.json().await?;
        if !status.is_success() {
            return Err(anyhow!("linear http error: {} body={}", status, v));
        }
        if v.get("errors").is_some() {
            return Err(anyhow!("linear graphql errors: {}", v));
        }
        Ok(v)
    }
}

impl Tracker {
    pub async fn fetch_candidate_issues(&self) -> Result<Vec<Issue>> {
        match self {
            Tracker::Memory => Ok(vec![Issue { id: "1".into(), identifier: "MEM-1".into(), title: "Example task".into(), description: Some("Implement sample".into()), state: "Todo".into(), priority: Some(1) }]),
            Tracker::Linear(t) => t.fetch_candidate_issues().await,
        }
    }

    pub async fn fetch_issue_by_identifier(&self, identifier: &str) -> Result<Option<Issue>> {
        match self {
            Tracker::Memory => {
                if identifier.eq_ignore_ascii_case("MEM-1") {
                    Ok(Some(Issue { id: "1".into(), identifier: "MEM-1".into(), title: "Example task".into(), description: Some("Implement sample".into()), state: "Todo".into(), priority: Some(1) }))
                } else {
                    Ok(None)
                }
            }
            Tracker::Linear(t) => t.fetch_issue_by_identifier(identifier).await,
        }
    }
}

fn parse_nodes(v: serde_json::Value) -> Result<Vec<Issue>> {
    let nodes = v.pointer("/data/issues/nodes").and_then(|x| x.as_array()).cloned().unwrap_or_default();
    nodes.iter().map(parse_issue).collect()
}

fn parse_issue(n: &serde_json::Value) -> Result<Issue> {
    Ok(Issue {
        id: n.get("id").and_then(|v| v.as_str()).unwrap_or_default().to_string(),
        identifier: n.get("identifier").and_then(|v| v.as_str()).unwrap_or_default().to_string(),
        title: n.get("title").and_then(|v| v.as_str()).unwrap_or_default().to_string(),
        description: n.get("description").and_then(|v| v.as_str()).map(|s| s.to_string()),
        state: n.pointer("/state/name").and_then(|v| v.as_str()).unwrap_or_default().to_string(),
        priority: n.get("priority").and_then(|v| v.as_i64()).map(|x| x as i32),
    })
}
