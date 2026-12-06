//! The window's own controls: the hover toolbar and the
//! "Claude needs you" banner.

use eframe::egui::{Align2, CornerRadius, CursorIcon, Pos2, Rect, Sense, Vec2};
use lucide_icons::Icon as LucideIcon;

use super::{badge, ghost, icon, label, row_hover, runs, text, text_width, Draw};
use crate::layout::model::TierId;
use crate::layout::suggest::{Lane, Suggestion};
use crate::data::model::Session;
use crate::card::theme::{font, WARN};
use crate::config::WindowMode;
use crate::data::model::Status as TaskStatus;

pub enum ToolbarAction {
    Views,
    Pin,
    Mode,
    Layout,
    Resize,
    Open,
    Close,
}

/// Ghost buttons in the top-right corner; they fade in while the pointer is
/// over the card.
pub fn toolbar(d: &mut Draw, rect: Rect, hovered: bool, pinned: bool, mode: WindowMode, expanded: bool, views: Option<bool>) -> Option<ToolbarAction> {
    let shown = d.m.spring("toolbar", if hovered { 1.0 } else { 0.0 }, 300.0);
    if shown < 0.02 {
        return None;
    }
    let mode_icon = match mode {
        WindowMode::OnTop => LucideIcon::Layers,
        WindowMode::Normal => LucideIcon::AppWindow,
        WindowMode::Desktop => LucideIcon::Monitor,
    };
    let mode_tip = format!("{} (click to change)", mode.label());
    // Suggested views: only on a session's page (`Some(open)`).
    let views = views.map(|open| (ToolbarAction::Views, LucideIcon::Sparkles, "Suggested views".to_string(), open));
    let buttons: Vec<_> = views.into_iter().chain([
        (ToolbarAction::Pin, if pinned { LucideIcon::PinOff } else { LucideIcon::Pin }, if pinned { "Unpin (close when you're back)" } else { "Keep open" }.to_string(), pinned),
        (ToolbarAction::Mode, mode_icon, mode_tip, mode != WindowMode::OnTop),
        (ToolbarAction::Layout, LucideIcon::LayoutDashboard, "Edit layout".to_string(), false),
        (ToolbarAction::Resize, if expanded { LucideIcon::Shrink } else { LucideIcon::Expand }, if expanded { "Compact" } else { "Expand" }.to_string(), false),
        (ToolbarAction::Open, LucideIcon::ExternalLink, "Open session".to_string(), false),
        (ToolbarAction::Close, LucideIcon::X, "Close".to_string(), false),
    ]).collect();
    let size = 24.0;
    let gap = 2.0;
    let total = buttons.len() as f32 * (size + gap) - gap;
    let bar = Rect::from_min_size(Pos2::new(rect.right() - total - 4.0, rect.top()), Vec2::new(total + 8.0, size + 8.0));
    let mut p = d.p.clone();
    p.multiply_opacity(shown);
    if !crate::card::glass::surface(&p, bar, 10.0, d.t.surface, crate::card::glass::Kind::Panel) {
        p.rect_filled(bar, CornerRadius::same(10), d.t.surface.gamma_multiply(0.92));
    }
    let saved = std::mem::replace(&mut d.p, p);
    let mut clicked = None;
    for (i, (action, glyph, tip, on)) in buttons.into_iter().enumerate() {
        let r = Rect::from_min_size(Pos2::new(bar.left() + 4.0 + i as f32 * (size + gap), bar.top() + 4.0), Vec2::splat(size));
        if ghost(d, r, &format!("tb-{i}"), glyph, &tip, on).clicked() {
            clicked = Some(action);
        }
    }
    d.p = saved;
    clicked
}

/// A strip across the top when a session waits for permission or an answer.
/// Returns true when it was clicked.
pub fn attention(d: &mut Draw, rect: Rect, session: &Session) -> bool {
    let response = d.ui.interact(rect, d.id("attention"), Sense::click());
    crate::card::hit::hot(rect);
    if response.hovered() {
        d.ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let color = if session.status == TaskStatus::Permission { d.t.destructive } else { WARN };
    let pulse = if d.m.enabled { (d.m.now * 2.6).sin() * 0.5 + 0.5 } else { 0.5 };
    d.p.rect_filled(rect, CornerRadius::same(8), color.gamma_multiply(0.14 + 0.10 * pulse));
    let glyph = if session.status == TaskStatus::Permission { LucideIcon::ShieldAlert } else { LucideIcon::MessageCircleQuestion };
    let mid = rect.center().y;
    icon(&d.p, Pos2::new(rect.left() + 14.0, mid), glyph, 14.0, color);
    let go = text(&d.p, Pos2::new(rect.right() - 10.0, mid), Align2::RIGHT_CENTER, "Open", font(11.5, true), color);
    let what = if session.detail.is_empty() { session.status.label().to_string() } else { session.detail.clone() };
    let what = if session.title.is_empty() { what } else { format!("{what} · {}", session.title) };
    runs(
        &d.p,
        Pos2::new(rect.left() + 28.0, mid - 8.0),
        &[("Claude needs you", font(12.0, true), color), (&format!("  {} · {what}", session.project), font(11.5, false), d.t.fg)],
        go.left() - rect.left() - 40.0,
    );
    response.clicked()
}

/// What was chosen in the views popover.
pub enum ViewPick {
    /// One of the suggestions, by index.
    Pick(usize),
    /// Back to the automatic choice.
    Auto,
}

/// The suggested views for this session, under the toolbar: one row each
/// (style, name, why, the size it wants), then "Auto".
pub fn views(d: &mut Draw, card: Rect, items: &[Suggestion], active: Option<&str>, tier: TierId) -> Option<ViewPick> {
    let shown = d.m.spring("views", 1.0, 260.0);
    // A short card gets one-line rows and no heading, so every choice fits.
    let rows = items.len() as f32 + 1.0;
    let top = card.top() + 42.0;
    let room = card.bottom() - top - 6.0;
    let tight = room < rows * 40.0 + 34.0;
    let head = if tight { 6.0 } else { 30.0 };
    let row_h = if tight { ((room - head - 4.0) / rows).clamp(18.0, 40.0) } else { 40.0 };
    let w = (card.width() - 16.0).min(320.0);
    let h = row_h * rows + head + 4.0;
    let rect = Rect::from_min_size(Pos2::new(card.right() - w - 8.0, top - (1.0 - shown) * 6.0), Vec2::new(w, h));
    let mut p = d.p.clone();
    p.multiply_opacity(shown);
    let saved = std::mem::replace(&mut d.p, p);
    crate::card::hit::hot(rect);
    d.p.rect_filled(rect.expand(1.0), CornerRadius::same(11), d.t.ring.gamma_multiply(0.35));
    if !crate::card::glass::surface(&d.p, rect, 10.0, d.t.surface, crate::card::glass::Kind::Panel) {
        d.p.rect_filled(rect, CornerRadius::same(10), d.t.surface);
    }
    if !tight {
        text(&d.p, Pos2::new(rect.left() + 12.0, rect.top() + 16.0), Align2::LEFT_CENTER, "Suggested for this session", font(11.0, true), d.t.muted_fg);
    }
    let mut picked = None;
    let mut y = rect.top() + head;
    for (i, s) in items.iter().enumerate() {
        let row = Rect::from_min_size(Pos2::new(rect.left() + 6.0, y), Vec2::new(rect.width() - 12.0, row_h - 4.0));
        if row_hover(d, row, &format!("view-{i}")).clicked() {
            picked = Some(ViewPick::Pick(i));
        }
        let (glyph, tone) = match s.lane {
            Lane::Productive => (LucideIcon::Target, d.accent),
            Lane::Animated => (LucideIcon::Sparkles, WARN),
            Lane::Data => (LucideIcon::ChartBar, d.t.chart[1]),
        };
        icon(&d.p, Pos2::new(row.left() + 12.0, row.center().y), glyph, 15.0, tone);
        let fits = tier >= s.tier;
        let chip = if fits { "fits".to_string() } else { format!("→ {}", s.tier.label()) };
        let chip_w = text_width(&d.p, &chip, font(10.5, true)) + 12.0;
        let chip_r = badge(&d.p, Pos2::new(row.right() - 8.0 - chip_w, row.center().y), &chip, if fits { d.t.muted_fg } else { tone }, d.t.muted);
        let room = chip_r.left() - row.left() - 48.0;
        if row_h >= 34.0 {
            label(&d.p, row.left() + 28.0, row.top() + 11.0, s.preset, font(12.5, true), d.t.fg, room);
            label(&d.p, row.left() + 28.0, row.top() + 26.0, &s.why, font(11.0, false), d.t.muted_fg, room);
        } else {
            label(&d.p, row.left() + 28.0, row.center().y, s.preset, font(12.0, true), d.t.fg, room);
        }
        if active == Some(s.preset) {
            icon(&d.p, Pos2::new(chip_r.left() - 12.0, row.center().y), LucideIcon::Check, 13.0, d.accent);
        }
        y += row_h;
    }
    {
        let row = Rect::from_min_size(Pos2::new(rect.left() + 6.0, y), Vec2::new(rect.width() - 12.0, row_h - 4.0));
        if row_hover(d, row, "view-auto").clicked() {
            picked = Some(ViewPick::Auto);
        }
        icon(&d.p, Pos2::new(row.left() + 12.0, row.center().y), LucideIcon::Wand, 14.0, d.t.muted_fg);
        label(&d.p, row.left() + 28.0, row.center().y, "Auto: choose for me", font(12.0, false), d.t.fg, row.width() - 60.0);
        if active.is_none() {
            icon(&d.p, Pos2::new(row.right() - 14.0, row.center().y), LucideIcon::Check, 13.0, d.accent);
        }
    }
    d.p = saved;
    picked
}
