//! Made-up sessions for the layout editor's preview, screenshots and tests.
//! `PULSE_FIXTURE=<file>` makes the card show a saved snapshot instead of
//! real sessions; `PULSE_FIXTURE=demo` shows these.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::model::{now_ms, Act, Agent, Ctx, Live, Session, Slowest, Source, Status, Step, Sys};
use super::stats::{Day, Recent, Stats};
use super::usage::Limit;
use super::Snapshot;

fn act(cat: &str, verb: &str, target: &str, ago_s: u64, ms: u64, live: bool, err: bool) -> Act {
    Act { cat: cat.into(), verb: verb.into(), target: target.into(), at: now_ms() - ago_s * 1000, ms, is_live: live, is_error: err }
}

fn step(text: &str, status: &str) -> Step {
    Step { text: text.into(), status: status.into() }
}

pub fn sys() -> Sys {
    let wave = |k: f32, base: f32| (0..60).map(|i| base + (i as f32 * k).sin() * 9.0 + (i as f32 * 0.37).cos() * 4.0).collect::<Vec<_>>();
    Sys { is_live: true, cpu: 23.0, used: 11.4 * 1_073_741_824.0, total: 31.7 * 1_073_741_824.0, cpu_hist: wave(0.31, 24.0), mem_hist: wave(0.07, 38.0) }
}

/// The main demo session: halfway through a five-step plan.
pub fn working() -> Live {
    let now = now_ms();
    let counts = [("read", 9), ("edit", 6), ("shell", 5), ("search", 4), ("agent", 1), ("web", 1)].into_iter().map(|(k, v)| (k.to_string(), v)).collect();
    Live {
        v: 2,
        session_id: "demo-1".into(),
        project: "storefront".into(),
        is_working: true,
        started_at: now - 754_000,
        ended_at: 0,
        updated_at: now,
        tools: 26,
        tokens: 48_200,
        steps: vec![
            step("Map the checkout flow", "completed"),
            step("Fix rounding in cart totals", "completed"),
            step("Add tests for discounts", "in_progress"),
            step("Update the API docs", "pending"),
            step("Run the full test suite", "pending"),
        ],
        counts,
        files: vec!["cart.rs".into(), "pricing.rs".into(), "discount_test.rs".into()],
        log: vec![
            act("read", "Read", "cart.rs", 300, 120, false, false),
            act("search", "Searched", "\u{201c}round_half\u{201d}", 280, 640, false, false),
            act("edit", "Edited", "pricing.rs", 240, 900, false, false),
            act("shell", "Ran", "cargo test pricing", 200, 14_200, false, true),
            act("edit", "Edited", "pricing.rs", 150, 700, false, false),
            act("shell", "Ran", "cargo test pricing", 120, 9_800, false, false),
            act("agent", "Delegated", "Find discount edge cases", 90, 41_000, false, false),
            act("edit", "Wrote", "discount_test.rs", 30, 1_100, false, false),
            act("shell", "Running", "cargo test discount", 6, 0, true, false),
        ],
        agents: vec![
            Agent { kind: "Explore".into(), desc: "Find discount edge cases".into(), is_live: false, start_time: now - 131_000, ended_at: now - 90_000, tokens: 18_400, samples: vec![2.0, 5.0, 9.0, 7.0, 12.0, 6.0], ..Agent::default() },
            Agent { kind: "general-purpose".into(), desc: "Check API docs".into(), is_live: true, start_time: now - 20_000, tokens: 3_100, samples: vec![1.0, 3.0, 2.0, 6.0], ..Agent::default() },
            Agent { kind: "Plan".into(), desc: "Sketch the refund flow".into(), is_live: true, start_time: now - 48_000, tokens: 9_800, samples: vec![2.0, 4.0, 6.0, 5.0, 8.0], ..Agent::default() },
            Agent { kind: "code-reviewer".into(), desc: "Review pricing.rs".into(), is_live: true, start_time: now - 12_000, tokens: 1_900, samples: vec![1.0, 2.0, 4.0], ..Agent::default() },
            Agent { kind: "test-runner".into(), desc: "Run the slow suite".into(), is_live: false, is_failed: true, start_time: now - 300_000, ended_at: now - 200_000, tokens: 4_200, samples: vec![3.0, 2.0, 1.0], ..Agent::default() },
        ],
        ctx: Ctx { percent: 38.0, tokens: 76_000, window: 200_000 },
        sys: sys(),
        edits: [("cart.rs", 2), ("pricing.rs", 3), ("discount_test.rs", 1)].into_iter().map(|(k, v)| (k.to_string(), v)).collect::<BTreeMap<_, _>>(),
        errors: 1,
        last_error: "Ran cargo test pricing".into(),
        slowest: Slowest { verb: "Delegated".into(), target: "Find discount edge cases".into(), ms: 41_000 },
    }
}

fn waiting() -> Live {
    let now = now_ms();
    Live {
        session_id: "demo-2".into(),
        project: "infra".into(),
        is_working: true,
        started_at: now - 95_000,
        ended_at: 0,
        updated_at: now - 4_000,
        tools: 4,
        tokens: 6_100,
        log: vec![act("read", "Read", "deploy.yml", 60, 90, false, false), act("shell", "Ran", "terraform plan", 30, 22_000, false, false)],
        counts: [("read".to_string(), 2), ("shell".to_string(), 2)].into_iter().collect(),
        ctx: Ctx { percent: 12.0, tokens: 24_000, window: 200_000 },
        sys: sys(),
        ..Live::default()
    }
}

fn finished() -> Live {
    let now = now_ms();
    Live {
        session_id: "demo-3".into(),
        project: "docs-site".into(),
        is_working: false,
        started_at: now - 1_900_000,
        ended_at: now - 600_000,
        updated_at: now - 600_000,
        tools: 31,
        tokens: 52_000,
        steps: vec![step("Draft the guide", "completed"), step("Add screenshots", "completed"), step("Fix links", "completed")],
        files: vec!["guide.md".into(), "index.md".into()],
        counts: [("edit".to_string(), 12), ("read".to_string(), 14), ("web".to_string(), 5)].into_iter().collect(),
        ctx: Ctx { percent: 61.0, tokens: 122_000, window: 200_000 },
        sys: sys(),
        ..Live::default()
    }
}

pub fn sessions() -> Vec<Session> {
    let now = now_ms();
    let s = |id: &str, source, project: &str, title: &str, status, detail: &str, live: Live| Session {
        id: id.into(),
        pid: 0,
        source,
        project: project.into(),
        title: title.into(),
        status,
        detail: detail.into(),
        last_ms: live.updated_at.max(now - 1000),
        live,
        ask: None,
        waiting_since: 0,
        branch: "feat/discounts".into(),
        cwd: String::new(),
    };
    let bash = serde_json::json!({"command": "terraform apply -auto-approve \\\n  -var-file=staging.tfvars \\\n  -target=module.web", "description": "Apply the staging plan"});
    let waiting = Session { ask: Some(super::ask::summarize("Bash", &bash)), waiting_since: now - 72_000, ..s("demo-2", Source::Terminal, "infra", "Plan the staging rollout", Status::Permission, "Allow Bash: terraform apply?", waiting()) };
    vec![
        waiting,
        s("demo-1", Source::Desktop, "storefront", "Fix cart rounding", Status::Working, "", working()),
        s("demo-3", Source::Terminal, "docs-site", "Write the setup guide", Status::Finished, "", finished()),
    ]
}

pub fn stats() -> Stats {
    let mut days: Vec<Day> = (0..30)
        .map(|i| {
            let k = ((i * 7919) % 13) as u32;
            let prompts = if i % 7 == 5 { 0 } else { 6 + k * 2 };
            Day { prompts, tools: prompts * 9, tokens: prompts as u64 * 4_100, cost: prompts as f64 * 0.42, added: prompts as u64 * 37, removed: prompts as u64 * 9, active_ms: prompts as u64 * 380_000, sessions: prompts / 5 + 1 }
        })
        .collect();
    days[29] = Day { prompts: 23, tools: 214, tokens: 96_000, cost: 9.8, added: 812, removed: 140, active_ms: 3 * 3_600_000 + 40 * 60_000, sessions: 5 };
    let mut hours = [[0u32; 24]; 7];
    for (d, row) in hours.iter_mut().enumerate() {
        for (h, v) in row.iter_mut().enumerate() {
            let work = (9..18).contains(&h) && d < 5;
            *v = if work { 3 + ((d * 5 + h * 3) % 7) as u32 } else if (20..24).contains(&h) { ((d + h) % 3) as u32 } else { 0 };
        }
    }
    let now = now_ms();
    let recent = [("Fix cart rounding", "storefront", 60), ("Plan the staging rollout", "infra", 300), ("Write the setup guide", "docs-site", 3_600), ("Speed up image builds", "infra", 20_000), ("Refactor auth flow", "accounts", 90_000)]
        .into_iter()
        .map(|(t, p, ago)| Recent { title: t.into(), project: p.into(), last_ms: now - ago * 1000, id: String::new() })
        .collect();
    Stats {
        ready: true,
        today_index: 0,
        days,
        hours,
        projects: vec![
            ("storefront".into(), Day { prompts: 64, active_ms: 9 * 3_600_000, ..Day::default() }),
            ("infra".into(), Day { prompts: 41, active_ms: 6 * 3_600_000, ..Day::default() }),
            ("docs-site".into(), Day { prompts: 22, active_ms: 3 * 3_600_000, ..Day::default() }),
            ("accounts".into(), Day { prompts: 12, active_ms: 3_600_000 + 1_800_000, ..Day::default() }),
        ],
        recent,
        models: vec![("claude-opus-5-5".into(), 1_200_000), ("claude-sonnet-5-5".into(), 640_000), ("claude-haiku-5-5".into(), 90_000)],
        streak: 12,
        sessions_total: 214,
    }
}

pub fn limits() -> Vec<Limit> {
    vec![
        Limit { label: "5h", percent: 46.0, resets_in: Some(Duration::from_secs(2 * 3600 + 14 * 60)) },
        Limit { label: "Week", percent: 71.0, resets_in: Some(Duration::from_secs(3 * 86_400 + 5 * 3600)) },
    ]
}

/// A session that asks the person a question with options.
pub fn question() -> Session {
    let input = serde_json::json!({"questions": [{"question": "Which database should the cart service use?", "options": [{"label": "Postgres"}, {"label": "SQLite"}, {"label": "Keep Redis"}]}]});
    Session {
        id: "demo-q".into(),
        source: Source::Desktop,
        project: "storefront".into(),
        title: "Move carts to a database".into(),
        status: Status::Waiting,
        detail: "Claude has a question".into(),
        last_ms: now_ms(),
        ask: Some(super::ask::summarize("AskUserQuestion", &input)),
        waiting_since: now_ms() - 25_000,
        live: Live { is_working: true, ..working() },
        ..Session::default()
    }
}

pub fn snapshot() -> Snapshot {
    Snapshot { sessions: sessions(), limits: limits(), limits_note: String::new(), sys: sys(), stats: Arc::new(stats()), version: 1 }
}

/// The same with no live sessions: what the idle dashboard shows.
pub fn idle_snapshot() -> Snapshot {
    Snapshot { sessions: Vec::new(), ..snapshot() }
}

#[derive(Serialize, Deserialize)]
struct FixtureFile {
    #[serde(default)]
    sessions: Vec<Session>,
    #[serde(default)]
    idle: bool,
}

/// `demo`, `idle`, or a JSON file with `{ "sessions": [...] }`.
pub fn from_file(path: &Path) -> Option<Snapshot> {
    match path.to_str() {
        Some("demo") => return Some(snapshot()),
        Some("idle") => return Some(idle_snapshot()),
        Some("working") => {
            let mut snap = snapshot();
            snap.sessions.retain(|x| x.id == "demo-1");
            return Some(snap);
        }
        Some("question") => {
            let mut snap = snapshot();
            snap.sessions.retain(|x| x.id != "demo-2");
            snap.sessions.insert(0, question());
            return Some(snap);
        }
        _ => {}
    }
    let file: FixtureFile = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    let mut snap = if file.idle { idle_snapshot() } else { snapshot() };
    if !file.sessions.is_empty() {
        snap.sessions = file.sessions;
    }
    Some(snap)
}
