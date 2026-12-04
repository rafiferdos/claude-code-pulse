//! Smaller components: the one-line Now, a timeline, errors, forecasts, the
//! branch, who's waiting, and time spent today.

use std::time::Duration;

use eframe::egui::{Align2, CornerRadius, Pos2, Rect, Vec2};
use lucide_icons::Icon as LucideIcon;

use super::{icon, label, runs, text, Draw};
use crate::card::theme::{font, kind, mix, WARN};
use crate::data::model::{duration, now_ms, span, Live, Session};
use crate::data::stats::Stats;
use crate::data::usage::Limit;

/// Local time of day `secs_from_now` ahead, as `HH:MM`.
fn at_time(ahead: Duration) -> String {
    let local = now_ms() as i64 / 1000 + ahead.as_secs() as i64 + crate::data::stats::utc_offset_minutes() * 60;
    format!("{:02}:{:02}", local.rem_euclid(86_400) / 3600, local.rem_euclid(3600) / 60)
}

/// What Claude is doing this second, then the last two calls, fading.
pub fn now(d: &mut Draw, r: Rect, live: &Live) {
    let y = r.top() + r.height().min(22.0) / 2.0;
    let mut x = r.left();
    let mut shown = 0;
    for (i, a) in live.log.iter().rev().enumerate().take(3) {
        if x > r.right() - 40.0 {
            break;
        }
        let (color, glyph, _) = kind(&a.cat);
        let fade = [1.0, 0.55, 0.32][i];
        let mut p = d.p.clone();
        p.multiply_opacity(fade);
        let took = if a.is_live { duration(now_ms().saturating_sub(a.at)) } else { duration(a.ms) };
        let parts = [(a.verb.as_str(), font(12.5, true), if i == 0 { color } else { d.t.fg }), (" ", font(12.5, false), d.t.fg), (a.target.as_str(), font(12.5, false), d.t.fg), ("  ", font(12.0, false), d.t.fg), (took.as_str(), font(11.5, false), d.t.muted_fg)];
        let room = if i == 0 { (r.right() - x - 20.0).min(r.width() * 0.6) } else { r.right() - x - 20.0 };
        // Older calls show whole or not at all.
        let need: f32 = parts.iter().map(|(t, f, _)| super::text_width(&d.p, t, f.clone())).sum();
        if i > 0 && need > room {
            break;
        }
        icon(&p, Pos2::new(x + 7.0, y), glyph, 13.0, color);
        let rect = runs(&p, Pos2::new(x + 18.0, y - 8.0), &parts, room);
        x = rect.right() + 16.0;
        shown += 1;
    }
    if shown == 0 {
        label(&d.p, r.left(), y, "Waiting for the first tool call", font(12.0, false), d.t.muted_fg, r.width());
    }
}

/// One line: the file Claude works on now, and how much it changed.
pub fn file(d: &mut Draw, r: Rect, live: &Live) {
    let y = r.top() + r.height().min(20.0) / 2.0;
    let Some((name, verb, edits, running)) = live.focus_file() else {
        icon(&d.p, Pos2::new(r.left() + 7.0, y), LucideIcon::FileCode, 13.0, d.t.muted_fg);
        label(&d.p, r.left() + 20.0, y, "No files touched yet", font(12.0, false), d.t.muted_fg, r.width() - 20.0);
        return;
    };
    let edited = edits > 0;
    let (color, _, _) = kind(if edited { "edit" } else { "read" });
    let state = match (running, edited) {
        (true, _) => format!("  {}", verb.to_lowercase()),
        (false, true) => format!("  {edits} edit{}", if edits == 1 { "" } else { "s" }),
        (false, false) => "  read".to_string(),
    };
    let others = live.changed().iter().filter(|(f, _)| f != name).count();
    let more = if others > 0 { format!("  +{others} more") } else { String::new() };
    icon(&d.p, Pos2::new(r.left() + 7.0, y), if edited { LucideIcon::FilePen } else { LucideIcon::FileCode }, 13.0, color);
    runs(&d.p, Pos2::new(r.left() + 20.0, y - 8.0), &[(name, font(12.5, true), d.t.fg), (&state, font(12.0, false), if running { color } else { d.t.muted_fg }), (&more, font(11.5, false), d.t.muted_fg)], r.width() - 20.0);
}

/// Tool calls over the last ten minutes: one lane per kind, a bar per call.
pub fn timeline(d: &mut Draw, r: Rect, live: &Live) {
    let now = now_ms();
    let span_ms = 10 * 60 * 1000;
    let from = now.saturating_sub(span_ms);
    let lanes = ["read", "edit", "shell", "search", "web", "agent"];
    let lane_h = ((r.height() - 14.0) / lanes.len() as f32).clamp(3.0, 10.0);
    let x_of = |t: u64| r.left() + (t.saturating_sub(from) as f32 / span_ms as f32) * r.width();
    for (li, lane) in lanes.iter().enumerate() {
        let y = r.top() + li as f32 * lane_h;
        d.p.rect_filled(Rect::from_min_size(Pos2::new(r.left(), y + lane_h * 0.5 - 0.5), Vec2::new(r.width(), 1.0)), 0, d.t.muted.gamma_multiply(0.6));
        for a in live.log.iter().filter(|a| a.cat == *lane || (*lane == "search" && a.cat == "mcp")) {
            if a.at + a.ms < from {
                continue;
            }
            let end = if a.is_live { now } else { a.at + a.ms.max(800) };
            let bar = Rect::from_min_max(Pos2::new(x_of(a.at.max(from)), y + 1.0), Pos2::new(x_of(end).max(x_of(a.at.max(from)) + 2.0), y + lane_h - 1.0));
            let c = if a.is_error { d.t.destructive } else { kind(&a.cat).0 };
            d.p.rect_filled(bar, CornerRadius::same(2), c);
        }
    }
    let base = r.top() + lanes.len() as f32 * lane_h + 9.0;
    text(&d.p, Pos2::new(r.left(), base), Align2::LEFT_CENTER, "10 min ago", font(10.5, false), d.t.muted_fg);
    text(&d.p, Pos2::new(r.right(), base), Align2::RIGHT_CENTER, "now", font(10.5, false), d.t.muted_fg);
}

pub fn errors(d: &mut Draw, r: Rect, live: &Live) {
    let failed: Vec<_> = live.log.iter().rev().filter(|a| a.is_error).take(4).collect();
    if failed.is_empty() {
        icon(&d.p, Pos2::new(r.left() + 7.0, r.top() + 10.0), LucideIcon::CircleCheck, 13.0, crate::card::theme::DONE);
        label(&d.p, r.left() + 20.0, r.top() + 10.0, "No failed calls this turn", font(12.0, false), d.t.muted_fg, r.width() - 20.0);
        return;
    }
    for (i, a) in failed.iter().enumerate() {
        let y = r.top() + 10.0 + i as f32 * 20.0;
        if y > r.bottom() - 6.0 {
            break;
        }
        icon(&d.p, Pos2::new(r.left() + 7.0, y), LucideIcon::CircleX, 12.0, d.t.destructive);
        let ago = span(Duration::from_millis(now_ms().saturating_sub(a.at)));
        runs(&d.p, Pos2::new(r.left() + 20.0, y - 8.0), &[(&a.verb, font(12.0, true), d.t.fg), (" ", font(12.0, false), d.t.fg), (&a.target, font(12.0, false), d.t.fg), (&format!("  {ago}"), font(11.0, false), d.t.muted_fg)], r.width() - 20.0);
    }
}

/// When a limit runs out at the pace used so far in its window, if that's
/// before it resets.
pub fn forecast(percent: f32, resets_in: Duration, window: Duration) -> Option<Duration> {
    let elapsed = window.saturating_sub(resets_in).as_secs_f32();
    if percent <= 1.0 || elapsed < 300.0 {
        return None;
    }
    let left = (100.0 - percent).max(0.0) / (percent / elapsed);
    (left < resets_in.as_secs_f32()).then(|| Duration::from_secs_f32(left))
}

/// The share used by the time a limit resets, at the pace so far.
pub fn projected(percent: f32, resets_in: Duration, window: Duration) -> f32 {
    let elapsed = window.saturating_sub(resets_in).as_secs_f32().max(60.0);
    percent + percent / elapsed * resets_in.as_secs_f32()
}

fn window(l: &Limit) -> Duration {
    if l.label.contains('h') { Duration::from_secs(5 * 3600) } else { Duration::from_secs(7 * 86_400) }
}

pub fn limit_forecast(d: &mut Draw, r: Rect, limits: &[Limit]) {
    let mut y = r.top() + 10.0;
    if limits.is_empty() {
        label(&d.p, r.left(), y, "Plan usage isn't available", font(12.0, false), d.t.muted_fg, r.width());
        return;
    }
    for l in limits.iter().take(2) {
        if y > r.bottom() - 4.0 {
            break;
        }
        let Some(reset) = l.resets_in else { continue };
        let name = if l.label.contains('h') { "5-hour limit" } else { "Weekly limit" };
        let (glyph, color, line) = match forecast(l.percent, reset, window(l)) {
            Some(out) => (LucideIcon::TriangleAlert, if out < Duration::from_secs(3600) { d.t.destructive } else { WARN }, format!("{name} runs out at {} (in {})", at_time(out), span(out).trim_end_matches(" ago"))),
            None => (LucideIcon::TrendingUp, d.t.muted_fg, format!("{name}: about {:.0}% by the reset at {}", projected(l.percent, reset, window(l)).min(100.0), at_time(reset))),
        };
        icon(&d.p, Pos2::new(r.left() + 7.0, y), glyph, 12.0, color);
        label(&d.p, r.left() + 20.0, y, &line, font(12.0, color != d.t.muted_fg), if color == d.t.muted_fg { d.t.fg } else { color }, r.width() - 20.0);
        y += 20.0;
    }
}

/// About how many more tool calls fit before Claude compacts the context.
pub fn calls_left(live: &Live) -> Option<u32> {
    let ctx = &live.ctx;
    if ctx.window == 0 || live.tools < 3 || ctx.tokens == 0 {
        return None;
    }
    let per_call = ctx.tokens as f32 / live.tools as f32;
    let room = ctx.window as f32 * 0.92 - ctx.tokens as f32;
    Some((room / per_call).max(0.0) as u32)
}

pub fn context_forecast(d: &mut Draw, r: Rect, live: &Live) {
    let y = r.top() + 10.0;
    let pct = live.ctx.percent;
    let color = if pct > 85.0 { d.t.destructive } else if pct > 65.0 { WARN } else { d.t.muted_fg };
    icon(&d.p, Pos2::new(r.left() + 7.0, y), LucideIcon::Layers, 12.0, color);
    let line = match calls_left(live) {
        Some(0) => "Auto-compact is due any moment".to_string(),
        Some(n) => format!("About {n} more tool calls before auto-compact"),
        None => "Not enough calls yet to tell".to_string(),
    };
    label(&d.p, r.left() + 20.0, y, &line, font(12.0, false), d.t.fg, r.width() - 20.0);
    if r.height() > 30.0 {
        let bar = Rect::from_min_size(Pos2::new(r.left() + 20.0, y + 14.0), Vec2::new(r.width() - 20.0, 4.0));
        let fill = if color == d.t.muted_fg { d.accent } else { color };
        super::bar(&d.p, bar, (pct / 100.0).clamp(0.0, 1.0), fill, d.t.well);
    }
}

pub fn git(d: &mut Draw, r: Rect, session: Option<&Session>) {
    let y = r.top() + r.height().min(22.0) / 2.0;
    let branch = session.map_or("", |s| s.branch.as_str());
    icon(&d.p, Pos2::new(r.left() + 7.0, y), LucideIcon::GitBranch, 13.0, d.t.muted_fg);
    let what = if branch.is_empty() { "Not a git repository" } else { branch };
    label(&d.p, r.left() + 20.0, y, what, font(12.5, !branch.is_empty()), if branch.is_empty() { d.t.muted_fg } else { d.t.fg }, r.width() - 20.0);
}

pub fn waiting(d: &mut Draw, r: Rect, sessions: &[Session]) {
    let list: Vec<_> = sessions.iter().filter(|s| s.needs_you()).collect();
    if list.is_empty() {
        icon(&d.p, Pos2::new(r.left() + 7.0, r.top() + 10.0), LucideIcon::CircleCheck, 13.0, crate::card::theme::DONE);
        label(&d.p, r.left() + 20.0, r.top() + 10.0, "Nothing is waiting on you", font(12.0, false), d.t.muted_fg, r.width() - 20.0);
        return;
    }
    for (i, s) in list.iter().enumerate() {
        let y = r.top() + 10.0 + i as f32 * 20.0;
        if y > r.bottom() - 6.0 {
            break;
        }
        let waited = if s.waiting_since > 0 { crate::data::model::clock(now_ms().saturating_sub(s.waiting_since) / 1000) } else { String::new() };
        let what = s.ask.as_ref().map_or(s.status.label().to_string(), |a| a.headline.clone());
        let c = if s.status == crate::data::model::Status::Permission { d.t.destructive } else { WARN };
        d.p.circle_filled(Pos2::new(r.left() + 5.0, y), 3.5, c);
        let rt = text(&d.p, Pos2::new(r.right(), y), Align2::RIGHT_CENTER, &waited, font(11.5, true), d.t.muted_fg);
        runs(&d.p, Pos2::new(r.left() + 16.0, y - 8.0), &[(&s.project, font(12.0, true), d.t.fg), ("  ", font(12.0, false), d.t.fg), (&what, font(12.0, false), d.t.muted_fg)], rt.left() - r.left() - 24.0);
    }
}

pub fn focus_time(d: &mut Draw, r: Rect, stats: &Stats) {
    let today = stats.today();
    let mins = today.active_ms / 60_000;
    let y = r.top() + 10.0;
    let (h, m) = (mins / 60, mins % 60);
    let spent = if h > 0 { format!("{h}h {m:02}m") } else { format!("{m}m") };
    let rested = mins >= 120;
    icon(&d.p, Pos2::new(r.left() + 7.0, y), LucideIcon::Coffee, 13.0, if rested { WARN } else { d.t.muted_fg });
    runs(&d.p, Pos2::new(r.left() + 20.0, y - 9.0), &[(&spent, font(13.0, true), d.t.fg), (" with Claude today", font(12.0, false), d.t.muted_fg)], r.width() - 20.0);
    if r.height() > 30.0 {
        let note = if rested { "A short break helps: stretch, water, look away" } else { "In the flow" };
        label(&d.p, r.left() + 20.0, y + 18.0, note, font(11.5, false), if rested { mix(WARN, d.t.fg, 0.3) } else { d.t.muted_fg }, r.width() - 20.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forecasts_the_limit() {
        let h5 = Duration::from_secs(5 * 3600);
        // 50% used in the first hour: runs out in another hour, well before the reset.
        let out = forecast(50.0, Duration::from_secs(4 * 3600), h5).unwrap();
        assert!((out.as_secs_f32() - 3600.0).abs() < 2.0);
        // 10% in four hours: fine until the reset.
        assert!(forecast(10.0, Duration::from_secs(3600), h5).is_none());
        assert!((projected(10.0, Duration::from_secs(3600), h5) - 12.5).abs() < 0.01);
        assert!(forecast(0.5, Duration::from_secs(3600), h5).is_none(), "too little to tell");
    }

    #[test]
    fn counts_calls_left_before_compact() {
        let live = Live { tools: 10, ctx: crate::data::model::Ctx { percent: 50.0, tokens: 100_000, window: 200_000 }, ..Live::default() };
        assert_eq!(calls_left(&live), Some(8));
        assert_eq!(calls_left(&Live::default()), None);
    }
}
