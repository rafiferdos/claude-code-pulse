//! What deserves the room, per session, right now: each section of the card
//! gets a relevance score from what changed lately, how big it is and how much
//! it usually matters. A small learned weight set (a few dozen numbers, no
//! model runtime) shifts those scores toward what the person picks. The lead
//! only changes after a minimum dwell and a clear margin, so layouts don't flicker.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::model::Comp;
use crate::data::model::{Session, Status};

/// One plan threshold for auto layout and suggested views alike.
pub const PLAN_MIN: usize = 3;
pub const N: usize = 9;
/// present, freshness, magnitude, importance, needs-you
pub const F: usize = 5;
/// The lead holds at least this long unless a floor applies.
pub const DWELL_MS: u64 = 4_000;
/// A challenger must beat the lead by this much.
pub const MARGIN: f32 = 0.15;
const FRESH_MS: f32 = 20_000.0;
/// A section shows a dot while it changed this recently.
pub const DOT_MS: u64 = 60_000;
const ERROR_FLOOR_MS: u64 = 30_000;
const LEARN_RATE: f32 = 0.05;
const WEEK_MS: u64 = 7 * 24 * 3600 * 1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Section {
    Plan,
    Now,
    File,
    Agents,
    Errors,
    Context,
    Limits,
    Time,
    Git,
}

impl Section {
    pub const ALL: [Section; N] = [Section::Plan, Section::Now, Section::File, Section::Agents, Section::Errors, Section::Context, Section::Limits, Section::Time, Section::Git];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn label(self) -> &'static str {
        match self {
            Section::Plan => "Plan",
            Section::Now => "Now",
            Section::File => "File",
            Section::Agents => "Agents",
            Section::Errors => "Errors",
            Section::Context => "Context",
            Section::Limits => "Limits",
            Section::Time => "Time",
            Section::Git => "Git",
        }
    }

    /// The existing one-line component that shows it (`None`: drawn by the spotlight itself).
    pub fn comp(self) -> Option<Comp> {
        match self {
            Section::Now => Some(Comp::Now),
            Section::File => Some(Comp::File),
            Section::Errors => Some(Comp::LastError),
            Section::Limits => Some(Comp::LimitsCompact),
            Section::Time => Some(Comp::Pace),
            Section::Git => Some(Comp::Git),
            Section::Plan | Section::Agents | Section::Context => None,
        }
    }

    /// The compact hero already shows these (step and progress, the now-line),
    /// so the spotlight and its dots leave them out.
    pub fn in_hero(self) -> bool {
        matches!(self, Section::Plan | Section::Now)
    }

    /// The section a component belongs to.
    pub fn of(c: Comp) -> Option<Section> {
        Some(match c {
            Comp::Plan | Comp::Stats | Comp::Progress => Section::Plan,
            Comp::Now | Comp::Activity | Comp::Timeline | Comp::Buddy => Section::Now,
            Comp::File | Comp::Files => Section::File,
            Comp::Agents | Comp::Squad => Section::Agents,
            Comp::Errors | Comp::LastError => Section::Errors,
            Comp::Context | Comp::ContextForecast => Section::Context,
            Comp::Limits | Comp::LimitsCompact | Comp::LimitForecast => Section::Limits,
            Comp::Pace | Comp::Clock | Comp::FocusTime => Section::Time,
            Comp::Git => Section::Git,
            _ => return None,
        })
    }

    /// The section a suggested view is mostly about.
    pub fn of_preset(name: &str) -> Option<Section> {
        Some(match name {
            "Plan first" => Section::Plan,
            "Ticker" | "Default" | "Glance" | "Timeline" | "Buddy" => Section::Now,
            "Big clock" => Section::Time,
            "Squad" | "Mission control" => Section::Agents,
            "Usage watch" => Section::Context,
            "Nerd stats" => Section::Errors,
            _ => return None,
        })
    }

    fn importance(self) -> f32 {
        match self {
            Section::Plan => 0.9,
            Section::Now => 0.8,
            Section::Errors => 0.7,
            Section::Agents => 0.6,
            Section::File => 0.5,
            Section::Context => 0.45,
            Section::Limits => 0.4,
            Section::Time | Section::Git => 0.2,
        }
    }
}

pub fn has_plan(s: &Session) -> bool {
    s.live.steps.len() >= PLAN_MIN
}

fn minutes(s: &Session, now: u64) -> u64 {
    if s.live.started_at > 0 { now.saturating_sub(s.live.started_at) / 60_000 } else { 0 }
}

/// The section's inputs, each 0..1, or `None` when there is nothing to show.
fn features(s: &Session, sec: Section, limit_pct: f32, age_ms: u64, now: u64) -> Option<[f32; F]> {
    let l = &s.live;
    let (present, mag) = match sec {
        Section::Plan => (has_plan(s), (l.steps.len() as f32 / 8.0).min(1.0)),
        Section::Now => (s.status == Status::Working || !l.log.is_empty() || s.needs_you(), if s.status == Status::Working { 0.5 } else { 0.2 }),
        Section::File => (!l.files.is_empty(), (l.edits.values().sum::<u32>() as f32 / 5.0).min(1.0)),
        Section::Agents => (!l.agents.is_empty(), (l.agents.iter().filter(|a| a.is_live).count() as f32 / 4.0).min(1.0)),
        Section::Errors => (l.errors > 0, (l.errors as f32 / 3.0).min(1.0)),
        Section::Context => (l.ctx.percent > 0.0, (l.ctx.percent / 100.0).clamp(0.0, 1.0)),
        Section::Limits => (limit_pct >= 1.0, (limit_pct / 100.0).clamp(0.0, 1.0)),
        Section::Time => (l.started_at > 0, (minutes(s, now) as f32 / 60.0).min(1.0)),
        Section::Git => (!s.branch.is_empty(), 0.3),
    };
    if !present {
        return None;
    }
    // What runs now changes with every tool call, so its change says nothing.
    let fresh = if age_ms == u64::MAX || sec == Section::Now { 0.0 } else { (-(age_ms as f32) / FRESH_MS).exp() };
    let needs = if sec == Section::Now && s.needs_you() { 1.0 } else { 0.0 };
    Some([1.0, fresh, mag, sec.importance(), needs])
}

// ---------------------------------------------------------------------------
// Weights and learning
// ---------------------------------------------------------------------------

/// The starting weights, and where learning pulls back to.
fn prior() -> [[f32; F]; N] {
    [[0.0, 1.2, 0.4, 0.7, 2.0]; N]
}

#[derive(Clone, Debug, PartialEq)]
pub struct Weights {
    pub w: [[f32; F]; N],
}

impl Default for Weights {
    fn default() -> Self {
        Weights { w: prior() }
    }
}

impl Weights {
    fn score(&self, sec: Section, x: &[f32; F]) -> f32 {
        self.w[sec.index()].iter().zip(x).map(|(w, x)| w * x).sum()
    }

    /// One online softmax step toward `chosen`; weights stay within ±1 of the prior.
    fn learn(&mut self, items: &[(Section, [f32; F])], chosen: Section) {
        if !items.iter().any(|(s, _)| *s == chosen) {
            return;
        }
        let scores: Vec<f32> = items.iter().map(|(s, x)| self.score(*s, x)).collect();
        let top = scores.iter().cloned().fold(f32::MIN, f32::max);
        let exp: Vec<f32> = scores.iter().map(|v| (v - top).exp()).collect();
        let sum: f32 = exp.iter().sum();
        let base = prior();
        for ((sec, x), e) in items.iter().zip(&exp) {
            let err = f32::from(*sec == chosen) - e / sum;
            let i = sec.index();
            // The "present" input is constant, so it stays a plain bias.
            for k in 0..F {
                self.w[i][k] = (self.w[i][k] + LEARN_RATE * err * x[k]).clamp(base[i][k] - 1.0, base[i][k] + 1.0);
            }
        }
    }

    /// Back toward the prior by 10% for every week since `saved`.
    fn decay(&mut self, saved: u64, now: u64) {
        let weeks = (now.saturating_sub(saved) / WEEK_MS) as i32;
        if weeks > 0 {
            let keep = 0.9f32.powi(weeks);
            let base = prior();
            for i in 0..N {
                for k in 0..F {
                    self.w[i][k] = base[i][k] + (self.w[i][k] - base[i][k]) * keep;
                }
            }
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Saved {
    saved: u64,
    w: Vec<f32>,
}

// ---------------------------------------------------------------------------
// Ranking
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
pub struct Pick {
    pub cur: Section,
    pub since: u64,
}

/// Keeps `cur` unless a floor applies, it vanished, or a challenger has beaten
/// it by `MARGIN` after the dwell. `scores` is best first.
pub fn settle(cur: Option<Pick>, scores: &[(Section, f32)], floor: Option<Section>, now: u64) -> Option<Pick> {
    let top = scores.first().map(|s| s.0);
    let want = floor.or(top)?;
    let Some(p) = cur else { return Some(Pick { cur: want, since: now }) };
    let cur_score = scores.iter().find(|s| s.0 == p.cur).map(|s| s.1);
    let switch = match (floor, cur_score) {
        (Some(f), _) => f != p.cur,
        (None, None) => true,
        (None, Some(cs)) => want != p.cur && now.saturating_sub(p.since) >= DWELL_MS && scores[0].1 >= cs + MARGIN,
    };
    Some(if switch { Pick { cur: want, since: now } } else { p })
}

#[derive(Clone, Debug, Default)]
pub struct Ranking {
    /// For the layout: the section that leads, held steady.
    pub lead: Option<Section>,
    /// For the compact spotlight: the lead among sections the hero doesn't already show.
    pub spot: Option<Section>,
    /// Every present section, best first.
    #[cfg_attr(not(test), allow(dead_code))]
    pub order: Vec<Section>,
    /// When each section last changed (0: not since Pulse saw it).
    pub changed: [u64; N],
}

impl Ranking {
    /// Sections other than `spot` and the hero's that changed lately, newest first.
    pub fn dots(&self, now: u64) -> Vec<(Section, u64)> {
        let mut v: Vec<_> = Section::ALL.iter().filter(|s| Some(**s) != self.spot && !s.in_hero()).filter_map(|s| {
            let at = self.changed[s.index()];
            (at > 0 && now.saturating_sub(at) <= DOT_MS).then(|| (*s, now.saturating_sub(at)))
        }).collect();
        v.sort_by_key(|(_, age)| *age);
        v.truncate(5);
        v
    }
}

fn hash(parts: &[u64]) -> u64 {
    parts.iter().fold(0xcbf29ce484222325, |h, p| (h ^ p).wrapping_mul(0x100000001b3))
}

fn hash_str(s: &str) -> u64 {
    s.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3))
}

/// A value that changes when the section shows something new.
fn fingerprints(s: &Session, limit_pct: f32, now: u64) -> [u64; N] {
    let l = &s.live;
    let act = l.log.iter().rev().find(|a| a.is_live).or(l.log.last());
    let mut f = [0; N];
    f[Section::Plan.index()] = hash(&[l.done_count() as u64, l.steps.len() as u64, l.current() as u64]);
    f[Section::Now.index()] = hash(&[s.status as u64, act.map_or(0, |a| hash(&[hash_str(&a.verb), hash_str(&a.target), a.is_live as u64]))]);
    f[Section::File.index()] = hash(&[l.files.last().map_or(0, |x| hash_str(x)), l.edits.values().sum::<u32>() as u64]);
    f[Section::Agents.index()] = hash(&[l.agents.iter().filter(|a| a.is_live).count() as u64, l.agents.len() as u64, l.agents.iter().filter(|a| a.is_failed).count() as u64]);
    f[Section::Errors.index()] = hash(&[l.errors as u64]);
    f[Section::Context.index()] = hash(&[(l.ctx.percent / 5.0).round() as u64]);
    f[Section::Limits.index()] = hash(&[(limit_pct / 5.0).floor() as u64]);
    f[Section::Time.index()] = hash(&[minutes(s, now) / 5]);
    f[Section::Git.index()] = hash_str(&s.branch);
    f
}

/// Scores, best first, with the floor (a section that must lead).
fn score_all(s: &Session, w: &Weights, limit_pct: f32, at: &[u64; N], now: u64) -> (Vec<(Section, f32, [f32; F])>, Option<Section>) {
    let mut v: Vec<_> = Section::ALL
        .iter()
        .filter_map(|sec| {
            let t = at[sec.index()];
            let x = features(s, *sec, limit_pct, if t == 0 { u64::MAX } else { now.saturating_sub(t) }, now)?;
            Some((*sec, w.score(*sec, &x), x))
        })
        .collect();
    v.sort_by(|a, b| b.1.total_cmp(&a.1));
    let error_fresh = s.live.errors > 0 && at[Section::Errors.index()] > 0 && now.saturating_sub(at[Section::Errors.index()]) < ERROR_FLOOR_MS;
    let floor = if s.needs_you() { Some(Section::Now) } else if error_fresh { Some(Section::Errors) } else { None };
    (v, floor)
}

/// The lead with no history: the prior weights and nothing marked as changed.
/// For places without an `Engine` (the layout preview, freezing Auto into Custom).
pub fn lead_static(s: &Session, limit_pct: f32, now: u64) -> Section {
    let (v, floor) = score_all(s, &Weights::default(), limit_pct, &[0; N], now);
    floor.or(v.first().map(|x| x.0)).unwrap_or(Section::Now)
}

#[derive(Default)]
struct State {
    fp: [u64; N],
    at: [u64; N],
    seen: bool,
    lead: Option<Pick>,
    spot: Option<Pick>,
    feats: Vec<(Section, [f32; F])>,
    rank: Ranking,
}

#[derive(Default)]
pub struct Engine {
    sessions: HashMap<String, State>,
    pub weights: Weights,
    pins: HashMap<String, Section>,
    pub learn: bool,
    dirty: bool,
}

impl Engine {
    pub fn new(learn: bool) -> Self {
        let mut e = Engine { learn, ..Engine::default() };
        e.load(crate::data::model::now_ms());
        e
    }

    fn path() -> std::path::PathBuf {
        crate::paths::app_dir().join("learn.json")
    }

    fn load(&mut self, now: u64) {
        let Some(saved) = std::fs::read_to_string(Self::path()).ok().and_then(|t| serde_json::from_str::<Saved>(&t).ok()) else { return };
        if saved.w.len() != N * F || saved.w.iter().any(|v| !v.is_finite()) {
            return;
        }
        for (i, v) in saved.w.iter().enumerate() {
            self.weights.w[i / F][i % F] = *v;
        }
        self.weights.decay(saved.saved, now);
    }

    /// Writes the weights when they changed since the last save.
    pub fn save(&mut self) {
        if !self.dirty {
            return;
        }
        self.dirty = false;
        let saved = Saved { saved: crate::data::model::now_ms(), w: self.weights.w.iter().flatten().copied().collect() };
        let _ = crate::paths::write_json_atomic(&Self::path(), &saved);
    }

    /// Forgets everything learned.
    pub fn reset(&mut self) {
        self.weights = Weights::default();
        let _ = std::fs::remove_file(Self::path());
        self.dirty = false;
    }

    pub fn update(&mut self, sessions: &[Session], limit_pct: f32, now: u64) {
        self.sessions.retain(|id, _| sessions.iter().any(|s| &s.id == id));
        self.pins.retain(|id, _| sessions.iter().any(|s| &s.id == id));
        for s in sessions {
            let st = self.sessions.entry(s.id.clone()).or_default();
            let fp = fingerprints(s, limit_pct, now);
            if st.seen {
                for i in 0..N {
                    if fp[i] != st.fp[i] {
                        st.at[i] = now;
                    }
                }
            }
            st.fp = fp;
            st.seen = true;
            let (scored, floor) = score_all(s, &self.weights, limit_pct, &st.at, now);
            let all: Vec<_> = scored.iter().map(|(s, v, _)| (*s, *v)).collect();
            let rest: Vec<_> = all.iter().copied().filter(|(s, _)| !s.in_hero()).collect();
            st.lead = settle(st.lead, &all, floor, now);
            let spot_floor = floor.filter(|f| !f.in_hero());
            let pin = self.pins.get(&s.id).copied().filter(|p| rest.iter().any(|(s, _)| s == p));
            st.spot = settle(st.spot, &rest, spot_floor.or(pin), now);
            st.feats = scored.iter().map(|(s, _, x)| (*s, *x)).collect();
            st.rank = Ranking { lead: st.lead.map(|p| p.cur), spot: st.spot.map(|p| p.cur), order: all.iter().map(|(s, _)| *s).collect(), changed: st.at };
        }
    }

    pub fn ranking(&self, id: &str) -> Option<&Ranking> {
        self.sessions.get(id).map(|s| &s.rank)
    }

    pub fn pin(&self, id: &str) -> Option<Section> {
        self.pins.get(id).copied()
    }

    /// Pins `sec` for the session (again: unpins) and learns from the choice.
    pub fn toggle_pin(&mut self, id: &str, sec: Section) {
        if self.pins.get(id) == Some(&sec) {
            self.pins.remove(id);
        } else {
            self.pins.insert(id.to_string(), sec);
            self.chose(id, sec);
        }
    }

    /// The person chose `sec` for this session: learn from it.
    pub fn chose(&mut self, id: &str, sec: Section) {
        if !self.learn {
            return;
        }
        if let Some(st) = self.sessions.get(id) {
            self.weights.learn(&st.feats, sec);
            self.dirty = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::model::{Agent, Step};

    fn session(id: &str) -> Session {
        let mut s = Session { id: id.into(), status: Status::Working, ..Session::default() };
        s.live.steps = (0..4).map(|i| Step { text: format!("s{i}"), ..Step::default() }).collect();
        s.live.files = vec!["a.rs".into()];
        s
    }

    fn engine() -> Engine {
        Engine { learn: true, ..Engine::default() }
    }

    #[test]
    fn a_fresh_change_outranks_a_stale_one() {
        let mut e = engine();
        let mut s = session("a");
        e.update(&[s.clone()], 0.0, 1_000);
        assert_eq!(e.ranking("a").unwrap().order[0], Section::Plan, "a plan leads while nothing changes");
        s.live.files.push("b.rs".into());
        e.update(&[s], 0.0, 2_000);
        assert_eq!(e.ranking("a").unwrap().order[0], Section::File);
        assert!(e.ranking("a").unwrap().changed[Section::File.index()] == 2_000);
    }

    #[test]
    fn the_lead_waits_for_the_dwell_and_the_margin() {
        let p = Pick { cur: Section::Plan, since: 0 };
        let strong = [(Section::File, 2.0), (Section::Plan, 1.0)];
        let slight = [(Section::File, 1.1), (Section::Plan, 1.0)];
        assert_eq!(settle(Some(p), &strong, None, 1_000).unwrap().cur, Section::Plan, "too soon");
        assert_eq!(settle(Some(p), &slight, None, 9_000).unwrap().cur, Section::Plan, "not clear enough");
        assert_eq!(settle(Some(p), &strong, None, 9_000).unwrap().cur, Section::File);
        assert_eq!(settle(Some(p), &[(Section::File, 1.0)], None, 100).unwrap().cur, Section::File, "the lead vanished");
    }

    #[test]
    fn a_floor_skips_the_dwell() {
        let p = Pick { cur: Section::Plan, since: 0 };
        let r = settle(Some(p), &[(Section::Plan, 3.0), (Section::Errors, 0.1)], Some(Section::Errors), 10);
        assert_eq!(r.unwrap().cur, Section::Errors);
        let mut s = session("a");
        s.status = Status::Waiting;
        assert_eq!(lead_static(&s, 0.0, 0), Section::Now, "needs-you always leads");
    }

    #[test]
    fn a_pin_beats_the_rank_but_not_a_fresh_error() {
        let mut e = engine();
        let mut s = session("a");
        s.live.agents = vec![Agent { is_live: true, ..Agent::default() }];
        e.update(&[s.clone()], 0.0, 1_000);
        e.toggle_pin("a", Section::Git);
        s.branch = "main".into();
        e.update(&[s.clone()], 0.0, 2_000);
        assert_eq!(e.ranking("a").unwrap().spot, Some(Section::Git));
        s.live.errors = 1;
        e.update(&[s.clone()], 0.0, 3_000);
        assert_eq!(e.ranking("a").unwrap().spot, Some(Section::Errors));
        e.toggle_pin("a", Section::Git);
        assert_eq!(e.pin("a"), None, "pinning again unpins");
    }

    #[test]
    fn dots_are_newest_first_and_capped() {
        let mut r = Ranking { spot: Some(Section::File), ..Ranking::default() };
        for (i, s) in Section::ALL.iter().enumerate() {
            r.changed[s.index()] = 100_000 - i as u64 * 1_000;
        }
        let d = r.dots(100_500);
        assert!(d.len() == 5 && d.windows(2).all(|w| w[0].1 <= w[1].1));
        assert!(d.iter().all(|(s, _)| *s != Section::File && !s.in_hero()));
        assert!(r.dots(300_000).is_empty(), "old changes drop out");
    }

    #[test]
    fn learning_lifts_what_is_picked_and_stays_bounded() {
        let mut e = engine();
        let mut s = session("a");
        s.branch = "main".into();
        e.update(&[s], 0.0, 1_000);
        let before = e.ranking("a").unwrap().order.iter().position(|x| *x == Section::Git).unwrap();
        for _ in 0..20 {
            e.chose("a", Section::Git);
        }
        let s2 = {
            let mut s = session("a");
            s.branch = "main".into();
            s
        };
        e.update(&[s2], 0.0, 2_000);
        let after = e.ranking("a").unwrap().order.iter().position(|x| *x == Section::Git).unwrap();
        assert!(after < before, "{before} -> {after}");
        for _ in 0..10_000 {
            e.chose("a", Section::Git);
        }
        let base = prior();
        assert!(e.weights.w.iter().zip(base.iter()).all(|(w, b)| w.iter().zip(b).all(|(w, b)| (w - b).abs() <= 1.0 + 1e-4)));
        e.learn = false;
        let w = e.weights.clone();
        e.chose("a", Section::Plan);
        assert_eq!(e.weights, w, "learning off changes nothing");
    }

    #[test]
    fn a_work_session_timeline_leads_with_what_changes() {
        // A tool call every 2 s; a subagent at 10 s, a step done at 30 s, an error at 40 s.
        let mut e = engine();
        let mut s = session("a");
        s.live.steps[0].status = "in_progress".into();
        let mut trace = Vec::new();
        for sec in 0..=90u64 {
            let now = 1_000 + sec * 1_000;
            if sec % 2 == 0 {
                s.live.tools += 1;
                s.live.log.push(crate::data::model::Act { verb: "Read".into(), target: format!("f{sec}"), at: now, ..Default::default() });
            }
            if sec == 10 {
                s.live.agents = vec![Agent { is_live: true, ..Agent::default() }, Agent { is_live: true, ..Agent::default() }];
            }
            if sec == 30 {
                s.live.steps[0].status = "completed".into();
            }
            if sec == 40 {
                s.live.errors = 1;
            }
            e.update(&[s.clone()], 0.0, now);
            let r = e.ranking("a").unwrap();
            trace.push((sec, r.lead.unwrap(), r.spot.unwrap(), r.dots(now).len()));
        }
        let at = |sec: usize| trace[sec];
        assert_eq!(at(1).1, Section::Plan, "a plan leads while nothing else changes");
        assert!((11..=16).any(|s| at(s).1 == Section::Agents), "subagents take the lead after they start: {:?}", &trace[8..18]);
        assert_eq!(at(41).1, Section::Errors, "a fresh error leads at once");
        assert_eq!(at(41).2, Section::Errors);
        // The spotlight never flips faster than the dwell, except for a fresh error.
        let flips: Vec<u64> = trace.windows(2).filter(|w| w[0].2 != w[1].2 && w[1].2 != Section::Errors).map(|w| w[1].0).collect();
        assert!(flips.windows(2).all(|f| f[1] - f[0] >= 4), "flips at {flips:?}");
        assert!(trace.iter().all(|t| t.3 <= 5));
    }

    #[test]
    fn decay_pulls_back_to_the_prior() {
        let mut w = Weights::default();
        w.w[0][1] = 2.2;
        w.decay(0, 3 * WEEK_MS);
        assert!(w.w[0][1] < 2.2 && w.w[0][1] > prior()[0][1]);
        let mut f = Weights::default();
        f.w[0][1] = 2.0;
        f.decay(10, 20);
        assert_eq!(f.w[0][1], 2.0, "under a week: untouched");
    }

    #[test]
    fn same_input_same_ranking() {
        let (mut a, mut b) = (engine(), engine());
        let s = session("a");
        a.update(&[s.clone()], 12.0, 5_000);
        b.update(&[s], 12.0, 5_000);
        assert_eq!(a.ranking("a").unwrap().order, b.ranking("a").unwrap().order);
    }
}
