//! The progress rail with its step dots, the finish flag, and Pip, the pixel
//! robot that walks from step to step.

use eframe::egui::{Color32, CornerRadius, Pos2, Rect, Stroke, Vec2};
use lucide_icons::Icon as LucideIcon;

use super::{check, hgrad, icon, Draw};
use crate::card::anim::{ease_out_back, ease_out_cubic};
use crate::data::model::Live;
use crate::card::theme::{kind, DONE, PLAN};

/// How far along the plan is, 0..=1: each step owns an equal segment, a
/// finished step fills its segment and the step being worked on fills half.
/// 1.0 is exactly the finish flag.
pub fn fraction(live: &Live) -> f32 {
    let n = live.steps.len();
    if n == 0 {
        return if !live.is_working && live.tools > 0 { 1.0 } else { 0.0 };
    }
    let done = live.done_count() as f32;
    let partial = if live.steps.iter().any(|s| s.status == "in_progress") { 0.5 } else { 0.0 };
    ((done + partial) / n as f32).clamp(0.0, 1.0)
}

/// Where step `i`'s dot sits: the middle of its segment, where the marker
/// stands while that step is in progress.
pub fn dot_x(i: usize, n: usize) -> f32 {
    if n == 0 { 0.0 } else { (i as f32 + 0.5) / n as f32 }
}

pub struct Mood {
    pub mascot: crate::config::Mascot,
    pub color: Color32,
    pub bubble: LucideIcon,
    pub walking: bool,
    /// Seconds since the plan was finished, for the victory hop.
    pub cheer: Option<f32>,
    pub action: super::sprites::Action,
    /// Subagents: colour, prop, still running, failed.
    pub agents: Vec<(Color32, super::sprites::Prop, bool, bool)>,
}

/// A glowing head with a fading tail behind it.
fn comet(d: &Draw, feet: Pos2, px: f32, mood: &Mood, pos: f32) {
    let c = Pos2::new(feet.x, feet.y - 4.0 * px);
    let tail = (pos * 220.0).min(70.0);
    for k in 0..12 {
        let f = k as f32 / 12.0;
        let r = (1.0 - f) * 3.2 * px;
        d.p.circle_filled(Pos2::new(c.x - f * tail, c.y + (d.m.now * 6.0 + f * 9.0).sin() * f * 2.0), r, mood.color.gamma_multiply((1.0 - f) * 0.5));
    }
    d.p.circle_filled(c, 3.4 * px, mood.color.gamma_multiply(0.35));
    d.p.circle_filled(c, 2.2 * px, Color32::WHITE);
}

/// Paints the track into `rect`; returns where Pip's feet are.
pub fn track(d: &mut Draw, rect: Rect, live: &Live, mood: &Mood, px: f32) -> Pos2 {
    let t = d.t;
    let n = live.steps.len();
    let (x0, x1) = (rect.left() + 6.0, rect.right() - 12.0);
    let at = |f: f32| x0 + f * (x1 - x0);
    let rail_y = rect.bottom() - 10.0;
    let dot = if px > 2.5 { 8.0 } else { 7.0 };

    // Rail, done segment, and a highlight flowing along it while working.
    let line = |from: f32, to: f32, color: Color32, w: f32| {
        d.p.line_segment([Pos2::new(from, rail_y), Pos2::new(to, rail_y)], Stroke::new(w, color));
        d.p.circle_filled(Pos2::new(from, rail_y), w / 2.0, color);
        d.p.circle_filled(Pos2::new(to, rail_y), w / 2.0, color);
    };
    line(at(0.0), at(1.0), t.muted, 3.0);
    let target = fraction(live);
    let pos = d.m.spring("pip-x", target, 22.0);
    let done_to = at(pos.max(0.004));
    line(at(0.0), done_to, d.accent, 3.0);
    if live.is_working && d.m.enabled && d.m.fx.shimmer && done_to - at(0.0) > 40.0 {
        let span = done_to - at(0.0);
        let head = at(0.0) + (d.m.now * 0.45).fract() * (span + 60.0) - 30.0;
        let glint = Rect::from_center_size(Pos2::new(head, rail_y), Vec2::new(46.0, 3.0)).intersect(Rect::from_x_y_ranges(at(0.0)..=done_to, rail_y - 2.0..=rail_y + 2.0));
        if glint.width() > 1.0 {
            let c = Color32::from_rgba_unmultiplied(255, 236, 220, 150);
            hgrad(&d.p, glint, Color32::TRANSPARENT, c, Color32::TRANSPARENT);
        }
    }

    let (accent, _, _) = kind(live.now_act().map_or("plan", |a| a.cat.as_str()));
    for (i, step) in live.steps.iter().enumerate() {
        let c = Pos2::new(at(dot_x(i, n)), rail_y);
        match step.status.as_str() {
            "completed" => {
                let age = d.m.age(&format!("done-{i}-{}", step.text));
                let pop = if age < 0.45 { ease_out_back(age / 0.45) } else { 1.0 };
                d.p.circle_filled(c, dot * pop.max(0.2), d.accent);
                let draw_on = ((age - 0.15) / 0.35).clamp(0.0, 1.0);
                check(&d.p, c, dot * 1.25, ease_out_cubic(draw_on), Stroke::new(1.8, Color32::WHITE));
            }
            "in_progress" => {
                let color = if live.is_working { accent } else { t.muted_fg };
                let pulse = (d.m.now * 2.2).sin() * 0.5 + 0.5;
                if live.is_working {
                    d.p.circle_filled(c, dot + 2.0 + pulse * 3.0, color.gamma_multiply(0.07 + 0.12 * (1.0 - pulse)));
                }
                d.p.circle_filled(c, dot, t.surface);
                d.p.circle_stroke(c, dot - 1.0, Stroke::new(2.0, color));
                d.p.circle_filled(c, dot * 0.36, color);
            }
            _ => {
                d.p.circle_filled(c, dot - 2.0, t.surface);
                d.p.circle_stroke(c, dot - 2.5, Stroke::new(1.5, t.ring));
            }
        }
    }
    let flag_c = Pos2::new(at(1.0) + 4.0, rail_y - 9.0);
    let all = live.all_done();
    icon(&d.p, flag_c, LucideIcon::Flag, if px > 2.5 { 17.0 } else { 14.0 }, if all { DONE } else { t.muted_fg });
    if all {
        let age = d.m.age("flag-sparkle");
        let a = (1.0 - (age - 1.2).max(0.0) / 2.0).clamp(0.35, 1.0) * ease_out_cubic(age / 0.4);
        icon(&d.p, flag_c + Vec2::new(-3.0, -14.0), LucideIcon::Sparkles, 11.0, PLAN.gamma_multiply(a));
    }

    // Pip, its hop, its bubble, and its sleep.
    let mut feet = Pos2::new(at(pos), rail_y - dot - 2.0);
    if let Some(cheer) = mood.cheer {
        if cheer < 0.9 {
            let k = (cheer / 0.45).min(2.0);
            feet.y -= (k * std::f32::consts::PI).sin().abs() * 10.0 * (1.0 - cheer / 0.9);
        }
    }
    if super::sprites::is_sprite(mood.mascot) {
        use super::sprites::{draw, Action};
        // Subagents: running ones follow behind, finished ones wait at the flag.
        let mpx = (px * 0.6).max(1.2);
        // Running subagents follow behind; on a narrow card they become a count.
        let running: Vec<_> = mood.agents.iter().filter(|a| a.2).collect();
        let room = rect.width() >= 500.0;
        let mut drawn = 0;
        for (i, (color, prop, _, _)) in running.iter().enumerate().take(if room { 6 } else { 0 }) {
            let x = feet.x - (5.0 * px + 6.0 * mpx) - i as f32 * 10.0 * mpx;
            if x - 6.0 * mpx > rect.left() {
                draw(&d.p, mood.mascot, Action::Walk, Pos2::new(x, rail_y - dot * 0.5), mpx, *color, *prop, d.m.now + i as f32 * 0.37, d.m.enabled && d.m.fx.mascot_walk);
                drawn += 1;
            }
        }
        if running.len() > drawn {
            let label = format!("+{}", running.len() - drawn);
            let left = if drawn == 0 { feet.x - 6.0 * px - 28.0 } else { feet.x - (5.0 * px + 6.0 * mpx) - drawn as f32 * 10.0 * mpx - 12.0 };
            if left > rect.left() {
                super::badge(&d.p, Pos2::new(left, rail_y - dot - 8.0), &label, t.fg, t.muted);
            }
        }
        draw(&d.p, mood.mascot, mood.action, feet, px, mood.color, super::sprites::Prop::None, d.m.now, d.m.enabled && d.m.fx.mascot_walk);
        return feet;
    }
    match mood.mascot {
        crate::config::Mascot::Comet => comet(d, feet, px, mood, pos),
        crate::config::Mascot::Dot => {
            let pulse = if mood.walking && d.m.fx.pulse { (d.m.now * 3.0).sin() * 0.5 + 0.5 } else { 0.0 };
            d.p.circle_filled(Pos2::new(feet.x, rail_y), dot + 2.0 + pulse * 3.0, mood.color.gamma_multiply(0.25));
            d.p.circle_filled(Pos2::new(feet.x, rail_y), dot - 1.0, mood.color);
            return feet;
        }
        _ => return feet,
    }
    let float = if d.m.enabled { (d.m.now * 3.0).sin() * 1.2 } else { 0.0 };
    let b = 8.0 * px;
    let side = if pos > 0.82 { -7.0 * px - b } else { 7.0 * px };
    let bubble = Rect::from_min_size(Pos2::new(feet.x + side, feet.y - 8.0 * px - b / 2.0 + float), Vec2::splat(b));
    d.p.rect_filled(bubble, CornerRadius::same((b * 0.3) as u8), mood.color.gamma_multiply(0.22));
    icon(&d.p, bubble.center(), mood.bubble, b * 0.66, mood.color);
    feet
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_is_exact() {
        use crate::data::model::Step;
        let mk = |st: &[&str], working: bool| Live { is_working: working, tools: 3, steps: st.iter().map(|s| Step { text: "x".into(), status: s.to_string() }).collect(), ..Live::default() };
        assert_eq!(fraction(&mk(&[], true)), 0.0);
        assert_eq!(fraction(&mk(&[], false)), 1.0, "a finished turn without a plan reaches the flag");
        assert_eq!(fraction(&mk(&["in_progress"], true)), 0.5);
        assert_eq!(fraction(&mk(&["completed", "in_progress"], true)), 0.75);
        assert_eq!(fraction(&mk(&["completed", "completed", "in_progress", "pending", "pending"], true)), 0.5);
        assert_eq!(fraction(&mk(&["completed"; 12], false)), 1.0);
        // While a step is in progress the marker stands exactly on its dot.
        for n in [1usize, 2, 5, 12] {
            for i in 0..n {
                let mut st = vec!["completed"; i];
                st.push("in_progress");
                st.extend(std::iter::repeat_n("pending", n - i - 1));
                assert!((fraction(&mk(&st, true)) - dot_x(i, n)).abs() < 1e-6, "n={n} i={i}");
            }
        }
    }
}
