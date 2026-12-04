//! Buddy: the character on its own stage, saying what Claude is doing; and
//! Squad: every subagent as a little character with its task.

use eframe::egui::{Align2, Color32, CornerRadius, Pos2, Rect, Stroke, Vec2};

use super::sprites::{agent_look, draw, Action, Prop};
use super::{label, text, Draw};
use crate::card::theme::{font, mix, DONE};
use crate::config::Mascot;
use super::lists::span_secs;
use crate::data::model::{now_ms, Live};

/// What the speech bubble says.
fn saying(live: &Live, action: Action) -> (String, String) {
    let n = live.steps.len();
    let sub = if n > 0 { format!("Step {} of {n} · {}", (live.current() + 1).min(n), live.steps[live.current().min(n - 1)].text) } else { String::new() };
    let main = match action {
        Action::Alert => "I need you for a moment!".to_string(),
        Action::Sleep => "Zzz… wake me with a prompt".to_string(),
        Action::Cheer => "Done! Everything's finished.".to_string(),
        Action::Sad => "Something went wrong.".to_string(),
        Action::Think => "Thinking…".to_string(),
        Action::Idle if live.tools == 0 => "Ready when you are.".to_string(),
        Action::Idle => "All done for now.".to_string(),
        _ => live.log.iter().rev().find(|a| a.is_live).map_or("Working…".to_string(), |a| format!("{} {}", a.verb, a.target).trim().to_string()),
    };
    (main, sub)
}

pub fn buddy(d: &mut Draw, r: Rect, live: &Live, who: Mascot, action: Action, color: Color32, minions: bool) {
    let who = if super::sprites::is_sprite(who) { who } else { Mascot::Robot };
    let px = ((r.height() - 16.0) / 13.0).clamp(2.0, 9.0).floor();
    // Centred in its space, with room for the sidekicks underneath.
    let feet = Pos2::new(r.left() + 8.0 + 6.0 * px, (r.center().y + 6.5 * px).min(r.bottom() - 4.0));
    let moving = d.m.enabled && d.m.fx.mascot_walk;
    // A soft spot of ground under the feet.
    d.p.rect_filled(Rect::from_center_size(Pos2::new(feet.x, feet.y - 1.0), Vec2::new(10.0 * px, 2.0)), CornerRadius::same(1), d.t.muted);
    let head = draw(&d.p, who, action, feet, px, color, Prop::None, d.m.now, moving);

    // Speech bubble to the right of the head.
    let left = feet.x + 7.5 * px;
    let (main, sub) = saying(live, action);
    let tw = super::text_width(&d.p, &main, font(13.5, true)).max(super::text_width(&d.p, &sub, font(11.5, false)));
    let w = (r.right() - left - 4.0).min(tw + 28.0);
    if w < 60.0 {
        return;
    }
    let h = if sub.is_empty() { 34.0 } else { 50.0 };
    let top = (head.y - 4.0).clamp(r.top(), r.bottom() - h);
    let bubble = Rect::from_min_size(Pos2::new(left, top), Vec2::new(w, h));
    let fill = if d.t.dark { mix(d.t.surface, d.t.muted, 0.8) } else { d.t.muted };
    d.p.rect_filled(bubble, CornerRadius::same(12), fill);
    let tail = [Pos2::new(left + 1.0, top + 14.0), Pos2::new(left - 7.0, top + 20.0), Pos2::new(left + 1.0, top + 24.0)];
    d.p.add(eframe::egui::Shape::convex_polygon(tail.to_vec(), fill, Stroke::NONE));
    label(&d.p, left + 12.0, top + 17.0, &main, font(13.5, true), d.t.fg, w - 24.0);
    if !sub.is_empty() {
        label(&d.p, left + 12.0, top + 35.0, &sub, font(11.5, false), d.t.muted_fg, w - 24.0);
    }

    // Running subagents line up under the bubble.
    if minions {
        let mpx = (px * 0.45).clamp(1.5, 3.0);
        let mut x = left + 6.0 * mpx;
        for (i, a) in live.agents.iter().filter(|a| a.is_live).enumerate() {
            if x + 6.0 * mpx > r.right() || bubble.bottom() + 12.0 * mpx > r.bottom() + 2.0 {
                break;
            }
            let (c, prop) = agent_look(&a.kind);
            draw(&d.p, who, Action::Walk, Pos2::new(x, (bubble.bottom() + 13.0 * mpx).min(r.bottom() - 2.0)), mpx, c, prop, d.m.now + i as f32 * 0.31, moving);
            x += 14.0 * mpx;
        }
    }
}

pub fn squad(d: &mut Draw, r: Rect, live: &Live, who: Mascot) {
    let who = if super::sprites::is_sprite(who) { who } else { Mascot::Robot };
    if live.agents.is_empty() {
        label(&d.p, r.left(), r.top() + 10.0, "No subagents this turn", font(12.0, false), d.t.muted_fg, r.width());
        return;
    }
    let cols = ((r.width() / 140.0).floor() as usize).max(1);
    let cell_w = r.width() / cols as f32;
    let cell_h = 38.0;
    let moving = d.m.enabled && d.m.fx.mascot_walk;
    let mut agents: Vec<_> = live.agents.iter().collect();
    agents.sort_by_key(|a| (!a.is_live, a.is_failed));
    for (i, a) in agents.iter().enumerate() {
        let (col, row) = (i % cols, i / cols);
        let cell = Rect::from_min_size(Pos2::new(r.left() + col as f32 * cell_w, r.top() + row as f32 * cell_h), Vec2::new(cell_w - 6.0, cell_h - 4.0));
        if cell.bottom() > r.bottom() + 1.0 {
            let more = agents.len() - i;
            text(&d.p, Pos2::new(r.right(), r.bottom() - 6.0), Align2::RIGHT_CENTER, &format!("+{more} more"), font(11.0, true), d.t.muted_fg);
            break;
        }
        let (c, prop) = agent_look(&a.kind);
        let (act, c) = if a.is_failed {
            (Action::Sad, d.t.muted_fg)
        } else if a.is_live {
            (Action::Walk, c)
        } else {
            (Action::Idle, c)
        };
        draw(&d.p, who, act, Pos2::new(cell.left() + 13.0, cell.bottom() - 4.0), 2.0, c, prop, d.m.now + i as f32 * 0.29, moving && a.is_live);
        let x = cell.left() + 30.0;
        let end = if a.is_live { now_ms() } else { a.ended_at.max(a.start_time) };
        let (state, sc) = if a.is_failed {
            ("failed".to_string(), d.t.destructive)
        } else if a.is_live {
            (span_secs(end.saturating_sub(a.start_time) / 1000), d.t.muted_fg)
        } else {
            ("done".to_string(), DONE)
        };
        super::runs(&d.p, Pos2::new(x, cell.top() + 4.0), &[(&a.kind, font(12.0, true), d.t.fg), (&format!("  {state}"), font(11.0, true), sc)], cell.right() - x);
        label(&d.p, x, cell.top() + 25.0, &a.desc, font(11.0, false), d.t.muted_fg, cell.right() - x);
    }
}
