//! The page a session gets while it waits for the person: what Claude asks
//! for, set large, with a way to answer it where it runs.

use eframe::egui::text::{LayoutJob, TextFormat, TextWrapping};
use eframe::egui::{Align2, Color32, CornerRadius, CursorIcon, FontId, Pos2, Rect, Sense, Stroke, Vec2};
use lucide_icons::Icon as LucideIcon;

use super::{icon, label, text, text_width, Draw};
use crate::card::theme::{font, mix, R_MD, R_SM, WARN};
use crate::data::model::{clock, now_ms, Session, Source, Status};

/// What the person did on the page.
pub enum Act {
    Open,
    Snooze,
    Expand,
}

pub fn source_name(source: Source) -> &'static str {
    match source {
        Source::Terminal => "Terminal",
        Source::Desktop => "Claude app",
        Source::Ide => "Editor",
    }
}

fn source_icon(source: Source) -> LucideIcon {
    match source {
        Source::Terminal => LucideIcon::SquareTerminal,
        Source::Desktop => LucideIcon::AppWindow,
        Source::Ide => LucideIcon::Code,
    }
}

/// Text wrapped to `width`, at most `rows` lines. Returns its rect.
fn para(d: &Draw, pos: Pos2, s: &str, f: FontId, color: Color32, width: f32, rows: usize) -> Rect {
    let mut job = LayoutJob::single_section(s.to_string(), TextFormat::simple(f, color));
    job.wrap = TextWrapping { max_width: width.max(20.0), max_rows: rows, break_anywhere: false, overflow_character: Some('…') };
    let galley = d.p.layout_job(job);
    let rect = Rect::from_min_size(pos, galley.size());
    d.p.galley(pos, galley, Color32::WHITE);
    rect
}

/// A button; `fill` makes it the primary one. Returns its rect and whether it was clicked.
fn button(d: &mut Draw, left: Pos2, h: f32, key: &str, glyph: LucideIcon, label_text: &str, fill: Option<Color32>) -> (Rect, bool) {
    let f = font(12.5, true);
    let w = text_width(&d.p, label_text, f.clone()) + 40.0;
    let rect = Rect::from_min_size(Pos2::new(left.x, left.y - h / 2.0), Vec2::new(w, h));
    let response = d.ui.interact(rect, d.id(key), Sense::click());
    crate::card::hit::hot(rect);
    let hover = d.m.spring(&format!("btn-{key}"), if response.hovered() { 1.0 } else { 0.0 }, 400.0);
    let fg = match fill {
        Some(c) => {
            let lift = if d.t.dark { Color32::BLACK } else { Color32::WHITE };
            d.p.rect_filled(rect, CornerRadius::same(R_MD), mix(c, lift, 0.12 * hover));
            d.t.surface
        }
        None => {
            if !crate::card::glass::surface(&d.p, rect, R_MD as f32, d.t.muted, crate::card::glass::Kind::Chip) {
                d.p.rect_filled(rect, CornerRadius::same(R_MD), d.t.muted.gamma_multiply(0.6 + 0.4 * hover));
            }
            d.p.rect_stroke(rect, CornerRadius::same(R_MD), Stroke::new(1.0, d.t.ring.gamma_multiply(0.35)), eframe::egui::StrokeKind::Inside);
            d.t.fg
        }
    };
    icon(&d.p, Pos2::new(rect.left() + 16.0, rect.center().y), glyph, 13.0, fg);
    text(&d.p, Pos2::new(rect.left() + 28.0, rect.center().y), Align2::LEFT_CENTER, label_text, f, fg);
    if response.hovered() {
        d.ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    (rect, response.clicked() && !d.preview)
}

/// Paints the attention page into `area` (already padded).
pub fn page(d: &mut Draw, area: Rect, s: &Session, title_size: f32, compact: bool, expanded: bool, details: bool) -> Option<Act> {
    let perm = s.status == Status::Permission;
    let ask = s.ask.as_ref();
    let tool = ask.map_or("", |a| a.tool.as_str());
    let question = tool == "AskUserQuestion";
    let color = if perm {
        d.t.destructive
    } else if d.t.dark {
        WARN
    } else {
        crate::card::theme::hex(0xB45309)
    };
    let (kicker, glyph) = if question {
        ("CLAUDE HAS A QUESTION", LucideIcon::MessageCircleQuestion)
    } else if tool == "ExitPlanMode" {
        ("PLAN READY FOR REVIEW", LucideIcon::ClipboardCheck)
    } else if perm {
        ("NEEDS YOUR PERMISSION", LucideIcon::ShieldAlert)
    } else {
        ("WAITING FOR YOU", LucideIcon::Hand)
    };
    // The headline is the ask itself; the description, if any, goes under it.
    let (headline, sub) = match ask {
        Some(a) if question => (a.headline.clone(), String::new()),
        Some(a) if !details => (format!("Allow {}?", a.tool), String::new()),
        Some(a) if a.tool == "Bash" || a.tool == "PowerShell" => {
            let first = a.lines.first().map(String::as_str).unwrap_or("");
            let head: Vec<&str> = first.split_whitespace().filter(|w| !w.starts_with('-') && *w != "\\").take(2).collect();
            if head.is_empty() { (format!("{}?", a.headline), String::new()) } else { (format!("Run {}?", head.join(" ")), if a.headline == "Run a command" { String::new() } else { a.headline.clone() }) }
        }
        Some(a) if a.tool == "ExitPlanMode" => (a.headline.clone(), String::new()),
        Some(a) => (format!("{}?", a.headline.trim_end_matches('?')), String::new()),
        None if !s.detail.is_empty() => (s.detail.clone(), String::new()),
        None => (s.status.label().to_string(), String::new()),
    };
    let lines: Vec<String> = if details { ask.map(|a| a.lines.clone()).unwrap_or_default() } else { Vec::new() };
    let options: Vec<String> = if details { ask.map(|a| a.options.clone()).unwrap_or_default() } else { Vec::new() };

    // Kicker: a pulsing dot, the ask, and how long it has waited.
    let pulse = if d.m.enabled { (d.m.now * 2.4).sin() * 0.5 + 0.5 } else { 0.6 };
    let y = area.top() + 9.0;
    d.p.circle_filled(Pos2::new(area.left() + 5.0, y), 4.0 + 3.0 * pulse, color.gamma_multiply(0.25 * (1.0 - pulse)));
    d.p.circle_filled(Pos2::new(area.left() + 5.0, y), 4.0, color);
    icon(&d.p, Pos2::new(area.left() + 22.0, y), glyph, 13.0, color);
    label(&d.p, area.left() + 34.0, y, kicker, font(11.5, true), color, area.width() - 110.0);
    let waited = if s.waiting_since > 0 { now_ms().saturating_sub(s.waiting_since) / 1000 } else { 0 };
    if waited > 0 {
        let r = text(&d.p, Pos2::new(area.right(), y), Align2::RIGHT_CENTER, &clock(waited), font(12.0, true), d.t.muted_fg);
        icon(&d.p, Pos2::new(r.left() - 9.0, y), LucideIcon::Timer, 12.0, d.t.muted_fg);
    }

    let mut top = area.top() + 24.0;
    let actions_h = if compact { 28.0 } else { 36.0 };
    let bottom = area.bottom() - actions_h - 6.0;

    // With room to spare, the character stands at the side, waving for you.
    let stage = !compact && area.width() > 520.0 && area.height() > 220.0;
    let cpx = ((area.height() - 80.0) / 24.0).clamp(3.0, 7.0).floor();
    let area_full = area;
    let area = if stage { Rect::from_min_max(area.min, Pos2::new(area.right() - 14.0 * cpx - 24.0, area.bottom())) } else { area };
    if stage {
        let feet = Pos2::new(area_full.right() - 8.0 * cpx, (area_full.center().y + 6.0 * cpx).min(bottom - 8.0));
        d.p.rect_filled(Rect::from_center_size(Pos2::new(feet.x, feet.y + 1.0), Vec2::new(11.0 * cpx, 2.0)), CornerRadius::same(1), d.t.muted);
        let moving = d.m.enabled && d.m.fx.mascot_walk;
        super::sprites::draw(&d.p, d.mascot_or_robot(), super::sprites::Action::Alert, feet, cpx, color, super::sprites::Prop::None, d.m.now, moving);
    }

    // The headline: the question itself, or what Claude wants to do.
    let size = if compact { title_size } else { title_size * 1.08 };
    let rows = if compact {
        if area.height() >= 100.0 { 2 } else { 1 }
    } else if expanded && !question {
        1
    } else {
        2
    };
    let r = para(d, Pos2::new(area.left(), top), &headline, font(size, true), d.t.fg, area.width(), rows);
    top = r.bottom() + 4.0;
    if !sub.is_empty() && !compact {
        let r = para(d, Pos2::new(area.left(), top), &sub, font(13.5, false), d.t.fg.gamma_multiply(0.8), area.width(), 1);
        top = r.bottom() + 4.0;
    }
    top += 2.0;

    // Where it runs.
    if !compact && !expanded {
        let meta = [s.project.as_str(), s.title.as_str()].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join("  ·  ");
        icon(&d.p, Pos2::new(area.left() + 7.0, top + 8.0), source_icon(s.source), 13.0, d.t.muted_fg);
        let mut x = area.left() + 18.0;
        if !tool.is_empty() && !question && tool != "ExitPlanMode" {
            let chip = super::badge(&d.p, Pos2::new(x, top + 8.0), tool, d.t.fg, d.t.muted);
            x = chip.right() + 8.0;
        }
        label(&d.p, x, top + 8.0, &meta, font(12.0, false), d.t.muted_fg, area.right() - x);
        top += 24.0;
    }

    // The request itself: every question with its choices, or the command in a well.
    let mut clipped = false;
    let all_questions = ask.filter(|a| details && !a.questions.is_empty());
    if let (false, Some(a)) = (compact, all_questions) {
        if bottom - top > 26.0 {
            let r = Rect::from_min_max(Pos2::new(area.left(), top), Pos2::new(area.right(), bottom));
            let (used, cut) = questions(d, r, a, color);
            top = used + 12.0;
            clipped = cut;
        } else {
            clipped = true;
        }
    } else if !compact && (!lines.is_empty() || !options.is_empty()) && bottom - top > 26.0 {
        let well = Rect::from_min_max(Pos2::new(area.left(), top), Pos2::new(area.right(), bottom));
        let mono = FontId::monospace(12.5);
        let line_h = 18.0;
        let mut inner_h = 16.0 + lines.len() as f32 * line_h;
        if !options.is_empty() {
            inner_h += 30.0;
        }
        let well = Rect::from_min_size(well.min, Vec2::new(well.width(), inner_h.min(well.height())));
        top = well.bottom() + 12.0;
        d.p.rect_filled(well, CornerRadius::same(R_MD), d.t.well);
        d.p.rect_filled(Rect::from_min_size(well.min, Vec2::new(3.0, well.height())), CornerRadius { nw: R_SM, sw: R_SM, ne: 0, se: 0 }, color.gamma_multiply(0.8));
        let mut ly = well.top() + 8.0;
        for line in &lines {
            if ly + line_h > well.bottom() - 4.0 {
                clipped = true;
                break;
            }
            let is_more = line.starts_with('…');
            let (prompt, c) = if is_more { ("", d.t.muted_fg) } else if tool == "Bash" || tool == "PowerShell" { ("$ ", d.t.fg) } else { ("", d.t.fg) };
            super::runs(&d.p, Pos2::new(well.left() + 14.0, ly), &[(prompt, mono.clone(), color), (line, mono.clone(), c)], well.width() - 26.0);
            ly += line_h;
        }
        if !options.is_empty() && ly + 24.0 <= well.bottom() + 2.0 {
            let mut x = well.left() + 12.0;
            for (i, opt) in options.iter().enumerate() {
                // Plain numbered answers: they're answered where Claude runs, not here.
                let num = format!("{}.", i + 1);
                let w = text_width(&d.p, &num, font(12.5, true)) + text_width(&d.p, opt, font(12.5, false)) + 26.0;
                if x + w > well.right() - 8.0 {
                    clipped = true;
                    break;
                }
                let n = text(&d.p, Pos2::new(x, ly + 11.0), Align2::LEFT_CENTER, &num, font(12.5, true), color);
                text(&d.p, Pos2::new(n.right() + 5.0, ly + 11.0), Align2::LEFT_CENTER, opt, font(12.5, false), d.t.fg);
                x += w;
            }
        }
    }

    // Actions sit at the bottom; the room above them says where the work stands.
    let ay = area.bottom() - actions_h / 2.0;
    if !compact && ay - actions_h / 2.0 - 12.0 - top >= 40.0 {
        context(d, Rect::from_min_max(Pos2::new(area.left(), ay - actions_h / 2.0 - 52.0), Pos2::new(area_full.right(), ay - actions_h / 2.0 - 10.0)), s);
    }
    let open_label = format!("{} in {}", if question { "Answer" } else { "Open" }, source_name(s.source));
    let (open, hit_open) = button(d, Pos2::new(area.left(), ay), actions_h, "open", LucideIcon::SquareArrowOutUpRight, &open_label, Some(d.t.fg));
    let mut act = hit_open.then_some(Act::Open);
    if compact && details && ask.is_some_and(|a| a.has_more()) {
        // The rest of the request: the card grows to show it.
        let (_, hit) = button(d, Pos2::new(open.right() + 8.0, ay), actions_h, "show", LucideIcon::Eye, "Show", None);
        if hit {
            act = Some(Act::Expand);
        }
    }
    if !compact {
        let (snooze, hit) = button(d, Pos2::new(open.right() + 8.0, ay), actions_h, "snooze", LucideIcon::BellOff, "Snooze 5m", None);
        if hit {
            act = Some(Act::Snooze);
        }
        if clipped || expanded {
            let (_, hit) = button(d, Pos2::new(snooze.right() + 8.0, ay), actions_h, "more", if expanded { LucideIcon::ChevronUp } else { LucideIcon::ChevronDown }, if expanded { "Less" } else { "More" }, None);
            if hit {
                act = Some(Act::Expand);
            }
        }
    }
    act
}

/// Every question as a header chip and its text, each choice as a row with a
/// radio (pick one) or a box (pick any) and its description beneath. Returns
/// the bottom it reached and whether anything didn't fit.
fn questions(d: &mut Draw, r: Rect, ask: &crate::data::ask::Ask, color: Color32) -> (f32, bool) {
    let mut y = r.top();
    let fits = |y: f32, h: f32| y + h <= r.bottom();
    for (qi, q) in ask.questions.iter().enumerate() {
        if !fits(y, 20.0) {
            return (y, true);
        }
        let mut x = r.left();
        if !q.header.is_empty() {
            x = super::badge(&d.p, Pos2::new(x, y + 9.0), &q.header, d.t.fg, d.t.muted).right() + 8.0;
        }
        let hint = if q.multi { "Pick any" } else { "Pick one" };
        if qi == 0 {
            // The first question is the headline already.
            label(&d.p, x, y + 9.0, hint, font(11.5, false), d.t.muted_fg, r.right() - x);
            y += 22.0;
        } else {
            let t = para(d, Pos2::new(x, y + 1.0), &q.text, font(13.0, true), d.t.fg, r.right() - x, 2);
            y = t.bottom().max(y + 18.0) + 4.0;
        }
        for (i, c) in q.options.iter().enumerate() {
            let desc_h = if c.desc.is_empty() { 0.0 } else { 16.0 };
            if !fits(y, 20.0 + desc_h) {
                return (y, true);
            }
            let mid = y + 10.0;
            let num = text(&d.p, Pos2::new(r.left() + 4.0, mid), Align2::LEFT_CENTER, &format!("{}", i + 1), font(12.0, true), color);
            let mark = Pos2::new(num.right() + 12.0, mid);
            if q.multi {
                d.p.rect_stroke(Rect::from_center_size(mark, Vec2::splat(10.0)), CornerRadius::same(2), Stroke::new(1.3, d.t.muted_fg), eframe::egui::StrokeKind::Inside);
            } else {
                d.p.circle_stroke(mark, 5.0, Stroke::new(1.3, d.t.muted_fg));
            }
            let lx = mark.x + 12.0;
            label(&d.p, lx, mid, &c.label, font(13.0, true), d.t.fg, r.right() - lx);
            y += 21.0;
            if !c.desc.is_empty() {
                let t = para(d, Pos2::new(lx, y - 3.0), &c.desc, font(11.5, false), d.t.muted_fg, r.right() - lx, 2);
                y = t.bottom() + 3.0;
            }
        }
        y += 8.0;
    }
    (y, false)
}

/// Points of height the page needs to show `s`'s whole request at `width`;
/// `None` when there's nothing past the headline.
pub fn wanted_height(s: &Session, width: f32) -> Option<f32> {
    let ask = s.ask.as_ref().filter(|a| a.has_more())?;
    Some(crate::data::ask::fit_height(ask, width))
}

/// A quiet footer: the plan step and the last thing Claude did before asking.
fn context(d: &mut Draw, r: Rect, s: &Session) {
    let live = &s.live;
    let n = live.steps.len();
    let line = |d: &Draw, y: f32, glyph: LucideIcon, what: &str| {
        icon(&d.p, Pos2::new(r.left() + 6.0, y), glyph, 12.0, d.t.muted_fg);
        label(&d.p, r.left() + 18.0, y, what, font(12.0, false), d.t.muted_fg, r.width() - 18.0);
    };
    d.p.line_segment([r.left_top(), r.right_top()], Stroke::new(1.0, d.t.muted));
    let y = r.top() + 12.0;
    if n > 0 {
        let k = live.current().min(n - 1);
        let frac = live.done_count() as f32 / n as f32;
        let bar = Rect::from_min_size(Pos2::new(r.right() - 90.0, y - 2.0), Vec2::new(90.0, 4.0));
        super::bar(&d.p, bar, frac, d.accent, d.t.well);
        let step = format!("Step {} of {n}  ·  {}", k + 1, live.steps[k].text);
        icon(&d.p, Pos2::new(r.left() + 6.0, y), LucideIcon::ListTodo, 12.0, d.t.muted_fg);
        label(&d.p, r.left() + 18.0, y, &step, font(12.0, false), d.t.muted_fg, r.width() - 120.0);
    } else if let Some(last) = live.log.last() {
        line(d, y, LucideIcon::History, &format!("Last: {} {}", last.verb, last.target));
    }
    if n > 0 {
        if let Some(last) = live.log.iter().rev().find(|a| !a.is_live) {
            line(d, y + 17.0, LucideIcon::History, &format!("Before this: {} {}", last.verb, last.target));
        }
    }
}
