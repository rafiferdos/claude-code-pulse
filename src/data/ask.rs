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
    /// Every question with its choices, for AskUserQuestion.
    pub questions: Vec<Question>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Question {
    /// The short chip label ("Database").
    pub header: String,
    pub text: String,
    /// More than one answer may be picked.
    pub multi: bool,
    pub options: Vec<Choice>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Choice {
    pub label: String,
    pub desc: String,
}

impl Ask {
    /// Something to show beyond the headline.
    pub fn has_more(&self) -> bool {
        !self.lines.is_empty() || !self.options.is_empty() || !self.questions.is_empty()
    }
}

/// Points of height the attention page needs to show all of `ask` at `width`:
/// kicker, headline, every question and choice, the action row and padding.
/// Text width is estimated per character so this stays pure.
pub fn fit_height(ask: &Ask, width: f32) -> f32 {
    let rows = |text: &str, px: f32| ((text.chars().count() as f32 * px) / width.max(120.0)).ceil().clamp(1.0, 3.0);
    let mut h = 24.0 + 2.0 * 26.0 + 8.0 + 24.0; // kicker, a two-row headline, gap, the project row
    if ask.questions.is_empty() {
        h += 16.0 + ask.lines.len() as f32 * 18.0 + if ask.options.is_empty() { 0.0 } else { 30.0 };
    } else {
        for (i, q) in ask.questions.iter().enumerate() {
            // The first question is the headline already; later ones get their own text.
            h += if i == 0 { 20.0 } else { 20.0 + rows(&q.text, 7.5) * 18.0 };
            for c in &q.options {
                h += 22.0 + if c.desc.is_empty() { 0.0 } else { rows(&c.desc, 6.5) * 16.0 };
            }
            h += 8.0;
        }
    }
    h + 12.0 + 36.0 + 2.0 * 16.0 // gap, actions, padding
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
    // A hidden value that opened a quote stays hidden until the quote closes.
    let mut open_quote: Option<char> = None;
    let opens = |v: &str| v.chars().next().filter(|c| matches!(c, '"' | '\'')).filter(|q| v.len() == 1 || !v[1..].contains(*q));
    for word in tidy(line).split(' ') {
        if let Some(q) = open_quote {
            if word.contains(q) {
                open_quote = None;
            }
            continue;
        }
        if hide_next && !word.is_empty() && word != "=" {
            out.push("•••".into());
            open_quote = opens(word);
            // `Authorization: Bearer abc`: the scheme is not the secret, the next word is.
            hide_next = matches!(word.trim_matches(['"', '\'']).to_ascii_lowercase().as_str(), "bearer" | "basic" | "token");
            continue;
        }
        if word == "=" && hide_next {
            out.push(word.to_string());
            continue;
        }
        // `?id=1&api_key=abc`, `--header=X-Api-Key:abc`: secrets inside a word's parameters.
        if let Some(masked) = mask_params(word) {
            out.push(masked);
            continue;
        }
        // `KEY=value` splits at `=`, `key: value` at `:`; `$env:API_KEY=value` keeps its `$env:`.
        let split = if word.contains('=') { word.split_once('=') } else { word.split_once(':') };
        if let Some((k, v)) = split.filter(|(k, v)| secret_key(k) && !v.is_empty()) {
            let sep = &word[k.len()..k.len() + 1];
            out.push(format!("{k}{sep}•••"));
            open_quote = opens(v);
            continue;
        }
        if looks_random(word) {
            out.push("•••".into());
            continue;
        }
        // `--token abc`, `Bearer abc`, `$env:GITHUB_TOKEN = abc`: hide the word after.
        let bare = word.trim_start_matches('-').trim_end_matches([':', '=']);
        let env = word.starts_with('$') || (bare.len() > 2 && bare.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_'));
        hide_next = !bare.is_empty() && secret_key(bare) && (word.starts_with('-') || word.ends_with(':') || bare.eq_ignore_ascii_case("bearer") || env);
        out.push(word.to_string());
    }
    out.join(" ")
}

/// `word` with each secret `name=value` (or `name:value`) among its `?&;,`
/// separated parts masked; `None` when there's nothing to mask past the first part.
fn mask_params(word: &str) -> Option<String> {
    let mut changed = false;
    let mut out = String::new();
    for (i, part) in word.split_inclusive(['&', '?', ';', ',']).enumerate() {
        let body = part.trim_end_matches(['&', '?', ';', ',']);
        let tail = &part[body.len()..];
        let hidden = body.split_once('=').and_then(|(k, v)| {
            if v.is_empty() {
                None
            } else if i > 0 && secret_key(k) {
                Some(format!("{k}=•••"))
            } else {
                // `--header=X-Api-Key:abc`
                v.split_once(':').filter(|(n, val)| secret_key(n) && !val.is_empty()).map(|(n, _)| format!("{k}={n}:•••"))
            }
        });
        match hidden {
            Some(h) => {
                changed = true;
                out.push_str(&h);
            }
            None => out.push_str(body),
        }
        out.push_str(tail);
    }
    changed.then_some(out)
}

/// The host of a URL, without credentials, port path or query.
pub fn host(url: &str) -> String {
    let rest = url.split("://").last().unwrap_or("");
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    authority.rsplit('@').next().unwrap_or("").to_string()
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
            ask.headline = format!("Fetch {}", host(s("url")));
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
            ask.questions = questions
                .iter()
                .take(4)
                .map(|q| Question {
                    header: cut(&mask(q["header"].as_str().unwrap_or("")), 24),
                    text: cut(&mask(q["question"].as_str().unwrap_or("")), 160),
                    multi: q["multiSelect"].as_bool().unwrap_or(false),
                    options: q["options"].as_array().map_or(Vec::new(), |o| {
                        o.iter().take(6).map(|x| Choice { label: cut(&mask(x["label"].as_str().unwrap_or("")), 48), desc: cut(&mask(x["description"].as_str().unwrap_or("")), 90) }).collect()
                    }),
                })
                .collect();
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
        assert_eq!(mask("curl -H \"Authorization: Bearer abc.def\" x"), "curl -H \"Authorization: ••• ••• x");
        assert_eq!(mask("$env:API_KEY=\"abc\"; run"), "$env:API_KEY=••• run");
        assert_eq!(mask("$env:GITHUB_TOKEN = \"abc\""), "$env:GITHUB_TOKEN = •••");
        assert_eq!(mask("app --password \"my secret pass\" go"), "app --password ••• go");
        assert_eq!(mask("API_KEY=\"a b c\" npm start"), "API_KEY=••• npm start");
        assert_eq!(host("https://user:pw@api.x.com:443/v1?key=abc"), "api.x.com:443");
        assert_eq!(mask("curl \"https://api.x.com/v1?id=1&api_key=S3CRET\""), "curl \"https://api.x.com/v1?id=1&api_key=•••");
        assert_eq!(mask("curl --header=X-Api-Key:abc url"), "curl --header=X-Api-Key:••• url");
        assert_eq!(mask("go run . -n=3"), "go run . -n=3");
        assert_eq!(host("https://api.x.com?key=abc"), "api.x.com");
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

        let m = summarize("AskUserQuestion", &json!({"questions": [
            {"header": "DB", "question": "Which DB?", "multiSelect": false, "options": [{"label": "Postgres", "description": "token=abc123"}, {"label": "SQLite"}]},
            {"header": "Extras", "question": "Which extras?", "multiSelect": true, "options": [{"label": "Auth"}, {"label": "Cache"}, {"label": "Queue"}]}]}));
        assert_eq!(m.questions.len(), 2);
        assert!(!m.questions[0].multi && m.questions[1].multi);
        assert_eq!(m.questions[0].options[0].desc, "token=•••");
        assert_eq!(m.questions[1].options.len(), 3);
        let one = fit_height(&q, 400.0);
        assert!(fit_height(&m, 400.0) > one + 100.0, "more questions need more room");
        assert_eq!(fit_height(&m, 400.0), fit_height(&m.clone(), 400.0));
        assert!(m.has_more() && !Ask::default().has_more());

        let p = summarize("ExitPlanMode", &json!({"plan": "intro\n# Ship v2\nmore"}));
        assert_eq!(p.lines, vec!["Ship v2"]);
    }
}
