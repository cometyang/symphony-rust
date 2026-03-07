use anyhow::{anyhow, Result};
use regex::Regex;
use std::path::{Path, PathBuf};

#[derive(Clone)]
pub struct WorkspaceManager {
    root: PathBuf,
}

impl WorkspaceManager {
    pub fn new(root: impl Into<PathBuf>) -> Result<Self> {
        let root = root.into();
        std::fs::create_dir_all(&root)?;
        Ok(Self { root })
    }

    pub fn ensure_for_issue(&self, identifier: &str) -> Result<(PathBuf, bool)> {
        let safe = safe_identifier(identifier);
        let p = self.root.join(safe);
        self.validate(&p)?;
        let created = if !p.exists() {
            std::fs::create_dir_all(&p)?;
            true
        } else {
            false
        };
        Ok((p, created))
    }

    fn validate(&self, p: &Path) -> Result<()> {
        let root = self.root.canonicalize().unwrap_or(self.root.clone());
        let full = p.to_path_buf();
        if full == root {
            return Err(anyhow!("workspace equals root"));
        }
        if !full.starts_with(&root) {
            return Err(anyhow!("workspace escapes root"));
        }
        Ok(())
    }
}

fn safe_identifier(s: &str) -> String {
    let re = Regex::new(r"[^a-zA-Z0-9._-]").unwrap();
    re.replace_all(if s.is_empty() { "issue" } else { s }, "_").to_string()
}
