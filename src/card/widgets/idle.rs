//! What the card shows when no session is running: today, history, habits.

use eframe::egui::{Align2, CornerRadius, Pos2, Rect, Vec2};
use lucide_icons::Icon as LucideIcon;

use super::{bar, icon, label, runs, text, Draw};
use crate::card::theme::{font, mix, PLAN, WARN};
use crate::data::model::{now_ms, span, tokens};
use crate::data::stats::{utc_offset_minutes, Day, Stats};
use crate::data::usage::Limit;

pub fn hours_minutes(ms: u64) -> String {
    let mins = ms / 60_000;
    if mins < 60 { format!("{mins}m") } else { format!("{}h {:02}m", mins / 60, mins % 60) }
}

fn money(v: f64) -> String {
    if v >= 100.0 { format!("${v:.0}") } else { format!("${v:.2}") }
}

fn not_ready(d: &Draw, rect: Rect, stats: &Stats) -> bool {
    if stats.ready {
        return false;
    }
    label(&d.p, rect.left(), rect.top() + 10.0, "Reading your history…", font(12.0, false), d.t.muted_fg, rect.width());
    true
}

/// A strip of big numbers for one day or week.
pub fn day_strip(d: &mut Draw, rect: Rect, day: &Day, key: &str) {
    let items: [(LucideIcon, String, &str); 6] = [
        (LucideIcon::MessageSquare, day.prompts.to_string(), "prompts"),
        (LucideIcon::Wrench, day.tools.to_string(), "tool calls"),
        (LucideIcon::Clock, hours_minutes(day.active_ms), "active"),
        (LucideIcon::Coins, tokens(day.tokens), "tokens out"),
        (LucideIcon::Plus, format!("+{}", day.added), "lines"),
        (LucideIcon::DollarSign, money(day.cost), "API value"),
    ];
    let n = if rect.width() > 560.0 { 6 } else if rect.width() > 380.0 { 4 } else { 3 };
    let w = rect.width() / n as f32;
    for (i, (glyph, value, what)) in items.iter().take(n).enumerate() {
        let x = rect.left() + i as f32 * w;
        let shown = d.m.spring(&format!("{key}-{i}"), 1.0, 120.0);
        let mut p = d.p.clone();
        p.multiply_opacity(shown);
        icon(&p, Pos2::new(x + 7.0, rect.top() + 12.0), *glyph, 13.0, d.t.muted_fg);
        text(&p, Pos2::new(x + 18.0, rect.top() + 12.0), Align2::LEFT_CENTER, value, font(17.0, true), d.t.fg);
        label(&p, x + 18.0, rect.top() + 32.0, what, font(10.5, false), d.t.muted_fg, w - 20.0);
    }
}

pub fn today(d: &mut Draw, rect: Rect, stats: &Stats) {
    if !not_ready(d, rect, stats) {
        day_strip(d, rect, &stats.today(), "today");
    }
}

pub fn week(d: &mut Draw, rect: Rect, stats: &Stats) {
    if !not_ready(d, rect, stats) {
        day_strip(d, rect, &stats.week(), "week");
    }
}

/// Prompts per day, oldest on the left, today highlighted.
pub fn day_bars(d: &mut Draw, rect: Rect, stats: &Stats) {
    if not_ready(d, rect, stats) {
        return;
    }
    let days = &stats.days;
    let n = days.len().max(1);
    let max = days.iter().map(|x| x.prompts).max().unwrap_or(0).max(1) as f32;
    let label_h = 14.0;
    let area = Rect::from_min_max(rect.min, Pos2::new(rect.right(), rect.bottom() - label_h));
    let gap = if area.width() / n as f32 > 8.0 { 2.0 } else { 1.0 };
    let w = (area.width() - gap * (n - 1) as f32) / n as f32;
    for (i, day) in days.iter().enumerate() {
        let target = day.prompts as f32 / max;
        let f = d.m.spring(&format!("daybar-{i}"), target, 50.0 + i as f32);
        let h = (area.height() * f).max(if day.prompts > 0 { 2.0 } else { 1.0 });
        let x = area.left() + i as f32 * (w + gap);
        let r = Rect::from_min_max(Pos2::new(x, area.bottom() - h), Pos2::new(x + w, area.bottom()));
        let today = i == n - 1;
        let color = if today { d.accent } else if day.prompts == 0 { d.t.muted } else { mix(d.t.muted, d.accent, 0.55) };
        d.p.rect_filled(r, CornerRadius::same((w / 2.0).min(3.0) as u8), color);
    }
    text(&d.p, Pos2::new(rect.left(), rect.bottom()), Align2::LEFT_BOTTOM, "30 days ago", font(10.0, false), d.t.muted_fg);
    let total: u32 = days.iter().map(|x| x.prompts).sum();
    text(&d.p, Pos2::new(rect.right(), rect.bottom()), Align2::RIGHT_BOTTOM, &format!("{total} prompts · today"), font(10.0, false), d.t.muted_fg);
}

/// Weekday × hour grid of prompt counts.
pub fn heatmap(d: &mut Draw, rect: Rect, stats: &Stats) {
    if not_ready(d, rect, stats) {
        return;
    }
    let names = ["M", "T", "W", "T", "F", "S", "S"];
    let left = 14.0;
    let bottom = 12.0;
    let cw = (rect.width() - left) / 24.0;
    let ch = ((rect.height() - bottom) / 7.0).min(cw * 1.4);
    let max = stats.hours.iter().flatten().copied().max().unwrap_or(0).max(1) as f32;
    for (row, line) in stats.hours.iter().enumerate() {
        let y = rect.top() + row as f32 * ch;
        text(&d.p, Pos2::new(rect.left(), y + ch / 2.0), Align2::LEFT_CENTER, names[row], font(9.5, false), d.t.muted_fg);
        for (h, v) in line.iter().enumerate() {
            let cell = Rect::from_min_size(Pos2::new(rect.left() + left + h as f32 * cw, y), Vec2::new(cw - 1.5, ch - 1.5));
            let k = *v as f32 / max;
            let color = if *v == 0 { d.t.muted } else { mix(d.t.muted, d.accent, 0.25 + 0.75 * k) };
            d.p.rect_filled(cell, CornerRadius::same(2), color);
        }
    }
    for h in [0usize, 6, 12, 18] {
        text(&d.p, Pos2::new(rect.left() + left + h as f32 * cw, rect.top() + 7.0 * ch + 1.0), Align2::LEFT_TOP, &format!("{h:02}"), font(9.0, false), d.t.muted_fg);
    }
}

pub fn recent(d: &mut Draw, rect: Rect, stats: &Stats) {
    if not_ready(d, rect, stats) {
        return;
    }
    let row = 22.0;
    let now = now_ms();
    for (i, r) in stats.recent.iter().enumerate() {
        let y = rect.top() + i as f32 * row;
        if y + row > rect.bottom() + 2.0 {
            break;
        }
        let mid = y + row / 2.0;
        let ago = format!("{} ago", span(std::time::Duration::from_millis(now.saturating_sub(r.last_ms))));
        let ago = if ago == "now ago" { "now".to_string() } else { ago };
        let right = text(&d.p, Pos2::new(rect.right(), mid), Align2::RIGHT_CENTER, &ago, font(10.5, false), d.t.muted_fg);
        icon(&d.p, Pos2::new(rect.left() + 6.0, mid), LucideIcon::MessageSquare, 11.0, d.t.muted_fg);
        let title = if r.title.is_empty() { "Untitled session" } else { r.title.as_str() };
        runs(&d.p, Pos2::new(rect.left() + 18.0, mid - 8.0), &[(title, font(12.0, true), d.t.fg), (&format!("  {}", r.project), font(11.0, false), d.t.muted_fg)], right.left() - rect.left() - 26.0);
    }
}

pub fn projects(d: &mut Draw, rect: Rect, stats: &Stats) {
    if not_ready(d, rect, stats) {
        return;
    }
    let row = 24.0;
    let max = stats.projects.iter().map(|p| p.1.active_ms).max().unwrap_or(1).max(1) as f32;
    for (i, (name, day)) in stats.projects.iter().enumerate() {
        let y = rect.top() + i as f32 * row;
        if y + row > rect.bottom() + 2.0 {
            break;
        }
        let value = text(&d.p, Pos2::new(rect.right(), y + 7.0), Align2::RIGHT_CENTER, &hours_minutes(day.active_ms), font(10.5, true), d.t.fg);
        label(&d.p, rect.left(), y + 7.0, name, font(11.5, false), d.t.fg, value.left() - rect.left() - 8.0);
        let f = d.m.spring(&format!("proj-{i}"), day.active_ms as f32 / max, 60.0);
        bar(&d.p, Rect::from_min_max(Pos2::new(rect.left(), y + 15.0), Pos2::new(rect.right(), y + 19.0)), f, d.t.chart[i % 5], d.t.well);
    }
}

pub fn models(d: &mut Draw, rect: Rect, stats: &Stats) {
    if not_ready(d, rect, stats) {
        return;
    }
    let total: u64 = stats.models.iter().map(|m| m.1).sum::<u64>().max(1);
    let row = 22.0;
    for (i, (name, n)) in stats.models.iter().enumerate() {
        let y = rect.top() + i as f32 * row;
        if y + row > rect.bottom() + 2.0 {
            break;
        }
        let share = *n as f32 / total as f32;
        let value = text(&d.p, Pos2::new(rect.right(), y + 7.0), Align2::RIGHT_CENTER, &format!("{:.0}%", share * 100.0), font(10.5, true), d.t.fg);
        let short = name.trim_start_matches("claude-");
        label(&d.p, rect.left(), y + 7.0, short, font(11.5, false), d.t.fg, value.left() - rect.left() - 8.0);
        let f = d.m.spring(&format!("model-{i}"), share, 60.0);
        bar(&d.p, Rect::from_min_max(Pos2::new(rect.left(), y + 14.0), Pos2::new(rect.right(), y + 18.0)), f, d.t.chart[(i + 1) % 5], d.t.well);
    }
}

pub fn streak(d: &mut Draw, rect: Rect, stats: &Stats) {
    let mid = rect.top() + (rect.height().min(48.0)) / 2.0;
    let color = if stats.streak > 0 { WARN } else { d.t.muted_fg };
    icon(&d.p, Pos2::new(rect.left() + 12.0, mid), LucideIcon::Flame, 22.0, color);
    let n = d.m.spring("streak", stats.streak as f32, 60.0).round() as u32;
    let big = text(&d.p, Pos2::new(rect.left() + 30.0, mid), Align2::LEFT_CENTER, &n.to_string(), font(24.0, true), d.t.fg);
    label(
        &d.p,
        big.right() + 8.0,
        mid,
        &format!("day{} in a row · {} sessions in all", if stats.streak == 1 { "" } else { "s" }, stats.sessions_total),
        font(11.5, false),
        d.t.muted_fg,
        rect.right() - big.right() - 10.0,
    );
}

pub fn next_reset(d: &mut Draw, rect: Rect, limits: &[Limit], note: &str) {
    let mid = rect.top() + rect.height().min(40.0) / 2.0;
    let next = limits.iter().filter_map(|l| l.resets_in.map(|r| (l, r))).min_by_key(|(_, r)| *r);
    icon(&d.p, Pos2::new(rect.left() + 10.0, mid), LucideIcon::Hourglass, 16.0, PLAN);
    match next {
        Some((l, r)) => {
            let big = text(&d.p, Pos2::new(rect.left() + 26.0, mid), Align2::LEFT_CENTER, &span(r), font(20.0, true), d.t.fg);
            label(&d.p, big.right() + 8.0, mid, &format!("until the {} limit resets ({:.0}% used)", l.label, l.percent), font(11.5, false), d.t.muted_fg, rect.right() - big.right() - 10.0);
        }
        None => {
            label(&d.p, rect.left() + 26.0, mid, if note.is_empty() { "No reset scheduled" } else { note }, font(12.0, false), d.t.muted_fg, rect.width() - 30.0);
        }
    }
}

/// Local time of day, large.
pub fn clock(d: &mut Draw, rect: Rect) {
    let local = now_ms() as i64 / 1000 + utc_offset_minutes() * 60;
    let (h, m) = ((local.rem_euclid(86_400)) / 3600, (local.rem_euclid(3600)) / 60);
    let size = (rect.height() * 0.75).clamp(18.0, 44.0);
    text(&d.p, Pos2::new(rect.left(), rect.top() + rect.height().min(56.0) / 2.0), Align2::LEFT_CENTER, &format!("{h:02}:{m:02}"), font(size, true), d.t.fg);
}

/// The quiet header: what's been happening when nothing is.
pub fn idle_title(stats: &Stats) -> (String, String) {
    let today = stats.today();
    if !stats.ready {
        return ("No Claude Code session running".into(), "Reading your history…".into());
    }
    let title = if today.prompts == 0 { "All quiet today".to_string() } else { format!("{} prompts today, {} active", today.prompts, hours_minutes(today.active_ms)) };
    let line = match stats.recent.first() {
        Some(r) => {
            let ago = span(std::time::Duration::from_millis(now_ms().saturating_sub(r.last_ms)));
            format!("Last: {} · {}{}", if r.title.is_empty() { &r.project } else { &r.title }, ago, if ago == "now" { "" } else { " ago" })
        }
        None => "Start Claude Code in a terminal or the desktop app".into(),
    };
    (title, line)
}
