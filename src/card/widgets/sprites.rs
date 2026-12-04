//! The pixel characters: who they are, what they're doing, and the little
//! ones that stand in for subagents.

use eframe::egui::{Align2, Color32, Painter, Pos2, Rect, Stroke, Vec2};

use crate::card::theme::{font, hex, shade};
use crate::config::Mascot;
use crate::data::model::{Live, Status};

/// What a character is doing, from what Claude is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Idle,
    Walk,
    Type,
    Read,
    Hammer,
    Scan,
    Think,
    Alert,
    Sleep,
    Cheer,
    Sad,
}

/// Something a subagent carries so you can tell its kind apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prop {
    None,
    Magnifier,
    Clipboard,
    Glasses,
    Hat,
}

/// The action for a session: needs you > error > the live tool > idle.
pub fn action_for(live: &Live, status: Status, asleep: bool, cheering: bool) -> Action {
    if cheering {
        return Action::Cheer;
    }
    if status.needs_you() {
        return Action::Alert;
    }
    if status == Status::Error {
        return Action::Sad;
    }
    if !live.is_working {
        return if asleep { Action::Sleep } else { Action::Idle };
    }
    match live.log.iter().rev().find(|a| a.is_live).map(|a| a.cat.as_str()) {
        Some("edit") => Action::Type,
        Some("read") => Action::Read,
        Some("shell") => Action::Hammer,
        Some("web") | Some("search") => Action::Scan,
        Some(_) => Action::Walk,
        None => Action::Think,
    }
}

/// A stable colour and prop per kind of subagent.
pub fn agent_look(kind: &str) -> (Color32, Prop) {
    let k = kind.to_ascii_lowercase();
    if k.contains("explore") {
        return (hex(0x14B8A6), Prop::Magnifier);
    }
    if k.contains("plan") || k.contains("architect") {
        return (hex(0xF97316), Prop::Clipboard);
    }
    if k.contains("review") || k.contains("audit") || k.contains("critique") {
        return (hex(0x8B5CF6), Prop::Glasses);
    }
    if k.contains("general") || k == "agent" || k == "claude" {
        return (hex(0x3B82F6), Prop::None);
    }
    const PALETTE: [u32; 8] = [0xEC4899, 0x22C55E, 0xEAB308, 0x06B6D4, 0xA855F7, 0xEF4444, 0x84CC16, 0x0EA5E9];
    let h = k.bytes().fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619));
    (hex(PALETTE[(h % 8) as usize]), if h % 3 == 0 { Prop::Hat } else { Prop::None })
}

struct Body {
    rows: [&'static str; 9],
    /// Has legs (the slime and the ghost glide).
    legs: bool,
}

fn body(m: Mascot) -> Body {
    match m {
        Mascot::Cat => Body {
            rows: ["..o......o..", ".obo....obo.", ".obboooobbo.", ".obbbbbbbbo.", ".obwkbbwkbo.", ".obbbbbbbbo.", ".obpbmmbpbo.", ".obbbbbbbbo.", "..oooooooo.."],
            legs: true,
        },
        Mascot::Ghost => Body {
            rows: ["....oooo....", "..oobbbboo..", ".obbbbbbbbo.", ".obwkbbwkbo.", ".obbbbbbbbo.", ".obbbmmbbbo.", ".obbbbbbbbo.", ".obbbbbbbbo.", ".obo.bo.obo."],
            legs: false,
        },
        Mascot::Slime => Body {
            rows: ["............", "............", "....oooo....", "..oobbbboo..", ".obbaabbbbo.", ".obwkbbwkbo.", ".obbbbbbbbo.", "obbbbmmbbbbo", "oooooooooooo"],
            legs: false,
        },
        Mascot::Astronaut => Body {
            rows: ["...oooooo...", "..owwwwwwo..", ".owoooooowo.", ".owokookowo.", ".owoooooowo.", ".owwoooowwo.", "..obbbbbbo..", ".obbabbabbo.", "..oooooooo.."],
            legs: true,
        },
        Mascot::Duck => Body {
            rows: ["...oooo.....", "..obbbbo....", "..obwkbo....", "..obbbbyyy..", "..obbbbooo..", "..obbbbbbo..", ".obbbbbbbbo.", ".obbbbbbbbo.", "..oooooooo.."],
            legs: true,
        },
        _ => Body {
            rows: [".....aa.....", "......o.....", "..oooooooo..", ".obbbbbbbbo.", ".obwwbbwwbo.", ".obwkbbwkbo.", ".obbbbbbbbo.", ".obbbmmbbbo.", "..oooooooo.."],
            legs: true,
        },
    }
}

pub fn is_sprite(m: Mascot) -> bool {
    matches!(m, Mascot::Robot | Mascot::Cat | Mascot::Ghost | Mascot::Slime | Mascot::Astronaut | Mascot::Duck)
}

const BEAK: Color32 = hex(0xF59E0B);

/// Draws a character with its feet centred on `feet`. Returns the top of its head.
#[allow(clippy::too_many_arguments)]
pub fn draw(p: &Painter, who: Mascot, action: Action, feet: Pos2, px: f32, color: Color32, prop: Prop, now: f32, moving: bool) -> Pos2 {
    let b = body(who);
    let t = if moving { now } else { 0.0 };
    let step = (t / 0.2) as u32 % 2 == 1;
    let hop = |period: f32, height: f32| (t * std::f32::consts::TAU / period).sin().abs() * height * px;
    let mut lift = match action {
        Action::Walk => if step { px * 0.5 } else { 0.0 },
        Action::Alert => hop(0.7, 2.5),
        Action::Cheer => hop(0.5, 3.5),
        Action::Sleep => ((t * 1.3).sin() * 0.5 + 0.5) * -px * 0.5,
        Action::Sad => -px * 0.5,
        _ => ((t * 2.0).sin() * 0.5 + 0.5) * px * 0.3,
    };
    if !b.legs {
        lift += (t * 2.4).sin() * px * 0.8 + px;
    }
    let origin = Pos2::new(feet.x - 6.0 * px, feet.y - 11.0 * px - lift);
    let blink = matches!(action, Action::Sleep) || (now % 3.4 > 3.22);
    let pal = |ch: char| match ch {
        'o' => Some(shade(color, -0.55)),
        'b' => Some(color),
        'w' if blink => Some(color),
        'w' => Some(Color32::WHITE),
        'k' if blink => Some(shade(color, -0.6)),
        'k' => Some(hex(0x1A1A1A)),
        'm' => Some(shade(color, -0.65)),
        'a' => Some(shade(color, 0.55)),
        'p' => Some(hex(0xF9A8D4)),
        'y' => Some(BEAK),
        _ => None,
    };
    let put = |rows: &[&str], y0: f32| {
        for (y, row) in rows.iter().enumerate() {
            for (x, ch) in row.chars().enumerate() {
                if let Some(c) = pal(ch) {
                    let min = origin + Vec2::new(x as f32 * px, (y0 + y as f32) * px);
                    p.rect_filled(Rect::from_min_size(min, Vec2::splat(px)), 0, c);
                }
            }
        }
    };
    put(&b.rows, 0.0);
    if b.legs {
        let leg = if who == Mascot::Duck { 'y' } else { 'o' };
        let a: [String; 2] = ["...oo..oo...".replace('o', &leg.to_string()), "...oo..oo...".replace('o', &leg.to_string())];
        let w: [String; 2] = ["..oo....oo..".replace('o', &leg.to_string()), ".oo......oo.".replace('o', &leg.to_string())];
        let walking = matches!(action, Action::Walk) && step;
        let rows = if walking { &w } else { &a };
        let refs: Vec<&str> = rows.iter().map(String::as_str).collect();
        // Legs stay on the ground while the body hops.
        for (y, row) in refs.iter().enumerate() {
            for (x, ch) in row.chars().enumerate() {
                if let Some(c) = pal(ch) {
                    let min = Pos2::new(feet.x - 6.0 * px + x as f32 * px, feet.y - 2.0 * px + y as f32 * px - lift.max(0.0) * 0.4);
                    p.rect_filled(Rect::from_min_size(min, Vec2::splat(px)), 0, c);
                }
            }
        }
    }
    let at = |x: f32, y: f32| origin + Vec2::new(x * px, y * px);
    let cell = |x: f32, y: f32, w: f32, h: f32, c: Color32| p.rect_filled(Rect::from_min_size(at(x, y), Vec2::new(w * px, h * px)), 0, c);
    let dark = shade(color, -0.55);

    match action {
        Action::Type => {
            // A laptop in front, the hands tapping.
            cell(9.0, 7.0, 5.0, 1.0, hex(0x9CA3AF));
            cell(12.5, 4.0, 1.0, 3.0, hex(0x6B7280));
            cell(13.0, 4.5, 0.5, 2.0, hex(0x93C5FD));
            let tap = ((t / 0.12) as u32).is_multiple_of(2);
            cell(if tap { 9.5 } else { 10.5 }, 6.0, 1.0, 1.0, dark);
        }
        Action::Read => {
            // An open book; a page turns now and then.
            cell(9.0, 5.0, 2.0, 3.0, Color32::WHITE);
            cell(11.0, 5.0, 2.0, 3.0, hex(0xE5E7EB));
            cell(10.8, 5.0, 0.4, 3.0, dark);
            if t % 2.0 > 1.7 {
                cell(11.0, 4.5, 1.5, 3.0, Color32::WHITE);
            }
        }
        Action::Hammer => {
            // A hammer swinging down onto the ground.
            let swing = ((t * 5.0).sin() * 0.5 + 0.5) * 1.3;
            let hand = at(10.5, 6.0);
            let tip = hand + Vec2::angled(-1.2 + swing) * 4.0 * px;
            p.line_segment([hand, tip], Stroke::new(px * 0.8, hex(0x92400E)));
            p.rect_filled(Rect::from_center_size(tip, Vec2::new(2.2 * px, 1.4 * px)), 0, hex(0x6B7280));
        }
        Action::Scan => {
            // A magnifier sweeping back and forth.
            let sx = 11.5 + (t * 2.2).sin() * 1.2;
            p.circle_stroke(at(sx, 4.0), 1.4 * px, Stroke::new(px * 0.6, hex(0x9CA3AF)));
            p.circle_filled(at(sx, 4.0), 1.0 * px, hex(0xBFDBFE).gamma_multiply(0.6));
            p.line_segment([at(sx - 1.0, 5.0), at(sx - 2.0, 6.2)], Stroke::new(px * 0.7, hex(0x6B7280)));
        }
        Action::Cheer => {
            cell(0.0, 2.0, 1.0, 2.0, color);
            cell(11.0, 2.0, 1.0, 2.0, color);
        }
        Action::Sad => {
            let fall = (t * 0.9).fract();
            cell(3.0, 6.0 + fall * 3.0, 0.8, 1.0, hex(0x60A5FA).gamma_multiply(1.0 - fall));
        }
        _ => {}
    }

    match prop {
        Prop::Magnifier if action != Action::Scan => {
            p.circle_stroke(at(12.0, 7.0), 1.2 * px, Stroke::new(px * 0.6, hex(0xE5E7EB)));
            p.line_segment([at(11.2, 7.8), at(10.4, 8.6)], Stroke::new(px * 0.6, hex(0x9CA3AF)));
        }
        Prop::Clipboard => {
            cell(-1.5, 5.0, 2.5, 3.0, hex(0xFDE68A));
            cell(-1.0, 4.5, 1.5, 0.6, hex(0x92400E));
        }
        Prop::Glasses => {
            cell(1.5, 4.0, 9.0, 0.6, hex(0x111827));
        }
        Prop::Hat => {
            cell(2.0, -1.0, 8.0, 1.0, hex(0xFACC15));
            cell(3.0, -2.0, 6.0, 1.0, hex(0xFACC15));
        }
        _ => {}
    }

    let head = at(6.0, if b.rows[0].trim_matches('.').is_empty() { 2.0 } else { 0.0 });
    let r = 2.2 * px;
    match action {
        Action::Think => {
            for k in 0..3 {
                let on = ((t * 2.0) as u32 % 4) > k;
                let c = Pos2::new(head.x + (k as f32 - 1.0) * 2.0 * px, head.y - 2.5 * px);
                p.circle_filled(c, px * 0.6, if on { color } else { color.gamma_multiply(0.3) });
            }
        }
        Action::Alert => {
            let c = Pos2::new(head.x + 5.0 * px, head.y - 1.0 * px);
            p.circle_filled(c, r, hex(0xEF4444));
            p.text(c, Align2::CENTER_CENTER, "!", font(r * 1.5, true), Color32::WHITE);
        }
        Action::Sleep => {
            for k in 0..3 {
                let phase = ((t * 0.5) + k as f32 / 3.0).fract();
                let z = Pos2::new(head.x + 4.0 * px + phase * 4.0 * px, head.y - phase * 6.0 * px);
                p.text(z, Align2::CENTER_CENTER, "z", font(px * 3.0 + phase * px * 2.0, true), shade(color, 0.3).gamma_multiply(1.0 - phase));
            }
        }
        _ => {}
    }
    head
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::model::Act;

    #[test]
    fn actions_follow_the_work() {
        let mut live = Live { is_working: true, ..Live::default() };
        assert_eq!(action_for(&live, Status::Working, false, false), Action::Think);
        live.log.push(Act { cat: "edit".into(), is_live: true, ..Act::default() });
        assert_eq!(action_for(&live, Status::Working, false, false), Action::Type);
        live.log.push(Act { cat: "shell".into(), is_live: true, ..Act::default() });
        assert_eq!(action_for(&live, Status::Working, false, false), Action::Hammer);
        assert_eq!(action_for(&live, Status::Permission, false, false), Action::Alert);
        assert_eq!(action_for(&live, Status::Working, false, true), Action::Cheer);
        live.is_working = false;
        assert_eq!(action_for(&live, Status::Idle, true, false), Action::Sleep);
        assert_eq!(action_for(&live, Status::Error, false, false), Action::Sad);
    }

    #[test]
    fn agent_kinds_get_stable_distinct_looks() {
        assert_eq!(agent_look("Explore").1, Prop::Magnifier);
        assert_eq!(agent_look("Plan").1, Prop::Clipboard);
        assert_eq!(agent_look("pr-review-toolkit:code-reviewer").1, Prop::Glasses);
        assert_eq!(agent_look("my-custom"), agent_look("my-custom"));
        assert_ne!(agent_look("Explore").0, agent_look("Plan").0);
    }
}
