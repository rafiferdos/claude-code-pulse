//! Progress from a session's transcript (`~/.claude/projects/<slug>/<id>.jsonl`).
//!
//! The file is read once and then tailed. Only structure is kept: tool names,
//! file base names, step texts, timestamps and token counts. Prompts and tool
//! output are never stored.

use std::collections::{BTreeMap, HashMap};
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;

use serde_json::Value;

use super::model::{base_name, past, Act, Agent, Ctx, Live, Slowest, Step};

/// Tool calls kept for the activity list.
const LOG_CAP: usize = 40;
pub const PLAN_TOOL: &str = "mcp__ccd_turn__update_plan";

/// What a tool call is doing, in words: `("edit", "Editing", "card.rs")`.
pub fn describe(tool: &str, a: &Value) -> (&'static str, String, String) {
    let s = |k: &str| a.get(k).and_then(Value::as_str).unwrap_or("");
    let cut = |t: &str, n: usize| {
        let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
        if t.chars().count() > n { format!("{}…", t.chars().take(n - 1).collect::<String>()) } else { t }
    };
    let host = super::ask::host;
    let quoted = |t: &str, n: usize| format!("\u{201c}{}\u{201d}", cut(t, n));
    let (cat, verb, target) = match tool {
        "Read" => ("read", "Reading", base_name(s("file_path"))),
        "NotebookRead" => ("read", "Reading", base_name(s("notebook_path"))),
        "Grep" => ("search", "Searching", quoted(s("pattern"), 32)),
        "Glob" => ("search", "Finding", cut(s("pattern"), 40)),
        "ToolSearch" => ("search", "Loading tools", cut(s("query"), 40)),
        "LSP" => ("search", "Inspecting", cut(if s("operation").is_empty() { s("symbol") } else { s("operation") }, 36)),
        "Edit" | "MultiEdit" => ("edit", "Editing", base_name(s("file_path"))),
        "Write" => ("edit", "Writing", base_name(s("file_path"))),
        "NotebookEdit" => ("edit", "Editing", base_name(s("notebook_path"))),
        "Bash" | "PowerShell" => ("shell", "Running", cut(if s("description").is_empty() { s("command") } else { s("description") }, 48)),
        "Monitor" => ("shell", "Watching", cut(if s("description").is_empty() { s("command") } else { s("description") }, 48)),
        "WebFetch" => ("web", "Fetching", host(s("url"))),
        "WebSearch" => ("web", "Searching web", quoted(s("query"), 36)),
        "Agent" | "Task" => ("agent", "Delegating", cut(s("description"), 40)),
        "Skill" => ("skill", "Using skill", cut(if s("skill").is_empty() { s("name") } else { s("skill") }, 36)),
        "AskUserQuestion" => ("ask", "Asking you", String::new()),
        "TodoWrite" | "EnterPlanMode" | "ExitPlanMode" | "TaskCreate" | "TaskUpdate" | "TaskList" | "TaskGet" => ("plan", "Updating plan", String::new()),
        t if t.starts_with("mcp__ccd_") => ("plan", "Updating plan", String::new()),
        t if t.starts_with("mcp__") => {
            let mut parts = t.split("__").skip(1);
            let server = parts.next().unwrap_or("");
            let name = parts.next().unwrap_or("");
            let lower = server.to_ascii_lowercase();
            let web = ["browser", "chrome", "playwright", "devtools"].iter().any(|w| lower.contains(w));
            let server = server.trim_start_matches("claude_ai_").trim_start_matches("plugin_").replace('_', " ");
            return (if web { "web" } else { "mcp" }, name.replace(['_', '-'], " "), server);
        }
        other => return ("other", other.to_string(), String::new()),
    };
    (cat, verb.to_string(), target)
}

/// Milliseconds since the epoch from an RFC 3339 UTC timestamp.
pub fn iso_ms(s: &str) -> Option<u64> {
    let b = s.as_bytes();
    if b.len() < 19 {
        return None;
    }
    let num = |from: usize, len: usize| s.get(from..from + len)?.parse::<i64>().ok();
    let (y, mo, d, h, mi, se) = (num(0, 4)?, num(5, 2)?, num(8, 2)?, num(11, 2)?, num(14, 2)?, num(17, 2)?);
    let ms = if b.get(19) == Some(&b'.') {
        let digits: String = s[20..].chars().take_while(|c| c.is_ascii_digit()).take(3).collect();
        format!("{digits:0<3}").parse::<i64>().unwrap_or(0)
    } else {
        0
    };
    // Days from civil (Howard Hinnant).
    let y = if mo <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (mo + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    u64::try_from(((days * 24 + h) * 60 + mi) * 60 + se).ok().map(|secs| secs * 1000 + ms as u64)
}

/// Everything the transcript says so far.
#[derive(Default)]
pub struct State {
    pub cwd: String,
    pub title: String,
    pub custom_title: String,
    pub model: String,
    pub steps: Vec<Step>,
    pub turn_start: u64,
    pub turn_end: u64,
    /// A prompt arrived and the turn has not reported its end.
    pub open_turn: bool,
    pub last_ms: u64,
    pub ctx_tokens: u64,
    pub max_ctx: u64,
    tools: u32,
    tokens: u64,
    last_message: String,
    log: Vec<Act>,
    pending: HashMap<String, (usize, String)>,
    counts: BTreeMap<String, u32>,
    files: Vec<String>,
    edits: BTreeMap<String, u32>,
    errors: u32,
    last_error: String,
    slowest: Slowest,
    agents: Vec<Agent>,
    agent_ids: HashMap<String, usize>,
    task_ids: Vec<usize>,
    /// The newest tool call still waiting for its result, as a safe summary.
    pending_ask: Option<(String, super::ask::Ask, u64)>,
}

impl State {
    fn new_turn(&mut self, at: u64) {
        if !self.steps.is_empty() && self.steps.iter().all(|s| s.status == "completed") {
            self.steps.clear();
        }
        self.turn_start = at;
        self.turn_end = 0;
        self.open_turn = true;
        self.tools = 0;
        self.tokens = 0;
        self.log.clear();
        self.pending.clear();
        self.pending_ask = None;
        self.counts.clear();
        self.files.clear();
        self.edits.clear();
        self.errors = 0;
        self.last_error.clear();
        self.slowest = Slowest::default();
        self.agents.retain(|a| a.is_live);
        self.agent_ids.clear();
    }

    fn end_turn(&mut self, at: u64) {
        self.open_turn = false;
        self.turn_end = at;
        for act in &mut self.log {
            if act.is_live {
                act.is_live = false;
                act.verb = past(&act.verb);
            }
        }
        self.pending.clear();
        self.pending_ask = None;
        for agent in &mut self.agents {
            if agent.is_live {
                agent.is_live = false;
                agent.ended_at = at;
            }
        }
    }

    pub fn apply(&mut self, line: &str) {
        // Request mirrors and bookkeeping can be megabytes; none of it matters here.
        if line.starts_with("{\"type\":\"api-request") || line.starts_with("{\"type\":\"data-flow") || line.starts_with("{\"type\":\"file-history") {
            return;
        }
        let Ok(v) = serde_json::from_str::<Value>(line) else { return };
        let kind = v.get("type").and_then(Value::as_str).unwrap_or("");
        let at = v.get("timestamp").and_then(Value::as_str).and_then(iso_ms);
        if let Some(at) = at {
            self.last_ms = self.last_ms.max(at);
        }
        let at = at.unwrap_or(self.last_ms);
        if v.get("isSidechain").and_then(Value::as_bool) == Some(true) {
            return;
        }
        if let Some(cwd) = v.get("cwd").and_then(Value::as_str) {
            if self.cwd.is_empty() {
                self.cwd = cwd.to_string();
            }
        }
        match kind {
            "user" => self.user(&v, at),
            "assistant" => self.assistant(&v, at),
            "system" => match v.get("subtype").and_then(Value::as_str) {
                Some("turn_duration") => self.end_turn(at),
                Some("stop_hook_summary") if self.open_turn && self.pending.is_empty() => self.end_turn(at),
                _ => {}
            },
            "custom-title" => self.custom_title = v.get("customTitle").and_then(Value::as_str).unwrap_or("").to_string(),
            "ai-title" => self.title = v.get("aiTitle").and_then(Value::as_str).unwrap_or("").to_string(),
            _ => {}
        }
    }

    fn user(&mut self, v: &Value, at: u64) {
        let content = &v["message"]["content"];
        if let Some(blocks) = content.as_array() {
            let mut any_result = false;
            for block in blocks {
                if block.get("type").and_then(Value::as_str) == Some("tool_result") {
                    any_result = true;
                    let id = block.get("tool_use_id").and_then(Value::as_str).unwrap_or("");
                    let is_error = block.get("is_error").and_then(Value::as_bool) == Some(true);
                    self.finish_tool(id, at, is_error, v.get("toolUseResult"));
                }
            }
            if any_result {
                return;
            }
        }
        let meta = v.get("isMeta").and_then(Value::as_bool) == Some(true)
            || v.get("isCompactSummary").and_then(Value::as_bool) == Some(true)
            || v.get("sourceToolUseID").is_some();
        let text = content.as_str().map(str::to_string).or_else(|| {
            content.as_array().map(|b| b.iter().filter_map(|x| x.get("text").and_then(Value::as_str)).collect::<Vec<_>>().join(" "))
        });
        // "[Request interrupted by user]" ends the turn; no turn_duration follows it.
        if text.as_deref().is_some_and(|t| t.trim_start().starts_with("[Request interrupted")) {
            if self.open_turn {
                self.end_turn(at);
            }
            return;
        }
        let command = text.as_deref().is_some_and(|t| t.trim_start().starts_with("<local-command") || t.trim_start().starts_with("<command-"));
        let prompt = v.get("promptSource").is_some() || (!meta && !command && text.is_some_and(|t| !t.trim().is_empty()));
        if prompt && !meta {
            self.new_turn(at);
        }
    }

    fn assistant(&mut self, v: &Value, at: u64) {
        let message = &v["message"];
        if let Some(model) = message.get("model").and_then(Value::as_str) {
            if !model.starts_with('<') {
                self.model = model.to_string();
            }
        }
        if let Some(usage) = message.get("usage") {
            let n = |k: &str| usage.get(k).and_then(Value::as_u64).unwrap_or(0);
            let ctx = n("input_tokens") + n("cache_read_input_tokens") + n("cache_creation_input_tokens");
            if ctx > 0 {
                self.ctx_tokens = ctx;
                self.max_ctx = self.max_ctx.max(ctx);
            }
            let id = message.get("id").and_then(Value::as_str).unwrap_or("");
            if id != self.last_message {
                self.last_message = id.to_string();
                self.tokens += n("output_tokens");
            }
        }
        if !self.open_turn && self.turn_start == 0 {
            // A transcript that starts mid-session still gets a clock.
            self.new_turn(at);
        }
        let Some(blocks) = message.get("content").and_then(Value::as_array) else { return };
        for block in blocks {
            if block.get("type").and_then(Value::as_str) != Some("tool_use") {
                continue;
            }
            let name = block.get("name").and_then(Value::as_str).unwrap_or("");
            let id = block.get("id").and_then(Value::as_str).unwrap_or("").to_string();
            let input = block.get("input").cloned().unwrap_or(Value::Null);
            self.start_tool(name, id, &input, at);
        }
    }

    fn start_tool(&mut self, name: &str, id: String, input: &Value, at: u64) {
        self.open_turn = true;
        self.pending_ask = Some((id.clone(), super::ask::summarize(name, input), at));
        self.plan_update(name, input);
        let (cat, verb, target) = describe(name, input);
        if cat == "plan" {
            return;
        }
        self.tools += 1;
        *self.counts.entry(cat.to_string()).or_default() += 1;
        if cat == "edit" && !target.is_empty() {
            self.files.retain(|f| f != &target);
            self.files.push(target.clone());
            *self.edits.entry(target.clone()).or_default() += 1;
        }
        if cat == "agent" {
            let s = |k: &str| input.get(k).and_then(Value::as_str).unwrap_or("").to_string();
            let kind = if s("subagent_type").is_empty() { "agent".to_string() } else { s("subagent_type") };
            self.agent_ids.insert(id.clone(), self.agents.len());
            self.agents.push(Agent { kind, desc: s("description"), is_live: true, start_time: at, ..Agent::default() });
        }
        self.log.push(Act { cat: cat.to_string(), verb, target, at, ms: 0, is_live: true, is_error: false });
        if self.log.len() > LOG_CAP {
            let drop = self.log.len() - LOG_CAP;
            self.log.drain(..drop);
            self.pending.retain(|_, (i, _)| *i >= drop);
            for (i, _) in self.pending.values_mut() {
                *i -= drop;
            }
        }
        self.pending.insert(id, (self.log.len() - 1, name.to_string()));
    }

    fn finish_tool(&mut self, id: &str, at: u64, is_error: bool, result: Option<&Value>) {
        if self.pending_ask.as_ref().is_some_and(|(p, _, _)| p == id) {
            self.pending_ask = None;
        }
        if let Some(&index) = self.agent_ids.get(id) {
            if let Some(agent) = self.agents.get_mut(index) {
                agent.is_live = false;
                agent.ended_at = at;
                agent.is_failed = is_error;
                if let Some(t) = result.and_then(|r| r.get("totalTokens")).and_then(Value::as_u64) {
                    agent.tokens = t;
                }
            }
        }
        let Some((index, _)) = self.pending.remove(id) else { return };
        let Some(act) = self.log.get_mut(index) else { return };
        act.is_live = false;
        act.ms = at.saturating_sub(act.at);
        act.verb = past(&act.verb);
        act.is_error = is_error;
        if is_error {
            self.errors += 1;
            self.last_error = format!("{} {}", act.verb, act.target).trim().to_string();
        }
        if act.ms > self.slowest.ms {
            self.slowest = Slowest { verb: act.verb.clone(), target: act.target.clone(), ms: act.ms };
        }
    }

    /// Steps from TodoWrite, the desktop app's plan tool, or TaskCreate/TaskUpdate.
    fn plan_update(&mut self, name: &str, input: &Value) {
        let todo = |t: &Value| Step {
            text: ["content", "text", "subject", "title", "description"]
                .iter()
                .find_map(|k| t.get(*k).and_then(Value::as_str).filter(|s| !s.is_empty()))
                .unwrap_or("")
                .to_string(),
            status: match t.get("status").and_then(Value::as_str).unwrap_or("pending") {
                "completed" | "done" => "completed",
                "in_progress" | "active" => "in_progress",
                _ => "pending",
            }
            .to_string(),
        };
        match name {
            "TodoWrite" => {
                if let Some(todos) = input.get("todos").and_then(Value::as_array) {
                    self.steps = todos.iter().map(todo).collect();
                }
            }
            PLAN_TOOL => {
                if let Some(items) = input.get("items").and_then(Value::as_array) {
                    self.steps = items.iter().map(todo).collect();
                    return;
                }
                if let Some(done) = input.get("done").and_then(Value::as_array) {
                    for i in done.iter().filter_map(Value::as_u64) {
                        if let Some(s) = self.steps.get_mut(i as usize) {
                            s.status = "completed".into();
                        }
                    }
                }
                if input.get("advance").and_then(Value::as_bool) == Some(true) {
                    if let Some(s) = self.steps.iter_mut().find(|s| s.status == "in_progress") {
                        s.status = "completed".into();
                    }
                    if let Some(s) = self.steps.iter_mut().find(|s| s.status == "pending") {
                        s.status = "in_progress".into();
                    }
                }
            }
            "TaskCreate" => {
                let step = todo(input);
                if !step.text.is_empty() {
                    self.task_ids.push(self.steps.len());
                    self.steps.push(step);
                }
            }
            "TaskUpdate" => {
                let id = input.get("taskId").and_then(|i| i.as_str().map(str::to_string).or(i.as_u64().map(|n| n.to_string())));
                let index = id.and_then(|i| i.parse::<usize>().ok()).and_then(|n| self.task_ids.get(n.wrapping_sub(1)).copied());
                if let (Some(index), Some(status)) = (index, input.get("status").and_then(Value::as_str)) {
                    if let Some(s) = self.steps.get_mut(index) {
                        s.status = todo(&serde_json::json!({ "status": status })).status;
                    }
                }
            }
            _ => {}
        }
    }

    /// What the newest unanswered tool call wants. Only meaningful when
    /// another source already says the session waits for the person.
    pub fn pending_ask(&self) -> Option<&super::ask::Ask> {
        self.pending_ask.as_ref().map(|(_, a, _)| a)
    }

    /// An unanswered question or plan approval, with when it was asked. These
    /// tools always wait for the person; an unanswered Bash may just be slow.
    pub fn blocking_ask(&self) -> Option<(&super::ask::Ask, u64)> {
        self.pending_ask
            .as_ref()
            .filter(|(_, a, _)| self.open_turn && matches!(a.tool.as_str(), "AskUserQuestion" | "ExitPlanMode"))
            .map(|(_, a, at)| (a, *at))
    }

    pub fn context_window(&self) -> u64 {
        if self.max_ctx > 200_000 || self.model.contains("[1m]") || self.model.ends_with("-1m") { 1_000_000 } else { 200_000 }
    }

    /// The live record for this transcript.
    pub fn live(&self, session_id: &str, project: &str, working: bool) -> Live {
        let window = self.context_window();
        let mut log: Vec<Act> = self.log.iter().rev().take(20).rev().cloned().collect();
        let mut agents = self.agents.clone();
        if !working {
            for act in &mut log {
                if act.is_live {
                    act.is_live = false;
                    act.verb = past(&act.verb);
                }
            }
            for a in &mut agents {
                a.is_live = false;
            }
        }
        Live {
            v: 2,
            session_id: session_id.to_string(),
            project: project.to_string(),
            is_working: working,
            started_at: self.turn_start,
            ended_at: if working { 0 } else { self.turn_end.max(self.last_ms) },
            updated_at: self.last_ms,
            tools: self.tools,
            tokens: self.tokens,
            steps: self.steps.clone(),
            counts: self.counts.clone(),
            files: self.files.clone(),
            log,
            agents,
            ctx: Ctx { percent: (self.ctx_tokens as f32 / window as f32 * 100.0).min(100.0), tokens: self.ctx_tokens, window },
            edits: self.edits.clone(),
            errors: self.errors,
            last_error: self.last_error.clone(),
            slowest: self.slowest.clone(),
            ..Live::default()
        }
    }
}

/// A transcript being followed: the state plus where reading stopped.
pub struct Tail {
    pub path: PathBuf,
    offset: u64,
    partial: Vec<u8>,
    pub state: State,
    pub modified: Option<std::time::SystemTime>,
}

impl Tail {
    pub fn new(path: PathBuf) -> Self {
        Self { path, offset: 0, partial: Vec::new(), state: State::default(), modified: None }
    }

    /// Reads what was appended since last time. Returns true if anything was.
    pub fn poll(&mut self) -> bool {
        let Ok(meta) = std::fs::metadata(&self.path) else { return false };
        let len = meta.len();
        self.modified = meta.modified().ok();
        if len < self.offset {
            // Rewritten from scratch: start over.
            *self = Self::new(self.path.clone());
        }
        if len == self.offset {
            return false;
        }
        let Ok(mut file) = std::fs::File::open(&self.path) else { return false };
        if file.seek(SeekFrom::Start(self.offset)).is_err() {
            return false;
        }
        let mut buf = Vec::with_capacity((len - self.offset) as usize);
        if file.take(len - self.offset).read_to_end(&mut buf).is_err() {
            return false;
        }
        self.offset += buf.len() as u64;
        let mut data = std::mem::take(&mut self.partial);
        data.extend_from_slice(&buf);
        let mut start = 0;
        for (i, &b) in data.iter().enumerate() {
            if b == b'\n' {
                if let Ok(line) = std::str::from_utf8(&data[start..i]) {
                    self.state.apply(line.trim_end_matches('\r'));
                }
                start = i + 1;
            }
        }
        self.partial = data[start..].to_vec();
        true
    }
}

/// `~/.claude/projects/<slug>/<id>.jsonl`, found by id (the slug scheme varies).
pub fn find(session_id: &str, cwd: &str) -> Option<PathBuf> {
    let projects = crate::paths::claude_home().join("projects");
    let file = format!("{session_id}.jsonl");
    let slug: String = cwd.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let direct = projects.join(&slug).join(&file);
    if direct.exists() {
        return Some(direct);
    }
    std::fs::read_dir(&projects).ok()?.flatten().map(|e| e.path().join(&file)).find(|p| p.exists())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(lines: &[&str]) -> State {
        let mut s = State::default();
        for l in lines {
            s.apply(l);
        }
        s
    }

    const PROMPT: &str = r#"{"type":"user","promptSource":"typed","timestamp":"2026-12-04T10:00:00.000Z","cwd":"D:\\dev\\shop","message":{"role":"user","content":"secret prompt text"}}"#;

    #[test]
    fn parses_iso_timestamps() {
        assert_eq!(iso_ms("1970-01-01T00:00:01.5Z"), Some(1500));
        assert_eq!(iso_ms("2026-12-04T10:00:00.000Z"), Some(1_796_378_400_000));
        assert_eq!(iso_ms("bad"), None);
    }

    #[test]
    fn pairs_tools_counts_and_steps() {
        let s = feed(&[
            PROMPT,
            r#"{"type":"assistant","timestamp":"2026-12-04T10:00:01.000Z","message":{"id":"m1","model":"claude-opus-5-5","usage":{"input_tokens":10,"cache_read_input_tokens":50000,"output_tokens":40},"content":[{"type":"tool_use","id":"t0","name":"TodoWrite","input":{"todos":[{"content":"Scan","status":"completed"},{"content":"Fix","status":"in_progress"},{"content":"Test","status":"pending"}]}}]}}"#,
            r#"{"type":"assistant","timestamp":"2026-12-04T10:00:02.000Z","message":{"id":"m1","usage":{"output_tokens":40},"content":[{"type":"tool_use","id":"t1","name":"Edit","input":{"file_path":"D:\\dev\\shop\\src\\cart.rs"}}]}}"#,
            r#"{"type":"user","timestamp":"2026-12-04T10:00:04.500Z","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":"ok"}]}}"#,
            r#"{"type":"assistant","timestamp":"2026-12-04T10:00:05.000Z","message":{"id":"m2","usage":{"output_tokens":7},"content":[{"type":"tool_use","id":"t2","name":"Bash","input":{"command":"cargo test","description":"Run tests"}}]}}"#,
            r#"{"type":"user","timestamp":"2026-12-04T10:00:15.000Z","message":{"content":[{"type":"tool_result","tool_use_id":"t2","is_error":true,"content":"fail"}]}}"#,
            r#"{"type":"assistant","timestamp":"2026-12-04T10:00:16.000Z","message":{"id":"m3","content":[{"type":"tool_use","id":"t3","name":"Read","input":{"file_path":"C:/x/lib.rs"}}]}}"#,
        ]);
        let live = s.live("abc", "shop", true);
        assert_eq!(live.steps.len(), 3);
        assert_eq!(live.current(), 1);
        assert_eq!(live.tools, 3, "plan updates are not counted as work");
        assert_eq!(live.tokens, 47, "each message counts once");
        assert_eq!(live.log[0].verb, "Edited");
        assert_eq!(live.log[0].target, "cart.rs");
        assert_eq!(live.log[0].ms, 2500);
        assert!(live.log[1].is_error);
        assert_eq!(live.errors, 1);
        assert_eq!(live.last_error, "Ran Run tests");
        assert_eq!(live.slowest.ms, 10_000);
        assert!(live.log[2].is_live, "Read has no result yet");
        assert_eq!(live.changed(), vec![("cart.rs".to_string(), 1)]);
        assert_eq!(live.ctx.tokens, 50_010);
        assert_eq!(live.ctx.window, 200_000);
        assert_eq!(live.started_at, iso_ms("2026-12-04T10:00:00.000Z").unwrap());
        assert!(s.open_turn);
        assert!(!format!("{live:?}").contains("secret"), "prompts are never kept");
    }

    #[test]
    fn questions_block_but_slow_commands_do_not() {
        let ask = r#"{"type":"assistant","timestamp":"2026-12-04T10:00:02.000Z","message":{"id":"m1","content":[{"type":"tool_use","id":"q1","name":"AskUserQuestion","input":{"questions":[{"question":"Which DB?","options":[{"label":"Postgres"},{"label":"SQLite"}]}]}}]}}"#;
        let mut s = feed(&[PROMPT, ask]);
        let (a, at) = s.blocking_ask().expect("an unanswered question waits for you");
        assert_eq!((a.headline.as_str(), at), ("Which DB?", iso_ms("2026-12-04T10:00:02.000Z").unwrap()));
        s.apply(r#"{"type":"user","timestamp":"2026-12-04T10:00:09.000Z","message":{"content":[{"type":"tool_result","tool_use_id":"q1","content":"Postgres"}]}}"#);
        assert!(s.blocking_ask().is_none(), "answered");
        let bash = r#"{"type":"assistant","timestamp":"2026-12-04T10:00:02.000Z","message":{"id":"m2","content":[{"type":"tool_use","id":"b1","name":"Bash","input":{"command":"cargo build"}}]}}"#;
        let s = feed(&[PROMPT, bash]);
        assert!(s.pending_ask().is_some() && s.blocking_ask().is_none(), "a slow command is not a question");
    }

    #[test]
    fn turn_end_and_new_turn_reset() {
        let mut s = feed(&[
            PROMPT,
            r#"{"type":"assistant","timestamp":"2026-12-04T10:00:02.000Z","message":{"id":"m1","content":[{"type":"tool_use","id":"a1","name":"Agent","input":{"description":"Map code","subagent_type":"Explore"}}]}}"#,
        ]);
        assert!(s.live("x", "p", true).agents[0].is_live);
        s.apply(r#"{"type":"system","subtype":"turn_duration","timestamp":"2026-12-04T10:01:00.000Z"}"#);
        assert!(!s.open_turn);
        let live = s.live("x", "p", false);
        assert!(!live.agents[0].is_live);
        assert_eq!(live.log[0].verb, "Delegated");
        s.apply(r#"{"type":"user","promptSource":"typed","timestamp":"2026-12-04T10:05:00.000Z","message":{"content":"next"}}"#);
        let live = s.live("x", "p", true);
        assert_eq!((live.tools, live.log.len()), (0, 0));
        assert!(s.open_turn);
    }

    #[test]
    fn desktop_plan_tool_and_task_tools() {
        let mut s = feed(&[
            PROMPT,
            r#"{"type":"assistant","timestamp":"2026-12-04T10:00:02.000Z","message":{"id":"m1","content":[{"type":"tool_use","id":"p1","name":"mcp__ccd_turn__update_plan","input":{"items":[{"content":"A","status":"in_progress"},{"content":"B","status":"pending"}]}}]}}"#,
        ]);
        s.apply(r#"{"type":"assistant","timestamp":"2026-12-04T10:00:03.000Z","message":{"id":"m2","content":[{"type":"tool_use","id":"p2","name":"mcp__ccd_turn__update_plan","input":{"advance":true}}]}}"#);
        let live = s.live("x", "p", true);
        assert_eq!(live.steps[0].status, "completed");
        assert_eq!(live.steps[1].status, "in_progress");
        let mut t = feed(&[PROMPT]);
        t.apply(r#"{"type":"assistant","timestamp":"2026-12-04T10:00:03.000Z","message":{"id":"m","content":[{"type":"tool_use","id":"c1","name":"TaskCreate","input":{"subject":"Write docs"}},{"type":"tool_use","id":"c2","name":"TaskCreate","input":{"subject":"Ship"}},{"type":"tool_use","id":"u1","name":"TaskUpdate","input":{"taskId":"1","status":"completed"}}]}}"#);
        let live = t.live("x", "p", true);
        assert_eq!(live.steps.iter().map(|s| s.status.as_str()).collect::<Vec<_>>(), ["completed", "pending"]);
    }

    #[test]
    fn describes_tools_like_the_pulse_mod() {
        let (cat, verb, target) = describe("Edit", &serde_json::json!({"file_path": "C:/x/hooks/desktop.tsx"}));
        assert_eq!((cat, verb.as_str(), target.as_str()), ("edit", "Editing", "desktop.tsx"));
        assert_eq!(describe("mcp__plugin_playwright_playwright__browser_click", &Value::Null).0, "web");
        assert_eq!(describe("mcp__claude_ai_Notion__notion-search", &Value::Null).0, "mcp");
        assert_eq!(describe("WebFetch", &serde_json::json!({"url": "https://docs.rs/egui/latest"})).2, "docs.rs");
    }
}
