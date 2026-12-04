//! History and statistics across every transcript, for the idle dashboard.
//!
//! A scan reads `~/.claude/projects/*/*.jsonl` with cheap substring checks
//! (no full JSON parse except the small `cost-state` lines), so a gigabyte of
//! history indexes in seconds on a low-priority thread. Per-file results are
//! cached in `stats-index.json`; only files that changed are read again.
//! Nothing textual is kept except session titles and project folder names.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::model::{base_name, now_ms, tidy};

/// Gaps longer than this between events don't count as active time.
const IDLE_GAP_MS: u64 = 5 * 60 * 1000;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Day {
    pub prompts: u32,
    pub tools: u32,
    pub tokens: u64,
    pub cost: f64,
    pub added: u64,
    pub removed: u64,
    pub active_ms: u64,
    pub sessions: u32,
}

impl Day {
    fn add(&mut self, o: &Day) {
        self.prompts += o.prompts;
        self.tools += o.tools;
        self.tokens += o.tokens;
        self.cost += o.cost;
        self.added += o.added;
        self.removed += o.removed;
        self.active_ms += o.active_ms;
        self.sessions += o.sessions;
    }
}

/// One transcript's contribution.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct FileAgg {
    pub len: u64,
    pub mtime: u64,
    pub project: String,
    pub title: String,
    pub first_ms: u64,
    pub last_ms: u64,
    /// Local day number → totals.
    pub days: BTreeMap<i64, Day>,
    /// Weekday (0 = Monday) × hour prompt counts.
    pub hours: Vec<u32>,
    pub models: BTreeMap<String, u64>,
}

/// What the dashboard draws.
#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub ready: bool,
    pub today_index: i64,
    /// The last 30 local days, oldest first.
    pub days: Vec<Day>,
    pub hours: [[u32; 24]; 7],
    pub projects: Vec<(String, Day)>,
    pub recent: Vec<Recent>,
    pub models: Vec<(String, u64)>,
    pub streak: u32,
    pub sessions_total: u32,
}

#[derive(Clone, Debug, Default)]
pub struct Recent {
    pub title: String,
    pub project: String,
    pub last_ms: u64,
    pub id: String,
}

impl Stats {
    pub fn today(&self) -> Day {
        self.days.last().cloned().unwrap_or_default()
    }

    pub fn week(&self) -> Day {
        let mut d = Day::default();
        for x in self.days.iter().rev().take(7) {
            d.add(x);
        }
        d
    }
}

/// Minutes east of UTC for local time.
pub fn utc_offset_minutes() -> i64 {
    use windows::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
    let mut tz = TIME_ZONE_INFORMATION::default();
    let kind = unsafe { GetTimeZoneInformation(&mut tz) };
    // 2 = daylight time in effect.
    let bias = tz.Bias + if kind == 2 { tz.DaylightBias } else { tz.StandardBias };
    -(bias as i64)
}

pub fn local_day(ms: u64, offset_min: i64) -> i64 {
    (ms as i64 / 1000 + offset_min * 60).div_euclid(86_400)
}

/// The value after `"key":` in a JSON line, as raw text up to the next delimiter.
fn raw<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let pat = format!("\"{key}\":");
    let at = line.find(&pat)? + pat.len();
    let rest = line[at..].trim_start();
    if let Some(stripped) = rest.strip_prefix('"') {
        let end = stripped.find('"')?;
        Some(&stripped[..end])
    } else {
        let end = rest.find([',', '}', ']']).unwrap_or(rest.len());
        Some(rest[..end].trim())
    }
}

/// Reads one transcript into its contribution.
pub fn scan(text: &str, offset_min: i64) -> FileAgg {
    let mut agg = FileAgg { hours: vec![0; 7 * 24], ..FileAgg::default() };
    let mut last_event = 0u64;
    let mut last_message = String::new();
    let (mut cost_seen, mut added_seen, mut removed_seen) = (0f64, 0u64, 0u64);
    let mut days_with_prompt: Vec<i64> = Vec::new();
    let mut custom = false;
    for line in text.lines() {
        if line.starts_with("{\"type\":\"api-request") || line.starts_with("{\"type\":\"data-flow") || line.starts_with("{\"type\":\"file-history") {
            continue;
        }
        if line.starts_with("{\"type\":\"custom-title\"") {
            if let Some(t) = raw(line, "customTitle") {
                agg.title = tidy(t);
                custom = true;
            }
            continue;
        }
        if line.starts_with("{\"type\":\"ai-title\"") {
            if let Some(t) = raw(line, "aiTitle").filter(|_| !custom) {
                agg.title = tidy(t);
            }
            continue;
        }
        let ts = raw(line, "timestamp").and_then(super::transcript::iso_ms);
        if line.starts_with("{\"type\":\"cost-state\"") {
            // Running totals for the session: attribute the growth to the day it shows up.
            let day = local_day(last_event.max(1), offset_min);
            let v: serde_json::Value = serde_json::from_str(line).unwrap_or_default();
            let cost = v["totalCostUSD"].as_f64().unwrap_or(0.0);
            let added = v["totalLinesAdded"].as_u64().unwrap_or(0);
            let removed = v["totalLinesRemoved"].as_u64().unwrap_or(0);
            let d = agg.days.entry(day).or_default();
            d.cost += (cost - cost_seen).max(0.0);
            d.added += added.saturating_sub(added_seen);
            d.removed += removed.saturating_sub(removed_seen);
            (cost_seen, added_seen, removed_seen) = (cost.max(cost_seen), added.max(added_seen), removed.max(removed_seen));
            continue;
        }
        let Some(ts) = ts else { continue };
        if line.contains("\"isSidechain\":true") {
            continue;
        }
        if agg.project.is_empty() {
            if let Some(cwd) = raw(line, "cwd") {
                agg.project = base_name(&cwd.replace("\\\\", "\\"));
            }
        }
        if agg.first_ms == 0 {
            agg.first_ms = ts;
        }
        agg.last_ms = agg.last_ms.max(ts);
        let day = local_day(ts, offset_min);
        let d = agg.days.entry(day).or_default();
        if last_event > 0 && ts > last_event && ts - last_event < IDLE_GAP_MS {
            d.active_ms += ts - last_event;
        }
        last_event = last_event.max(ts);
        let is_user = line.contains("\"type\":\"user\"");
        if is_user && line.contains("\"promptSource\"") {
            d.prompts += 1;
            if !days_with_prompt.contains(&day) {
                days_with_prompt.push(day);
            }
            let local_secs = ts as i64 / 1000 + offset_min * 60;
            // 1970-01-01 was a Thursday (index 3 with Monday = 0).
            let weekday = ((local_secs.div_euclid(86_400) + 3).rem_euclid(7)) as usize;
            let hour = (local_secs.rem_euclid(86_400) / 3600) as usize;
            agg.hours[weekday * 24 + hour] += 1;
        } else if line.contains("\"type\":\"assistant\"") {
            d.tools += line.matches("\"type\":\"tool_use\"").count() as u32;
            let id = raw(line, "id").unwrap_or("");
            if id != last_message {
                last_message = id.to_string();
                let out = raw(line, "output_tokens").and_then(|n| n.parse::<u64>().ok()).unwrap_or(0);
                d.tokens += out;
                if let Some(model) = raw(line, "model").filter(|m| m.starts_with("claude")) {
                    *agg.models.entry(model.to_string()).or_default() += out;
                }
            }
        }
    }
    if let Some(first) = days_with_prompt.first() {
        agg.days.entry(*first).or_default().sessions += 1;
    }
    agg
}

fn index_path() -> PathBuf {
    crate::paths::app_dir().join("stats-index.json")
}

/// The per-file cache and the scan over it.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Index {
    files: HashMap<String, FileAgg>,
    #[serde(skip)]
    dirty: bool,
}

impl Index {
    pub fn load() -> Self {
        std::fs::read(index_path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    fn transcripts() -> Vec<(PathBuf, u64, u64)> {
        let projects = crate::paths::claude_home().join("projects");
        let mut out = Vec::new();
        for dir in std::fs::read_dir(projects).into_iter().flatten().flatten() {
            for file in std::fs::read_dir(dir.path()).into_iter().flatten().flatten() {
                let path = file.path();
                if path.extension().and_then(|e| e.to_str()) != Some("jsonl") {
                    continue;
                }
                let Ok(meta) = file.metadata() else { continue };
                let mtime = meta.modified().ok().and_then(|m| m.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
                out.push((path, meta.len(), mtime));
            }
        }
        out
    }

    /// Re-reads changed transcripts for up to `budget`. True if anything changed.
    pub fn refresh(&mut self, budget: Duration) -> bool {
        let start = Instant::now();
        let offset = utc_offset_minutes();
        let list = Self::transcripts();
        let present: Vec<String> = list.iter().map(|(p, _, _)| p.to_string_lossy().to_string()).collect();
        let before = self.files.len();
        self.files.retain(|k, _| present.contains(k));
        let mut changed = before != self.files.len();
        let mut todo: Vec<&(PathBuf, u64, u64)> = list
            .iter()
            .filter(|(p, len, mtime)| self.files.get(&*p.to_string_lossy()).is_none_or(|f| f.len != *len || f.mtime != *mtime))
            .collect();
        // Newest first: today's numbers show up before old history.
        todo.sort_by(|a, b| b.2.cmp(&a.2));
        for (path, len, mtime) in todo {
            if start.elapsed() > budget {
                self.dirty = true;
                break;
            }
            let Ok(bytes) = std::fs::read(path) else { continue };
            let text = String::from_utf8_lossy(&bytes);
            let mut agg = scan(&text, offset);
            (agg.len, agg.mtime) = (*len, *mtime);
            self.files.insert(path.to_string_lossy().to_string(), agg);
            changed = true;
        }
        if changed {
            let _ = crate::paths::write_json_atomic(&index_path(), self);
        }
        changed
    }

    /// Whether files are still waiting to be read.
    pub fn behind(&self) -> bool {
        self.dirty
    }

    pub fn summary(&self) -> Stats {
        summarize(self.files.iter().map(|(k, v)| (k.as_str(), v)), utc_offset_minutes(), now_ms())
    }
}

pub fn summarize<'a>(files: impl Iterator<Item = (&'a str, &'a FileAgg)>, offset: i64, now: u64) -> Stats {
    let today = local_day(now, offset);
    let mut days = vec![Day::default(); 30];
    let mut hours = [[0u32; 24]; 7];
    let mut projects: HashMap<String, Day> = HashMap::new();
    let mut models: HashMap<String, u64> = HashMap::new();
    let mut recent = Vec::new();
    let mut active_days: Vec<i64> = Vec::new();
    let mut sessions_total = 0;
    for (path, f) in files {
        if f.first_ms == 0 {
            continue;
        }
        sessions_total += 1;
        for (day, d) in &f.days {
            let back = today - day;
            if (0..30).contains(&back) {
                days[(29 - back) as usize].add(d);
                projects.entry(f.project.clone()).or_default().add(d);
            }
            if d.prompts > 0 && !active_days.contains(day) {
                active_days.push(*day);
            }
        }
        if today - local_day(f.last_ms, offset) < 30 {
            for (i, n) in f.hours.iter().enumerate() {
                hours[i / 24][i % 24] += n;
            }
            for (m, n) in &f.models {
                *models.entry(m.clone()).or_default() += n;
            }
        }
        let id = Path::new(path).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        recent.push(Recent { title: f.title.clone(), project: f.project.clone(), last_ms: f.last_ms, id });
    }
    recent.sort_by(|a, b| b.last_ms.cmp(&a.last_ms));
    recent.truncate(12);
    let mut projects: Vec<(String, Day)> = projects.into_iter().filter(|(_, d)| d.prompts > 0 || d.active_ms > 0).collect();
    projects.sort_by(|a, b| b.1.active_ms.cmp(&a.1.active_ms));
    projects.truncate(8);
    let mut models: Vec<(String, u64)> = models.into_iter().collect();
    models.sort_by(|a, b| b.1.cmp(&a.1));
    let mut streak = 0;
    let mut day = today;
    // Today without prompts yet doesn't break a streak.
    if !active_days.contains(&day) {
        day -= 1;
    }
    while active_days.contains(&day) {
        streak += 1;
        day -= 1;
    }
    Stats { ready: true, today_index: today, days, hours, projects, recent, models, streak, sessions_total }
}

/// Runs the index on its own lowest-priority thread; `slot` receives each new summary.
pub fn spawn(slot: std::sync::Arc<std::sync::Mutex<std::sync::Arc<Stats>>>) {
    let _ = std::thread::Builder::new().name("pulse-stats".into()).spawn(move || {
        unsafe {
            use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_LOWEST};
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_LOWEST);
        }
        let mut index = Index::load();
        *slot.lock().unwrap() = std::sync::Arc::new(index.summary());
        loop {
            index.dirty = false;
            if index.refresh(Duration::from_secs(4)) {
                *slot.lock().unwrap() = std::sync::Arc::new(index.summary());
            }
            std::thread::sleep(if index.behind() { Duration::from_millis(200) } else { Duration::from_secs(90) });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scans_prompts_tools_tokens_and_cost() {
        let text = [
            r#"{"type":"ai-title","aiTitle":"Fix the C:\\x\\cart.rs bug","sessionId":"s"}"#,
            r#"{"parentUuid":null,"type":"user","promptSource":"typed","cwd":"D:\\dev\\shop","timestamp":"2026-12-04T10:00:00.000Z","message":{"content":"hi"}}"#,
            r#"{"parentUuid":"a","type":"assistant","timestamp":"2026-12-04T10:01:00.000Z","message":{"id":"m1","model":"claude-opus-5-5","content":[{"type":"tool_use","id":"t"},{"type":"tool_use","id":"u"}],"usage":{"output_tokens":120}}}"#,
            r#"{"parentUuid":"a","type":"assistant","timestamp":"2026-12-04T10:01:30.000Z","message":{"id":"m1","model":"claude-opus-5-5","content":[],"usage":{"output_tokens":120}}}"#,
            r#"{"type":"api-request","huge":"ignored","timestamp":"2026-12-04T10:02:00.000Z"}"#,
            r#"{"type":"cost-state","totalCostUSD":1.5,"totalLinesAdded":30,"totalLinesRemoved":4}"#,
            r#"{"parentUuid":"a","type":"user","promptSource":"typed","timestamp":"2026-12-04T11:00:00.000Z","message":{"content":"again"}}"#,
        ]
        .join("\n");
        let agg = scan(&text, 0);
        let day = local_day(super::super::transcript::iso_ms("2026-12-04T10:00:00Z").unwrap(), 0);
        let d = &agg.days[&day];
        assert_eq!((d.prompts, d.tools, d.tokens, d.sessions), (2, 2, 120, 1));
        assert_eq!((d.cost, d.added, d.removed), (1.5, 30, 4));
        assert_eq!(d.active_ms, 90_000, "the hour-long gap is not active time");
        assert_eq!(agg.project, "shop");
        assert_eq!(agg.title, "Fix the cart.rs bug", "titles lose their paths");
        assert_eq!(agg.models["claude-opus-5-5"], 120);
        // 2026-12-04 is a Friday.
        assert_eq!(agg.hours[4 * 24 + 10], 1);
        let stats = summarize([("a/s.jsonl", &agg)].into_iter(), 0, super::super::transcript::iso_ms("2026-12-05T09:00:00Z").unwrap());
        assert_eq!(stats.days[28].prompts, 2);
        assert_eq!(stats.streak, 1, "yesterday counts while today is still empty");
        assert_eq!(stats.recent[0].project, "shop");
    }
}
