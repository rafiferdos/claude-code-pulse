//! Paints one page of the card from the person's layout: the header (progress
//! and hero) and the rows of components, or the overview of all sessions.

use std::time::Duration;

use eframe::egui::{self, Align2, Color32, CornerRadius, Pos2, Rect, Stroke, Vec2};
use lucide_icons::Icon as LucideIcon;

use super::theme::{font, kind, DONE};
use super::widgets::track::Mood;
use super::widgets::{charts, icon, idle, lists, numbers, panel, progress, row_hover, runs, text, tile, track, Draw};
use crate::config::Mascot;
use crate::data::model::{clock, duration, Live, Session, Source, Status};
use crate::data::Snapshot;
use crate::layout::catalog::info;
use crate::layout::engine::{columns, rows, stack, take_top};
use crate::layout::model::{Comp, ProgressStyle, TierId, TierLayout};

pub struct Scale {
    pub pad: f32,
    pub gap: f32,
    pub track_h: f32,
    pub pip_px: f32,
    pub title: f32,
    pub clock: f32,
}

pub fn scale(tier: TierId) -> Scale {
    match tier {
        TierId::Compact => Scale { pad: 10.0, gap: 6.0, track_h: 38.0, pip_px: 2.0, title: 15.0, clock: 24.0 },
        TierId::Small => Scale { pad: 14.0, gap: 10.0, track_h: 44.0, pip_px: 2.0, title: 18.0, clock: 30.0 },
        TierId::Medium => Scale { pad: 16.0, gap: 12.0, track_h: 54.0, pip_px: 3.0, title: 22.0, clock: 34.0 },
        TierId::Large => Scale { pad: 18.0, gap: 12.0, track_h: 58.0, pip_px: 3.0, title: 26.0, clock: 40.0 },
    }
}

/// What a page shows.
pub struct View<'a> {
    pub snap: &'a Snapshot,
    /// The session on this page; `None` on the idle page.
    pub session: Option<&'a Session>,
    pub tier: TierId,
    pub layout: &'a TierLayout,
    pub mascot: Mascot,
    pub cheer: Option<f32>,
    /// How big the character is (1 = the tier's size).
    pub mascot_scale: f32,
    /// One colour for the character, instead of the colour of the work.
    pub mascot_tint: Option<Color32>,
    /// Little characters for subagents.
    pub minions: bool,
    /// Show this session's request large when it needs the person.
    pub attention: bool,
    /// The attention page gives the request all the room.
    pub expanded: bool,
    /// Show commands and questions, not just the tool's name.
    pub details: bool,
    /// Compact, Auto layout: the spotlight line (`None`: the layout's own last row).
    pub spot: Option<&'a super::spotlight::State>,
}

/// Something the person clicked that the window has to act on.
pub enum Click {
    Focus(String),
    Page(String),
    Snooze(String),
    Expand,
    /// Pin (or unpin) a section in the compact spotlight.
    Pin(crate::layout::relevance::Section),
}

fn source_icon(source: Source) -> LucideIcon {
    match source {
        Source::Terminal => LucideIcon::SquareTerminal,
        Source::Desktop => LucideIcon::AppWindow,
        Source::Ide => LucideIcon::Code,
    }
}

pub fn status_color(status: Status, d: &Draw) -> Color32 {
    match status {
        Status::Working => DONE,
        Status::Waiting => super::theme::WARN,
        Status::Permission | Status::Error => d.t.destructive,
        Status::Finished => d.t.muted_fg,
        Status::Idle => d.t.ring,
    }
}

/// The whole page. Returns where the mascot stands (for confetti) and any click.
/// The tier's scale with the character grown to the person's size.
fn scaled(v: &View) -> Scale {
    let mut s = scale(v.tier);
    let px = (s.pip_px * v.mascot_scale.clamp(0.75, 3.0)).round().max(1.0);
    s.track_h += (px - s.pip_px) * 11.0;
    s.pip_px = px;
    s
}

pub fn page(d: &mut Draw, rect: Rect, v: &View, bottom_reserve: f32) -> (Option<Pos2>, Option<Click>) {
    let s = scaled(v);
    let mut area = rect.shrink(s.pad);
    area.max.y -= bottom_reserve;
    let mut click = None;

    // Another session needs the person: say so across the top.
    if let Some(other) = v.snap.attention().filter(|a| v.session.is_none_or(|s| s.id != a.id) || v.layout.rows.is_empty()) {
        let h = if v.tier == TierId::Compact { 26.0 } else { 30.0 };
        if let Some(strip) = take_top(&mut area, h, s.gap * 0.7) {
            if super::widgets::chrome::attention(d, strip, other) && !d.preview {
                click = Some(Click::Focus(other.id.clone()));
            }
        }
    }

    if let Some(sess) = v.session.filter(|x| x.needs_you() && v.attention) {
        use super::widgets::attention::{self, Act};
        let act = attention::page(d, area, sess, s.title, v.tier == TierId::Compact, v.expanded, v.details);
        let mine = match act {
            Some(Act::Open) => Some(Click::Focus(sess.id.clone())),
            Some(Act::Snooze) => Some(Click::Snooze(sess.id.clone())),
            Some(Act::Expand) => Some(Click::Expand),
            None => None,
        };
        return (None, mine.or(click));
    }

    let header = v.layout.header;
    let empty = Live::default();
    let live = v.session.map_or(&empty, |x| &x.live);
    let mut feet = None;

    if v.session.is_some() && header.progress != ProgressStyle::None {
        let h = progress::height(header.progress, s.track_h);
        if let Some(r) = take_top(&mut area, h, s.gap * 0.6) {
            feet = progress_row(d, r, header.progress, live, v, &s);
        }
    }
    if header.has_hero() {
        hero(d, &mut area, v, live, &s);
    }
    let rank = |c: Comp| v.layout.rank(c);
    d.m.drawn = Default::default();
    for (ri, row_rect) in rows(area, &v.layout.rows, s.gap, &rank) {
        d.m.drawn.rows.push((ri, row_rect));
        // Compact + Auto: the first row is the spotlight, not a fixed component.
        if let (Some(st), 0) = (v.spot, ri) {
            if let Some(c) = super::spotlight::draw(d, row_rect, st, |d, r, sec| spot_line(d, r, sec, v, live, &s)) {
                click = Some(c);
            }
            continue;
        }
        let row = &v.layout.rows[ri];
        // Too narrow for every cell: the least important give way.
        let cell_rank: Vec<usize> = row.cells.iter().map(|c| c.items.iter().map(|x| rank(*x)).min().unwrap_or(usize::MAX)).collect();
        let cell_min: Vec<f32> = row.cells.iter().map(|c| if c.framed { 120.0 } else { 70.0 }).collect();
        let kept = crate::layout::engine::fit_columns(row_rect.width(), &cell_min, &cell_rank, s.gap);
        let weights: Vec<f32> = kept.iter().map(|&i| row.cells[i].weight).collect();
        for (&ci, cell_rect) in kept.iter().zip(columns(row_rect, &weights, s.gap)) {
            let cell = &row.cells[ci];
            d.m.drawn.cells.push(((ri, ci), cell_rect));
            let mins: Vec<f32> = cell.items.iter().map(|c| info(*c).min + if cell.framed { crate::layout::engine::FRAME } else { 0.0 }).collect();
            let ranks: Vec<usize> = cell.items.iter().map(|c| rank(*c)).collect();
            for (ii, r) in stack(cell_rect, &mins, &ranks, s.gap) {
                let comp = &cell.items[ii];
                d.m.drawn.slots.push((crate::layout::edit::Slot { row: ri, cell: ci, item: ii }, r));
                d.m.scope = format!("r{ri}c{ci}i{ii}");
                let inner = if cell.framed {
                    let meta = info(*comp);
                    let aside = aside(*comp, v, live);
                    panel(d, r, meta.name, meta.icon, aside.as_deref())
                } else {
                    r
                };
                if let Some(c) = component(d, *comp, inner, v, live, &s, cell.framed) {
                    click = Some(c);
                }
            }
        }
    }
    d.m.scope.clear();
    (feet, click)
}

fn progress_row(d: &mut Draw, r: Rect, style: ProgressStyle, live: &Live, v: &View, s: &Scale) -> Option<Pos2> {
    match style {
        ProgressStyle::Track => Some(track::track(d, r, live, &mood(d, live, v), s.pip_px)),
        ProgressStyle::Segments => {
            progress::segments(d, r, live);
            None
        }
        ProgressStyle::Ring => {
            progress::ring(d, r, live);
            None
        }
        ProgressStyle::Chips => {
            progress::chips(d, r, live);
            None
        }
        ProgressStyle::Line => {
            progress::line(d, r, live);
            Some(Pos2::new(r.left() + r.width() * track::fraction(live), r.center().y))
        }
        ProgressStyle::Percent => {
            progress::percent(d, r, live);
            None
        }
        ProgressStyle::None => None,
    }
}

fn mood(d: &Draw, live: &Live, v: &View) -> Mood {
    let finished = !live.is_working;
    let all_done = live.all_done() || (finished && live.steps.is_empty() && live.tools > 0);
    let (cat_color, cat_icon, _) = kind(live.now_act().map_or("plan", |a| a.cat.as_str()));
    let accent = if !finished {
        cat_color
    } else if all_done {
        DONE
    } else {
        d.t.muted_fg
    };
    let asleep = finished && live.started_at > 0 && live.idle_for() > Duration::from_secs(120);
    let status = v.session.map_or(crate::data::model::Status::Idle, |x| x.status);
    let cheering = v.cheer.is_some_and(|c| c < 1.2);
    let agents = if v.minions {
        live.agents.iter().map(|a| {
            let (c, prop) = super::widgets::sprites::agent_look(&a.kind);
            (c, prop, a.is_live, a.is_failed)
        }).collect()
    } else {
        Vec::new()
    };
    Mood {
        mascot: v.mascot,
        color: if finished && !all_done { accent } else { v.mascot_tint.unwrap_or(accent) },
        action: super::widgets::sprites::action_for(live, status, asleep, cheering),
        agents,
        bubble: if !finished { cat_icon } else if all_done { LucideIcon::Check } else { LucideIcon::Pause },
        walking: live.is_working,
        cheer: v.cheer,
    }
}

/// Kicker, title and now-line on the left; the clock on the right. Parts that
/// are switched off take no room.
fn hero(d: &mut Draw, area: &mut Rect, v: &View, live: &Live, s: &Scale) {
    let h = v.layout.header;
    let session = v.session;
    let idle_text = session.is_none().then(|| idle::idle_title(&v.snap.stats));
    let finished = !live.is_working;
    let all_done = live.all_done() || (finished && live.steps.is_empty() && live.tools > 0);
    let failed = finished && live.errors > 0 && !all_done;
    let (cat_color, _, _) = kind(live.now_act().map_or("plan", |a| a.cat.as_str()));
    let accent = if session.is_none() {
        d.t.muted_fg
    } else if !finished {
        cat_color
    } else if all_done {
        DONE
    } else {
        d.t.muted_fg
    };

    let tile_s = if v.tier >= TierId::Medium { 20.0 } else { 17.0 };
    let kicker_h = if h.kicker { 16.0 } else { 0.0 };
    let title_h = if h.title { s.title * 1.3 + 6.0 } else { 0.0 };
    let now_h = if h.now_line { tile_s } else { 0.0 };
    let clock_font = font(s.clock, true);
    let clock_h = if h.clock { numbers::row_height(&d.p, &clock_font) + 15.0 } else { 0.0 };
    let height = (kicker_h + title_h + now_h).max(clock_h);
    let Some(hero) = take_top(area, height, s.gap) else { return };

    // Clock, rolling, with what it measures beneath.
    let mut left_w = hero.width();
    if h.clock {
        let at = Pos2::new(hero.right(), hero.top());
        let (clock_r, sub) = match (session, live.elapsed_secs()) {
            (Some(_), Some(secs)) => {
                let r = numbers::odometer(d, "clock", at, &clock(secs), clock_font.clone(), d.t.fg, d.t.muted_fg);
                let tools = numbers::count(d, "hero-tools", live.tools as f32).round() as u64;
                let sub = match (finished, v.tier) {
                    (true, TierId::Compact) => "total".to_string(),
                    (false, TierId::Compact) => "elapsed".to_string(),
                    (true, _) => format!("total  ·  {tools} tools"),
                    (false, _) => format!("elapsed  ·  {tools} tools"),
                };
                (r, sub)
            }
            (Some(_), None) => (text(&d.p, at, Align2::RIGHT_TOP, "--:--", clock_font.clone(), d.t.muted_fg.gamma_multiply(0.5)), String::new()),
            (None, _) => {
                let local = crate::data::model::now_ms() as i64 / 1000 + crate::data::stats::utc_offset_minutes() * 60;
                let t = format!("{:02}:{:02}", local.rem_euclid(86_400) / 3600, local.rem_euclid(3600) / 60);
                (numbers::odometer(d, "clock", at, &t, clock_font.clone(), d.t.fg, d.t.fg), "local time".to_string())
            }
        };
        text(&d.p, Pos2::new(hero.right(), clock_r.bottom() + 1.0), Align2::RIGHT_TOP, &sub, font(11.0, false), d.t.muted_fg);
        left_w = clock_r.left() - hero.left() - 18.0;
    }

    let mut y = hero.top();
    if h.kicker {
        let n = live.steps.len();
        let current = live.current();
        let kicker = match session {
            None => "No session running".to_string(),
            Some(sess) if sess.needs_you() => sess.status.label().to_string(),
            Some(_) => match (n, finished) {
                (0, false) if live.tools == 0 && live.started_at == 0 => "Waiting for Claude".to_string(),
                (0, false) => "Working".to_string(),
                (0, true) if failed => format!("Done with {} error{}", live.errors, if live.errors == 1 { "" } else { "s" }),
                (0, true) if live.started_at == 0 => "No activity yet".to_string(),
                (0, true) => "Done".to_string(),
                (_, true) if live.all_done() => format!("All {n} steps done"),
                (_, true) => format!("Stopped at step {} of {n}", (current + 1).min(n)),
                _ => format!("Step {} of {n}", (current + 1).min(n)),
            },
        };
        let kicker_color = session.filter(|x| x.needs_you()).map_or(d.t.muted_fg, |x| status_color(x.status, d));
        let mut x = hero.left();
        if let Some(sess) = session {
            super::widgets::icon(&d.p, Pos2::new(x + 6.0, y + 8.0), source_icon(sess.source), 12.0, d.t.muted_fg);
            x += 16.0;
        }
        let project = session.map(|x| format!("   {}", x.project)).unwrap_or_default();
        let mut parts: Vec<(&str, egui::FontId, Color32)> = vec![(&kicker, font(11.5, true), kicker_color)];
        if v.tier >= TierId::Small && !project.trim().is_empty() {
            parts.push((&project, font(11.5, false), d.t.muted_fg));
        }
        runs(&d.p, Pos2::new(x, y), &parts, left_w - (x - hero.left()));
        y += kicker_h;
    }
    if h.title {
        let title = match (&idle_text, session) {
            (Some((t, _)), _) => t.clone(),
            (None, Some(sess)) if all_done => match live.changed().len() {
                0 if !sess.title.is_empty() => sess.title.clone(),
                0 if live.tools > 0 => format!("{} tool calls", live.tools),
                0 => "Claude is idle".to_string(),
                1 => "Changed 1 file".to_string(),
                k => format!("Changed {k} files"),
            },
            (None, Some(sess)) => live
                .steps
                .get(live.current())
                .map(|s| s.text.clone())
                // The session's own name; the current tool is already on the now-line.
                .or_else(|| (!sess.title.is_empty()).then(|| sess.title.clone()))
                .or_else(|| live.now_act().map(|a| format!("{} {}", a.verb, a.target)))
                .unwrap_or_else(|| "Claude is idle".to_string()),
            (None, None) => String::new(),
        };
        runs(&d.p, Pos2::new(hero.left(), y), &[(&title, font(s.title, true), d.t.fg)], left_w);
        y += title_h;
    }
    if h.now_line {
        now_line(d, Rect::from_min_size(Pos2::new(hero.left(), y), Vec2::new(left_w, tile_s)), v, live, accent, all_done, failed, &idle_text);
    }
}

#[allow(clippy::too_many_arguments)]
fn now_line(d: &mut Draw, r: Rect, v: &View, live: &Live, accent: Color32, all_done: bool, failed: bool, idle_text: &Option<(String, String)>) {
    let tile_s = r.height();
    let tile_r = Rect::from_min_size(r.min, Vec2::splat(tile_s));
    let size = if v.tier >= TierId::Medium { 13.0 } else { 12.0 };
    let text_pos = Pos2::new(r.left() + tile_s + 7.0, r.top() + (tile_s - size * 1.25) / 2.0);
    let max = r.width() - tile_s - 8.0;
    if let Some((_, line)) = idle_text {
        tile(&d.p, tile_r, d.t.muted_fg, LucideIcon::Moon, 0.0);
        runs(&d.p, text_pos, &[(line, font(size, false), d.t.muted_fg)], max);
        return;
    }
    let session = v.session.expect("live page");
    if session.needs_you() {
        let color = status_color(session.status, d);
        let what = if session.detail.is_empty() { session.status.label().to_string() } else { session.detail.clone() };
        tile(&d.p, tile_r, color, if session.status == Status::Permission { LucideIcon::ShieldAlert } else { LucideIcon::MessageCircleQuestion }, 0.5);
        runs(&d.p, text_pos, &[(&what, font(size, true), color)], max);
    } else if !live.is_working && live.started_at > 0 {
        if failed {
            let errors = format!("{} error{}  ", live.errors, if live.errors == 1 { "" } else { "s" });
            let last = format!("last: {}", live.last_error);
            tile(&d.p, tile_r, d.t.destructive, LucideIcon::CircleX, 0.0);
            runs(&d.p, text_pos, &[(&errors, font(size, true), d.t.destructive), (&last, font(size, false), d.t.muted_fg)], max);
        } else {
            let files = live.changed().into_iter().map(|(f, _)| f).collect::<Vec<_>>().join(", ");
            let summary = if files.is_empty() { format!("{} tool calls, no files changed", live.tools) } else { files };
            tile(&d.p, tile_r, accent, if all_done { LucideIcon::Check } else { LucideIcon::Pause }, 0.0);
            runs(&d.p, text_pos, &[(&summary, font(size, false), d.t.muted_fg)], max);
        }
    } else if session.stuck(crate::data::model::now_ms()) {
        // The stuck detector already rings; say it where you look, too.
        let quiet = crate::data::model::now_ms().saturating_sub(session.last_ms) / 60_000;
        let what = if quiet >= 1 { format!("No progress for {quiet}m — may be stuck") } else { "The same call keeps failing — may be stuck".to_string() };
        tile(&d.p, tile_r, super::theme::WARN, LucideIcon::TriangleAlert, 0.0);
        runs(&d.p, text_pos, &[(&what, font(size, true), super::theme::WARN)], max);
    } else if let Some(act) = live.now_act() {
        let (color, glyph, _) = kind(&act.cat);
        let glow = if act.is_live && d.m.enabled && d.m.fx.pulse { (d.m.now * 4.0).sin() * 0.5 + 0.5 } else { 0.0 };
        tile(&d.p, tile_r, color, glyph, glow);
        let target = format!("  {}", act.target);
        // How long the live call has run, once it's long enough to wonder about.
        let secs = if act.is_live { crate::data::model::now_ms().saturating_sub(act.at) / 1000 } else { 0 };
        let took = if secs >= 3 { format!("  ·  {}", duration(secs * 1000)) } else { String::new() };
        runs(&d.p, text_pos, &[(&act.verb, font(size, true), color), (&target, font(size, false), d.t.fg), (&took, font(size - 0.5, false), d.t.muted_fg)], max);
    } else if live.is_working {
        tile(&d.p, tile_r, d.accent, LucideIcon::Sparkles, 0.0);
        runs(&d.p, text_pos, &[("Thinking", font(size, true), d.accent)], max);
    }
}

fn aside(c: Comp, v: &View, live: &Live) -> Option<String> {
    match c {
        Comp::Plan => (!live.steps.is_empty()).then(|| format!("{}/{}", live.done_count(), live.steps.len())),
        Comp::Activity => live.average_ms().map(|ms| format!("avg {}", duration(ms))),
        Comp::Files => Some(live.changed().len().to_string()),
        Comp::Agents => Some(format!("{} running", live.agents.iter().filter(|a| a.is_live).count())),
        Comp::Sessions => Some(v.snap.sessions.len().to_string()),
        Comp::Limits | Comp::LimitsCompact => Some("Claude".into()),
        Comp::DayBars => Some("30 days".into()),
        Comp::Heatmap | Comp::Projects | Comp::Models => Some("30 days".into()),
        Comp::Context => Some(format!("{:.0}%", live.ctx.percent)),
        _ => None,
    }
}

fn no_session(d: &Draw, r: Rect) {
    super::widgets::label(&d.p, r.left(), r.top() + 10.0, "Shows while a session runs", font(11.5, false), d.t.muted_fg, r.width());
}

/// One section as a single line, for the compact spotlight.
fn spot_line(d: &mut Draw, r: Rect, sec: crate::layout::relevance::Section, v: &View, live: &Live, s: &Scale) {
    use crate::layout::relevance::Section;
    let y = r.top() + r.height().min(20.0) / 2.0;
    let dots = |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
    match sec {
        Section::Plan => {
            let (n, done) = (live.steps.len(), live.done_count());
            let left = dots(n - done.min(n), "step left", "steps left");
            icon(&d.p, Pos2::new(r.left() + 7.0, y), LucideIcon::ListChecks, 13.0, DONE);
            runs(&d.p, Pos2::new(r.left() + 20.0, y - 8.0), &[(&format!("{done} of {n} done"), font(12.5, true), d.t.fg), (&format!("  {left}"), font(12.0, false), d.t.muted_fg)], r.width() - 20.0);
        }
        Section::Agents => {
            let live_agents: Vec<_> = live.agents.iter().filter(|a| a.is_live).collect();
            let failed = live.agents.iter().filter(|a| a.is_failed).count();
            let kinds = live_agents.iter().take(2).map(|a| a.kind.as_str()).collect::<Vec<_>>().join(", ");
            let head = if live_agents.is_empty() { dots(live.agents.len(), "subagent finished", "subagents finished") } else { format!("{} running", live_agents.len()) };
            let tail = if failed > 0 { format!("  {failed} failed") } else if kinds.is_empty() { String::new() } else { format!("  {kinds}") };
            icon(&d.p, Pos2::new(r.left() + 7.0, y), LucideIcon::Bot, 13.0, d.t.chart[1]);
            runs(&d.p, Pos2::new(r.left() + 20.0, y - 8.0), &[(&head, font(12.5, true), d.t.fg), (&tail, font(12.0, false), if failed > 0 { d.t.destructive } else { d.t.muted_fg })], r.width() - 20.0);
        }
        Section::Context => {
            let c = super::theme::meter(live.ctx.percent, &d.t);
            icon(&d.p, Pos2::new(r.left() + 7.0, y), LucideIcon::Gauge, 13.0, c);
            let used = format!("  {} of {}", crate::data::model::tokens(live.ctx.tokens), crate::data::model::tokens(live.ctx.window));
            runs(&d.p, Pos2::new(r.left() + 20.0, y - 8.0), &[(&format!("Context {:.0}%", live.ctx.percent), font(12.5, true), c), (&used, font(12.0, false), d.t.muted_fg)], r.width() - 20.0);
        }
        _ => {
            if let Some(c) = sec.comp() {
                component(d, c, r, v, live, s, false);
            }
        }
    }
}

/// Draws one component into `r`.
fn component(d: &mut Draw, c: Comp, r: Rect, v: &View, live: &Live, s: &Scale, framed: bool) -> Option<Click> {
    let snap = v.snap;
    let live_only = !info(c).anytime;
    if live_only && v.session.is_none() {
        no_session(d, r);
        return None;
    }
    match c {
        Comp::Stats => lists::stats(d, r, live),
        Comp::Plan => lists::plan(d, r, live),
        Comp::Activity => lists::timeline(d, r, live),
        Comp::WorkMix => {
            // The ring's outer edge is rad + stroke / 2; the legend starts past it.
            let rad = (r.height() / 2.0 - 2.0).min(40.0).min(r.width() * 0.22).max(8.0);
            let outer = rad + (rad * 0.3).max(5.0) / 2.0;
            charts::donut(d, Pos2::new(r.left() + outer + 2.0, r.center().y), rad, live);
            let rest = Rect::from_min_max(Pos2::new(r.left() + outer * 2.0 + 14.0, r.top()), r.max);
            if v.tier == TierId::Large && rest.width() > 120.0 {
                charts::kind_bars(d, rest, live);
            } else {
                charts::legend(d, rest, live);
            }
        }
        Comp::KindBars => charts::kind_bars(d, r, live),
        Comp::MixBar => charts::mix_bar(d, Rect::from_min_size(r.min, Vec2::new(r.width(), r.height().min(4.0))), live),
        Comp::Files => lists::files(d, r, live),
        Comp::Context => {
            let rad = (r.height().min(r.width()) / 2.0 - 4.0).clamp(10.0, 44.0);
            numbers::ring(d, "ctx-ring", Pos2::new(r.left() + rad + 4.0, r.center().y), rad, live.ctx.percent, super::theme::meter(live.ctx.percent, &d.t), true);
            let x = r.left() + rad * 2.0 + 16.0;
            text(&d.p, Pos2::new(x, r.center().y - 8.0), Align2::LEFT_CENTER, &format!("{} of {}", crate::data::model::tokens(live.ctx.tokens), crate::data::model::tokens(live.ctx.window)), font(12.0, true), d.t.fg);
            text(&d.p, Pos2::new(x, r.center().y + 9.0), Align2::LEFT_CENTER, "context used", font(11.0, false), d.t.muted_fg);
        }
        Comp::Limits => {
            if snap.limits.is_empty() {
                super::widgets::label(&d.p, r.left(), r.top() + 9.0, &snap.limits_note, font(12.0, false), d.t.muted_fg, r.width());
            } else {
                charts::limits(d, r, &snap.limits, false);
            }
        }
        Comp::LimitsCompact => {
            if snap.limits.is_empty() {
                super::widgets::label(&d.p, r.left(), r.top() + 8.0, &snap.limits_note, font(11.0, false), d.t.muted_fg, r.width());
            } else {
                charts::limits(d, r, &snap.limits, true);
            }
        }
        Comp::System => charts::system(d, r, &snap.sys, live.ctx.percent),
        Comp::SystemMini => charts::system_mini(d, r, &snap.sys),
        Comp::Agents => lists::agents(d, r, live),
        Comp::Sessions => {
            if let Some(id) = sessions(d, r, snap, v.session.map(|x| x.id.as_str()).unwrap_or("")) {
                return Some(Click::Page(id));
            }
        }
        Comp::Pace => lists::pace(d, r, live),
        Comp::LastError => {
            let (color, msg) = if live.errors == 0 { (d.t.muted_fg, "No errors this turn".to_string()) } else { (d.t.destructive, live.last_error.clone()) };
            super::widgets::icon(&d.p, Pos2::new(r.left() + 7.0, r.top() + 10.0), LucideIcon::CircleX, 13.0, color);
            super::widgets::label(&d.p, r.left() + 20.0, r.top() + 10.0, &msg, font(12.0, false), color, r.width() - 22.0);
        }
        Comp::Summary => summary(d, r, live),
        Comp::Progress => {
            let style = if v.layout.header.progress == ProgressStyle::None { ProgressStyle::Segments } else { v.layout.header.progress };
            let h = progress::height(style, s.track_h).min(r.height());
            let pr = Rect::from_min_size(r.min, Vec2::new(r.width(), h));
            progress_row(d, pr, style, live, v, s);
        }
        Comp::Today => idle::today(d, r, &snap.stats),
        Comp::Week => idle::week(d, r, &snap.stats),
        Comp::DayBars => idle::day_bars(d, r, &snap.stats),
        Comp::Heatmap => idle::heatmap(d, r, &snap.stats),
        Comp::Recent => idle::recent(d, r, &snap.stats),
        Comp::Projects => idle::projects(d, r, &snap.stats),
        Comp::Models => idle::models(d, r, &snap.stats),
        Comp::Streak => idle::streak(d, r, &snap.stats),
        Comp::NextReset => idle::next_reset(d, r, &snap.limits, &snap.limits_note),
        Comp::Clock => idle::clock(d, r),
        Comp::Buddy => {
            let m = mood(d, live, v);
            super::widgets::buddy::buddy(d, r, live, v.mascot, m.action, m.color, v.minions);
        }
        Comp::Squad => super::widgets::buddy::squad(d, r, live, v.mascot),
        Comp::Now => super::widgets::extra::now(d, r, live),
        Comp::File => super::widgets::extra::file(d, r, live),
        Comp::Timeline => super::widgets::extra::timeline(d, r, live),
        Comp::Errors => super::widgets::extra::errors(d, r, live),
        Comp::LimitForecast => super::widgets::extra::limit_forecast(d, r, &snap.limits),
        Comp::ContextForecast => super::widgets::extra::context_forecast(d, r, live),
        Comp::Git => super::widgets::extra::git(d, r, v.session),
        Comp::Waiting => super::widgets::extra::waiting(d, r, &snap.sessions),
        Comp::FocusTime => super::widgets::extra::focus_time(d, r, &snap.stats),
        Comp::Ask => match v.session.filter(|x| x.needs_you()) {
            Some(sess) => {
                use super::widgets::attention::{self, Act};
                match attention::page(d, r, sess, s.title * 0.8, false, true, v.details) {
                    Some(Act::Open) => return Some(Click::Focus(sess.id.clone())),
                    Some(Act::Snooze) => return Some(Click::Snooze(sess.id.clone())),
                    _ => {}
                }
            }
            None => {
                super::widgets::icon(&d.p, Pos2::new(r.left() + 7.0, r.top() + 10.0), LucideIcon::CircleCheck, 13.0, DONE);
                super::widgets::label(&d.p, r.left() + 20.0, r.top() + 10.0, "Nothing waiting on you here", font(12.0, false), d.t.muted_fg, r.width() - 20.0);
            }
        },
    }
    let _ = framed;
    None
}

fn summary(d: &mut Draw, r: Rect, live: &Live) {
    let items = [
        (LucideIcon::Clock, live.elapsed_secs().map(clock).unwrap_or_else(|| "--:--".into()), "time"),
        (LucideIcon::Wrench, live.tools.to_string(), "tools"),
        (LucideIcon::FilePen, live.changed().len().to_string(), "files"),
        (LucideIcon::CircleX, live.errors.to_string(), "errors"),
    ];
    let w = r.width() / items.len() as f32;
    for (i, (glyph, value, what)) in items.iter().enumerate() {
        let x = r.left() + i as f32 * w;
        super::widgets::icon(&d.p, Pos2::new(x + 7.0, r.top() + 10.0), *glyph, 12.0, d.t.muted_fg);
        text(&d.p, Pos2::new(x + 18.0, r.top() + 10.0), Align2::LEFT_CENTER, value, font(15.0, true), d.t.fg);
        super::widgets::label(&d.p, x + 18.0, r.top() + 28.0, what, font(10.5, false), d.t.muted_fg, w - 20.0);
    }
}

/// Every live session; a click switches the card to it.
pub fn sessions(d: &mut Draw, rect: Rect, snap: &Snapshot, this: &str) -> Option<String> {
    let row = 24.0;
    if snap.sessions.is_empty() {
        super::widgets::label(&d.p, rect.left(), rect.top() + 10.0, "No sessions running", font(12.0, false), d.t.muted_fg, rect.width());
        return None;
    }
    let mut clicked = None;
    for (slot, s) in snap.sessions.iter().enumerate() {
        let y = rect.top() + row * slot as f32;
        if y + row > rect.bottom() + 2.0 {
            break;
        }
        let r = Rect::from_min_size(Pos2::new(rect.left(), y), Vec2::new(rect.width(), row - 2.0));
        if row_hover(d, r, &format!("session-{}", s.id)).clicked() && !d.preview {
            clicked = Some(s.id.clone());
        }
        let mid = r.center().y;
        let color = status_color(s.status, d);
        let pulsing = matches!(s.status, Status::Working | Status::Waiting | Status::Permission) && d.m.fx.pulse;
        let pulse = if pulsing { (d.m.now * 3.0).sin() * 0.5 + 0.5 } else { 0.0 };
        d.p.circle_filled(Pos2::new(r.left() + 5.0, mid), 5.0 + pulse * 2.0, color.gamma_multiply(0.18 * pulse));
        d.p.circle_filled(Pos2::new(r.left() + 5.0, mid), 3.5, color);
        let state_r = text(&d.p, Pos2::new(r.right(), mid), Align2::RIGHT_CENTER, s.status.label(), font(10.5, true), color);
        let mut x = r.left() + 16.0;
        super::widgets::icon(&d.p, Pos2::new(x + 5.0, mid), source_icon(s.source), 11.0, d.t.muted_fg);
        x += 14.0;
        if s.id == this {
            x = super::widgets::badge(&d.p, Pos2::new(x, mid), "this", d.t.fg, d.t.muted).right() + 6.0;
        }
        let what = if !s.detail.is_empty() { s.detail.clone() } else { s.title.clone() };
        runs(&d.p, Pos2::new(x, mid - 8.0), &[(&s.project, font(12.0, true), d.t.fg), (&format!("  {what}"), font(11.5, false), d.t.muted_fg)], state_r.left() - x - 8.0);
    }
    clicked
}

/// The overview page: every session as a rich row.
pub fn overview(d: &mut Draw, rect: Rect, snap: &Snapshot, tier: TierId, bottom_reserve: f32) -> Option<Click> {
    let s = scale(tier);
    let mut area = rect.shrink(s.pad);
    area.max.y -= bottom_reserve;
    let working = snap.sessions.iter().filter(|x| x.status == Status::Working).count();
    let needs = snap.sessions.iter().filter(|x| x.needs_you()).count();
    let head = format!("{} sessions", snap.sessions.len());
    let sub = match (working, needs) {
        (0, 0) => "all idle".to_string(),
        (w, 0) => format!("{w} working"),
        (0, n) => format!("{n} need you"),
        (w, n) => format!("{w} working · {n} need you"),
    };
    if let Some(r) = take_top(&mut area, 22.0, s.gap * 0.6) {
        runs(&d.p, r.min, &[(&head, font(15.0, true), d.t.fg), (&format!("   {sub}"), font(12.0, false), d.t.muted_fg)], r.width());
    }
    let row = if tier >= TierId::Medium { 46.0 } else { 38.0 };
    let mut click = None;
    for (i, sess) in snap.sessions.iter().enumerate() {
        let y = area.top() + i as f32 * (row + 4.0);
        if y + row > area.bottom() + 2.0 {
            break;
        }
        let r = Rect::from_min_size(Pos2::new(area.left(), y), Vec2::new(area.width(), row));
        d.m.scope = format!("ov{i}");
        let fill = if d.t.dark { super::theme::mix(d.t.surface, d.t.muted, 0.55) } else { super::theme::mix(d.t.surface, d.t.muted, 0.9) };
        d.p.rect_filled(r, CornerRadius::same(8), fill);
        if row_hover(d, r, &format!("ov-{}", sess.id)).clicked() && !d.preview {
            click = Some(Click::Page(sess.id.clone()));
        }
        let color = status_color(sess.status, d);
        let live = &sess.live;
        d.p.circle_filled(Pos2::new(r.left() + 12.0, r.top() + 14.0), 4.0, color);
        let clock_s = live.elapsed_secs().map(clock).unwrap_or_default();
        let right = text(&d.p, Pos2::new(r.right() - 10.0, r.top() + 14.0), Align2::RIGHT_CENTER, &clock_s, font(12.5, true), d.t.fg);
        let title = if sess.title.is_empty() { sess.project.clone() } else { sess.title.clone() };
        runs(
            &d.p,
            Pos2::new(r.left() + 24.0, r.top() + 6.0),
            &[(&sess.project, font(12.0, true), d.t.fg), (&format!("  {title}"), font(11.5, false), d.t.muted_fg)],
            right.left() - r.left() - 34.0,
        );
        let line = if sess.needs_you() {
            if sess.detail.is_empty() { sess.status.label().to_string() } else { sess.detail.clone() }
        } else if let Some(a) = live.now_act().filter(|_| live.is_working) {
            format!("{} {}", a.verb, a.target)
        } else {
            sess.status.label().to_string()
        };
        let bar_w = (r.width() * 0.28).min(160.0);
        let bar_r = Rect::from_min_size(Pos2::new(r.right() - 10.0 - bar_w, r.bottom() - 13.0), Vec2::new(bar_w, 4.0));
        let f = d.m.spring("ov-f", track::fraction(live), 30.0);
        super::widgets::bar(&d.p, bar_r, f, d.accent, d.t.muted);
        super::widgets::label(&d.p, r.left() + 24.0, r.bottom() - 11.0, &line, font(11.0, false), if sess.needs_you() { color } else { d.t.muted_fg }, bar_r.left() - r.left() - 34.0);
        super::widgets::icon(&d.p, Pos2::new(r.left() + 12.0, r.bottom() - 11.0), source_icon(sess.source), 10.0, d.t.muted_fg);
    }
    d.m.scope.clear();
    click
}

/// Page dots along the bottom edge: a grid for the overview, then one dot per
/// session in its status colour; the current page is a wider pill.
pub fn dots(d: &mut Draw, rect: Rect, pages: &[(Option<Status>, bool)], current: usize, follow: bool) -> Option<usize> {
    if pages.len() < 2 {
        return None;
    }
    let y = rect.bottom() - 9.0;
    let gap = 12.0;
    let total = gap * (pages.len() - 1) as f32 + 10.0;
    let mut x = rect.center().x - total / 2.0;
    let mut clicked = None;
    for (i, (status, _)) in pages.iter().enumerate() {
        let on = i == current;
        let w = d.m.spring(&format!("dot-{i}"), if on { 16.0 } else { 6.0 }, 260.0);
        let color = match status {
            None => d.t.muted_fg,
            Some(st) => status_color(*st, d),
        };
        let r = Rect::from_center_size(Pos2::new(x + w / 2.0, y), Vec2::new(w, 6.0));
        let hit = r.expand2(Vec2::new(4.0, 6.0));
        if row_hover(d, hit, &format!("dot-{i}")).clicked() && !d.preview {
            clicked = Some(i);
        }
        if status.is_none() {
            // The overview's mark: a small grid.
            for k in 0..4 {
                let c = Pos2::new(r.center().x - 2.0 + (k % 2) as f32 * 4.0, y - 2.0 + (k / 2) as f32 * 4.0);
                d.p.rect_filled(Rect::from_center_size(c, Vec2::splat(2.6)), 0, if on { d.t.fg } else { color });
            }
        } else {
            d.p.rect_filled(r, CornerRadius::same(3), if on { color } else { color.gamma_multiply(0.55) });
        }
        x += w + gap - 6.0;
    }
    if !follow {
        super::widgets::icon(&d.p, Pos2::new(rect.center().x + total / 2.0 + 14.0, y), LucideIcon::Pin, 10.0, d.t.muted_fg);
    }
    let _ = Stroke::NONE;
    clicked
}
