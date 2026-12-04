//! The progress rail with its step dots, the finish flag, and Pip, the pixel
//! robot that walks from step to step.

use eframe::egui::{Align2, Color32, CornerRadius, Pos2, Rect, Stroke, Vec2};
use lucide_icons::Icon as LucideIcon;

use super::{check, hgrad, icon, text, Draw};
use crate::card::anim::{ease_out_back, ease_out_cubic};
use crate::data::model::Live;
use crate::card::theme::{font, hex, kind, shade, DONE, PLAN};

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
    pub asleep: bool,
    /// Seconds since the plan was finished, for the victory hop.
    pub cheer: Option<f32>,
}

const PIP: [&str; 9] = [
    ".....aa.....",
    "......o.....",
    "..oooooooo..",
    ".obbbbbbbbo.",
    ".obwwbbwwbo.",
    ".obwkbbwkbo.",
    ".obbbbbbbbo.",
    ".obbbmmbbbo.",
    "..oooooooo..",
];
const LEGS_A: [&str; 2] = ["...oo..oo...", "...oo..oo..."];
const LEGS_B: [&str; 2] = ["..oo....oo..", ".oo......oo."];

/// Pip with its feet centred on `feet`.
fn pip(d: &Draw, feet: Pos2, px: f32, mood: &Mood, now: f32) {
    let color = mood.color;
    let pal = |ch: char| match ch {
        'o' => Some(shade(color, -0.55)),
        'b' => Some(color),
        'w' => Some(Color32::WHITE),
        'k' => Some(hex(0x1A1A1A)),
        'm' => Some(shade(color, -0.65)),
        'a' => Some(shade(color, 0.55)),
        _ => None,
    };
    let phase = (now / 0.2) as u32 % 2 == 1 && d.m.fx.mascot_walk;
    let breathe = if mood.asleep { ((now * 1.3).sin() * 0.5 + 0.5) * px * 0.5 } else { 0.0 };
    let bob = if mood.walking && phase { -px * 0.5 } else { 0.0 } + breathe;
    let origin = Pos2::new(feet.x - 6.0 * px, feet.y - 11.0 * px);
    let put = |rows: &[&str], y0: usize, dy: f32| {
        for (y, row) in rows.iter().enumerate() {
            for (x, ch) in row.chars().enumerate() {
                if let Some(c) = pal(ch) {
                    let min = origin + Vec2::new(x as f32 * px, (y0 + y) as f32 * px + dy);
                    d.p.rect_filled(Rect::from_min_size(min, Vec2::splat(px)), 0, c);
                }
            }
        }
    };
    // Antenna light blinks while working.
    put(&PIP, 0, bob);
    if mood.walking && (now * 2.0).fract() < 0.5 {
        let min = origin + Vec2::new(5.0 * px, bob);
        d.p.rect_filled(Rect::from_min_size(min, Vec2::new(2.0 * px, px)), 0, Color32::WHITE.gamma_multiply(0.8));
    }
    put(if mood.walking && phase { &LEGS_B } else { &LEGS_A }, 9, 0.0);
    let lids = mood.asleep || now % 3.4 > 3.18;
    if lids {
        let min = origin + Vec2::new(2.0 * px, 4.0 * px + bob);
        d.p.rect_filled(Rect::from_min_size(min, Vec2::new(8.0 * px, 2.0 * px)), 0, color);
        if mood.asleep {
            for eye in [2.0, 6.0] {
                let min = origin + Vec2::new((eye + 0.0) * px, 5.0 * px + bob);
                d.p.rect_filled(Rect::from_min_size(min, Vec2::new(2.0 * px, px * 0.6)), 0, shade(color, -0.6));
            }
        }
    }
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
    match mood.mascot {
        crate::config::Mascot::Robot => pip(d, feet, px, mood, d.m.now),
        crate::config::Mascot::Comet => comet(d, feet, px, mood, pos),
        crate::config::Mascot::Dot => {
            let pulse = if mood.walking && d.m.fx.pulse { (d.m.now * 3.0).sin() * 0.5 + 0.5 } else { 0.0 };
            d.p.circle_filled(Pos2::new(feet.x, rail_y), dot + 2.0 + pulse * 3.0, mood.color.gamma_multiply(0.25));
            d.p.circle_filled(Pos2::new(feet.x, rail_y), dot - 1.0, mood.color);
            return feet;
        }
        crate::config::Mascot::None => return feet,
    }
    let float = if d.m.enabled { (d.m.now * 3.0).sin() * 1.2 } else { 0.0 };
    let b = 8.0 * px;
    // Near the flag the bubble flips to the left so it stays on the card.
    let side = if pos > 0.82 { -7.0 * px - b } else { 7.0 * px };
    let bubble = Rect::from_min_size(Pos2::new(feet.x + side, feet.y - 8.0 * px - b / 2.0 + float), Vec2::splat(b));
    if mood.asleep {
        for k in 0..3 {
            let phase = ((d.m.now * 0.5) + k as f32 / 3.0).fract();
            let p = Pos2::new(feet.x + side.signum() * (7.0 * px + phase * 10.0), feet.y - 8.0 * px - phase * 14.0);
            text(&d.p, p, Align2::CENTER_CENTER, "z", font(8.0 + phase * 5.0, true), t.muted_fg.gamma_multiply(1.0 - phase));
        }
    } else {
        d.p.rect_filled(bubble, CornerRadius::same((b * 0.3) as u8), mood.color.gamma_multiply(0.22));
        icon(&d.p, bubble.center(), mood.bubble, b * 0.66, mood.color);
    }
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
