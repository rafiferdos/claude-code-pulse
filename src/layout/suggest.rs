//! Three views worth trying for a session, one per style (productive,
//! animated, data), each with the size that keeps it useful.

use super::model::TierId;
use super::relevance::PLAN_MIN;
use crate::data::model::{Session, Status};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lane {
    Productive,
    Animated,
    Data,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Suggestion {
    pub lane: Lane,
    /// A preset name (`presets::by_name`).
    pub preset: &'static str,
    /// Why, in a few words, from the session's own numbers.
    pub why: String,
    /// The smallest size at which the view does its job.
    pub tier: TierId,
}

/// What the session looks like, in the numbers the choice is made on.
struct Signals {
    steps: usize,
    agents: usize,
    acts: usize,
    tools: u32,
    errors: u32,
    ctx: f32,
    minutes: u64,
    working: bool,
    needs_you: bool,
}

fn signals(s: &Session, now_ms: u64) -> Signals {
    let l = &s.live;
    Signals {
        steps: l.steps.len(),
        agents: l.agents.iter().filter(|a| a.is_live).count(),
        acts: l.log.len(),
        tools: l.tools,
        errors: l.errors,
        ctx: l.ctx.percent,
        minutes: if l.started_at > 0 { now_ms.saturating_sub(l.started_at) / 60_000 } else { 0 },
        working: s.status == Status::Working,
        needs_you: s.needs_you(),
    }
}

/// The best view in each lane for `s`; `limits` is the fullest plan limit (0..=100).
pub fn top3(s: &Session, limits: f32, now_ms: u64) -> [Suggestion; 3] {
    let g = signals(s, now_ms);
    let pick = |lane: Lane, preset: &'static str, why: String| Suggestion { lane, preset, tier: tier_for(preset, &g), why };

    let productive = if g.needs_you {
        pick(Lane::Productive, "Glance", "Waiting on you: who and what, at a glance".into())
    } else if g.steps >= PLAN_MIN {
        pick(Lane::Productive, "Plan first", format!("{} steps in the plan", g.steps))
    } else if g.acts >= 8 {
        pick(Lane::Productive, "Ticker", format!("{} actions so far, no plan", g.acts))
    } else if g.minutes >= 20 {
        pick(Lane::Productive, "Big clock", format!("Running for {} min", g.minutes))
    } else if g.working {
        pick(Lane::Productive, "Default", "The step, and what runs now".into())
    } else {
        pick(Lane::Productive, "Focus", "Just the progress and the title".into())
    };

    let animated = if g.agents >= 2 {
        pick(Lane::Animated, "Squad", format!("{} subagents running", g.agents))
    } else if g.working || g.needs_you {
        pick(Lane::Animated, "Buddy", "Your character acts out the work".into())
    } else {
        pick(Lane::Animated, "Zen", "Quiet: the character and the clock".into())
    };

    let data = if g.ctx >= 60.0 || limits >= 70.0 {
        let why = if g.ctx >= limits { format!("Context {:.0}% full", g.ctx) } else { format!("Plan limit {:.0}% used", limits) };
        pick(Lane::Data, "Usage watch", why)
    } else if g.errors > 0 {
        pick(Lane::Data, "Nerd stats", format!("{} failed call{}", g.errors, if g.errors == 1 { "" } else { "s" }))
    } else if g.agents >= 2 && g.steps >= 2 {
        pick(Lane::Data, "Mission control", format!("{} agents on a {}-step plan", g.agents, g.steps))
    } else if g.tools >= 25 {
        pick(Lane::Data, "Timeline", format!("{} tool calls so far", g.tools))
    } else {
        pick(Lane::Data, "Dashboard", "Every number, where it fits".into())
    };

    [productive, animated, data]
}

/// The smallest tier at which `preset` shows this session usefully.
fn tier_for(preset: &str, g: &Signals) -> TierId {
    match preset {
        "Plan first" if g.steps >= 8 => TierId::Large,
        "Plan first" | "Ticker" | "Timeline" | "Default" | "Usage watch" | "Nerd stats" => TierId::Medium,
        "Squad" if g.agents >= 4 => TierId::Large,
        "Squad" => TierId::Medium,
        "Mission control" | "Dashboard" => TierId::Large,
        _ => TierId::Small,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::model::{Agent, Step};

    fn session(steps: usize, agents: usize, status: Status) -> Session {
        let mut s = Session { status, ..Session::default() };
        s.live.steps = (0..steps).map(|i| Step { text: format!("step {i}"), ..Step::default() }).collect();
        s.live.agents = (0..agents).map(|_| Agent { is_live: true, ..Agent::default() }).collect();
        s
    }

    #[test]
    fn a_plan_leads_and_grows_with_its_length() {
        let [p, a, d] = top3(&session(4, 0, Status::Working), 0.0, 0);
        assert_eq!((p.preset, p.tier), ("Plan first", TierId::Medium));
        assert_eq!(a.preset, "Buddy");
        assert_eq!(d.preset, "Dashboard");
        assert_eq!(top3(&session(9, 0, Status::Working), 0.0, 0)[0].tier, TierId::Large);
    }

    #[test]
    fn subagents_get_the_squad_and_mission_control() {
        let [_, a, d] = top3(&session(3, 3, Status::Working), 0.0, 0);
        assert_eq!((a.preset, a.why.as_str()), ("Squad", "3 subagents running"));
        assert_eq!(d.preset, "Mission control");
        assert_eq!(top3(&session(0, 5, Status::Working), 0.0, 0)[1].tier, TierId::Large);
    }

    #[test]
    fn a_full_context_or_limit_asks_for_usage() {
        let mut s = session(0, 0, Status::Working);
        s.live.ctx.percent = 80.0;
        let d = &top3(&s, 10.0, 0)[2];
        assert_eq!((d.preset, d.why.as_str()), ("Usage watch", "Context 80% full"));
        assert_eq!(top3(&session(0, 0, Status::Working), 92.0, 0)[2].why, "Plan limit 92% used");
    }

    #[test]
    fn quiet_sessions_stay_calm_and_lanes_never_repeat() {
        let [p, a, d] = top3(&session(0, 0, Status::Idle), 0.0, 0);
        assert_eq!((p.preset, a.preset), ("Focus", "Zen"));
        assert_eq!([p.lane, a.lane, d.lane], [Lane::Productive, Lane::Animated, Lane::Data]);
        let s = session(5, 2, Status::Waiting);
        assert_eq!(top3(&s, 0.0, 0), top3(&s, 0.0, 0), "same input, same answer");
        assert_eq!(top3(&s, 0.0, 0)[0].preset, "Glance");
    }
}
