//! The hot corner: the card tucked into a screen corner as a small tab. Resting
//! the pointer in the corner (or on the tab) brings the whole card out; Esc or
//! moving away tucks it back. A session that needs you makes the tab knock.

use std::time::{Duration, Instant};

use eframe::egui::{Align2, CornerRadius, Pos2, Rect, Vec2};
use lucide_icons::Icon as LucideIcon;
use windows::Win32::Foundation::RECT;

use super::theme::font;
use super::widgets::{icon, text, Draw};
use crate::config::{Corner, DockSize};
use crate::data::model::Status;
use crate::data::Snapshot;

/// Card sizes in points.
pub const SMALL: [f32; 2] = [380.0, 168.0];
pub const MEDIUM: [f32; 2] = [460.0, 250.0];
pub const LARGE: [f32; 2] = [650.0, 380.0];
/// Tab sizes in points: resting, and when a session needs you.
pub const TAB: [f32; 2] = [10.0, 64.0];
pub const TAB_ASK: [f32; 2] = [34.0, 72.0];
/// How far the card slides toward the screen edge as it fades (points).
pub const SLIDE: f32 = 36.0;
/// How far a knock pushes the tab out (points).
pub const KNOCK: f32 = 8.0;
const KNOCK_SECS: f32 = 0.9;

fn left(c: Corner) -> bool {
    matches!(c, Corner::TopLeft | Corner::BottomLeft)
}

fn top(c: Corner) -> bool {
    matches!(c, Corner::TopLeft | Corner::TopRight)
}

/// Sign of "away from the corner's side edge" along x.
pub fn inward(c: Corner) -> i32 {
    if left(c) { 1 } else { -1 }
}

/// The card's rect at `corner` of `work`, `margin` px in from both edges.
pub fn card_rect(c: Corner, work: RECT, size: [i32; 2], margin: i32) -> [i32; 4] {
    let w = size[0].min(work.right - work.left - 2 * margin).max(1);
    let h = size[1].min(work.bottom - work.top - 2 * margin).max(1);
    let x = if left(c) { work.left + margin } else { work.right - margin - w };
    let y = if top(c) { work.top + margin } else { work.bottom - margin - h };
    [x, y, w, h]
}

/// The tab's rect: flush with the corner's side edge, `inset` px from the corner.
pub fn tab_rect(c: Corner, work: RECT, size: [i32; 2], inset: i32) -> [i32; 4] {
    let x = if left(c) { work.left } else { work.right - size[0] };
    let y = if top(c) { work.top + inset } else { work.bottom - inset - size[1] };
    [x, y, size[0], size[1]]
}

/// The pointer rests in `corner` of `monitor` (within `zone` px of both edges).
pub fn in_corner(c: Corner, monitor: RECT, p: [i32; 2], zone: i32) -> bool {
    let inside = p[0] >= monitor.left && p[0] < monitor.right && p[1] >= monitor.top && p[1] < monitor.bottom;
    let x = if left(c) { p[0] < monitor.left + zone } else { p[0] >= monitor.right - zone };
    let y = if top(c) { p[1] < monitor.top + zone } else { p[1] >= monitor.bottom - zone };
    c != Corner::Off && inside && x && y
}

/// How far out a knock is `secs` after it began (0..=1): three taps, each a
/// little softer, then still.
pub fn knock(secs: f32) -> f32 {
    if !(0.0..KNOCK_SECS).contains(&secs) {
        return 0.0;
    }
    let phase = (secs / (KNOCK_SECS / 3.0)).fract();
    (phase * std::f32::consts::PI).sin().powi(2) * (1.0 - secs / KNOCK_SECS * 0.4)
}

/// The size to come out at.
pub fn class(choice: DockSize, needs_you: bool, working: bool, expanded: bool) -> DockSize {
    match choice {
        DockSize::Smart if needs_you || expanded => DockSize::Large,
        DockSize::Smart if working => DockSize::Medium,
        DockSize::Smart => DockSize::Small,
        fixed => fixed,
    }
}

pub fn points(size: DockSize) -> [f32; 2] {
    match size {
        DockSize::Small => SMALL,
        DockSize::Medium | DockSize::Smart => MEDIUM,
        DockSize::Large => LARGE,
    }
}

fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

/// What the dock reads each frame.
pub struct Frame {
    pub cursor: Option<[i32; 2]>,
    /// Moving this far (physical px) after coming out without touching the card counts as leaving.
    pub reach: i32,
    pub hold: f32,
    /// The pointer is over the window (card or tab).
    pub on_window: bool,
    /// A drag, the layout editor or a held button: stay as is.
    pub busy: bool,
    pub esc: bool,
    /// A fullscreen app: the tab is hidden and the corner does nothing.
    pub hidden: bool,
    pub dt: f32,
    pub motion: bool,
}

#[derive(Default)]
pub struct Dock {
    /// Wanted: out (true) or tucked.
    pub out: bool,
    /// 0 tucked .. 1 out, animated toward `out`.
    t: f32,
    /// The tab fading in after the card went back.
    tab_t: f32,
    resting_since: Option<Instant>,
    away_since: Option<Instant>,
    entered: bool,
    opened_at: Option<[i32; 2]>,
    knock_at: Option<Instant>,
}

impl Dock {
    pub fn come_out(&mut self, cursor: Option<[i32; 2]>) {
        self.out = true;
        self.entered = false;
        self.opened_at = cursor;
        self.away_since = None;
        self.resting_since = None;
        self.knock_at = None;
    }

    pub fn tuck(&mut self) {
        self.out = false;
        self.away_since = None;
        self.resting_since = None;
        self.entered = false;
    }

    pub fn knock(&mut self) {
        if !self.out {
            self.knock_at = Some(Instant::now());
        }
    }

    /// The window is the tab (not the card) right now.
    pub fn tucked(&self) -> bool {
        !self.out && self.t <= 0.0
    }

    /// Window opacity for this frame (0..=1).
    pub fn fade(&self) -> f32 {
        if self.tucked() { self.tab_t } else { ease_out(self.t) }
    }

    /// How far (points) the card sits toward the edge while it slides.
    pub fn slide(&self) -> f32 {
        (1.0 - ease_out(self.t)) * SLIDE
    }

    /// Knock offset in points.
    pub fn knock_offset(&self) -> f32 {
        self.knock_at.map_or(0.0, |k| knock(k.elapsed().as_secs_f32()) * KNOCK)
    }

    pub fn animating(&self) -> bool {
        ((self.t > 0.0 || self.out) && self.t < 1.0) || (self.tucked() && self.tab_t < 1.0) || self.knock_at.is_some_and(|k| k.elapsed().as_secs_f32() < KNOCK_SECS)
    }

    pub fn tick(&mut self, f: &Frame) {
        let now = Instant::now();
        if self.out {
            if f.on_window {
                self.entered = true;
                self.away_since = None;
            }
            if f.esc && !f.busy {
                self.tuck();
            } else if !f.on_window && !f.busy {
                let moved = match (self.opened_at, f.cursor) {
                    (Some(a), Some(c)) => (a[0] - c[0]).abs().max((a[1] - c[1]).abs()) > f.reach,
                    _ => false,
                };
                if (self.entered || moved) && self.away_since.get_or_insert(now).elapsed() > Duration::from_millis(350) {
                    self.tuck();
                }
            } else if f.busy {
                self.away_since = None;
            }
        }
        let speed = if f.motion { f.dt / 0.2 } else { 1.0 };
        let goal = if self.out { 1.0 } else { 0.0 };
        self.t = if self.t < goal { (self.t + speed).min(goal) } else { (self.t - speed).max(goal) };
        self.tab_t = if self.tucked() { (self.tab_t + if f.motion { f.dt / 0.15 } else { 1.0 }).min(1.0) } else { 0.0 };
    }

    /// Counts the rest in the corner (or on the tab) and comes out after `hold`.
    pub fn rest(&mut self, resting: bool, f: &Frame) {
        if self.out || f.hidden || !resting {
            self.resting_since = None;
            return;
        }
        if self.resting_since.get_or_insert_with(Instant::now).elapsed().as_secs_f32() >= f.hold {
            self.come_out(f.cursor);
        }
    }
}

/// The tucked tab: a pill in the session's colour; when one needs you, its
/// sign and how many wait.
pub fn paint(d: &mut Draw, rect: Rect, snap: &Snapshot, knock: f32) {
    let waiting: Vec<_> = snap.sessions.iter().filter(|s| s.needs_you()).collect();
    let pulse = if d.m.enabled { (d.m.now * 2.6).sin() * 0.5 + 0.5 } else { 0.5 };
    let glow = pulse.max(knock / KNOCK);
    if let Some(s) = waiting.first() {
        let color = super::render::status_color(s.status, d);
        d.p.rect_filled(rect, CornerRadius::ZERO, color.gamma_multiply(0.14 + 0.16 * glow));
        let glyph = if s.status == Status::Permission { LucideIcon::ShieldAlert } else { LucideIcon::MessageCircleQuestion };
        let mid = Pos2::new(rect.center().x, rect.top() + rect.height() * 0.38);
        icon(&d.p, mid, glyph, 16.0, color);
        if waiting.len() > 1 {
            text(&d.p, Pos2::new(rect.center().x, rect.bottom() - 16.0), Align2::CENTER_CENTER, &waiting.len().to_string(), font(11.0, true), color);
        }
    } else {
        let working = snap.any_working();
        let color = if working { d.accent } else { d.t.muted_fg };
        let alpha = if working { 0.55 + 0.45 * pulse } else { 0.5 };
        let pill = Rect::from_center_size(rect.center(), Vec2::new((rect.width() - 6.0).max(2.0), rect.height() - 16.0));
        d.p.rect_filled(pill, CornerRadius::same(4), color.gamma_multiply(alpha));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: RECT = RECT { left: 0, top: 0, right: 1920, bottom: 1040 };
    const SCREEN: RECT = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };

    #[test]
    fn card_and_tab_sit_in_their_corner() {
        assert_eq!(card_rect(Corner::TopLeft, WORK, [400, 200], 10), [10, 10, 400, 200]);
        assert_eq!(card_rect(Corner::BottomRight, WORK, [400, 200], 10), [1510, 830, 400, 200]);
        assert_eq!(card_rect(Corner::TopRight, WORK, [5000, 5000], 10), [10, 10, 1900, 1020], "never larger than the work area");
        assert_eq!(tab_rect(Corner::TopLeft, WORK, [10, 64], 16), [0, 16, 10, 64]);
        assert_eq!(tab_rect(Corner::BottomRight, WORK, [10, 64], 16), [1910, 960, 10, 64]);
        assert_eq!(tab_rect(Corner::BottomLeft, WORK, [34, 72], 16), [0, 952, 34, 72]);
    }

    #[test]
    fn corner_zone_is_at_the_screen_corner() {
        assert!(in_corner(Corner::TopLeft, SCREEN, [0, 0], 6));
        assert!(in_corner(Corner::TopLeft, SCREEN, [5, 5], 6));
        assert!(!in_corner(Corner::TopLeft, SCREEN, [6, 0], 6));
        assert!(in_corner(Corner::BottomRight, SCREEN, [1919, 1079], 6));
        assert!(!in_corner(Corner::BottomRight, SCREEN, [1919, 1080], 6), "off this monitor");
        assert!(!in_corner(Corner::Off, SCREEN, [0, 0], 6));
    }

    #[test]
    fn knocks_three_times_then_rests() {
        assert_eq!(knock(0.0), 0.0);
        assert_eq!(knock(0.95), 0.0);
        assert_eq!(knock(-0.1), 0.0);
        let peaks: Vec<f32> = [0.15, 0.45, 0.75].iter().map(|&s| knock(s)).collect();
        assert!(peaks.iter().all(|&p| p > 0.5));
        assert!(peaks[0] > peaks[2], "each tap a little softer");
        assert!(knock(0.3) < 0.01, "back in between taps");
    }

    #[test]
    fn smart_size_follows_what_happens() {
        assert_eq!(class(DockSize::Smart, true, true, false), DockSize::Large);
        assert_eq!(class(DockSize::Smart, false, true, false), DockSize::Medium);
        assert_eq!(class(DockSize::Smart, false, false, false), DockSize::Small);
        assert_eq!(class(DockSize::Smart, false, false, true), DockSize::Large);
        assert_eq!(class(DockSize::Small, true, true, true), DockSize::Small);
    }

    fn frame(on_window: bool, cursor: [i32; 2], esc: bool) -> Frame {
        Frame { cursor: Some(cursor), reach: 40, hold: 0.0, on_window, busy: false, esc, hidden: false, dt: 1.0, motion: false }
    }

    #[test]
    fn comes_out_and_goes_back() {
        let mut d = Dock::default();
        d.tick(&frame(false, [500, 500], false));
        assert!(d.tucked() && d.fade() == 1.0);
        d.rest(true, &frame(false, [0, 0], false));
        assert!(d.out);
        d.tick(&frame(true, [20, 20], false));
        assert!(!d.tucked() && d.fade() == 1.0);
        d.tick(&frame(true, [20, 20], true));
        assert!(!d.out, "Esc tucks it");
        d.tick(&frame(false, [500, 500], false));
        assert!(d.tucked());
        // Out by hotkey: moving far without touching it tucks it after a moment.
        d.come_out(Some([500, 500]));
        d.tick(&frame(false, [505, 505], false));
        assert!(d.out, "a small wobble keeps it out");
    }
}
