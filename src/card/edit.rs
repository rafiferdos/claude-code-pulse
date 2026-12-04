//! Editing the layout on the card itself: drag a component onto another to
//! swap, onto an edge to place it beside, onto the tray to remove; drag the
//! tray's chips in; drag the gaps between rows and cells to resize; click a
//! number to make that component the most important (right-click: least).

use eframe::egui::{Align2, Color32, CornerRadius, CursorIcon, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use lucide_icons::Icon as LucideIcon;

use super::theme::{font, mix, R_MD};
use super::widgets::{icon, label, text, text_width, Draw};
use crate::layout::catalog::info;
use crate::layout::edit::{self as ops, Side, Slot};
use crate::layout::model::{Comp, TierLayout};

#[derive(Clone, Copy)]
enum Source {
    Slot(Slot),
    Tray(Comp),
    Row { row: usize, h0: f32 },
    Col { row: usize, col: usize, widths: (f32, f32) },
}

struct Drag {
    src: Source,
    start: Pos2,
    /// The layout when the drag began, so resizing is relative to it.
    base: TierLayout,
}

#[derive(Default)]
pub struct Editor {
    pub on: bool,
    pub undo: Vec<TierLayout>,
    /// The set (live or idle) and tier the undo steps belong to.
    pub at: Option<(bool, crate::layout::model::TierId)>,
    drag: Option<Drag>,
    tray_from: usize,
}

/// What the person did this frame.
pub enum Change {
    /// The layout to show and save (pushes undo when `step` is true).
    Layout { layout: TierLayout, step: bool },
    Undo,
    Reset,
    Done,
}

/// What the page drew where, recorded by the renderer.
#[derive(Default, Clone)]
pub struct Drawn {
    pub slots: Vec<(Slot, Rect)>,
    pub rows: Vec<(usize, Rect)>,
    pub cells: Vec<((usize, usize), Rect)>,
}

const TRAY_H: f32 = 46.0;
const BAR_H: f32 = 30.0;

fn side_of(r: Rect, p: Pos2, from_tray: bool) -> Side {
    let (fx, fy) = ((p.x - r.left()) / r.width().max(1.0), (p.y - r.top()) / r.height().max(1.0));
    let edge = 0.24;
    if fx < edge && fx <= fy.min(1.0 - fy) {
        Side::Left
    } else if fx > 1.0 - edge && 1.0 - fx <= fy.min(1.0 - fy) {
        Side::Right
    } else if fy < edge {
        Side::Top
    } else if fy > 1.0 - edge {
        Side::Bottom
    } else if from_tray {
        // A new row: stacked into a full cell it could be squeezed out.
        Side::Bottom
    } else {
        Side::Swap
    }
}

/// The part of `r` a drop on `side` lights up.
fn zone(r: Rect, side: Side) -> Rect {
    match side {
        Side::Left => Rect::from_min_max(r.min, Pos2::new(r.left() + r.width() * 0.3, r.bottom())),
        Side::Right => Rect::from_min_max(Pos2::new(r.right() - r.width() * 0.3, r.top()), r.max),
        Side::Top => Rect::from_min_max(r.min, Pos2::new(r.right(), r.top() + r.height() * 0.3)),
        Side::Bottom => Rect::from_min_max(Pos2::new(r.left(), r.bottom() - r.height() * 0.3), r.max),
        Side::Into | Side::Swap => r.shrink(3.0),
    }
}

fn chip(d: &Draw, center: Pos2, c: Comp, strong: bool) -> Rect {
    let meta = info(c);
    let w = text_width(&d.p, meta.name, font(12.0, true)) + 34.0;
    let r = Rect::from_center_size(center, Vec2::new(w, 26.0));
    d.p.rect_filled(r, CornerRadius::same(13), if strong { d.accent } else { d.t.muted });
    let fg = if strong { Color32::WHITE } else { d.t.fg };
    icon(&d.p, Pos2::new(r.left() + 14.0, r.center().y), meta.icon, 12.0, fg);
    text(&d.p, Pos2::new(r.left() + 25.0, r.center().y), Align2::LEFT_CENTER, meta.name, font(12.0, true), fg);
    r
}

fn bar_button(d: &mut Draw, right: f32, y: f32, key: &str, glyph: LucideIcon, label_text: &str, strong: bool) -> (f32, bool) {
    let w = text_width(&d.p, label_text, font(12.0, true)) + 32.0;
    let r = Rect::from_min_size(Pos2::new(right - w, y - 11.0), Vec2::new(w, 22.0));
    let resp = d.ui.interact(r, d.id(key), Sense::click());
    let hover = resp.hovered();
    let fill = if strong { d.accent } else if hover { d.t.muted } else { mix(d.t.surface, d.t.muted, 0.5) };
    d.p.rect_filled(r, CornerRadius::same(11), fill);
    let fg = if strong { Color32::WHITE } else { d.t.fg };
    icon(&d.p, Pos2::new(r.left() + 13.0, y), glyph, 12.0, fg);
    text(&d.p, Pos2::new(r.left() + 23.0, y), Align2::LEFT_CENTER, label_text, font(12.0, true), fg);
    if hover {
        d.ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    (r.left() - 6.0, resp.clicked())
}

impl Editor {
    /// Draws the edit overlay over a page drawn with `layout`.
    pub fn overlay(&mut self, d: &mut Draw, rect: Rect, layout: &TierLayout, palette: &[Comp], drawn: &Drawn, title: &str) -> Option<Change> {
        let mut change = None;
        super::hit::hot(rect);
        let pointer = d.ui.ctx().pointer_latest_pos();
        let released = d.ui.ctx().input(|i| i.pointer.any_released());

        // Every component, outlined, with its name and its rank.
        d.p.rect_filled(rect, 0, d.t.surface.gamma_multiply(0.35));
        let ordered = layout.ordered();
        for (slot, r) in &drawn.slots {
            let Some(c) = ops::get(layout, *slot) else { continue };
            let resp = d.ui.interact(*r, d.id(&format!("edit-{}-{}-{}", slot.row, slot.cell, slot.item)), Sense::click_and_drag());
            let dragging_me = matches!(self.drag.as_ref().map(|x| x.src), Some(Source::Slot(s)) if s == *slot);
            let hover = resp.hovered() && self.drag.is_none();
            d.p.rect_filled(*r, CornerRadius::same(R_MD), d.accent.gamma_multiply(if dragging_me { 0.18 } else if hover { 0.10 } else { 0.04 }));
            d.p.rect_stroke(*r, CornerRadius::same(R_MD), Stroke::new(if hover { 2.0 } else { 1.2 }, d.accent.gamma_multiply(0.75)), StrokeKind::Inside);
            let name = info(c).name;
            let tag = Rect::from_min_size(r.min + Vec2::new(6.0, 6.0), Vec2::new(text_width(&d.p, name, font(11.0, true)) + 26.0, 20.0));
            if tag.width() < r.width() - 30.0 {
                d.p.rect_filled(tag, CornerRadius::same(10), d.t.surface);
                icon(&d.p, Pos2::new(tag.left() + 11.0, tag.center().y), LucideIcon::GripVertical, 11.0, d.t.muted_fg);
                text(&d.p, Pos2::new(tag.left() + 20.0, tag.center().y), Align2::LEFT_CENTER, name, font(11.0, true), d.t.fg);
            }
            // Priority badge: click to make it the most important, right-click the least.
            let rank = ordered.iter().position(|x| *x == c).unwrap_or(0) + 1;
            let badge = Rect::from_center_size(Pos2::new(r.right() - 14.0, r.top() + 15.0), Vec2::splat(20.0));
            let b = d.ui.interact(badge, d.id(&format!("rank-{}-{}-{}", slot.row, slot.cell, slot.item)), Sense::click()).on_hover_text("Priority: what stays when the card gets smaller.\nClick: most important · Right-click: least");
            d.p.circle_filled(badge.center(), 10.0, if b.hovered() { d.accent } else { d.t.fg });
            text(&d.p, badge.center(), Align2::CENTER_CENTER, &rank.to_string(), font(11.0, true), if b.hovered() { Color32::WHITE } else { d.t.surface });
            if b.clicked() || b.secondary_clicked() {
                let mut l = layout.clone();
                self.remember(layout);
                ops::rank_to(&mut l, c, b.clicked());
                change = Some(Change::Layout { layout: l, step: true });
            }
            if resp.hovered() && self.drag.is_none() {
                d.ui.ctx().set_cursor_icon(CursorIcon::Grab);
            }
            if resp.drag_started() {
                self.drag = Some(Drag { src: Source::Slot(*slot), start: pointer.unwrap_or(r.center()), base: layout.clone() });
            }
        }

        // Gaps between rows and between cells resize them.
        for pair in drawn.rows.windows(2) {
            let (row, above) = pair[0];
            let below = pair[1].1;
            let mid = (above.bottom() + below.top()) / 2.0;
            let handle = Rect::from_center_size(Pos2::new(rect.center().x, mid), Vec2::new(rect.width() - 40.0, (below.top() - above.bottom()).max(6.0)));
            let resp = d.ui.interact(handle, d.id(&format!("row-split-{row}")), Sense::drag());
            if resp.hovered() || resp.dragged() {
                d.ui.ctx().set_cursor_icon(CursorIcon::ResizeVertical);
                d.p.rect_filled(Rect::from_center_size(handle.center(), Vec2::new(36.0, 4.0)), CornerRadius::same(2), d.accent);
            }
            if resp.drag_started() {
                self.remember(layout);
                self.drag = Some(Drag { src: Source::Row { row, h0: above.height() }, start: pointer.unwrap_or(handle.center()), base: layout.clone() });
            }
        }
        for pair in drawn.cells.windows(2) {
            let ((row, col), left) = pair[0];
            let ((row2, _), right) = pair[1];
            if row != row2 {
                continue;
            }
            let handle = Rect::from_min_max(Pos2::new(left.right(), left.top() + 10.0), Pos2::new(right.left().max(left.right() + 6.0), left.bottom() - 10.0));
            let resp = d.ui.interact(handle.expand2(Vec2::new(2.0, 0.0)), d.id(&format!("col-split-{row}-{col}")), Sense::drag());
            if resp.hovered() || resp.dragged() {
                d.ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
                d.p.rect_filled(Rect::from_center_size(handle.center(), Vec2::new(4.0, 36.0)), CornerRadius::same(2), d.accent);
            }
            if resp.drag_started() {
                self.remember(layout);
                self.drag = Some(Drag { src: Source::Col { row, col, widths: (left.width(), right.width()) }, start: pointer.unwrap_or(handle.center()), base: layout.clone() });
            }
        }

        // The top bar: what this is and the way out.
        let bar = Rect::from_min_size(rect.min, Vec2::new(rect.width(), BAR_H));
        d.p.rect_filled(bar, 0, d.t.surface);
        d.p.line_segment([bar.left_bottom(), bar.right_bottom()], Stroke::new(1.0, d.t.muted));
        let y = bar.center().y;
        icon(&d.p, Pos2::new(bar.left() + 14.0, y), LucideIcon::LayoutDashboard, 13.0, d.accent);
        let (mut right, done) = bar_button(d, bar.right() - 8.0, y, "edit-done", LucideIcon::Check, "Done", true);
        let (r2, reset) = bar_button(d, right, y, "edit-reset", LucideIcon::RotateCcw, "Reset", false);
        right = r2;
        let mut undo = false;
        if !self.undo.is_empty() {
            let (r3, u) = bar_button(d, right, y, "edit-undo", LucideIcon::Undo, "Undo", false);
            right = r3;
            undo = u;
        }
        label(&d.p, bar.left() + 26.0, y, title, font(12.0, true), d.t.fg, right - bar.left() - 34.0);
        if done {
            change = Some(Change::Done);
        } else if reset {
            change = Some(Change::Reset);
        } else if undo {
            change = Some(Change::Undo);
        }

        // The tray: components not on the card yet; drop one here to remove it.
        let tray = Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - TRAY_H), rect.max);
        let over_tray = pointer.is_some_and(|p| tray.contains(p));
        let removing = over_tray && matches!(self.drag.as_ref().map(|x| x.src), Some(Source::Slot(_)));
        d.p.rect_filled(tray, 0, if removing { mix(d.t.surface, d.t.destructive, 0.25) } else { d.t.surface });
        d.p.line_segment([tray.left_top(), tray.right_top()], Stroke::new(1.0, d.t.muted));
        if removing {
            icon(&d.p, Pos2::new(tray.center().x - 60.0, tray.center().y), LucideIcon::Trash, 14.0, d.t.destructive);
            text(&d.p, Pos2::new(tray.center().x - 48.0, tray.center().y), Align2::LEFT_CENTER, "Drop to remove", font(12.5, true), d.t.destructive);
        } else {
            let unused: Vec<Comp> = palette.iter().copied().filter(|c| !layout.items().contains(c)).collect();
            if d.ui.rect_contains_pointer(tray) {
                let scroll = d.ui.ctx().input(|i| i.smooth_scroll_delta.x + i.smooth_scroll_delta.y);
                if scroll < -1.0 {
                    self.tray_from = (self.tray_from + 1).min(unused.len().saturating_sub(1));
                } else if scroll > 1.0 {
                    self.tray_from = self.tray_from.saturating_sub(1);
                }
            }
            self.tray_from = self.tray_from.min(unused.len().saturating_sub(1));
            let mut x = tray.left() + 10.0;
            if self.tray_from > 0 {
                text(&d.p, Pos2::new(x, tray.center().y), Align2::LEFT_CENTER, "‹", font(16.0, true), d.t.muted_fg);
                x += 14.0;
            }
            for c in unused.iter().skip(self.tray_from) {
                let w = text_width(&d.p, info(*c).name, font(12.0, true)) + 34.0;
                if x + w > tray.right() - 20.0 {
                    text(&d.p, Pos2::new(tray.right() - 10.0, tray.center().y), Align2::RIGHT_CENTER, "›", font(16.0, true), d.t.muted_fg);
                    break;
                }
                let r = chip(d, Pos2::new(x + w / 2.0, tray.center().y), *c, false);
                let resp = d.ui.interact(r, d.id(&format!("tray-{c:?}")), Sense::drag()).on_hover_text(info(*c).about);
                if resp.hovered() {
                    d.ui.ctx().set_cursor_icon(CursorIcon::Grab);
                }
                if resp.drag_started() {
                    self.drag = Some(Drag { src: Source::Tray(*c), start: pointer.unwrap_or(r.center()), base: layout.clone() });
                }
                x += w + 6.0;
            }
            if unused.is_empty() {
                label(&d.p, tray.left() + 12.0, tray.center().y, "Everything is on the card. Drag one here to remove it.", font(12.0, false), d.t.muted_fg, tray.width() - 24.0);
            }
        }

        // While dragging: where it would go, and what happens on release.
        let mut keep_undo = false;
        if let (Some(drag), Some(p)) = (self.drag.as_ref(), pointer) {
            let delta = p - drag.start;
            match drag.src {
                Source::Row { row, h0 } => {
                    let mut l = drag.base.clone();
                    ops::resize_row(&mut l, row, delta.y, h0);
                    change = Some(Change::Layout { layout: l, step: false });
                }
                Source::Col { row, col, widths } => {
                    let mut l = drag.base.clone();
                    ops::resize_col(&mut l, row, col, delta.x, widths);
                    change = Some(Change::Layout { layout: l, step: false });
                }
                Source::Slot(_) | Source::Tray(_) => {
                    let from_tray = matches!(drag.src, Source::Tray(_));
                    let target = drawn.slots.iter().find(|(_, r)| r.contains(p)).copied();
                    if let Some((to, r)) = target.filter(|_| !over_tray) {
                        let side = side_of(r, p, from_tray);
                        d.p.rect_filled(zone(r, side), CornerRadius::same(R_MD), d.accent.gamma_multiply(0.28));
                        d.p.rect_stroke(zone(r, side), CornerRadius::same(R_MD), Stroke::new(2.0, d.accent), StrokeKind::Inside);
                        if released {
                            let mut l = layout.clone();
                            let moved = match drag.src {
                                Source::Slot(from) => ops::get(layout, from),
                                Source::Tray(c) => Some(c),
                                _ => None,
                            };
                            let ok = match drag.src {
                                Source::Slot(from) => ops::move_item(&mut l, from, to, side),
                                Source::Tray(c) => ops::insert(&mut l, c, to, side),
                                _ => false,
                            };
                            if let (true, Some(c), Some(target)) = (ok && side != Side::Swap, moved, ops::get(layout, to)) {
                                ops::rank_after(&mut l, c, target);
                            }
                            if ok {
                                keep_undo = true;
                                change = Some(Change::Layout { layout: l, step: true });
                            }
                        }
                    } else if released && removing {
                        if let Source::Slot(from) = drag.src {
                            let mut l = layout.clone();
                            keep_undo = true;
                            ops::remove(&mut l, from);
                            change = Some(Change::Layout { layout: l, step: true });
                        }
                    } else if released && drawn.slots.is_empty() && !over_tray {
                        if let Source::Tray(c) = drag.src {
                            let mut l = layout.clone();
                            keep_undo = true;
                            ops::insert(&mut l, c, Slot { row: 0, cell: 0, item: 0 }, Side::Bottom);
                            change = Some(Change::Layout { layout: l, step: true });
                        }
                    }
                    let c = match drag.src {
                        Source::Slot(s) => ops::get(layout, s),
                        Source::Tray(c) => Some(c),
                        _ => None,
                    };
                    if let Some(c) = c {
                        chip(d, p + Vec2::new(0.0, -18.0), c, true);
                    }
                    d.ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                }
            }
        }
        if keep_undo {
            self.remember(layout);
        }
        if released {
            // A resize ends as one undo step.
            if let Some(Drag { src: Source::Row { .. } | Source::Col { .. }, .. }) = self.drag {
                if let Some(Change::Layout { layout, .. }) = change.take() {
                    change = Some(Change::Layout { layout, step: true });
                }
            }
            self.drag = None;
        }
        change
    }

    fn remember(&mut self, layout: &TierLayout) {
        self.undo.push(layout.clone());
        if self.undo.len() > 20 {
            self.undo.remove(0);
        }
    }

    /// The room the overlay's bar and tray take from the page.
    pub fn insets() -> (f32, f32) {
        (BAR_H, TRAY_H)
    }
}
