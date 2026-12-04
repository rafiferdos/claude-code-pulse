//! The live session list: Claude Code writes `~/.claude/sessions/<pid>.json`
//! for every running interactive session, from a terminal, an editor or the
//! desktop app. A file whose process is gone is a leftover and is skipped.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::model::Source;

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Entry {
    pub pid: u32,
    pub session_id: String,
    pub cwd: String,
    pub started_at: u64,
    /// The process creation time as a FILETIME tick count, as a string.
    pub proc_start: String,
    pub kind: String,
    pub entrypoint: String,
    pub name: String,
    /// "busy" or "idle", when the Claude Code version writes it.
    pub status: String,
    pub status_updated_at: u64,
    pub updated_at: u64,
}

impl Entry {
    pub fn source(&self) -> Source {
        match self.entrypoint.as_str() {
            "claude-desktop" => Source::Desktop,
            e if e.contains("vscode") || e.contains("ide") || e.contains("jetbrains") => Source::Ide,
            _ => Source::Terminal,
        }
    }

    pub fn busy(&self) -> Option<bool> {
        match self.status.as_str() {
            "busy" => Some(true),
            "idle" => Some(false),
            _ => None,
        }
    }
}

pub fn dir() -> PathBuf {
    crate::paths::claude_home().join("sessions")
}

/// Parses one registry file; `None` for anything else in the folder.
pub fn parse(path: &Path) -> Option<Entry> {
    if path.extension().and_then(|e| e.to_str()) != Some("json") {
        return None;
    }
    let entry: Entry = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    (!entry.session_id.is_empty() && entry.pid != 0).then_some(entry)
}

/// Every registered session whose process is still the one that wrote it.
pub fn live(alive: impl Fn(u32, u64) -> bool) -> Vec<Entry> {
    let Ok(read) = std::fs::read_dir(dir()) else { return Vec::new() };
    let mut out: Vec<Entry> = read
        .flatten()
        .filter_map(|e| parse(&e.path()))
        .filter(|e| alive(e.pid, e.proc_start.parse().unwrap_or(0)))
        .collect();
    out.sort_by(|a, b| a.started_at.cmp(&b.started_at));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_registry_files_and_skips_dead_ones() {
        let dir = tempfile::tempdir().unwrap();
        let sessions = dir.path().join("sessions");
        std::fs::create_dir_all(&sessions).unwrap();
        std::fs::write(
            sessions.join("10.json"),
            r#"{"pid":10,"sessionId":"aaa","cwd":"D:\\dev\\app","startedAt":5,"procStart":"777","entrypoint":"cli","status":"busy"}"#,
        )
        .unwrap();
        std::fs::write(sessions.join("11.json"), r#"{"pid":11,"sessionId":"bbb","cwd":"x","entrypoint":"claude-desktop","status":"idle"}"#).unwrap();
        std::fs::write(sessions.join("11.abc.key"), "secret").unwrap();
        let entries: Vec<Entry> = std::fs::read_dir(&sessions).unwrap().flatten().filter_map(|e| parse(&e.path())).collect();
        assert_eq!(entries.len(), 2, "key files are never read");
        let a = entries.iter().find(|e| e.pid == 10).unwrap();
        assert_eq!((a.source(), a.busy(), a.proc_start.parse::<u64>().unwrap()), (Source::Terminal, Some(true), 777));
        let b = entries.iter().find(|e| e.pid == 11).unwrap();
        assert_eq!((b.source(), b.busy()), (Source::Desktop, Some(false)));
    }
}
