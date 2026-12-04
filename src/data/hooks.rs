//! Attention states (permission, a question, finished) for sessions, from
//! Claude Code hooks. Two writers are understood:
//! - Pulse's own opt-in hook (`claude-pulse.exe --hook`), in `<app dir>\events`;
//! - Claude Code Usage Monitor's hook records, when that taskbar app is installed.
//!
//! This module also installs and removes Pulse's hook in `~/.claude/settings.json`.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::model::{now_ms, tidy, Status};

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Event {
    pub status: Status,
    pub detail: String,
    pub updated_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ask: Option<super::ask::Ask>,
}

fn events_dir() -> PathBuf {
    crate::paths::app_dir().join("events")
}

fn monitor_dir() -> PathBuf {
    crate::paths::roaming().join("ClaudeCodeUsageMonitor").join("tasks")
}

/// The newest hook-reported state per session id.
pub fn states() -> HashMap<String, Event> {
    let mut out: HashMap<String, Event> = HashMap::new();
    let mut put = |id: String, e: Event| {
        if out.get(&id).is_none_or(|old| old.updated_ms < e.updated_ms) {
            out.insert(id, e);
        }
    };
    for entry in std::fs::read_dir(events_dir()).into_iter().flatten().flatten() {
        let path = entry.path();
        if let (Some(id), Some(e)) = (path.file_stem().map(|s| s.to_string_lossy().to_string()), read::<Event>(&path)) {
            put(id, e);
        }
    }
    for entry in std::fs::read_dir(monitor_dir()).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Some(v) = read::<Value>(&path) else { continue };
        let status = match v["status"].as_str().unwrap_or("") {
            "permission" => Status::Permission,
            "waiting" => Status::Waiting,
            "working" => Status::Working,
            "error" => Status::Error,
            "finished" => Status::Finished,
            _ => Status::Idle,
        };
        let id = v["session_id"].as_str().unwrap_or("").to_string();
        if !id.is_empty() {
            put(id, Event { status, detail: tidy(v["detail"].as_str().unwrap_or("")), updated_ms: v["updated_ms"].as_u64().unwrap_or(0), ask: None });
        }
    }
    out
}

fn read<T: for<'a> Deserialize<'a>>(path: &Path) -> Option<T> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

/// What one hook event means for the session.
pub fn interpret(event: &Value) -> Option<Event> {
    let name = event["hook_event_name"].as_str().unwrap_or("");
    let tool = event["tool_name"].as_str().unwrap_or("");
    let message = tidy(event["message"].as_str().unwrap_or(""));
    let (status, detail) = match name {
        "UserPromptSubmit" | "PostToolUse" | "SessionStart" => (Status::Working, String::new()),
        "PermissionRequest" => (Status::Permission, if tool.is_empty() { "Permission needed".into() } else { format!("Allow {tool}?") }),
        "Notification" => match event["notification_type"].as_str().unwrap_or("") {
            "permission_prompt" => (Status::Permission, message),
            "idle_prompt" | "elicitation_dialog" => (Status::Waiting, message),
            _ if message.to_lowercase().contains("permission") => (Status::Permission, message),
            _ if message.to_lowercase().contains("waiting") => (Status::Waiting, message),
            _ => return None,
        },
        "Stop" => (Status::Finished, String::new()),
        "StopFailure" => (Status::Error, message),
        _ => return None,
    };
    let ask = (name == "PermissionRequest").then(|| super::ask::summarize(tool, &event["tool_input"]));
    Some(Event { status, detail, updated_ms: now_ms(), ask })
}

/// `claude-pulse.exe --hook`: Claude Code pipes one event as JSON on stdin.
/// Must stay fast and quiet; it runs on every hooked event.
pub fn run_hook() {
    let mut input = String::new();
    let _ = std::io::stdin().take(1 << 20).read_to_string(&mut input);
    let Ok(event) = serde_json::from_str::<Value>(&input) else { return };
    let id = event["session_id"].as_str().unwrap_or("");
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return;
    }
    let path = events_dir().join(format!("{id}.json"));
    if event["hook_event_name"] == "SessionEnd" {
        let _ = std::fs::remove_file(path);
        return;
    }
    if let Some(e) = interpret(&event) {
        let _ = crate::paths::write_json_atomic(&path, &e);
    }
}

// ---------------------------------------------------------------------------
// Installing the hook
// ---------------------------------------------------------------------------

const EVENTS: [&str; 6] = ["UserPromptSubmit", "PostToolUse", "PermissionRequest", "Notification", "Stop", "SessionEnd"];

pub fn settings_path() -> PathBuf {
    crate::paths::claude_home().join("settings.json")
}

fn is_ours(hook: &Value) -> bool {
    hook["command"].as_str().is_some_and(|c| c.contains("claude-pulse") && c.contains("--hook"))
}

/// `settings` with Pulse's hook added to every event it listens to (once).
pub fn with_hook(settings: Value, command: &str) -> Value {
    // An older Pulse hook may point at an exe that moved: replace it, don't keep it.
    let mut settings = without_hook(settings);
    let settings_obj = settings.as_object_mut().expect("settings is an object");
    let hooks = settings_obj.entry("hooks").or_insert_with(|| json!({}));
    if !hooks.is_object() {
        *hooks = json!({});
    }
    for event in EVENTS {
        let list = hooks.as_object_mut().unwrap().entry(event).or_insert_with(|| json!([]));
        if !list.is_array() {
            *list = json!([]);
        }
        let arr = list.as_array_mut().unwrap();
        let present = arr.iter().any(|group| group["hooks"].as_array().is_some_and(|h| h.iter().any(is_ours)));
        if !present {
            // async: Claude Code never waits on it, so tool calls aren't slowed.
            arr.push(json!({ "hooks": [{ "type": "command", "command": command, "async": true, "timeout": 5 }] }));
        }
    }
    settings
}

/// `settings` with every Pulse hook removed; other hooks are untouched.
pub fn without_hook(mut settings: Value) -> Value {
    let Some(hooks) = settings.get_mut("hooks").and_then(Value::as_object_mut) else { return settings };
    for list in hooks.values_mut() {
        if let Some(arr) = list.as_array_mut() {
            for group in arr.iter_mut() {
                if let Some(h) = group.get_mut("hooks").and_then(Value::as_array_mut) {
                    h.retain(|x| !is_ours(x));
                }
            }
            arr.retain(|group| group["hooks"].as_array().is_none_or(|h| !h.is_empty()));
        }
    }
    hooks.retain(|_, list| list.as_array().is_none_or(|a| !a.is_empty()));
    settings
}

pub fn installed() -> bool {
    read::<Value>(&settings_path()).is_some_and(|s| s["hooks"].as_object().is_some_and(|h| h.values().flat_map(|l| l.as_array().into_iter().flatten()).any(|g| g["hooks"].as_array().is_some_and(|x| x.iter().any(is_ours)))))
}

/// Adds or removes the hook, keeping a backup of the previous settings.
pub fn set_installed(on: bool) -> Result<(), String> {
    let path = settings_path();
    let original = std::fs::read(&path).ok();
    let settings: Value = match &original {
        Some(bytes) => serde_json::from_slice(bytes).map_err(|e| format!("settings.json is not valid JSON ({e}); left unchanged"))?,
        None => json!({}),
    };
    if !settings.is_object() {
        return Err("settings.json is not a JSON object; left unchanged".into());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let command = format!("\"{}\" --hook", exe.display());
    let next = if on { with_hook(settings, &command) } else { without_hook(settings) };
    if let Some(bytes) = original {
        // The first backup holds the settings from before Pulse; never overwrite it.
        let backup = path.with_extension("json.pulse-backup");
        if !backup.exists() {
            std::fs::write(backup, bytes).map_err(|e| e.to_string())?;
        }
    }
    crate::paths::write_json_atomic(&path, &next).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_and_remove_keep_other_hooks() {
        let settings = json!({
            "model": "opus",
            "hooks": { "Stop": [{ "hooks": [{ "type": "command", "command": "other.exe --hook" }] }] }
        });
        let added = with_hook(settings.clone(), "\"C:\\x\\claude-pulse.exe\" --hook");
        assert_eq!(added["hooks"]["Stop"].as_array().unwrap().len(), 2);
        assert_eq!(added["hooks"]["Stop"][1]["hooks"][0]["async"], true);
        assert!(added["hooks"]["PermissionRequest"].is_array());
        let twice = with_hook(added.clone(), "\"C:\\x\\claude-pulse.exe\" --hook");
        assert_eq!(twice, added, "installing twice changes nothing");
        let moved = with_hook(added.clone(), "\"D:\\y\\claude-pulse.exe\" --hook");
        let text = moved.to_string();
        assert!(text.contains("D:\\\\y") && !text.contains("C:\\\\x"), "a moved exe replaces the old hook");
        assert_eq!(moved["hooks"]["Stop"].as_array().unwrap().len(), 2);
        let removed = without_hook(added);
        assert_eq!(removed, settings, "removal restores the original");
    }

    #[test]
    fn interprets_events() {
        let e = interpret(&json!({"hook_event_name":"PermissionRequest","tool_name":"Bash"})).unwrap();
        assert_eq!((e.status, e.detail.as_str()), (Status::Permission, "Allow Bash?"));
        let e = interpret(&json!({"hook_event_name":"Notification","notification_type":"idle_prompt","message":"Claude is waiting for your input"})).unwrap();
        assert_eq!(e.status, Status::Waiting);
        assert_eq!(interpret(&json!({"hook_event_name":"Stop"})).unwrap().status, Status::Finished);
        assert!(interpret(&json!({"hook_event_name":"PreCompact"})).is_none());
    }
}
