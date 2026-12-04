//! What Claude is asking for, in a form safe to show: paths cut to base names
//! and anything secret-looking masked before it reaches the screen or disk.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::model::{base_name, tidy};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ask {
    /// The tool asking ("Bash", "AskUserQuestion").
    pub tool: String,
    /// One line in plain words ("Run a command", the question).
    pub headline: String,
    /// Up to a few lines of detail (the command, the file and its size).
    pub lines: Vec<String>,
    /// Answers to pick from, for questions.
    pub options: Vec<String>,
}

const SECRET_WORDS: [&str; 7] = ["token", "key", "secret", "password", "passwd", "bearer", "authorization"];

fn secret_key(word: &str) -> bool {
    let w = word.to_ascii_lowercase();
    SECRET_WORDS.iter().any(|s| w.contains(s))
}

/// A long run that looks like a key or hash (letters and digits mixed).
fn looks_random(word: &str) -> bool {
    let core: String = word.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '_' | '-' | '=')).collect();
    core.len() >= 24 && core.chars().any(|c| c.is_ascii_digit()) && core.chars().any(|c| c.is_ascii_alphabetic()) && !word.contains(['\\', '.'])
}

/// One line with paths shortened and secret-looking values replaced by `•••`.
pub fn mask(line: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut hide_next = false;
    for word in tidy(line).split(' ') {
        if hide_next && !word.is_empty() {
            out.push("•••".into());
            hide_next = false;
            continue;
        }
        if let Some((k, _)) = word.split_once(['=', ':']).filter(|(k, v)| secret_key(k) && !v.is_empty()) {
            let sep = &word[k.len()..k.len() + 1];
            out.push(format!("{k}{sep}•••"));
            continue;
        }
        if looks_random(word) {
            out.push("•••".into());
            continue;
        }
        // `--token abc`, `Bearer abc`, `-p secret`: hide the word after.
        let bare = word.trim_start_matches('-').trim_end_matches([':', '=']);
        hide_next = !bare.is_empty() && secret_key(bare) && (word.starts_with('-') || word.ends_with(':') || bare.eq_ignore_ascii_case("bearer"));
        out.push(word.to_string());
    }
    out.join(" ")
}

fn cut(text: &str, n: usize) -> String {
    let t = text.trim();
    if t.chars().count() > n { format!("{}…", t.chars().take(n - 1).collect::<String>()) } else { t.to_string() }
}

fn lines_of(text: &str, max: usize, width: usize) -> Vec<String> {
    let all: Vec<&str> = text.lines().map(str::trim_end).filter(|l| !l.trim().is_empty()).collect();
    let mut out: Vec<String> = all.iter().take(max).map(|l| cut(&mask(l), width)).collect();
    if all.len() > max {
        out.push(format!("… {} more lines", all.len() - max));
    }
    out
}

fn count_lines(v: &Value) -> usize {
    v.as_str().map_or(0, |s| s.lines().count().max(usize::from(!s.is_empty())))
}

fn short_value(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(cut(&mask(s.lines().next().unwrap_or("")), 60)),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

fn pairs(input: &Value, max: usize) -> Vec<String> {
    let Some(map) = input.as_object() else { return Vec::new() };
    map.iter()
        .filter_map(|(k, v)| {
            let value = if secret_key(k) { Some("•••".to_string()) } else { short_value(v) }?;
            Some(format!("{k}: {value}"))
        })
        .take(max)
        .collect()
}

/// A safe summary of the tool call Claude wants to make.
pub fn summarize(tool: &str, input: &Value) -> Ask {
    let s = |k: &str| input.get(k).and_then(Value::as_str).unwrap_or("");
    let mut ask = Ask { tool: tool.to_string(), ..Ask::default() };
    match tool {
        "Bash" | "PowerShell" | "Monitor" => {
            ask.headline = if s("description").is_empty() { "Run a command".into() } else { cut(&mask(s("description")), 90) };
            ask.lines = lines_of(s("command"), 3, 160);
        }
        "Edit" | "MultiEdit" => {
            ask.headline = format!("Edit {}", base_name(s("file_path")));
            let (old, new) = match input.get("edits").and_then(Value::as_array) {
                Some(edits) => edits.iter().fold((0, 0), |(o, n), e| (o + count_lines(&e["old_string"]), n + count_lines(&e["new_string"]))),
                None => (count_lines(&input["old_string"]), count_lines(&input["new_string"])),
            };
            ask.lines = vec![format!("−{old} +{new} lines")];
        }
        "Write" => {
            ask.headline = format!("Write {}", base_name(s("file_path")));
            ask.lines = vec![format!("{} lines", count_lines(&input["content"]))];
        }
        "NotebookEdit" => ask.headline = format!("Edit {}", base_name(s("notebook_path"))),
        "Read" => ask.headline = format!("Read {}", base_name(s("file_path"))),
        "WebFetch" => {
            let host = s("url").split("://").last().unwrap_or("").split('/').next().unwrap_or("");
            ask.headline = format!("Fetch {host}");
        }
        "WebSearch" => {
            ask.headline = "Search the web".into();
            ask.lines = vec![cut(&mask(s("query")), 120)];
        }
        "Agent" | "Task" => {
            let kind = if s("subagent_type").is_empty() { "a subagent" } else { s("subagent_type") };
            ask.headline = format!("Start {kind}");
            ask.lines = vec![cut(&mask(s("description")), 120)];
        }
        "AskUserQuestion" => {
            let questions = input.get("questions").and_then(Value::as_array).cloned().unwrap_or_default();
            let first = questions.first().cloned().unwrap_or(Value::Null);
            ask.headline = cut(&mask(first["question"].as_str().unwrap_or("Claude has a question")), 160);
            ask.options = first["options"].as_array().map_or(Vec::new(), |o| o.iter().filter_map(|x| x["label"].as_str()).map(|l| cut(&mask(l), 40)).take(6).collect());
            ask.lines = questions.iter().skip(1).filter_map(|q| q["question"].as_str()).map(|q| cut(&mask(q), 120)).take(2).collect();
        }
        "ExitPlanMode" => {
            ask.headline = "Approve the plan?".into();
            let plan = s("plan");
            let heading = plan.lines().find(|l| l.starts_with('#')).or_else(|| plan.lines().find(|l| !l.trim().is_empty())).unwrap_or("");
            if !heading.is_empty() {
                ask.lines = vec![cut(&mask(heading.trim_start_matches('#')), 120)];
            }
        }
        t if t.starts_with("mcp__") => {
            let mut parts = t.split("__").skip(1);
            let server = parts.next().unwrap_or("").trim_start_matches("claude_ai_").trim_start_matches("plugin_").replace('_', " ");
            let name = parts.next().unwrap_or("").replace(['_', '-'], " ");
            ask.headline = format!("{name} ({server})");
            ask.lines = pairs(input, 3);
        }
        other => {
            ask.headline = format!("Use {other}");
            ask.lines = pairs(input, 3);
        }
    }
    ask.lines.retain(|l| !l.is_empty());
    ask
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn masks_secrets_and_paths() {
        assert_eq!(mask("curl -H Authorization: abc https://x.io"), "curl -H Authorization: ••• https://x.io");
        assert_eq!(mask("API_KEY=sk123 npm run build"), "API_KEY=••• npm run build");
        assert_eq!(mask("gh --token ghp_x run"), "gh --token ••• run");
        assert_eq!(mask("echo 9f8e7d6c5b4a39281706f5e4d3c2b1a0ffee"), "echo •••");
        assert_eq!(mask("cat C:\\Users\\me\\proj\\main.rs"), "cat main.rs");
        assert_eq!(mask("Bearer abc.def"), "Bearer •••");
        assert_eq!(mask("cargo test --release"), "cargo test --release");
    }

    #[test]
    fn summarizes_each_kind() {
        let b = summarize("Bash", &json!({"command": "npm run build\nnpm test\nls\nrm -rf /tmp/x/build", "description": "Build and test"}));
        assert_eq!(b.headline, "Build and test");
        assert_eq!(b.lines, vec!["npm run build", "npm test", "ls", "… 1 more lines"]);

        let e = summarize("Edit", &json!({"file_path": "/home/me/src/app.rs", "old_string": "a\nb", "new_string": "c"}));
        assert_eq!((e.headline.as_str(), e.lines[0].as_str()), ("Edit app.rs", "−2 +1 lines"));

        let q = summarize("AskUserQuestion", &json!({"questions": [{"question": "Which DB?", "options": [{"label": "Postgres"}, {"label": "SQLite"}]}]}));
        assert_eq!((q.headline.as_str(), q.options.len()), ("Which DB?", 2));

        let m = summarize("mcp__claude_ai_Gmail__send_message", &json!({"to": "a@b.c", "api_key": "zzz"}));
        assert_eq!(m.headline, "send message (Gmail)");
        assert!(m.lines.contains(&"api_key: •••".to_string()));

        let p = summarize("ExitPlanMode", &json!({"plan": "intro\n# Ship v2\nmore"}));
        assert_eq!(p.lines, vec!["Ship v2"]);
    }
}
