//! The shape of one session's progress, whichever source filled it in, and
//! the text helpers every view uses.

use std::collections::BTreeMap;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Live {
    pub v: u32,
    pub session_id: String,
    pub project: String,
    pub is_working: bool,
    pub started_at: u64,
    pub ended_at: u64,
    pub updated_at: u64,
    pub tools: u32,
    pub tokens: u64,
    pub steps: Vec<Step>,
    pub counts: BTreeMap<String, u32>,
    pub files: Vec<String>,
    pub log: Vec<Act>,
    pub agents: Vec<Agent>,
    pub ctx: Ctx,
    pub sys: Sys,
    pub edits: BTreeMap<String, u32>,
    pub errors: u32,
    pub last_error: String,
    pub slowest: Slowest,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Step {
    pub text: String,
    pub status: String,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Act {
    pub cat: String,
    pub verb: String,
    pub target: String,
    pub at: u64,
    pub ms: u64,
    pub is_live: bool,
    pub is_error: bool,
}

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Agent {
    #[serde(rename = "type")]
    pub kind: String,
    pub desc: String,
    /// v1 files listed live agents only.
    #[serde(default = "yes")]
    pub is_live: bool,
    pub is_failed: bool,
    pub start_time: u64,
    pub ended_at: u64,
    pub tokens: u64,
    pub samples: Vec<f64>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Ctx {
    pub percent: f32,
    pub tokens: u64,
    pub window: u64,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Sys {
    pub is_live: bool,
    pub cpu: f32,
    pub used: f64,
    pub total: f64,
    pub cpu_hist: Vec<f32>,
    pub mem_hist: Vec<f32>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Slowest {
    pub verb: String,
    pub target: String,
    pub ms: u64,
}

pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// Strips paths and fixes tenses in a live record, whatever wrote it.
pub fn clean(mut live: Live) -> Live {
    live.project = base_name(&live.project);
    live.files = live.files.iter().map(|f| base_name(f)).collect();
    live.edits = live.edits.iter().map(|(f, n)| (base_name(f), *n)).collect();
    live.last_error = tidy(&live.last_error);
    live.slowest.target = tidy(&live.slowest.target);
    for act in &mut live.log {
        act.target = tidy(&act.target);
        // A stopped session has nothing running, whatever its last write said.
        act.is_live &= live.is_working;
        if !act.is_live {
            act.verb = past(&act.verb);
        }
    }
    live.slowest.verb = past(&live.slowest.verb);
    for step in &mut live.steps {
        step.text = tidy(&step.text);
    }
    live
}

impl Live {
    pub fn done_count(&self) -> usize {
        self.steps.iter().filter(|s| s.status == "completed").count()
    }

    pub fn all_done(&self) -> bool {
        !self.steps.is_empty() && self.done_count() == self.steps.len()
    }

    pub fn current(&self) -> usize {
        self.steps.iter().position(|s| s.status == "in_progress").unwrap_or_else(|| self.done_count())
    }

    /// The live action, else the latest one.
    pub fn now_act(&self) -> Option<&Act> {
        self.log.iter().rev().find(|a| a.is_live).or(self.log.last())
    }

    /// Seconds of this turn so far, or its whole length once it ended.
    pub fn elapsed_secs(&self) -> Option<u64> {
        if self.started_at == 0 {
            return None;
        }
        let end = if self.is_working {
            now_ms()
        } else if self.ended_at > 0 {
            self.ended_at
        } else {
            self.updated_at
        };
        Some(end.saturating_sub(self.started_at) / 1000)
    }

    pub fn tools_per_minute(&self) -> f32 {
        let mins = self.elapsed_secs().unwrap_or(0) as f32 / 60.0;
        if mins < 0.05 { 0.0 } else { self.tools as f32 / mins }
    }

    pub fn average_ms(&self) -> Option<u64> {
        let done: Vec<u64> = self.log.iter().filter(|a| !a.is_live && a.ms > 0).map(|a| a.ms).collect();
        (!done.is_empty()).then(|| done.iter().sum::<u64>() / done.len() as u64)
    }

    /// The file being worked on: the newest edit, else the newest read.
    /// (name, verb, edits to it this turn, still running)
    pub fn focus_file(&self) -> Option<(&str, &str, u32, bool)> {
        let pick = |cat: &str| self.log.iter().rev().find(|a| a.cat == cat && !a.target.is_empty());
        let a = pick("edit").or_else(|| pick("read"))?;
        Some((a.target.as_str(), a.verb.as_str(), self.edits.get(&a.target).copied().unwrap_or(0), a.is_live))
    }

    /// Edits per changed file, newest first; v1 files carry no counts.
    pub fn changed(&self) -> Vec<(String, u32)> {
        let mut out: Vec<(String, u32)> = self
            .files
            .iter()
            .rev()
            .map(|f| (f.clone(), self.edits.get(f).copied().unwrap_or(1)))
            .collect();
        for (f, n) in &self.edits {
            if !self.files.contains(f) {
                out.push((f.clone(), *n));
            }
        }
        out
    }

    pub fn idle_for(&self) -> Duration {
        if self.is_working {
            return Duration::ZERO;
        }
        Duration::from_millis(now_ms().saturating_sub(self.updated_at.max(self.ended_at)))
    }
}

// ---------------------------------------------------------------------------
// Sessions
// ---------------------------------------------------------------------------

/// Where a session runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    #[default]
    Terminal,
    Desktop,
    Ide,
}

impl Source {
    pub fn label(self) -> &'static str {
        match self {
            Source::Terminal => "Terminal",
            Source::Desktop => "Desktop",
            Source::Ide => "Editor",
        }
    }
}

/// What a session is doing, most urgent first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Permission,
    Waiting,
    Working,
    Error,
    Finished,
    #[default]
    Idle,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Status::Permission => "Needs permission",
            Status::Waiting => "Waiting for you",
            Status::Working => "Working",
            Status::Error => "Error",
            Status::Finished => "Finished",
            Status::Idle => "Idle",
        }
    }

    pub fn needs_you(self) -> bool {
        matches!(self, Status::Permission | Status::Waiting)
    }
}

/// One live Claude Code session and its progress.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Session {
    pub id: String,
    pub pid: u32,
    pub source: Source,
    pub project: String,
    /// The session's name as Claude shows it (title), never the prompt.
    pub title: String,
    pub status: Status,
    /// What it waits for, path-free ("Allow Bash?").
    pub detail: String,
    pub live: Live,
    /// Last sign of life, ms since the epoch.
    pub last_ms: u64,
    /// What it asks for, when it waits for the person.
    pub ask: Option<super::ask::Ask>,
    /// When it started waiting for the person, ms since the epoch.
    pub waiting_since: u64,
    /// The git branch of its folder, if any.
    #[serde(default)]
    pub branch: String,
    /// Its folder: only to open it on request; never shown or saved.
    #[serde(skip)]
    pub cwd: String,
}

impl Session {
    /// Working but nothing new for a while (4 min; 10 while a tool runs), or
    /// the last three calls all failed.
    pub fn stuck(&self, now: u64) -> bool {
        if self.status != Status::Working {
            return false;
        }
        let quiet = now.saturating_sub(self.last_ms);
        let running = self.live.log.iter().any(|a| a.is_live);
        let limit = if running { 600_000 } else { 240_000 };
        let tail: Vec<_> = self.live.log.iter().rev().filter(|a| !a.is_live).take(3).collect();
        (self.last_ms > 0 && quiet > limit) || (tail.len() == 3 && tail.iter().all(|a| a.is_error))
    }

    pub fn needs_you(&self) -> bool {
        self.status.needs_you()
    }
}

// ---------------------------------------------------------------------------
// Text
// ---------------------------------------------------------------------------

pub fn clock(secs: u64) -> String {
    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m:02}:{s:02}") }
}

pub fn tokens(count: u64) -> String {
    match count {
        0..=999 => count.to_string(),
        1_000..=9_999 => format!("{:.1}k", count as f64 / 1e3),
        10_000..=999_999 => format!("{}k", count / 1000),
        _ => format!("{:.1}M", count as f64 / 1e6),
    }
}

pub fn duration(ms: u64) -> String {
    match ms {
        0..=999 => format!("{ms}ms"),
        1_000..=59_999 => format!("{:.1}s", ms as f64 / 1e3),
        60_000..=3_599_999 => format!("{}m {:02}s", ms / 60_000, ms / 1000 % 60),
        _ => format!("{}h {:02}m", ms / 3_600_000, ms / 60_000 % 60),
    }
}

pub fn span(d: Duration) -> String {
    let mins = d.as_secs() / 60;
    match mins {
        0 => "now".into(),
        1..=59 => format!("{mins}m"),
        60..=1439 => format!("{}h {:02}m", mins / 60, mins % 60),
        _ => format!("{}d {}h", mins / 1440, mins / 60 % 24),
    }
}

/// Paths never show: every path-like word becomes its last name (URLs stay).
pub fn tidy(s: &str) -> String {
    s.split(' ')
        .map(|word| {
            let core = word.trim_matches(|c| matches!(c, '"' | '\'' | '(' | ')' | ',' | ';'));
            let is_path = !core.contains("://")
                && core.chars().any(char::is_alphanumeric)
                && (core.contains('\\') || (core.contains('/') && (core.contains(':') || core.starts_with(['/', '~', '.']))));
            if !is_path {
                return word.to_string();
            }
            let last = core.trim_end_matches(['\\', '/']).rsplit(['\\', '/']).next().unwrap_or(core);
            word.replace(core, last)
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The mod names actions as they run ("Running"); a finished one reads "Ran".
pub fn past(verb: &str) -> String {
    let done = match verb {
        "Running" => "Ran",
        "Reading" => "Read",
        "Writing" => "Wrote",
        "Finding" => "Found",
        "Thinking" => "Thought",
        "Editing" => "Edited",
        "Searching" => "Searched",
        "Fetching" => "Fetched",
        "Delegating" => "Delegated",
        "Fixing" => "Fixed",
        "Updating" => "Updated",
        "Using" => "Used",
        "Loading" => "Loaded",
        "Inspecting" => "Inspected",
        "Asking" => "Asked",
        "Looking" => "Looked",
        "Watching" => "Watched",
        "Working" => "Worked",
        other => other,
    };
    done.to_string()
}

/// A project's folder name, whatever form the path came in.
pub fn base_name(path: &str) -> String {
    path.trim_end_matches(['\\', '/']).rsplit(['\\', '/']).next().unwrap_or(path).to_string()
}

pub fn gb(bytes: f64) -> String {
    format!("{:.1}", bytes / 1_073_741_824.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn focus_file_prefers_the_newest_edit() {
        let act = |cat: &str, verb: &str, target: &str, live: bool| Act { cat: cat.into(), verb: verb.into(), target: target.into(), is_live: live, ..Act::default() };
        let mut live = Live::default();
        assert_eq!(live.focus_file(), None);
        live.log.push(act("read", "Read", "a.rs", false));
        assert_eq!(live.focus_file(), Some(("a.rs", "Read", 0, false)));
        live.log.push(act("edit", "Edited", "b.rs", false));
        live.edits.insert("b.rs".into(), 2);
        live.log.push(act("read", "Reading", "c.rs", true));
        live.log.push(act("shell", "Running", "cargo test", true));
        assert_eq!(live.focus_file(), Some(("b.rs", "Edited", 2, false)), "an edit outranks a later read");
    }

    #[test]
    fn reads_v1_and_v2_live_files() {
        let v1: Live = serde_json::from_str(
            r#"{"v":1,"isWorking":true,"startedAt":5,"tools":3,"tokens":143000,
                "steps":[{"text":"Scan","status":"completed"},{"text":"Edit","status":"in_progress"}],
                "counts":{"search":2},"files":["a.ts"],
                "log":[{"cat":"edit","verb":"Editing","target":"card.tsx","ms":0,"isLive":true,"isError":false}],
                "agents":[{"type":"Explore","desc":"look"}]}"#,
        )
        .unwrap();
        assert_eq!(v1.current(), 1);
        assert!(v1.agents[0].is_live, "v1 agents were live ones");
        assert_eq!(v1.changed(), vec![("a.ts".to_string(), 1)]);

        let v2: Live = serde_json::from_str(
            r#"{"v":2,"project":"pulse","ctx":{"percent":41.5,"tokens":82000,"window":200000},
                "sys":{"isLive":true,"cpu":12,"used":8589934592,"total":17179869184,"cpuHist":[1,2],"memHist":[50]},
                "edits":{"card.tsx":3},"files":["card.tsx"],"errors":1,"lastError":"Ran tests",
                "slowest":{"verb":"Ran","target":"tests","ms":5200},
                "agents":[{"type":"Explore","desc":"x","isLive":false,"tokens":900,"samples":[1,4]}]}"#,
        )
        .unwrap();
        assert_eq!(v2.ctx.window, 200_000);
        assert_eq!(gb(v2.sys.used), "8.0");
        assert_eq!(v2.changed(), vec![("card.tsx".to_string(), 3)]);
        assert!(!v2.agents[0].is_live);
        assert_eq!(v2.slowest.ms, 5200);
    }

    #[test]
    fn formats_numbers_and_times() {
        assert_eq!((clock(65), clock(3725)), ("01:05".into(), "1:02:05".into()));
        assert_eq!((tokens(950), tokens(1_500), tokens(143_000), tokens(2_300_000)), ("950".into(), "1.5k".into(), "143k".into(), "2.3M".into()));
        assert_eq!((duration(450), duration(3_800), duration(75_000)), ("450ms".into(), "3.8s".into(), "1m 15s".into()));
        assert_eq!(duration(11_518_000), "3h 11m");
        assert_eq!(span(Duration::from_secs(8_040)), "2h 14m");
    }

    #[test]
    fn finished_actions_read_in_past_tense() {
        assert_eq!(past("Running"), "Ran");
        assert_eq!(past("Editing"), "Edited");
        assert_eq!(past("Ran"), "Ran");
    }

    #[test]
    fn paths_become_names() {
        assert_eq!(tidy(r"Bash: ls D:\dev\personal\billbari"), "Bash: ls billbari");
        assert_eq!(tidy("Read \"C:/Users/x/AppData/card.tsx\""), "Read \"card.tsx\"");
        assert_eq!(tidy("open https://lucide.dev/icons now"), "open https://lucide.dev/icons now");
        assert_eq!(tidy("a/b is not a path"), "a/b is not a path");
        assert_eq!(base_name(r"D:\dev\personal\billbari"), "billbari");
        assert_eq!(base_name("pulse"), "pulse");
    }
}
