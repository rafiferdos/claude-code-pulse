//! Auto layout: picks components from what the session is doing and the
//! space it has. A plan leads when there is one, subagents get a stage when
//! several run, failures show when there are any.

use super::model::{Cell, Comp, Header, Height, Row, TierId, TierLayout};
use crate::data::model::Session;

fn one(h: Height, c: Comp) -> Row {
    Row::single(h, c, false)
}

fn framed(h: Height, cells: &[(Comp, f32)]) -> Row {
    Row::new(h, cells.iter().map(|(c, w)| Cell::one(*c, *w, true)).collect())
}

/// Compact: a thin progress line, the hero (step, title, now-line, clock) and the file.
pub fn compact() -> TierLayout {
    let header = Header { progress: super::model::ProgressStyle::Line, ..Header::default() };
    TierLayout { header, rows: vec![one(Height::Px(18.0), Comp::File)], priority: vec![Comp::File] }
}

pub fn live(s: &Session, tier: TierId) -> TierLayout {
    use Comp::*;
    let live = &s.live;
    let plan = live.steps.len() >= 2;
    let running = live.agents.iter().filter(|a| a.is_live).count();
    let any_agents = !live.agents.is_empty();
    let failed = live.errors > 0;
    let quiet = Header { now_line: false, ..Header::default() };
    let fill = Height::Fill(1.0);
    let (rows, priority) = match tier {
        // The smallest card keeps only what you'd glance for: the step, what
        // runs now (the now-line), and the file it's on.
        TierId::Compact => return compact(),
        TierId::Small => {
            let main = if plan { Plan } else if running >= 2 { Squad } else { Activity };
            (
                vec![one(Height::Px(22.0), Now), one(Height::Px(20.0), File), one(fill, main), Row::new(Height::Px(34.0), vec![Cell::one(LimitsCompact, 1.0, false), Cell::one(SystemMini, 1.0, false)])],
                vec![Now, main, File],
            )
        }
        TierId::Medium => {
            let side = if running >= 2 { Squad } else if any_agents { Agents } else { Buddy };
            let main = if plan { Plan } else { Activity };
            let note = if failed { Errors } else { Files };
            (
                vec![one(Height::Px(22.0), Stats), one(Height::Px(22.0), Now), framed(fill, &[(main, 1.5), (side, 1.0)]), framed(Height::Px(118.0), &[(WorkMix, 1.15), (note, 1.0), (Limits, 1.0)])],
                vec![main, Now, side, note, Limits, Stats, WorkMix],
            )
        }
        TierId::Large => {
            let main = if plan { Plan } else { Activity };
            let second = if running >= 1 { Squad } else if plan { Activity } else { Timeline };
            let note = if failed { Errors } else { Files };
            let last = if live.ctx.percent > 60.0 { ContextForecast } else { System };
            (
                vec![
                    one(Height::Px(22.0), Stats),
                    one(Height::Px(22.0), Now),
                    framed(fill, &[(main, 1.5), (second, 1.2)]),
                    framed(Height::Px(124.0), &[(WorkMix, 1.4), (note, 1.0), (Limits, 1.0), (last, 1.1)]),
                ],
                vec![main, Now, second, note, Limits, Stats, last, WorkMix],
            )
        }
    };
    TierLayout { header: quiet, rows, priority }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::model::{Agent, Live, Step};

    fn session(steps: usize, agents: usize, errors: u32) -> Session {
        let live = Live {
            is_working: true,
            steps: (0..steps).map(|_| Step { text: "x".into(), status: "pending".into() }).collect(),
            agents: (0..agents).map(|_| Agent { kind: "Explore".into(), is_live: true, ..Agent::default() }).collect(),
            errors,
            ..Live::default()
        };
        Session { live, ..Session::default() }
    }

    #[test]
    fn a_plan_leads_and_activity_steps_back() {
        let l = live(&session(4, 0, 0), TierId::Medium);
        assert_eq!(l.ordered()[0], Comp::Plan);
        assert!(l.items().contains(&Comp::Now) && !l.items().contains(&Comp::Activity));
    }

    #[test]
    fn subagents_and_failures_get_room() {
        let l = live(&session(0, 3, 2), TierId::Medium);
        assert!(l.items().contains(&Comp::Squad) && l.items().contains(&Comp::Errors) && l.items().contains(&Comp::Activity));
        let small = live(&session(0, 3, 0), TierId::Small);
        assert!(small.items().contains(&Comp::Squad));
        let c = live(&session(5, 0, 0), TierId::Compact);
        assert!(c.items() == vec![Comp::File] && c.header.now_line && c.header.clock, "compact: the file, with the now-line in the header");
        let s = live(&session(0, 0, 0), TierId::Small);
        assert!(s.ordered().iter().position(|x| *x == Comp::File) > s.ordered().iter().position(|x| *x == Comp::Now), "the file gives way before what runs now");
    }
}
