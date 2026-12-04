//! Everything the card shows, gathered on a worker thread so drawing never
//! waits on the disk or the network. The card takes the latest [`Snapshot`].

pub mod ask;
pub mod demo;
pub mod desktop;
pub mod hooks;
pub mod model;
pub mod registry;
pub mod stats;
pub mod sys;
pub mod transcript;
pub mod usage;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use model::{base_name, clean, now_ms, tidy, Live, Session, Status, Sys};
use usage::Limit;

/// One consistent picture of all sessions and the machine.
#[derive(Clone, Default)]
pub struct Snapshot {
    /// Live sessions, most urgent first.
    pub sessions: Vec<Session>,
    pub limits: Vec<Limit>,
    /// Why `limits` is empty.
    pub limits_note: String,
    pub sys: Sys,
    pub stats: Arc<stats::Stats>,
    /// Bumped whenever anything changes.
    pub version: u64,
}

impl Snapshot {
    pub fn attention(&self) -> Option<&Session> {
        self.sessions.iter().find(|s| s.needs_you())
    }

    pub fn any_working(&self) -> bool {
        self.sessions.iter().any(|s| s.status == Status::Working)
    }
}

/// Most urgent first: needs you, then working (newest turn first), then recent.
pub fn order(sessions: &mut [Session]) {
    sessions.sort_by(|a, b| {
        let rank = |s: &Session| match s.status {
            Status::Permission | Status::Waiting => 0,
            Status::Working => 1,
            Status::Error | Status::Finished => 2,
            Status::Idle => 3,
        };
        rank(a).cmp(&rank(b)).then(b.live.started_at.cmp(&a.live.started_at)).then(b.last_ms.cmp(&a.last_ms))
    });
}

/// Hands the worker's snapshots to the UI thread.
pub struct Feed {
    shared: Arc<Mutex<Arc<Snapshot>>>,
    pub snap: Arc<Snapshot>,
    settings: Arc<Mutex<FeedSettings>>,
}

#[derive(Clone, Copy)]
pub struct FeedSettings {
    pub usage_polling: bool,
    /// Index history for the idle dashboard (the agent doesn't need it).
    pub stats: bool,
}

impl Feed {
    pub fn start(settings: FeedSettings, repaint: impl Fn() + Send + 'static) -> Self {
        let shared = Arc::new(Mutex::new(Arc::new(Snapshot::default())));
        let settings = Arc::new(Mutex::new(settings));
        if let Some(fixture) = std::env::var_os("PULSE_FIXTURE").map(PathBuf::from) {
            let mut snap = demo::from_file(&fixture).unwrap_or_else(demo::snapshot);
            snap.version = 1;
            *shared.lock().unwrap() = Arc::new(snap);
        } else {
            let (s, cfg) = (shared.clone(), settings.clone());
            std::thread::Builder::new()
                .name("pulse-feed".into())
                .spawn(move || Worker::default().run(s, cfg, repaint))
                .expect("feed thread");
        }
        let snap = shared.lock().unwrap().clone();
        Self { shared, snap, settings }
    }

    pub fn set_settings(&self, settings: FeedSettings) {
        *self.settings.lock().unwrap() = settings;
    }

    /// Takes the newest snapshot; true when it changed.
    pub fn poll(&mut self) -> bool {
        let latest = self.shared.lock().unwrap().clone();
        if latest.version != self.snap.version {
            self.snap = latest;
            true
        } else {
            false
        }
    }
}

#[derive(Default)]
struct Worker {
    tails: HashMap<String, transcript::Tail>,
    missing: HashMap<String, Instant>,
    entries: Vec<registry::Entry>,
    desktop: HashMap<String, desktop::Record>,
    hooks: HashMap<String, hooks::Event>,
    sys: sys::Sampler,
    limits: (Vec<Limit>, String),
    stats: Arc<stats::Stats>,
    version: u64,
    last: Option<Arc<Snapshot>>,
}

fn every(last: &mut Option<Instant>, period: Duration) -> bool {
    if last.is_none_or(|t| t.elapsed() >= period) {
        *last = Some(Instant::now());
        true
    } else {
        false
    }
}

impl Worker {
    fn run(mut self, shared: Arc<Mutex<Arc<Snapshot>>>, settings: Arc<Mutex<FeedSettings>>, repaint: impl Fn()) {
        let (mut t_registry, mut t_desktop, mut t_hooks, mut t_sys, mut t_usage) = (None, None, None, None, None);
        let stats_slot = Arc::new(Mutex::new(Arc::new(stats::Stats::default())));
        if settings.lock().unwrap().stats {
            stats::spawn(stats_slot.clone());
        }
        loop {
            let polling = settings.lock().unwrap().usage_polling;
            let want_usage = settings.lock().unwrap().stats;
            if every(&mut t_registry, Duration::from_millis(1000)) {
                self.entries = registry::live(crate::win::process_alive);
                let ids: Vec<&String> = self.entries.iter().map(|e| &e.session_id).collect();
                self.tails.retain(|id, _| ids.contains(&id));
            }
            if every(&mut t_desktop, Duration::from_secs(3)) {
                self.desktop = desktop::recent();
            }
            if every(&mut t_hooks, Duration::from_millis(700)) {
                self.hooks = hooks::states();
            }
            if every(&mut t_sys, Duration::from_secs(1)) {
                self.sys.sample();
            }
            if want_usage && every(&mut t_usage, Duration::from_secs(30)) {
                self.limits = usage::limits(polling);
            }
            self.stats = stats_slot.lock().unwrap().clone();
            self.follow_transcripts();
            let snap = self.snapshot();
            let changed = self.last.as_ref().is_none_or(|old| !same(old, &snap));
            if changed {
                self.version += 1;
                let mut snap = snap;
                snap.version = self.version;
                let snap = Arc::new(snap);
                self.last = Some(snap.clone());
                *shared.lock().unwrap() = snap;
                repaint();
            }
            std::thread::sleep(Duration::from_millis(400));
        }
    }

    fn follow_transcripts(&mut self) {
        for entry in &self.entries {
            if !self.tails.contains_key(&entry.session_id) {
                if self.missing.get(&entry.session_id).is_some_and(|t| t.elapsed() < Duration::from_secs(5)) {
                    continue;
                }
                match transcript::find(&entry.session_id, &entry.cwd) {
                    Some(path) => {
                        self.tails.insert(entry.session_id.clone(), transcript::Tail::new(path));
                    }
                    None => {
                        self.missing.insert(entry.session_id.clone(), Instant::now());
                        continue;
                    }
                }
            }
            if let Some(tail) = self.tails.get_mut(&entry.session_id) {
                tail.poll();
            }
        }
    }

    fn snapshot(&self) -> Snapshot {
        let now = now_ms();
        let mut sessions: Vec<Session> = self
            .entries
            .iter()
            .map(|entry| {
                let tail = self.tails.get(&entry.session_id);
                let state = tail.map(|t| &t.state);
                let project = base_name(if entry.cwd.is_empty() { state.map_or("", |s| s.cwd.as_str()) } else { &entry.cwd });
                let open = state.is_some_and(|s| s.open_turn);
                let last = state.map_or(entry.updated_at, |s| s.last_ms.max(entry.status_updated_at));
                let fresh = now.saturating_sub(last) < 10 * 60 * 1000;
                // The registry's busy/idle is authoritative when present; older
                // Claude Code versions don't write it, so the transcript decides.
                let working = match entry.busy() {
                    Some(busy) => busy || (open && now.saturating_sub(last) < 15_000),
                    None => open && fresh,
                };
                let mut live = state.map(|s| s.live(&entry.session_id, &project, working)).unwrap_or_else(|| Live {
                    session_id: entry.session_id.clone(),
                    project: project.clone(),
                    is_working: working,
                    ..Live::default()
                });
                if let Some(pulse) = pulse_live(&entry.session_id, now) {
                    live = Live { project: project.clone(), session_id: entry.session_id.clone(), is_working: working || pulse.is_working, ..pulse };
                }
                live.sys = self.sys_now();
                let desk = self.desktop.get(&entry.session_id);
                let title = [entry.name.as_str(), desk.map_or("", |d| d.title.as_str()), state.map_or("", |s| s.custom_title.as_str()), state.map_or("", |s| s.title.as_str())]
                    .into_iter()
                    .find(|t| !t.trim().is_empty())
                    .map(tidy)
                    .unwrap_or_default();
                let hook = self.hooks.get(&entry.session_id).filter(|e| e.updated_ms + 2_000 >= last.min(now));
                // A question or plan approval Claude is waiting on, from the transcript.
                let blocking = state.and_then(|s| s.blocking_ask()).filter(|(_, at)| now.saturating_sub(*at) >= 1_000);
                // The turn ended on a failure (not one it retried past), recently.
                let failed_last = live.log.iter().rev().find(|a| !a.is_live).is_some_and(|a| a.is_error);
                let (status, detail) = match hook {
                    Some(e) if e.status.needs_you() => (e.status, e.detail.clone()),
                    _ if blocking.is_some() => (Status::Waiting, blocking.map(|(a, _)| a.headline.clone()).unwrap_or_default()),
                    _ if working => (Status::Working, String::new()),
                    _ => match desk.and_then(|d| d.needs_action()) {
                        Some(ask) if !working => (Status::Waiting, tidy(&ask)),
                        _ if failed_last && live.ended_at > 0 && !live.all_done() && now.saturating_sub(live.ended_at) < 30 * 60 * 1000 => (Status::Error, live.last_error.clone()),
                        _ if live.ended_at > 0 && now.saturating_sub(live.ended_at) < 30 * 60 * 1000 => (Status::Finished, String::new()),
                        _ => (Status::Idle, String::new()),
                    },
                };
                // A permission prompt holds the turn open: it is not finished.
                if status == Status::Permission {
                    live.is_working = true;
                }
                // Only a source that says the session waits may attach what it waits for:
                // an unanswered tool call alone may just be a slow one.
                let (ask, waiting_since) = if status.needs_you() {
                    let ask = hook.filter(|e| e.status.needs_you()).and_then(|e| e.ask.clone()).or_else(|| state.and_then(|s| s.pending_ask().cloned()));
                    let since = match (hook.filter(|e| e.status.needs_you()), blocking) {
                        (Some(e), _) => e.updated_ms,
                        (None, Some((_, at))) => at,
                        _ => last,
                    };
                    (ask, since)
                } else {
                    (None, 0)
                };
                let cwd = if entry.cwd.is_empty() { state.map_or("", |s| s.cwd.as_str()) } else { &entry.cwd }.to_string();
                let branch = git_branch(&cwd);
                Session { id: entry.session_id.clone(), pid: entry.pid, source: entry.source(), project, title, status, detail, live, last_ms: last, ask, waiting_since, branch, cwd }
            })
            .collect();
        order(&mut sessions);
        Snapshot {
            sessions,
            limits: self.limits.0.clone(),
            limits_note: self.limits.1.clone(),
            sys: self.sys_now(),
            stats: self.stats.clone(),
            version: 0,
        }
    }

    fn sys_now(&self) -> Sys {
        self.sys.current().clone()
    }
}

/// Snapshots that would draw the same (ignoring the always-moving system sample).
fn same(a: &Snapshot, b: &Snapshot) -> bool {
    let key = |s: &Snapshot| {
        let sessions: Vec<_> = s.sessions.iter().map(|x| (x.id.clone(), x.status, x.title.clone(), x.detail.clone(), x.live.updated_at, x.live.is_working, x.live.tools, x.live.steps.len(), x.ask.clone())).collect();
        (sessions, s.limits.clone(), s.limits_note.clone(), Arc::as_ptr(&s.stats))
    };
    key(a) == key(b) && a.sys.cpu_hist.len() == b.sys.cpu_hist.len() && a.sys.cpu == b.sys.cpu
}

/// The branch in `cwd`'s `.git/HEAD` (worktrees too); empty when detached or not a repo.
pub fn git_branch(cwd: &str) -> String {
    if cwd.is_empty() {
        return String::new();
    }
    let dot = std::path::Path::new(cwd).join(".git");
    let head = if dot.is_file() {
        std::fs::read_to_string(&dot).ok().and_then(|t| t.strip_prefix("gitdir:").map(|g| std::path::PathBuf::from(g.trim()).join("HEAD")))
    } else {
        Some(dot.join("HEAD"))
    };
    head.and_then(|h| std::fs::read_to_string(h).ok())
        .and_then(|t| t.trim().strip_prefix("ref: refs/heads/").map(str::to_string))
        .unwrap_or_default()
}

/// The pulse mod's richer file for this session, when it is current.
fn pulse_live(session_id: &str, now: u64) -> Option<Live> {
    let path = crate::paths::claude_home().join("pulse-live").join("sessions").join(format!("{session_id}.json"));
    let live: Live = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    (now.saturating_sub(live.updated_at) < 5_000 && live.session_id == session_id).then(|| clean(live))
}
