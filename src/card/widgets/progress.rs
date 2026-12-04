//! The progress styles other than the track: segments, ring, chips, a thin
//! line and a percentage. All read the same [`fraction`], so every style puts
//! the same step at the same place.

use eframe::egui::{Align2, Color32, CornerRadius, Pos2, Rect, Stroke, Vec2};

use super::track::{dot_x, fraction};
use super::{arc, bar, check, hgrad, runs, text, Draw};
use crate::card::theme::{font, DONE};
use crate::data::model::Live;
use crate::layout::model::ProgressStyle;

/// Height a style's row takes at a given card scale.
pub fn height(style: ProgressStyle, track_h: f32) -> f32 {
    match style {
        ProgressStyle::Track => track_h,
        ProgressStyle::Segments => 12.0,
        ProgressStyle::Ring => (track_h * 1.4).max(46.0),
        ProgressStyle::Chips => 26.0,
        ProgressStyle::Line => 4.0,
        ProgressStyle::Percent => 30.0,
        ProgressStyle::None => 0.0,
    }
}

fn shimmer(d: &mut Draw, rect: Rect) {
    if !d.m.enabled || !d.m.fx.shimmer || rect.width() < 20.0 {
        return;
    }
    d.m.busy = true;
    let head = rect.left() + (d.m.now * 0.5).fract() * (rect.width() + 80.0) - 40.0;
    let glint = Rect::from_center_size(Pos2::new(head, rect.center().y), Vec2::new(60.0, rect.height())).intersect(rect);
    if glint.width() > 1.0 {
        hgrad(&d.p, glint, Color32::TRANSPARENT, Color32::from_rgba_unmultiplied(255, 240, 225, 110), Color32::TRANSPARENT);
    }
}

/// One segment per step; a plan-less turn is a single bar.
pub fn segments(d: &mut Draw, rect: Rect, live: &Live) {
    let n = live.steps.len();
    let h = rect.height().min(8.0);
    let row = Rect::from_center_size(rect.center(), Vec2::new(rect.width(), h));
    if n == 0 {
        let f = d.m.spring("seg-f", fraction(live), 30.0);
        bar(&d.p, row, f, d.accent, d.t.muted);
        if live.is_working {
            shimmer(d, row);
        }
        return;
    }
    let gap = 3.0;
    let w = (row.width() - gap * (n - 1) as f32) / n as f32;
    let r = CornerRadius::same((h / 2.0) as u8);
    for (i, step) in live.steps.iter().enumerate() {
        let seg = Rect::from_min_size(Pos2::new(row.left() + i as f32 * (w + gap), row.top()), Vec2::new(w, h));
        d.p.rect_filled(seg, r, d.t.muted);
        let target = match step.status.as_str() {
            "completed" => 1.0,
            "in_progress" => 0.5,
            _ => 0.0,
        };
        let f = d.m.spring(&format!("seg-{i}"), target, 40.0);
        if f > 0.01 {
            d.p.rect_filled(Rect::from_min_size(seg.min, Vec2::new((w * f).max(h), h)), r, d.accent);
        }
        if step.status == "in_progress" && live.is_working {
            shimmer(d, seg);
        }
    }
}

/// A thin line with a soft glow at its head.
pub fn line(d: &mut Draw, rect: Rect, live: &Live) {
    let f = d.m.spring("line-f", fraction(live), 30.0);
    let row = Rect::from_center_size(rect.center(), Vec2::new(rect.width(), rect.height().clamp(2.0, 4.0)));
    bar(&d.p, row, f, d.accent, d.t.muted);
    if live.is_working {
        let head = Pos2::new(row.left() + row.width() * f, row.center().y);
        let pulse = if d.m.fx.pulse { (d.m.now * 3.0).sin() * 0.5 + 0.5 } else { 0.5 };
        d.p.circle_filled(head, 3.0 + pulse * 2.0, d.accent.gamma_multiply(0.3));
        if f < 0.02 {
            shimmer(d, row);
        }
    }
}

fn step_label(live: &Live) -> String {
    let n = live.steps.len();
    if n == 0 {
        return if live.is_working { "Working".into() } else { "Done".into() };
    }
    if live.all_done() {
        return format!("All {n} steps done");
    }
    format!("Step {} of {n}", (live.current() + 1).min(n))
}

/// A ring with a tick per step and the percentage inside; the step to the right.
pub fn ring(d: &mut Draw, rect: Rect, live: &Live) {
    let r = (rect.height() / 2.0 - 3.0).max(8.0);
    let c = Pos2::new(rect.left() + r + 3.0, rect.center().y);
    let f = d.m.spring("ring-f", fraction(live), 30.0);
    let w = (r * 0.2).max(3.0);
    d.p.circle_stroke(c, r, Stroke::new(w, d.t.muted));
    let start = -std::f32::consts::FRAC_PI_2;
    // Done steps in full colour, the step in progress fainter, so the ring
    // agrees with the "2 of 5 done" beside it.
    let n_steps = live.steps.len().max(1) as f32;
    let done = if live.steps.is_empty() { f } else { live.done_count() as f32 / n_steps };
    if f > done + 0.002 {
        arc(&d.p, c, r, start, start + f * std::f32::consts::TAU, Stroke::new(w, d.accent.gamma_multiply(0.35)));
    }
    if done > 0.002 {
        arc(&d.p, c, r, start, start + done * std::f32::consts::TAU, Stroke::new(w, d.accent));
    }
    let n = live.steps.len();
    for i in 0..n {
        let a = start + (i as f32 + 1.0) / n as f32 * std::f32::consts::TAU;
        let dir = Vec2::new(a.cos(), a.sin());
        d.p.line_segment([c + dir * (r - w), c + dir * (r + w)], Stroke::new(1.5, d.t.surface));
    }
    let middle = if live.steps.is_empty() { format!("{:.0}%", f * 100.0) } else { format!("{}/{}", live.done_count(), live.steps.len()) };
    text(&d.p, c, Align2::CENTER_CENTER, &middle, font(r * 0.5, true), d.t.fg);
    // The hero already names the current step; this says what's done and what's next.
    let x = c.x + r + 12.0;
    let (done_line, next_line) = done_and_next(live);
    runs(&d.p, Pos2::new(x, rect.center().y - 17.0), &[(&done_line, font(12.0, true), d.accent)], rect.right() - x);
    runs(&d.p, Pos2::new(x, rect.center().y + 1.0), &[(&next_line, font(12.0, false), d.t.muted_fg)], rect.right() - x);
}

/// "2 of 5 done" and "Next: …", or what fits when there's no plan.
fn done_and_next(live: &Live) -> (String, String) {
    let n = live.steps.len();
    if n == 0 {
        return (if live.is_working { "No plan yet".into() } else { "Finished".into() }, format!("{} tool calls", live.tools));
    }
    let next = live.steps.iter().skip(live.current() + 1).find(|s| s.status != "completed").map(|s| s.text.clone());
    (format!("{} of {n} done", live.done_count()), next.map_or("Last step".to_string(), |t| format!("Next: {t}")))
}

/// Numbered chips joined by a line; done ones show a check.
pub fn chips(d: &mut Draw, rect: Rect, live: &Live) {
    let n = live.steps.len();
    if n == 0 {
        line(d, rect, live);
        return;
    }
    let r = (rect.height() / 2.0 - 2.0).min(11.0);
    let x0 = rect.left() + r;
    let x1 = rect.right() - r;
    let y = rect.center().y;
    let at = |i: usize| x0 + (x1 - x0) * if n == 1 { 0.5 } else { i as f32 / (n - 1) as f32 };
    d.p.line_segment([Pos2::new(x0, y), Pos2::new(x1, y)], Stroke::new(2.0, d.t.muted));
    let f = d.m.spring("chips-f", fraction(live), 30.0);
    // The joining line fills to where the marker would be on the track.
    let reach = if n == 1 { f } else { ((f * n as f32) - 0.5) / (n - 1) as f32 };
    if reach > 0.0 {
        d.p.line_segment([Pos2::new(x0, y), Pos2::new(x0 + (x1 - x0) * reach.clamp(0.0, 1.0), y)], Stroke::new(2.0, d.accent));
    }
    for (i, step) in live.steps.iter().enumerate() {
        let c = Pos2::new(at(i), y);
        match step.status.as_str() {
            "completed" => {
                d.p.circle_filled(c, r, d.accent);
                check(&d.p, c, r * 1.2, 1.0, Stroke::new(1.8, Color32::WHITE));
            }
            "in_progress" => {
                let pulse = if live.is_working && d.m.fx.pulse { (d.m.now * 2.4).sin() * 0.5 + 0.5 } else { 0.0 };
                d.p.circle_filled(c, r + 2.0 + pulse * 2.5, d.accent.gamma_multiply(0.18));
                d.p.circle_filled(c, r, d.t.surface);
                d.p.circle_stroke(c, r - 1.0, Stroke::new(2.0, d.accent));
                text(&d.p, c, Align2::CENTER_CENTER, &(i + 1).to_string(), font(r * 0.95, true), d.accent);
            }
            _ => {
                d.p.circle_filled(c, r, d.t.surface);
                d.p.circle_stroke(c, r - 1.0, Stroke::new(1.5, d.t.ring));
                text(&d.p, c, Align2::CENTER_CENTER, &(i + 1).to_string(), font(r * 0.9, false), d.t.muted_fg);
            }
        }
    }
    let _ = dot_x;
}

/// "60%" large, the step count and a bar.
pub fn percent(d: &mut Draw, rect: Rect, live: &Live) {
    let f = d.m.spring("pct-f", fraction(live), 30.0);
    let big = text(&d.p, Pos2::new(rect.left(), rect.center().y), Align2::LEFT_CENTER, &format!("{:.0}%", f * 100.0), font(rect.height() * 0.8, true), if live.all_done() { DONE } else { d.t.fg });
    let x = big.right() + 12.0;
    let (done_line, next_line) = done_and_next(live);
    runs(&d.p, Pos2::new(x, rect.top() - 2.0), &[(&done_line, font(11.5, true), d.accent), ("  ", font(11.5, false), d.t.fg), (&next_line, font(11.5, false), d.t.muted_fg)], rect.right() - x);
    bar(&d.p, Rect::from_min_max(Pos2::new(x, rect.bottom() - 9.0), Pos2::new(rect.right(), rect.bottom() - 4.0)), f, d.accent, d.t.muted);
}
