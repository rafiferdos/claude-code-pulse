//! How the card behaves around other windows: z-order modes, stepping aside
//! for fullscreen apps, dodging what you're working on, popping over when a
//! session needs you, see-through on Ctrl + hover, and dimming when idle.

use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_LBUTTON};
use windows::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_QUIET_TIME, QUNS_RUNNING_D3D_FULL_SCREEN};
use windows::Win32::UI::WindowsAndMessaging::{
    GetGUIThreadInfo, GetWindowLongPtrW, GetWindowRect, SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos, GUITHREADINFO, GWL_EXSTYLE, HWND_BOTTOM,
    HWND_NOTOPMOST, HWND_TOPMOST, LWA_ALPHA, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, WS_EX_LAYERED, WS_EX_TRANSPARENT,
};

use crate::config::{Config, FullscreenMode, WindowMode};

/// Where the card sits in the z-order right now; read by the window
/// procedure, which keeps a desktop-mode card at the bottom.
pub static PIN_BOTTOM: AtomicBool = AtomicBool::new(false);
/// Alpha the card should have (0..=255), for the window procedure's repaints.
pub static ALPHA: AtomicI32 = AtomicI32::new(255);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Layer {
    Top,
    Normal,
    Bottom,
}

/// What the window should look like this moment.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Wanted {
    pub layer: Layer,
    pub alpha: u8,
    pub click_through: bool,
    /// Top-left to move to instead of home, when dodging.
    pub dodge_to: Option<[i32; 2]>,
    /// Tucked into a corner during a fullscreen app: out of sight.
    pub hidden: bool,
}

fn intersects(a: [i32; 4], b: &RECT) -> bool {
    a[0] < b.right && b.left < a[0] + a[2] && a[1] < b.bottom && b.top < a[1] + a[3]
}

/// Somewhere in `work` for a card shaped like `home` that touches none of
/// `obstacles`, as close to home as possible; `None` when home is clear (or
/// nowhere is).
pub fn dodge_target(home: [i32; 4], work: RECT, obstacles: &[RECT]) -> Option<[i32; 2]> {
    if !obstacles.iter().any(|o| intersects(home, o)) {
        return None;
    }
    let [hx, hy, w, h] = home;
    let m = 14;
    let (l, t, r, b) = (work.left + m, work.top + m, work.right - w - m, work.bottom - h - m);
    let mut candidates = vec![[l, t], [r, t], [l, b], [r, b], [hx, t], [hx, b], [l, hy], [r, hy]];
    // Just past each obstacle, above/below/left/right of it.
    for o in obstacles {
        candidates.extend([[hx, o.top - h - 8], [hx, o.bottom + 8], [o.left - w - 8, hy], [o.right + 8, hy]]);
    }
    candidates
        .into_iter()
        .filter(|[x, y]| *x >= work.left && *y >= work.top && x + w <= work.right && y + h <= work.bottom)
        .filter(|[x, y]| !obstacles.iter().any(|o| intersects([*x, *y, w, h], o)))
        .min_by_key(|[x, y]| (x - hx).pow(2) + (y - hy).pow(2))
}

fn overlap(a: [i32; 4], b: &RECT) -> i64 {
    let w = (a[0] + a[2]).min(b.right) - a[0].max(b.left);
    let h = (a[1] + a[3]).min(b.bottom) - a[1].max(b.top);
    if w > 0 && h > 0 { w as i64 * h as i64 } else { 0 }
}

/// A clear spot near home when windows cover more than 15% of the card and
/// none is maximized (then nothing is free, and the card stays home).
pub fn free_spot(home: [i32; 4], work: RECT, windows: &[(RECT, bool)]) -> Option<[i32; 2]> {
    let on: Vec<&(RECT, bool)> = windows.iter().filter(|(r, _)| r.left < work.right && work.left < r.right && r.top < work.bottom && work.top < r.bottom).collect();
    if on.iter().any(|(_, maximized)| *maximized) {
        return None;
    }
    let card = (home[2] as i64 * home[3] as i64).max(1);
    let covered = on.iter().map(|(r, _)| overlap(home, r)).max().unwrap_or(0);
    if covered * 100 <= card * 15 {
        return None;
    }
    let rects: Vec<RECT> = on.iter().map(|(r, _)| *r).collect();
    dodge_target(home, work, &rects)
}

/// How opaque a card left alone for `untouched` is (1 = as set): stays put
/// for `after`, then eases to `floor` over 20 s.
pub fn rest_factor(untouched: Duration, after: f32, floor: f32) -> f32 {
    let t = ((untouched.as_secs_f32() - after) / 20.0).clamp(0.0, 1.0);
    let ease = t * t * (3.0 - 2.0 * t);
    1.0 - (1.0 - floor.clamp(0.4, 1.0)) * ease
}

/// A window that covers its whole monitor, other than the desktop and the card.
pub fn covers_monitor(win: RECT, monitor: RECT) -> bool {
    win.left <= monitor.left && win.top <= monitor.top && win.right >= monitor.right && win.bottom >= monitor.bottom
}

fn notification_state() -> i32 {
    unsafe { SHQueryUserNotificationState().map(|s| s.0).unwrap_or(0) }
}

/// A game, video or presentation fills the screen the card is on.
pub fn fullscreen_app(card: HWND) -> bool {
    let state = notification_state();
    if state == QUNS_RUNNING_D3D_FULL_SCREEN.0 || state == QUNS_PRESENTATION_MODE.0 {
        return true;
    }
    let Some(fg) = crate::win::foreground() else { return false };
    if fg == card {
        return false;
    }
    let class = crate::win::class_name(fg);
    if matches!(class.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") {
        return false;
    }
    let mut r = RECT::default();
    if unsafe { GetWindowRect(fg, &mut r) }.is_err() {
        return false;
    }
    let monitor = crate::win::monitor_full(card);
    let same_monitor = crate::win::monitor_full(fg) == monitor;
    same_monitor && (covers_monitor(r, monitor) || state == QUNS_BUSY.0 && covers_monitor(r, monitor))
}

/// The desktop (wallpaper and icons) is the foreground window.
fn desktop_in_front() -> bool {
    crate::win::foreground().is_some_and(|h| matches!(crate::win::class_name(h).as_str(), "Progman" | "WorkerW"))
}

/// Do Not Disturb, a presentation or a fullscreen game.
pub fn quiet_time() -> bool {
    let s = notification_state();
    s == QUNS_QUIET_TIME.0 || s == QUNS_PRESENTATION_MODE.0 || s == QUNS_RUNNING_D3D_FULL_SCREEN.0
}

/// The text cursor of the foreground app, in screen coordinates.
fn caret() -> Option<RECT> {
    let mut info = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    unsafe { GetGUIThreadInfo(0, &mut info).ok()? };
    if info.hwndCaret.is_invalid() {
        return None;
    }
    let r = info.rcCaret;
    let mut tl = POINT { x: r.left, y: r.top };
    let mut br = POINT { x: r.right, y: r.bottom };
    unsafe {
        let _ = windows::Win32::Graphics::Gdi::ClientToScreen(info.hwndCaret, &mut tl);
        let _ = windows::Win32::Graphics::Gdi::ClientToScreen(info.hwndCaret, &mut br);
    }
    Some(RECT { left: tl.x - 6, top: tl.y - 4, right: br.x.max(tl.x + 2) + 6, bottom: br.y + 4 })
}

/// The focused control's bounds, from UI Automation on its own thread (a hung
/// app can stall these calls; the card must never wait on them).
#[derive(Clone, Default)]
pub struct Focus {
    latest: Arc<Mutex<Option<(RECT, Instant)>>>,
    wanted: Arc<AtomicBool>,
}

impl Focus {
    pub fn start() -> Self {
        let focus = Focus::default();
        let (latest, wanted) = (focus.latest.clone(), focus.wanted.clone());
        let _ = std::thread::Builder::new().name("pulse-focus".into()).spawn(move || {
            use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
            use windows::Win32::UI::Accessibility::{CUIAutomation, IUIAutomation};
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            let Ok(automation) = (unsafe { CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER) }) else { return };
            loop {
                std::thread::sleep(Duration::from_millis(250));
                if !wanted.load(Ordering::Relaxed) {
                    continue;
                }
                let rect = unsafe { automation.GetFocusedElement().and_then(|e| e.CurrentBoundingRectangle()) };
                *latest.lock().unwrap() = rect.ok().map(|r| (r, Instant::now()));
            }
        });
        focus
    }

    pub fn want(&self, on: bool) {
        self.wanted.store(on, Ordering::Relaxed);
    }

    fn rect(&self) -> Option<RECT> {
        self.latest.lock().unwrap().filter(|(_, at)| at.elapsed() < Duration::from_secs(1)).map(|(r, _)| r)
    }
}

/// The smart state carried between checks.
pub struct Smart {
    pub focus: Focus,
    pub peek_until: Option<Instant>,
    pub raise_until: Option<Instant>,
    clear_since: Option<Instant>,
    dodged: Option<[i32; 2]>,
    /// Free spot found from the window list, and when it was looked for.
    space: Option<(Instant, Option<[i32; 2]>)>,
    applied: Option<Wanted>,
    layered: bool,
}

pub struct Inputs<'a> {
    pub config: &'a Config,
    pub home: Option<[i32; 4]>,
    pub hovered: bool,
    pub idle_for: Duration,
    /// Since the pointer was last over the card.
    pub untouched: Duration,
    /// A session needs the person.
    pub urgent: bool,
    pub editing: bool,
    pub dragging: bool,
    /// Tucked into a corner (hot corner on), and whether it's the tab now.
    pub docked: bool,
    pub tucked: bool,
}

impl Smart {
    pub fn new() -> Self {
        Self { focus: Focus::start(), peek_until: None, raise_until: None, clear_since: None, dodged: None, space: None, applied: None, layered: false }
    }

    /// The person moved the card: wherever it is now is clear by definition.
    pub fn forget_dodge(&mut self) {
        self.dodged = None;
        self.clear_since = None;
    }

    pub fn peek(&mut self) {
        self.peek_until = Some(Instant::now() + Duration::from_secs(5));
    }

    /// Pops the card over everything for a while (a session needs you).
    pub fn raise(&mut self, config: &Config) {
        if config.smart.pop_over && !(config.smart.respect_quiet && quiet_time()) {
            self.raise_until = Some(Instant::now() + Duration::from_secs(8));
        }
    }

    pub fn decide(&mut self, hwnd: HWND, i: &Inputs) -> Wanted {
        let c = i.config;
        let now = Instant::now();
        let peeking = self.peek_until.is_some_and(|t| t > now);
        let raised = self.raise_until.is_some_and(|t| t > now);
        let mut layer = match c.card.window_mode {
            WindowMode::OnTop => Layer::Top,
            WindowMode::Normal => Layer::Normal,
            // Show Desktop (Win+D) covers bottom windows: while the desktop
            // itself is in front, the widget sits above it.
            WindowMode::Desktop if desktop_in_front() => Layer::Top,
            WindowMode::Desktop => Layer::Bottom,
        };
        // A corner-tucked card is always within reach above other windows.
        if i.docked {
            layer = Layer::Top;
        }
        let mut alpha = (c.card.opacity.clamp(0.3, 1.0) * 255.0) as u8;
        let mut click_through = false;
        let mut hidden = false;

        let fullscreen = c.smart.fullscreen != FullscreenMode::Off && fullscreen_app(hwnd);
        if fullscreen && i.docked {
            // Summoned on purpose stays; the tab steps out of a game or video.
            if i.tucked {
                alpha = 0;
                click_through = true;
                hidden = true;
            }
        } else if fullscreen && !raised && !peeking {
            layer = Layer::Bottom;
            if c.smart.fullscreen == FullscreenMode::Hide {
                alpha = 0;
                click_through = true;
            }
        }
        if (raised || peeking) && !hidden {
            layer = Layer::Top;
            alpha = 255;
        }
        // Left alone, the card fades (never below 40%); hover brings it back.
        if c.smart.auto_dim && !i.docked && !i.hovered && !raised && !peeking && !i.urgent && !i.editing {
            alpha = (alpha as f32 * rest_factor(i.untouched, c.smart.rest_after, c.smart.rest_opacity)) as u8;
        }
        let ctrl = unsafe { GetAsyncKeyState(VK_CONTROL.0 as i32) } as u16 & 0x8000 != 0;
        // Not for a desktop widget (under every window anyway) or a tucked card.
        if c.smart.see_through && i.hovered && ctrl && !i.docked && c.card.window_mode != WindowMode::Desktop {
            alpha = 48;
            click_through = true;
        }

        // Dodge: the caret, a small focused control, or a drag passing under the card.
        self.focus.want(c.smart.dodge && !i.docked);
        let mut dodge_to = None;
        let moving_allowed = (c.smart.dodge || c.smart.find_space) && !i.docked;
        if let (true, Some(home), false) = (moving_allowed, i.home, i.dragging || i.editing || i.hovered && !ctrl) {
            let work = crate::win::work_at([home[0] + home[2] / 2, home[1] + home[3] / 2]);
            let work_area = ((work.right - work.left) * (work.bottom - work.top)).max(1) as i64;
            let mut obstacles: Vec<RECT> = Vec::new();
            if c.smart.dodge && crate::win::foreground() != Some(hwnd) {
                obstacles.extend(caret());
                if let Some(f) = self.focus.rect() {
                    let area = ((f.right - f.left) as i64) * ((f.bottom - f.top) as i64);
                    // A whole editor or page being "focused" says nothing about where you look.
                    if area > 0 && area < work_area / 5 {
                        obstacles.push(f);
                    }
                }
                let lbutton = unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) } as u16 & 0x8000 != 0;
                if lbutton {
                    if let Some([x, y]) = crate::win::cursor() {
                        obstacles.push(RECT { left: x - 20, top: y - 20, right: x + 20, bottom: y + 20 });
                    }
                }
            }
            // Free space: looked for every 2 s, as windows move slowly.
            if c.smart.find_space {
                if self.space.is_none_or(|(at, _)| at.elapsed() > Duration::from_secs(2)) {
                    self.space = Some((now, free_spot(home, work, &crate::win::app_windows(hwnd))));
                }
            } else {
                self.space = None;
            }
            let target = dodge_target(home, work, &obstacles).or(self.space.and_then(|s| s.1));
            match (target, self.dodged) {
                (Some(t), _) => {
                    self.dodged = Some(t);
                    self.clear_since = None;
                }
                (None, Some(old)) => {
                    // Stay out of the way until the spot has been clear for 2 s.
                    let still_blocked = obstacles.iter().any(|o| intersects([old[0], old[1], home[2], home[3]], o));
                    if still_blocked {
                        self.clear_since = None;
                    }
                    let since = *self.clear_since.get_or_insert(now);
                    if since.elapsed() > Duration::from_secs(2) {
                        self.dodged = None;
                    }
                }
                (None, None) => {}
            }
            dodge_to = self.dodged;
        } else if !moving_allowed {
            self.dodged = None;
        } else {
            dodge_to = self.dodged;
        }
        Wanted { layer, alpha, click_through, dodge_to, hidden }
    }

    /// Applies what changed.
    pub fn apply(&mut self, hwnd: HWND, w: Wanted) {
        let old = self.applied;
        if old.map(|o| o.layer) != Some(w.layer) {
            PIN_BOTTOM.store(w.layer == Layer::Bottom, Ordering::Relaxed);
            let after = match w.layer {
                Layer::Top => HWND_TOPMOST,
                Layer::Normal => HWND_NOTOPMOST,
                Layer::Bottom => HWND_BOTTOM,
            };
            unsafe {
                if w.layer == Layer::Bottom {
                    let _ = SetWindowPos(hwnd, Some(HWND_NOTOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                }
                let _ = SetWindowPos(hwnd, Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
        if old.map(|o| (o.alpha, o.click_through)) != Some((w.alpha, w.click_through)) {
            ALPHA.store(w.alpha as i32, Ordering::Relaxed);
            unsafe {
                let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                let mut next = style | WS_EX_LAYERED.0 as isize;
                if w.click_through {
                    next |= WS_EX_TRANSPARENT.0 as isize;
                } else {
                    next &= !(WS_EX_TRANSPARENT.0 as isize);
                }
                if next != style || !self.layered {
                    SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next);
                    self.layered = true;
                }
                let _ = SetLayeredWindowAttributes(hwnd, windows::Win32::Foundation::COLORREF(0), w.alpha, LWA_ALPHA);
            }
        }
        self.applied = Some(w);
    }
}

/// Where the card goes when it grows to `size` for a while: the corner nearest
/// the screen's edge stays put, and it stays inside the work area.
pub fn grow_rect(from: [i32; 4], size: [i32; 2], work: RECT) -> [i32; 4] {
    let (ww, wh) = (work.right - work.left, work.bottom - work.top);
    let (w, h) = (size[0].min(ww).max(1), size[1].min(wh).max(1));
    let right = from[0] + from[2] / 2 > work.left + ww / 2;
    let bottom = from[1] + from[3] / 2 > work.top + wh / 2;
    let x = if right { from[0] + from[2] - w } else { from[0] };
    let y = if bottom { from[1] + from[3] - h } else { from[1] };
    [x.clamp(work.left, work.right - w), y.clamp(work.top, work.bottom - h), w, h]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn growing_keeps_the_nearest_corner() {
        let work = RECT { left: 0, top: 0, right: 1920, bottom: 1040 };
        // Bottom right: grows up and to the left.
        assert_eq!(grow_rect([1500, 880, 400, 150], [600, 500], work), [1300, 530, 600, 500]);
        // Top left: grows down and to the right.
        assert_eq!(grow_rect([20, 20, 400, 150], [600, 500], work), [20, 20, 600, 500]);
        // Too big for the screen: as big as fits, inside it.
        assert_eq!(grow_rect([20, 20, 400, 150], [3000, 2000], work), [0, 0, 1920, 1040]);
        // Near the top but pushed past the bottom: clamped up.
        assert_eq!(grow_rect([100, 400, 400, 150], [400, 800], work), [100, 240, 400, 800]);
    }

    #[test]
    fn free_spot_moves_only_when_covered_and_nothing_is_maximized() {
        let work = RECT { left: 0, top: 0, right: 1920, bottom: 1040 };
        let home = [1500, 700, 400, 300];
        let r = |l, t, rr, b| RECT { left: l, top: t, right: rr, bottom: b };
        // A window over the left half: home is clear.
        assert_eq!(free_spot(home, work, &[(r(0, 0, 960, 1040), false)]), None);
        // Barely touching (under 15%): stay.
        assert_eq!(free_spot(home, work, &[(r(0, 0, 1530, 1040), false)]), None);
        // Covering the right side: go to a clear spot, nowhere touching the window.
        let w = r(1200, 400, 1920, 1040);
        let [x, y] = free_spot(home, work, &[(w, false)]).expect("moves");
        assert!(!intersects([x, y, 400, 300], &w) && x >= 0 && y >= 0 && x + 400 <= 1920 && y + 300 <= 1040);
        // Anything maximized: stay home.
        assert_eq!(free_spot(home, work, &[(w, false), (r(0, 0, 1920, 1040), true)]), None);
    }

    /// Counts this desktop's app windows (no titles): `cargo test -- --ignored counts_windows --nocapture`.
    #[test]
    #[ignore]
    fn counts_windows() {
        let w = crate::win::app_windows(HWND::default());
        println!("app windows: {}, maximized: {}", w.len(), w.iter().filter(|x| x.1).count());
    }

    #[test]
    fn rest_fade_waits_then_eases_to_the_floor() {
        assert_eq!(rest_factor(Duration::from_secs(5), 8.0, 0.4), 1.0);
        let mid = rest_factor(Duration::from_secs(18), 8.0, 0.4);
        assert!(mid < 1.0 && mid > 0.4);
        assert!((rest_factor(Duration::from_secs(60), 8.0, 0.4) - 0.4).abs() < 1e-5);
        assert!((rest_factor(Duration::from_secs(60), 8.0, 0.1) - 0.4).abs() < 1e-5, "never below 40%");
    }

    const WORK: RECT = RECT { left: 0, top: 0, right: 1920, bottom: 1040 };

    #[test]
    fn stays_home_when_clear_and_moves_the_least_when_not() {
        let home = [1440, 820, 460, 200];
        assert_eq!(dodge_target(home, WORK, &[RECT { left: 10, top: 10, right: 40, bottom: 30 }]), None);
        let caret = RECT { left: 1500, top: 900, right: 1504, bottom: 920 };
        let to = dodge_target(home, WORK, &[caret]).expect("somewhere to go");
        assert!(!intersects([to[0], to[1], 460, 200], &caret));
        assert!(to[0] + 460 <= WORK.right && to[1] >= WORK.top);
        // The nearest free spot: straight up past the caret, not across the screen.
        assert_eq!(to, [1440, 900 - 200 - 8 - 4 + 4]);
    }

    #[test]
    fn fullscreen_means_covering_the_monitor() {
        let mon = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        assert!(covers_monitor(RECT { left: 0, top: 0, right: 1920, bottom: 1080 }, mon));
        assert!(covers_monitor(RECT { left: -8, top: -8, right: 1928, bottom: 1088 }, mon));
        assert!(!covers_monitor(RECT { left: 0, top: 0, right: 1920, bottom: 1040 }, mon), "a maximized window leaves the taskbar");
    }
}
