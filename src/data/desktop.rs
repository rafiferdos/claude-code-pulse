//! What the Claude desktop app knows about its Claude Code sessions:
//! `%APPDATA%\Claude\claude-code-sessions\<account>\<org>\local_*.json`.
//! Used for titles and "needs your action" of desktop sessions.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use serde::Deserialize;

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Record {
    pub session_id: String,
    pub cli_session_id: String,
    pub title: String,
    pub last_activity_at: u64,
    pub last_turn_edge_at: u64,
    pub completed_turns: u64,
    pub is_archived: bool,
    pub post_turn_summary: Option<Summary>,
    pub interrupted_awaiting_person: Option<serde_json::Value>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Summary {
    pub status_category: String,
    pub needs_action: String,
}

impl Record {
    /// The last turn ended asking the person for something.
    pub fn needs_action(&self) -> Option<String> {
        let ask = self.post_turn_summary.as_ref().map(|s| s.needs_action.trim()).filter(|s| !s.is_empty()).map(str::to_string);
        ask.or_else(|| self.interrupted_awaiting_person.as_ref().filter(|v| !v.is_null()).map(|_| "Waiting for you".to_string()))
    }
}

fn root() -> PathBuf {
    crate::paths::roaming().join("Claude").join("claude-code-sessions")
}

/// Desktop session records touched in the last day, by CLI session id.
pub fn recent() -> HashMap<String, Record> {
    let mut out = HashMap::new();
    let cutoff = SystemTime::now() - Duration::from_secs(24 * 3600);
    let walk = |dir: PathBuf| std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path());
    for account in walk(root()).filter(|p| p.is_dir()) {
        for org in walk(account).filter(|p| p.is_dir()) {
            let waiting: Vec<String> = walk(org.join("waiting-input")).filter_map(|p| Some(p.file_stem()?.to_string_lossy().to_string())).collect();
            for file in walk(org) {
                let name = file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                if !name.starts_with("local_") || !name.ends_with(".json") {
                    continue;
                }
                if std::fs::metadata(&file).and_then(|m| m.modified()).is_ok_and(|m| m < cutoff) {
                    continue;
                }
                let Some(mut record) = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice::<Record>(&b).ok()) else { continue };
                if waiting.iter().any(|w| w.contains(&record.session_id) || (!record.cli_session_id.is_empty() && w.contains(&record.cli_session_id))) {
                    record.interrupted_awaiting_person = Some(serde_json::Value::Bool(true));
                }
                if !record.cli_session_id.is_empty() {
                    out.insert(record.cli_session_id.clone(), record);
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_titles_and_needs_action() {
        let r: Record = serde_json::from_str(
            r#"{"sessionId":"local_1","cliSessionId":"abc","title":"Fix login","postTurnSummary":{"status_category":"blocked","needs_action":"Approve the migration"},"interruptedAwaitingPerson":null}"#,
        )
        .unwrap();
        assert_eq!(r.needs_action().as_deref(), Some("Approve the migration"));
        let r: Record = serde_json::from_str(r#"{"cliSessionId":"abc","postTurnSummary":{"needs_action":""}}"#).unwrap();
        assert_eq!(r.needs_action(), None);
    }
}
