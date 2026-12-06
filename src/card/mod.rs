//! The card: a borderless, resizable window showing every Claude Code session
//! (terminal, editor or desktop app) and, when none runs, your usage and
//! history. Its own process (`--card`); the agent starts and stops it.

pub mod anim;
pub mod dock;
pub mod edit;
pub mod glass;
pub mod hit;
pub mod pages;
pub mod render;
pub mod skins;
pub mod spotlight;
pub mod smart;
pub mod theme;
pub mod widgets;

use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Vec2};
use lucide_icons::Icon as LucideIcon;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DWMWCP_ROUND};
use windows::Win32::Graphics::Gdi::{MonitorFromRect, MONITOR_DEFAULTTONULL};
use windows::Win32::UI::WindowsAndMessaging::{GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW};

use crate::config::{self, Celebration, Config, ThemeChoice, WindowMode};
use crate::data::model::{Source, Status};
use crate::data::{Feed, FeedSettings, Snapshot};
use crate::layout::model::{ProgressStyle, TierId};
use anim::{ease_out_cubic, Confetti, Motion};
use pages::{Page, Pager};
use render::{Click, View};
use theme::DONE;
use widgets::{ghost, Draw};

pub const CARD_MUTEX: &str = "Local\\ClaudePulseCard";
pub const TITLE: &str = "Pulse for Claude Code";
const DEFAULT_SIZE: [f32; 2] = [460.0, 250.0];
const COMPACT_SIZE: [f32; 2] = [380.0, 168.0];
const EXPANDED_SIZE: [f32; 2] = [860.0, 500.0];

/// Commands other Pulse processes post to the card (the message's wparam).
pub mod command {
    pub const CLOSE: usize = 1;
    pub const NEXT: usize = 2;
    pub const PREV: usize = 3;
    pub const CYCLE_MODE: usize = 4;
    pub const PEEK: usize = 5;
    /// Close unless the person opened or pinned the card.
    pub const AUTO_CLOSE: usize = 6;
    pub const ATTENTION: usize = 7;
    pub const OVERVIEW: usize = 8;
    pub const EDIT: usize = 9;
}

mod menu {
    pub const EDIT_LAYOUT: u32 = 10;
    pub const SETTINGS: u32 = 11;
    pub const PIN: u32 = 12;
    pub const FOLLOW: u32 = 13;
    pub const OPEN: u32 = 14;
    pub const OVERVIEW: u32 = 15;
    pub const CLOSE: u32 = 16;
    pub const LAYOUT_WINDOW: u32 = 17;
    pub const CALM: u32 = 18;
    pub const FOCUS: u32 = 19;
    pub const COPY_RESUME: u32 = 50;
    pub const OPEN_FOLDER: u32 = 51;
    pub const VIEW: u32 = 90; // + suggestion index; + 3 is Auto
    pub const SKIN: u32 = 60; // + index
    pub const MODE: u32 = 20; // + index
    pub const STYLE: u32 = 30; // + index
    pub const MOTION: u32 = 40; // + index
}

/// A size the card took for a while to show a whole request.
struct Grown {
    /// Where it was and how big, to go back to.
    from: [i32; 4],
    /// Where it went.
    to: [i32; 4],
    /// The session and request it grew for; a new one sizes again.
    key: (String, crate::data::ask::Ask),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reason {
    /// Started by the agent's rules (a working session went to the background).
    Auto,
    /// A session needs the person.
    Attention,
    /// The person asked for it.
    Asked,
}

pub fn handle_cli_mode(args: &[String]) -> bool {
    if !args.iter().any(|a| a == "--card") {
        return false;
    }
    let reason = if args.iter().any(|a| a == "--pinned" || a == "--asked") {
        Reason::Asked
    } else if args.iter().any(|a| a == "--attention") {
        Reason::Attention
    } else {
        Reason::Auto
    };
    let Some(_instance) = crate::win::claim(CARD_MUTEX) else { return true };
    let config = config::load();
    let transparent = config.card.backdrop != config::Backdrop::Solid;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(TITLE)
            .with_app_id("ClaudePulse.Card")
            .with_inner_size(DEFAULT_SIZE)
            .with_min_inner_size([260.0, 100.0])
            .with_decorations(false)
            .with_resizable(true)
            .with_transparent(transparent)
            .with_always_on_top()
            .with_taskbar(false)
            .with_active(false),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    let _ = eframe::run_native(
        "ClaudePulse.Card",
        options,
        Box::new(move |cc| {
            crate::fonts::install(&cc.egui_ctx);
            Ok(Box::new(CardApp::new(window_of(cc), reason, config, &cc.egui_ctx)))
        }),
    );
    true
}

pub fn window_of(cc: &eframe::CreationContext) -> Option<HWND> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match cc.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(HWND(handle.hwnd.get() as *mut _)),
        _ => None,
    }
}

/// The card's window, from another process.
/// The character's own colour, when the person picked one.
pub fn mascot_tint(config: &Config, accent: Color32) -> Option<Color32> {
    match config.motion.mascot_color {
        config::MascotColor::Work => None,
        config::MascotColor::Accent => Some(accent),
        config::MascotColor::Fixed => config::parse_hex(&config.motion.mascot_fixed).map(|[r, g, b]| Color32::from_rgb(r, g, b)),
    }
}

pub fn find_card() -> Option<HWND> {
    let title = crate::win::wide(TITLE);
    let class = crate::win::wide("ClaudePulse.Card");
    unsafe {
        windows::Win32::UI::WindowsAndMessaging::FindWindowW(windows::core::PCWSTR::null(), windows::core::PCWSTR(title.as_ptr()))
            .ok()
            .filter(|h| !h.is_invalid())
            .or_else(|| windows::Win32::UI::WindowsAndMessaging::FindWindowW(windows::core::PCWSTR(class.as_ptr()), windows::core::PCWSTR::null()).ok().filter(|h| !h.is_invalid()))
    }
}

/// Posts a [`command`] to the running card.
pub fn send(cmd: usize) -> bool {
    let Some(hwnd) = find_card() else { return false };
    unsafe { windows::Win32::UI::WindowsAndMessaging::PostMessageW(Some(hwnd), hit::command_message(), windows::Win32::Foundation::WPARAM(cmd), windows::Win32::Foundation::LPARAM(0)).is_ok() }
}

fn set_border(hwnd: HWND, dark: bool, rounded: bool) {
    let rgb: u32 = if dark { 0x44403C } else { 0xD6D3D1 };
    let colorref = ((rgb & 0xFF) << 16) | (rgb & 0xFF00) | (rgb >> 16);
    let corner = if rounded { DWMWCP_ROUND } else { DWMWCP_DONOTROUND };
    unsafe {
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR, &colorref as *const _ as *const _, 4);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &corner as *const _ as *const _, 4);
    }
}

fn set_backdrop(hwnd: HWND, backdrop: config::Backdrop) {
    // DWMWA_SYSTEMBACKDROP_TYPE = 38: 1 none, 2 Mica, 3 Acrylic.
    let kind: u32 = match backdrop {
        config::Backdrop::Solid => 1,
        config::Backdrop::Mica => 2,
        config::Backdrop::Acrylic => 3,
    };
    unsafe {
        let _ = DwmSetWindowAttribute(hwnd, windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE(38), &kind as *const _ as *const _, 4);
    }
}

fn dark_mode(choice: ThemeChoice) -> bool {
    skins::is_dark(choice)
}

/// The saved rect if it is still on a monitor, else the bottom-right of the work area.
fn initial_rect(hwnd: HWND, saved: Option<[i32; 4]>) -> [i32; 4] {
    if let Some([x, y, w, h]) = saved.filter(|r| r[2] > 100 && r[3] > 60) {
        let rect = RECT { left: x, top: y, right: x + w, bottom: y + h };
        if !unsafe { MonitorFromRect(&rect, MONITOR_DEFAULTTONULL) }.is_invalid() {
            return [x, y, w, h];
        }
    }
    let [_, _, w, h] = crate::win::window_rect(hwnd).unwrap_or([0, 0, 460, 250]);
    let work = crate::win::monitor_work(hwnd);
    [work.right - w - 14, work.bottom - h - 14, w, h]
}

pub struct CardApp {
    hwnd: Option<HWND>,
    reason: Reason,
    config: Config,
    watch: config::Watch,
    feed: Feed,
    motion: Motion,
    confetti: Confetti,
    pager: Pager,
    smart: smart::Smart,
    frames: u32,
    born: Instant,
    last_frame: Instant,
    last_smart: Instant,
    last_save_check: Instant,
    /// Where the card lives when nothing pushes it away (physical px).
    home: Option<[i32; 4]>,
    /// The animated window position while gliding (appear, dodge, return).
    glide: Option<[f32; 2]>,
    /// Where the card last put its window; anything else is someone else's move.
    placed: Option<[i32; 2]>,
    wanted: Option<smart::Wanted>,
    anchor: Option<([i32; 2], u8)>,
    border: Option<(bool, bool)>,
    backdrop: Option<config::Backdrop>,
    dirty_since: Option<Instant>,
    attention_cleared: Option<Instant>,
    was_attention: bool,
    done_before: HashMap<String, bool>,
    cheer: Option<(String, f32)>,
    /// The attention page gives the request all the room.
    expanded: bool,
    /// The card grew to show a whole request; it goes back to `from` after.
    grown: Option<Grown>,
    /// A request already found to fit without growing.
    fits: Option<((String, crate::data::ask::Ask), [i32; 2])>,
    editor: edit::Editor,
    hover_since: Option<Instant>,
    last_activity: Instant,
    last_touch: Instant,
    /// The hot corner: tucked into a corner, out on demand.
    dock: dock::Dock,
    docked: bool,
    /// The window was the tab last frame.
    was_tab: bool,
    /// The view picked for a session (preset, and the size it wants).
    views: HashMap<String, (&'static str, TierId)>,
    /// The suggested-views popover is open for this session.
    views_open: Option<String>,
    /// What matters most in each session right now, and what the person taught it.
    engine: crate::layout::relevance::Engine,
    engine_at: Instant,
    engine_saved: Instant,
    learn_epoch: u32,
    glass: glass::Driver,
    /// Per session: the spotlight's section, the one before it, and when it changed.
    spot_seen: HashMap<String, (crate::layout::relevance::Section, Option<crate::layout::relevance::Section>, Instant)>,
}

impl CardApp {
    fn new(hwnd: Option<HWND>, reason: Reason, config: Config, ctx: &egui::Context) -> Self {
        let repaint_ctx = ctx.clone();
        let feed = Feed::start(FeedSettings { usage_polling: config.data.usage_polling, stats: true }, move || repaint_ctx.request_repaint());
        let mut pager = Pager::default();
        pager.update(&feed.snap, config.smart.follow, config.smart.jump);
        ctx.set_zoom_factor(config.card.scale);
        hit::SNAP.store(config.smart.snap, Ordering::Relaxed);
        let mut app = Self {
            hwnd,
            reason,
            watch: config::Watch::new(),
            feed,
            motion: Motion::default(),
            confetti: Confetti::default(),
            pager,
            smart: smart::Smart::new(),
            frames: 0,
            born: Instant::now(),
            last_frame: Instant::now(),
            last_smart: Instant::now() - Duration::from_secs(1),
            last_save_check: Instant::now(),
            home: None,
            glide: None,
            placed: None,
            wanted: None,
            anchor: None,
            border: None,
            backdrop: None,
            dirty_since: None,
            attention_cleared: None,
            was_attention: false,
            done_before: HashMap::new(),
            cheer: None,
            expanded: false,
            grown: None,
            fits: None,
            editor: edit::Editor::default(),
            hover_since: None,
            last_activity: Instant::now(),
            last_touch: Instant::now(),
            dock: dock::Dock::default(),
            docked: config.card.dock.on(),
            was_tab: false,
            views: HashMap::new(),
            views_open: None,
            engine: crate::layout::relevance::Engine::new(config.smart.learn),
            engine_at: Instant::now() - Duration::from_secs(1),
            engine_saved: Instant::now(),
            learn_epoch: config.smart.learn_epoch,
            glass: glass::Driver::default(),
            spot_seen: HashMap::new(),
            config,
        };
        hit::DOCKED.store(app.docked, Ordering::Relaxed);
        match reason {
            Reason::Asked => app.dock.come_out(crate::win::cursor()),
            Reason::Attention => app.dock.knock(),
            Reason::Auto => {}
        }
        if reason == Reason::Attention && !app.docked {
            app.smart.raise(&app.config);
        }
        app
    }

    fn pinned(&self) -> bool {
        self.config.card.pinned || self.reason == Reason::Asked || self.config.launch.mode == config::LaunchMode::Always || self.config.card.dock.on()
    }

    /// Saves this card's own fields onto whatever is on disk now, so settings
    /// changed elsewhere are never overwritten.
    fn save_card_fields(&mut self) {
        let mut on_disk = config::load();
        on_disk.card.rect = self.config.card.rect;
        on_disk.card.pinned = self.config.card.pinned;
        on_disk.card.window_mode = self.config.card.window_mode;
        on_disk.smart.follow = self.config.smart.follow;
        on_disk.layouts = self.config.layouts.clone();
        on_disk.layout_mode = self.config.layout_mode;
        on_disk.motion = self.config.motion.clone();
        config::save(&on_disk);
        self.watch.saved();
        self.config = on_disk;
    }

    fn mark_dirty(&mut self) {
        self.dirty_since.get_or_insert(Instant::now());
    }

    fn snapshot(&self) -> &Snapshot {
        &self.feed.snap
    }

    fn current_session_id(&self) -> Option<String> {
        match &self.pager.current {
            Page::Session(id) => Some(id.clone()),
            _ => None,
        }
    }

    fn open_session(&self, id: &str) {
        if let Some(s) = self.snapshot().sessions.iter().find(|s| s.id == id) {
            crate::win::focus_session(s.pid, s.project.clone(), s.source == Source::Desktop);
        }
    }

    fn open_current(&self) {
        match self.current_session_id() {
            Some(id) => self.open_session(&id),
            None => crate::win::open_claude(),
        }
    }

    fn menu_items(&self) -> Vec<hit::MenuItem> {
        let mut m: Vec<hit::MenuItem> = Vec::new();
        let tier = self.tier_now();
        m.push((menu::EDIT_LAYOUT, if self.editor.on { "Stop editing the layout".into() } else { format!("Edit layout here ({})", tier.1.label()) }, self.editor.on));
        m.push((menu::LAYOUT_WINDOW, "Layout editor window…".into(), false));
        if let Some(s) = self.current_session_id().and_then(|id| self.snapshot().sessions.iter().find(|s| s.id == id).cloned()) {
            m.push((menu::COPY_RESUME, "Copy resume command".into(), false));
            if !s.cwd.is_empty() {
                m.push((menu::OPEN_FOLDER, format!("Open {} folder", s.project), false));
            }
            m.push((0, String::new(), false));
        }
        if let Some((id, items)) = self.suggestions() {
            let active = self.views.get(&id).map(|v| v.0);
            m.push((0, "Views for this session>".into(), false));
            for (i, s) in items.iter().enumerate() {
                m.push((menu::VIEW + i as u32, format!("{} \u{2014} {}", s.preset, s.why), active == Some(s.preset)));
            }
            m.push((menu::VIEW + 3, "Auto: choose for me".into(), active.is_none()));
            m.push((0, "<".into(), false));
        }
        m.push((menu::SETTINGS, "Settings…".into(), false));
        m.push((menu::FOCUS, "Focus mode".into(), self.config.card.focus));
        m.push((menu::CALM, "Calm mode".into(), self.config.card.calm));
        m.push((0, "Skin>".into(), false));
        for (i, skin) in skins::SKINS.iter().enumerate() {
            m.push((menu::SKIN + i as u32, skin.name.into(), self.config.card.skin.eq_ignore_ascii_case(skin.name)));
        }
        m.push((0, "<".into(), false));
        m.push((0, String::new(), false));
        m.push((0, "Window>".into(), false));
        for (i, mode) in WindowMode::ALL.iter().enumerate() {
            m.push((menu::MODE + i as u32, mode.label().into(), self.config.card.window_mode == *mode));
        }
        m.push((0, "<".into(), false));
        m.push((0, "Progress style>".into(), false));
        let set = if tier.0 { &self.config.layouts.live } else { &self.config.layouts.idle };
        let current = set.get(tier.1).header.progress;
        for (i, style) in ProgressStyle::ALL.iter().enumerate() {
            m.push((menu::STYLE + i as u32, style.label().into(), current == *style));
        }
        m.push((0, "<".into(), false));
        m.push((0, "Animations>".into(), false));
        for (i, (name, preset)) in [("Off", config::MotionPreset::Off), ("Subtle", config::MotionPreset::Subtle), ("Full", config::MotionPreset::Full)].iter().enumerate() {
            m.push((menu::MOTION + i as u32, (*name).into(), self.config.motion.preset == *preset));
        }
        m.push((0, "<".into(), false));
        m.push((menu::PIN, "Keep open".into(), self.config.card.pinned));
        m.push((menu::FOLLOW, "Follow the busiest session".into(), self.config.smart.follow));
        if self.snapshot().sessions.len() > 1 {
            m.push((menu::OVERVIEW, "All sessions".into(), self.pager.current == Page::Overview));
        }
        m.push((0, String::new(), false));
        m.push((menu::OPEN, if self.current_session_id().is_some() { "Open this session".into() } else { "Open Claude".into() }, false));
        m.push((menu::CLOSE, "Close card".into(), false));
        m
    }

    /// (is live layout, tier) for the current window size.
    fn tier_now(&self) -> (bool, TierId) {
        let live = self.pager.current != Page::Idle;
        let size = self.hwnd.and_then(crate::win::window_rect).map(|r| [r[2] as f32 / self.zoom(), r[3] as f32 / self.zoom()]).unwrap_or(DEFAULT_SIZE);
        let set = if live { &self.config.layouts.live } else { &self.config.layouts.idle };
        (live, set.tier(size))
    }

    fn toggle_editing(&mut self) {
        if self.editor.on {
            self.editor.on = false;
            self.save_card_fields();
            return;
        }
        let list = pages::pages(self.snapshot());
        if self.pager.current == Page::Overview {
            if let Some(p) = list.get(1).cloned() {
                self.pager.pick(&list, p);
            }
        }
        let (live, tier) = self.tier_now();
        if live && self.config.layout_mode == config::LayoutMode::Auto {
            // Start from what Auto shows right now, so the edit changes what you see.
            let id = self.current_session_id();
            if let Some(sess) = id.and_then(|id| self.snapshot().sessions.iter().find(|s| s.id == id).cloned()) {
                self.config.layouts.live.tiers[tier.index()] = crate::layout::auto::live(&sess, tier, self.lead_of(&sess));
            }
            self.config.layout_mode = config::LayoutMode::Custom;
            self.save_card_fields();
        }
        self.editor = edit::Editor::default();
        self.editor.on = true;
    }

    fn apply_edit(&mut self, change: edit::Change, live: bool, tier: TierId) {
        let i = tier.index();
        let set = if live { &mut self.config.layouts.live } else { &mut self.config.layouts.idle };
        match change {
            edit::Change::Layout { layout, step } => {
                set.tiers[i] = layout;
                if live {
                    self.config.layout_mode = config::LayoutMode::Custom;
                }
                if step {
                    self.save_card_fields();
                } else {
                    self.mark_dirty();
                }
            }
            edit::Change::Undo => {
                if let Some(l) = self.editor.undo.pop() {
                    set.tiers[i] = l;
                    self.save_card_fields();
                }
            }
            edit::Change::Reset => {
                let base = if live { crate::layout::model::presets::live_default() } else { crate::layout::model::presets::idle_default() };
                self.editor.undo.push(set.tiers[i].clone());
                set.tiers[i] = base.tiers[i].clone();
                self.save_card_fields();
            }
            edit::Change::Done => {
                self.editor.on = false;
                self.save_card_fields();
            }
        }
    }

    fn zoom(&self) -> f32 {
        let dpi = self.hwnd.map_or(96, |h| unsafe { windows::Win32::UI::HiDpi::GetDpiForWindow(h) }.max(96));
        dpi as f32 / 96.0 * self.config.card.scale
    }

    fn handle(&mut self, ctx: &egui::Context, cmd: hit::Cmd) {
        let list = pages::pages(self.snapshot());
        match cmd {
            hit::Cmd::Page(n) => self.pager.step(&list, n),
            hit::Cmd::Open => self.open_current(),
            hit::Cmd::Tap => {
                if self.docked && !self.dock.out {
                    self.dock.come_out(crate::win::cursor());
                }
            }
            hit::Cmd::Agent(c) => match c {
                command::CLOSE => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                command::NEXT => self.pager.step(&list, 1),
                command::PREV => self.pager.step(&list, -1),
                command::CYCLE_MODE => {
                    self.config.card.window_mode = self.config.card.window_mode.next();
                    self.save_card_fields();
                }
                command::PEEK if self.docked => {
                    if self.dock.out {
                        self.dock.tuck();
                    } else {
                        self.dock.come_out(crate::win::cursor());
                    }
                }
                command::PEEK => self.smart.peek(),
                command::AUTO_CLOSE if !self.pinned() && self.reason != Reason::Attention => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                command::ATTENTION => self.call_attention(),
                command::OVERVIEW => self.pager.pick(&list, Page::Overview),
                command::EDIT => self.toggle_editing(),
                _ => {}
            },
            hit::Cmd::Menu(id) => {
                let tier = self.tier_now();
                match id {
                    menu::EDIT_LAYOUT => self.toggle_editing(),
                    menu::LAYOUT_WINDOW => crate::win::launch(&["--settings", "--page", "layout", "--tier", &format!("{:?}", tier.1).to_lowercase(), if tier.0 { "--live" } else { "--idle" }]),
                    menu::SETTINGS => crate::win::launch(&["--settings"]),
                    v if (menu::VIEW..=menu::VIEW + 3).contains(&v) => {
                        if let Some((id, items)) = self.suggestions() {
                            let pick = items.get((v - menu::VIEW) as usize).cloned();
                            self.pick_view(ctx, id, pick.as_ref());
                        }
                    }
                    menu::COPY_RESUME => {
                        if let Some(id) = self.current_session_id() {
                            ctx.copy_text(format!("claude --resume {id}"));
                        }
                    }
                    menu::OPEN_FOLDER => {
                        if let Some(s) = self.current_session_id().and_then(|id| self.snapshot().sessions.iter().find(|s| s.id == id).cloned()) {
                            let _ = std::process::Command::new("explorer").arg(&s.cwd).spawn();
                        }
                    }
                    menu::FOCUS | menu::CALM => {
                        let mut on_disk = config::load();
                        if id == menu::FOCUS {
                            on_disk.card.focus = !self.config.card.focus;
                        } else {
                            on_disk.card.calm = !self.config.card.calm;
                        }
                        config::save(&on_disk);
                        self.watch.saved();
                        self.config = on_disk;
                    }
                    id if (menu::SKIN..menu::SKIN + skins::SKINS.len() as u32).contains(&id) => {
                        let mut on_disk = config::load();
                        on_disk.card.skin = skins::SKINS[(id - menu::SKIN) as usize].name.into();
                        config::save(&on_disk);
                        self.watch.saved();
                        self.config = on_disk;
                    }
                    menu::PIN => {
                        self.config.card.pinned = !self.config.card.pinned;
                        self.save_card_fields();
                    }
                    menu::FOLLOW => {
                        self.config.smart.follow = !self.config.smart.follow;
                        if self.config.smart.follow {
                            self.pager.release();
                        }
                        self.save_card_fields();
                    }
                    menu::OPEN => self.open_current(),
                    menu::OVERVIEW => self.pager.pick(&list, Page::Overview),
                    menu::CLOSE => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                    m if (menu::MODE..menu::MODE + 3).contains(&m) => {
                        self.config.card.window_mode = WindowMode::ALL[(m - menu::MODE) as usize];
                        self.save_card_fields();
                    }
                    m if (menu::STYLE..menu::STYLE + 7).contains(&m) => {
                        let style = ProgressStyle::ALL[(m - menu::STYLE) as usize];
                        let set = if tier.0 { &mut self.config.layouts.live } else { &mut self.config.layouts.idle };
                        set.tiers[tier.1.index()].header.progress = style;
                        self.save_card_fields();
                    }
                    m if (menu::MOTION..menu::MOTION + 3).contains(&m) => {
                        self.config.motion.preset = [config::MotionPreset::Off, config::MotionPreset::Subtle, config::MotionPreset::Full][(m - menu::MOTION) as usize];
                        self.save_card_fields();
                    }
                    _ => {}
                }
            }
        }
    }

    fn apply_config(&mut self, ctx: &egui::Context, next: Config) {
        if next.card.scale != self.config.card.scale {
            ctx.set_zoom_factor(next.card.scale);
        }
        hit::SNAP.store(next.smart.snap, Ordering::Relaxed);
        self.feed.set_settings(FeedSettings { usage_polling: next.data.usage_polling, stats: true });
        // The card's own position stays ours.
        let rect = self.config.card.rect;
        self.config = next;
        self.config.card.rect = rect;
        // A docked card keeps the last decision: it may be hiding from a fullscreen app.
        if !self.docked {
            self.wanted = None;
        }
    }

    /// Bookkeeping every few hundred ms: position saving, attention, closing.
    fn housekeeping(&mut self, ctx: &egui::Context) {
        if self.last_save_check.elapsed() < Duration::from_millis(300) {
            return;
        }
        self.last_save_check = Instant::now();
        if self.hwnd.is_none() { return; }
        if self.dirty_since.is_some_and(|t| t.elapsed() > Duration::from_millis(900)) {
            self.dirty_since = None;
            self.save_card_fields();
        }
        let attention = self.snapshot().attention().is_some();
        if attention && !self.was_attention && self.config.launch.attention_popups && self.config.quiet_until < crate::data::model::now_ms() {
            self.call_attention();
        }
        self.was_attention = attention;
        if self.reason == Reason::Attention && !self.pinned() {
            if attention {
                self.attention_cleared = None;
            } else if self.attention_cleared.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(6) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    /// Keeps each session's section ranking current (a few times a second, not every frame).
    fn tick_engine(&mut self) {
        if self.config.smart.learn_epoch != self.learn_epoch {
            self.learn_epoch = self.config.smart.learn_epoch;
            self.engine.reset();
        }
        self.engine.learn = self.config.smart.learn;
        if self.engine_at.elapsed() >= Duration::from_millis(250) {
            self.engine_at = Instant::now();
            let snap = &self.feed.snap;
            let limits = snap.limits.iter().map(|l| l.percent).fold(0.0, f32::max);
            self.engine.update(&snap.sessions, limits, crate::data::model::now_ms());
        }
        if self.engine_saved.elapsed() >= Duration::from_secs(60) {
            self.engine_saved = Instant::now();
            self.engine.save();
        }
    }

    /// The compact card's spotlight for `id`: what's shown, what fades out, the dots.
    fn spot_state(&mut self, id: &str, cross_fade: bool) -> Option<spotlight::State> {
        let r = self.engine.ranking(id)?;
        let shown = r.spot?;
        let dots = r.dots(crate::data::model::now_ms());
        let e = self.spot_seen.entry(id.to_string()).or_insert((shown, None, Instant::now()));
        if e.0 != shown {
            *e = (shown, Some(e.0), Instant::now());
        }
        let k = if cross_fade { (e.2.elapsed().as_secs_f32() / spotlight::FADE).min(1.0) } else { 1.0 };
        if k >= 1.0 {
            e.1 = None;
        }
        Some(spotlight::State { shown, prev: e.1, k, dots, pinned: self.engine.pin(id) })
    }

    /// The section that leads for `s` right now.
    fn lead_of(&self, s: &crate::data::model::Session) -> crate::layout::relevance::Section {
        self.engine.ranking(&s.id).and_then(|r| r.lead).unwrap_or_else(|| {
            let limits = self.snapshot().limits.iter().map(|l| l.percent).fold(0.0, f32::max);
            crate::layout::relevance::lead_static(s, limits, crate::data::model::now_ms())
        })
    }

    fn celebrate(&mut self, now: f32) {
        let snap = self.feed.snap.clone();
        for s in &snap.sessions {
            let done = s.live.all_done() && !s.live.is_working;
            let before = self.done_before.insert(s.id.clone(), done);
            if done && before == Some(false) && self.current_session_id().as_deref() == Some(&s.id) {
                self.cheer = Some((s.id.clone(), now));
            }
        }
    }

    /// Three views worth trying for the session on show.
    fn suggestions(&self) -> Option<(String, [crate::layout::suggest::Suggestion; 3])> {
        let id = self.current_session_id()?;
        let snap = self.snapshot();
        let s = snap.sessions.iter().find(|s| s.id == id)?;
        let limits = snap.limits.iter().map(|l| l.percent).fold(0.0, f32::max);
        Some((id, crate::layout::suggest::top3(s, limits, crate::data::model::now_ms())))
    }

    /// Shows `id` in a suggested view (`None`: back to automatic), growing the
    /// card when the view needs more room. Picking the active view again undoes it.
    fn pick_view(&mut self, ctx: &egui::Context, id: String, pick: Option<&crate::layout::suggest::Suggestion>) {
        self.views_open = None;
        let Some(s) = pick.filter(|s| self.views.get(&id).map(|v| v.0) != Some(s.preset)) else {
            self.views.remove(&id);
            return;
        };
        if let Some(sec) = crate::layout::relevance::Section::of_preset(s.preset) {
            self.engine.chose(&id, sec);
        }
        self.views.insert(id, (s.preset, s.tier));
        // Docked, the dock sizes the card from the pick; never shrink otherwise.
        let (live, now) = self.tier_now();
        if self.docked || !live || now >= s.tier {
            return;
        }
        let t = self.config.layouts.live.thresholds[s.tier.index().saturating_sub(1).min(2)];
        self.resize_to(ctx, [t[0] + 8.0, t[1] + 8.0]);
    }

    /// Resizes the card to `size` points, keeping its bottom-right corner.
    fn resize_to(&mut self, ctx: &egui::Context, size: [f32; 2]) {
        // Resized while grown: measure from the size it grew from, never the grown one.
        let from = self.grown.take().map(|g| g.from);
        self.fits = None;
        if let Some([x, y, w, h]) = from.or_else(|| self.hwnd.and_then(crate::win::window_rect)) {
            self.anchor = Some(([x + w, y + h], 3));
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::from(size)));
    }

    /// A session needs the person: a tucked card knocks, a free one pops over.
    fn call_attention(&mut self) {
        if !self.docked {
            self.smart.raise(&self.config);
        } else if self.config.card.dock.knock {
            self.dock.knock();
        }
    }

    /// The hot corner turned on or off.
    fn set_docked(&mut self, ctx: &egui::Context, on: bool) {
        self.docked = on;
        hit::DOCKED.store(on, Ordering::Relaxed);
        self.dock = dock::Dock::default();
        self.grown = None;
        self.fits = None;
        self.expanded = false;
        // The window's smallest size: a tab is far below the card's.
        let min = if on { Vec2::splat(1.0) } else { Vec2::new(260.0, 100.0) };
        ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(min));
        if on {
            return;
        }
        self.wanted = None;
        // Back home, at the size it had there.
        if let (Some(hwnd), Some(h)) = (self.hwnd, self.home) {
            unsafe {
                let _ = SetWindowPos(hwnd, None, h[0], h[1], h[2], h[3], SWP_NOZORDER | SWP_NOACTIVATE);
            }
            self.placed = Some([h[0], h[1]]);
            self.glide = None;
        }
    }

    /// Places a docked card: the tab in its corner, or the card coming out,
    /// out, or going back; with its fade.
    fn dock_frame(&mut self, hovered: bool, dragging: bool, dt: f32, motion: bool) {
        use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VIRTUAL_KEY, VK_ESCAPE, VK_LBUTTON, VK_RBUTTON};
        let Some(hwnd) = self.hwnd else { return };
        let prefs = self.config.card.dock;
        let zoom = self.zoom();
        let monitor = crate::win::monitor_full(hwnd);
        let work = crate::win::monitor_work(hwnd);
        let cursor = crate::win::cursor();
        let key = |k: VIRTUAL_KEY| unsafe { GetAsyncKeyState(k.0 as i32) } as u16 & 0x8000 != 0;
        let f = dock::Frame {
            cursor,
            reach: (40.0 * zoom) as i32,
            hold: prefs.hold.clamp(0.2, 2.0),
            on_window: hovered,
            busy: dragging || self.editor.on || key(VK_LBUTTON) || key(VK_RBUTTON),
            esc: key(VK_ESCAPE),
            hidden: self.wanted.is_some_and(|w| w.hidden),
            dt,
            motion,
        };
        let zone = (6.0 * zoom).round().max(2.0) as i32;
        // The tab under the pointer counts; the card sliding away under it does not.
        let resting = (hovered && self.dock.tucked()) || cursor.is_some_and(|p| dock::in_corner(prefs.corner, monitor, p, zone));
        self.dock.rest(resting, &f);
        self.dock.tick(&f);

        let px = |size: [f32; 2]| [(size[0] * zoom).round() as i32, (size[1] * zoom).round() as i32];
        let tab = self.dock.tucked();
        if tab {
            self.expanded = false;
        }
        let target = {
            let snap = &self.feed.snap;
            let needs = snap.attention().is_some();
            if tab {
                let mut r = dock::tab_rect(prefs.corner, work, px(if needs { dock::TAB_ASK } else { dock::TAB }), (16.0 * zoom) as i32);
                r[0] += dock::inward(prefs.corner) * (self.dock.knock_offset() * zoom).round() as i32;
                r
            } else {
                let picked = self.current_session_id().and_then(|id| self.views.get(&id)).map(|v| match v.1 {
                    TierId::Large => config::DockSize::Large,
                    TierId::Medium => config::DockSize::Medium,
                    _ => config::DockSize::Small,
                });
                let class = picked.filter(|_| prefs.size == config::DockSize::Smart && !needs).unwrap_or_else(|| dock::class(prefs.size, needs, snap.any_working(), self.expanded));
                let mut size = dock::points(class);
                if class == config::DockSize::Large {
                    // Room for the whole question, like grow-to-fit does for a free card.
                    let shown = self.current_session_id().and_then(|id| snap.sessions.iter().find(|s| s.id == id)).filter(|s| s.needs_you());
                    if let Some(need) = shown.and_then(|s| widgets::attention::wanted_height(s, size[0] - 32.0 - 130.0)) {
                        let strip = if snap.attention().is_some_and(|a| shown.is_some_and(|s| s.id != a.id)) { 38.0 } else { 0.0 };
                        let dots = if pages::pages(snap).len() > 1 { 10.0 } else { 0.0 };
                        size[1] = size[1].max(need + strip + dots);
                    }
                    size[1] = size[1].min((work.bottom - work.top) as f32 * 0.85 / zoom);
                }
                let mut r = dock::card_rect(prefs.corner, work, px(size), (10.0 * zoom).round() as i32);
                r[0] -= dock::inward(prefs.corner) * (self.dock.slide() * zoom).round() as i32;
                r
            }
        };
        let full = (self.config.card.opacity.clamp(0.3, 1.0) * 255.0) as u8;
        let mut w = self.wanted.unwrap_or(smart::Wanted { layer: smart::Layer::Top, alpha: full, click_through: false, dodge_to: None, hidden: false });
        // Invisible for the one frame the window changes between tab and card.
        w.alpha = if tab != self.was_tab { 0 } else { (w.alpha as f32 * self.dock.fade()) as u8 };
        self.was_tab = tab;
        self.smart.apply(hwnd, w);
        if crate::win::window_rect(hwnd) != Some(target) {
            unsafe {
                let _ = SetWindowPos(hwnd, None, target[0], target[1], target[2], target[3], SWP_NOZORDER | SWP_NOACTIVATE);
            }
        }
        self.placed = Some([target[0], target[1]]);
    }

    /// Moves the window toward where it should be, a little each frame. A
    /// move or resize the card didn't make (a drag, Windows snapping, another
    /// tool) becomes the new home.
    fn glide(&mut self, appear: f32, dragging: bool) {
        let Some(hwnd) = self.hwnd else { return };
        let Some(home) = self.home else { return };
        let Some(rect) = crate::win::window_rect(hwnd) else { return };
        // Grown for a request: that size is not a new home.
        if self.grown.is_some() {
            return;
        }
        let moved_by_someone = self.placed.is_some_and(|p| p != [rect[0], rect[1]]);
        if dragging || moved_by_someone || [rect[2], rect[3]] != [home[2], home[3]] {
            self.placed = Some([rect[0], rect[1]]);
            self.glide = None;
            if self.home != Some(rect) {
                self.home = Some(rect);
                self.config.card.rect = Some(rect);
                self.smart.forget_dodge();
                self.mark_dirty();
            }
            return;
        }
        let target = self.wanted.and_then(|w| w.dodge_to).unwrap_or([home[0], home[1]]);
        let lift = (1.0 - appear) * 18.0;
        let goal = [target[0] as f32, target[1] as f32 + lift];
        let at = self.glide.unwrap_or([rect[0] as f32, rect[1] as f32]);
        let k = if self.motion.enabled && self.motion.fx.appear { 0.22 } else { 1.0 };
        let next = [at[0] + (goal[0] - at[0]) * k, at[1] + (goal[1] - at[1]) * k];
        let settled = (next[0] - goal[0]).abs() < 0.6 && (next[1] - goal[1]).abs() < 0.6;
        let place = if settled { goal } else { next };
        let to = [place[0].round() as i32, place[1].round() as i32];
        if to != [rect[0], rect[1]] {
            unsafe {
                let _ = SetWindowPos(hwnd, None, to[0], to[1], 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            }
        }
        self.placed = Some(to);
        self.glide = if settled { None } else { Some(next) };
    }

    /// Grows the card to show a whole request (asked with Show, or a question
    /// with choices), and puts it back once nothing waits on the person.
    fn fit_request(&mut self, snap: &Snapshot, editing: bool, dots: bool) {
        let Some(hwnd) = self.hwnd else { return };
        let session = self.current_session_id().and_then(|id| snap.sessions.iter().find(|s| s.id == id));
        let waiting = session.filter(|s| s.needs_you() && !editing && self.config.smart.attention_view && self.config.smart.show_details && !self.pager.snoozed(&s.id));
        if waiting.is_none() {
            self.expanded = false;
        }
        let choices = |s: &&crate::data::model::Session| s.ask.as_ref().is_some_and(|a| a.questions.iter().map(|q| q.options.len()).sum::<usize>() >= 2 || a.questions.len() >= 2);
        let wanted = waiting.filter(|s| self.expanded || (self.config.smart.grow_to_fit && choices(s)));
        let Some(sess) = wanted else {
            self.fits = None;
            if let Some(g) = self.grown.take() {
                // Back to the old size; a drag while grown keeps its offset.
                let now = crate::win::window_rect(hwnd).unwrap_or(g.to);
                let to = [g.from[0] + now[0] - g.to[0], g.from[1] + now[1] - g.to[1], g.from[2], g.from[3]];
                unsafe {
                    let _ = SetWindowPos(hwnd, None, to[0], to[1], to[2], to[3], SWP_NOZORDER | SWP_NOACTIVATE);
                }
                self.placed = Some([to[0], to[1]]);
                self.glide = None;
            }
            return;
        };
        let key = (sess.id.clone(), sess.ask.clone().unwrap_or_default());
        let Some(now) = crate::win::window_rect(hwnd) else { return };
        if self.grown.as_ref().is_some_and(|g| g.key == key) || (self.grown.is_none() && self.fits.as_ref() == Some(&(key.clone(), [now[2], now[3]]))) {
            return;
        }
        let from = self.grown.as_ref().map_or(now, |g| g.from);
        let zoom = self.zoom();
        // Sized once for the grown (roomier) page, so the new tier can't change the answer.
        let width = (from[2] as f32 / zoom).max(460.0);
        let inner = width - 32.0 - if width - 32.0 > 520.0 { 130.0 } else { 0.0 };
        let Some(need) = crate::card::widgets::attention::wanted_height(sess, inner) else { return };
        let strip = if snap.attention().is_some_and(|a| a.id != sess.id) { 38.0 } else { 0.0 };
        let need = need + strip + if dots { 10.0 } else { 0.0 };
        let work = crate::win::monitor_work(hwnd);
        let max_h = (work.bottom - work.top) as f32 * 0.85 / zoom;
        let height = need.min(max_h).max(from[3] as f32 / zoom);
        let size = [(width * zoom).round() as i32, (height * zoom).round() as i32];
        if size[0] <= from[2] && size[1] <= from[3] {
            // Already big enough; nothing to undo later.
            match &mut self.grown {
                Some(g) => g.key = key,
                None => self.fits = Some((key, [now[2], now[3]])),
            }
            return;
        }
        let to = smart::grow_rect(from, size, work);
        unsafe {
            let _ = SetWindowPos(hwnd, None, to[0], to[1], to[2], to[3], SWP_NOZORDER | SWP_NOACTIVATE);
        }
        self.placed = Some([to[0], to[1]]);
        self.glide = None;
        self.grown = Some(Grown { from, to, key });
    }

    fn keep_anchor(&mut self) {
        let Some((corner, wait)) = self.anchor else { return };
        if wait > 0 {
            self.anchor = Some((corner, wait - 1));
            return;
        }
        self.anchor = None;
        if let Some(hwnd) = self.hwnd {
            if let Some([_, _, w, h]) = crate::win::window_rect(hwnd) {
                let work = crate::win::monitor_work(hwnd);
                let x = (corner[0] - w).min(work.right - w).max(work.left);
                let y = (corner[1] - h).min(work.bottom - h).max(work.top);
                self.home = Some([x, y, w, h]);
                self.config.card.rect = self.home;
                self.placed = Some([x, y]);
                self.mark_dirty();
                unsafe {
                    let _ = SetWindowPos(hwnd, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                }
            }
        }
    }
}

impl eframe::App for CardApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        if self.config.card.backdrop == config::Backdrop::Solid {
            [0.0, 0.0, 0.0, 1.0]
        } else {
            [0.0, 0.0, 0.0, 0.0]
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.frames == 0 {
            if let Some(hwnd) = self.hwnd {
                hit::install(hwnd, &ctx);
                if self.docked {
                    ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(Vec2::splat(1.0)));
                }
                unsafe {
                    let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                    SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | (WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0) as isize);
                }
            }
        }
        if self.frames < 3 {
            if let Some(hwnd) = self.hwnd {
                let [x, y, w, h] = initial_rect(hwnd, self.config.card.rect);
                unsafe {
                    // Starts a little low; the glide lifts it home as it fades in.
                    let _ = SetWindowPos(hwnd, None, x, y + 18, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
                }
                if self.docked {
                    self.smart.apply(hwnd, smart::Wanted { layer: smart::Layer::Top, alpha: 0, click_through: false, dodge_to: None, hidden: false });
                }
                if self.frames == 2 {
                    self.home = Some([x, y, w, h]);
                    self.placed = Some([x, y + 18]);
                }
            }
        }
        self.frames += 1;
        if let Some(next) = self.watch.poll() {
            self.apply_config(&ctx, next);
        }
        if self.config.card.dock.on() != self.docked {
            self.set_docked(&ctx, self.config.card.dock.on());
        }
        let changed = self.feed.poll();
        if changed {
            self.pager.update(&self.feed.snap.clone(), self.config.smart.follow, self.config.smart.jump);
            let snap = &self.feed.snap;
            self.views.retain(|id, _| snap.sessions.iter().any(|s| &s.id == id));
        }
        // Two waiting sessions would resize a grown card every few seconds.
        if self.grown.is_none() {
            self.pager.rotate(&self.feed.snap);
        }
        hit::MENU.lock().map(|mut m| *m = self.menu_items()).ok();
        for cmd in hit::take() {
            self.last_activity = Instant::now();
            self.handle(&ctx, cmd);
        }
        self.keep_anchor();

        let dt = self.last_frame.elapsed().as_secs_f32().min(0.1);
        self.last_frame = Instant::now();
        let now = self.born.elapsed().as_secs_f32();
        let fx = self.config.motion.effects();
        let motion_on = anim::motion_allowed() && self.config.motion.preset != config::MotionPreset::Off && !self.config.card.calm;
        self.motion.fx = fx;
        self.motion.frame(now, dt * self.config.motion.speed, motion_on);
        if changed {
            self.celebrate(now);
        }
        self.tick_engine();

        let dark = dark_mode(self.config.card.theme);
        if let Some(hwnd) = self.hwnd {
            if self.border != Some((dark, self.config.card.rounded)) {
                set_border(hwnd, dark, self.config.card.rounded);
                self.border = Some((dark, self.config.card.rounded));
            }
            if self.backdrop != Some(self.config.card.backdrop) {
                set_backdrop(hwnd, self.config.card.backdrop);
                self.backdrop = Some(self.config.card.backdrop);
            }
        }

        let hovered = self.hwnd.and_then(crate::win::window_rect).zip(crate::win::cursor()).is_some_and(|([x, y, w, h], [cx, cy])| cx >= x && cx < x + w && cy >= y && cy < y + h);
        if hovered {
            self.hover_since.get_or_insert(Instant::now());
            self.last_activity = Instant::now();
            self.last_touch = Instant::now();
        } else {
            self.hover_since = None;
        }
        if self.snapshot().any_working() {
            self.last_activity = Instant::now();
        }
        let dragging = hit::dragging();
        self.housekeeping(&ctx);

        // Smart window behaviour, ten times a second.
        if self.last_smart.elapsed() > Duration::from_millis(100) && self.frames > 3 {
            self.last_smart = Instant::now();
            if let Some(hwnd) = self.hwnd {
                // A monitor went away: come back to one.
                if let Some([x, y, w, h]) = self.home {
                    let r = RECT { left: x, top: y, right: x + w, bottom: y + h };
                    if unsafe { MonitorFromRect(&r, MONITOR_DEFAULTTONULL) }.is_invalid() {
                        self.home = Some(initial_rect(hwnd, None));
                        self.smart.forget_dodge();
                    }
                }
                let urgent = self.snapshot().attention().is_some();
                let inputs = smart::Inputs { config: &self.config, home: self.home, hovered, idle_for: self.last_activity.elapsed(), untouched: self.last_touch.elapsed(), urgent, editing: self.editor.on, dragging, docked: self.docked, tucked: self.dock.tucked() };
                let w = self.smart.decide(hwnd, &inputs);
                // A docked card's fade is applied every frame by the dock.
                if !self.docked {
                    self.smart.apply(hwnd, w);
                }
                if dragging {
                    self.glide = None;
                }
                self.wanted = Some(w);
            }
        }
        let appear = if motion_on && fx.appear { ease_out_cubic(now / 0.35) } else { 1.0 };
        if self.frames > 3 {
            if self.docked {
                self.dock_frame(hovered, dragging, dt, motion_on);
            } else {
                self.glide(appear, dragging);
            }
        }

        let rect = ui.max_rect();
        ui.set_opacity(appear);
        let (mut t, accent) = skins::resolve(&self.config.card, dark);
        let translucent = self.config.card.backdrop != config::Backdrop::Solid;
        if translucent {
            t.surface = t.surface.gamma_multiply(0.72);
        }
        // Liquid Glass needs the opaque (Solid) window; it draws its own refracted backdrop.
        let glass_skin = skins::is_glass(&self.config.card) && !translucent;
        glass::begin_frame(t.dark, self.config.card.glass.refraction);
        if let Some(h) = self.hwnd {
            // Tucked into a corner there is no body to refract: stop copying the screen.
            self.glass.tick(h, glass_skin && !(self.docked && self.dock.tucked()), self.config.card.glass.quality);
        }
        if glass_skin {
            glass::body(ui.painter(), rect, t.surface, t.dark, self.config.card.glass.refraction);
        } else {
            ui.painter().rect_filled(rect, CornerRadius::ZERO, t.surface);
        }
        let snap = self.feed.snap.clone();
        if self.docked && self.dock.tucked() {
            let knock = self.dock.knock_offset();
            let mut d = Draw { ui, p: ui.painter().with_clip_rect(rect), t, m: &mut self.motion, accent, preview: false, mascot: self.config.motion.mascot };
            dock::paint(&mut d, rect, &snap, knock);
            ctx.request_repaint_after(Duration::from_millis(if self.dock.animating() { 16 } else { 60 }));
            hit::commit(ctx.pixels_per_point());
            return;
        }
        let list = pages::pages(&snap);
        let index = self.pager.index(&list);
        let live_set = self.pager.current != Page::Idle;
        let set = if live_set { &self.config.layouts.live } else { &self.config.layouts.idle };
        let tier = set.tier([rect.width(), rect.height()]);
        let shown = match &self.pager.current {
            Page::Session(id) => snap.sessions.iter().find(|x| &x.id == id),
            _ => None,
        };
        // `PULSE_PRESET` shows one preset, for screenshots and trying them out.
        let forced = std::env::var("PULSE_PRESET").ok().and_then(|n| crate::layout::model::presets::by_name(&n)).filter(|_| live_set);
        // Focus mode: just the progress and what's happening now.
        // A view picked for this session beats Focus mode (the layout editor edits the person's own).
        let forced = forced.or_else(|| shown.filter(|_| live_set && !self.editor.on).and_then(|s| self.views.get(&s.id)).and_then(|v| crate::layout::model::presets::by_name(v.0)));
        let forced = forced.or_else(|| (self.config.card.focus && live_set && !self.editor.on).then(|| crate::layout::model::presets::by_name("Focus")).flatten());
        let auto = forced.is_none() && shown.is_some() && self.config.layout_mode == config::LayoutMode::Auto;
        let layout = match (forced, shown) {
            (Some(p), _) => p.get(tier).clone(),
            (None, Some(sess)) if self.config.layout_mode == config::LayoutMode::Auto => crate::layout::auto::live(sess, tier, self.lead_of(sess)),
            _ => set.get(tier).clone(),
        };
        let editing = self.editor.on && self.pager.current != Page::Overview;
        // Undo steps belong to one tier; resizing into another starts afresh.
        if editing && self.editor.at != Some((live_set, tier)) {
            self.editor.undo.clear();
            self.editor.at = Some((live_set, tier));
        }
        let (edit_top, edit_bottom) = edit::Editor::insets();
        let bottom_reserve = if editing { edit_bottom } else if list.len() > 1 { 10.0 } else { 0.0 };

        // Slide the new page in from the side it came from.
        let since = self.pager.changed_at.elapsed().as_secs_f32();
        let slide = if motion_on && fx.page_slide && self.pager.direction != 0.0 && since < 0.3 {
            self.motion.busy = true;
            (1.0 - ease_out_cubic(since / 0.3)) * self.pager.direction * rect.width() * 0.18
        } else {
            0.0
        };
        let mut page_rect = rect.translate(Vec2::new(slide, 0.0));
        if editing {
            page_rect.min.y += edit_top;
        }

        // The views popover closes on a page change, Esc or leaving the card.
        let esc = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE.0 as i32) } as u16 & 0x8000 != 0;
        if self.views_open.is_some() && (self.views_open != self.current_session_id() || esc || !hovered || editing) {
            self.views_open = None;
        }
        let views_button = self.current_session_id().map(|_| self.views_open.is_some());
        let views_data = self.views_open.as_ref().and(self.suggestions()).map(|(id, items)| {
            let active = self.views.get(&id).map(|v| v.0);
            (id, items, active)
        });
        let cheer = self.cheer.as_ref().filter(|(id, _)| self.current_session_id().as_deref() == Some(id)).map(|(_, at)| now - at);
        let spot = match shown {
            Some(s) if auto && tier == TierId::Compact && !editing => {
                let fade = motion_on && fx.tweens;
                self.spot_state(&s.id, fade)
            }
            _ => None,
        };
        let mut d = Draw { ui, p: ui.painter().with_clip_rect(rect), t, m: &mut self.motion, accent, preview: false, mascot: self.config.motion.mascot };
        if slide != 0.0 {
            d.p.multiply_opacity(1.0 - slide.abs() / (rect.width() * 0.18) * 0.7);
        }
        let (feet, click) = match &self.pager.current {
            Page::Overview => (None, render::overview(&mut d, page_rect, &snap, tier, bottom_reserve)),
            page => {
                let session = match page {
                    Page::Session(id) => snap.sessions.iter().find(|s| &s.id == id),
                    _ => None,
                };
                let attention = !editing && self.config.smart.attention_view && session.is_some_and(|x| !self.pager.snoozed(&x.id));
                let view = View { snap: &snap, session, tier, layout: &layout, mascot: self.config.motion.mascot, cheer, mascot_scale: self.config.motion.mascot_scale, mascot_tint: mascot_tint(&self.config, accent), minions: self.config.motion.minions, attention, expanded: self.expanded, details: self.config.smart.show_details, spot: spot.as_ref() };
                render::page(&mut d, page_rect, &view, bottom_reserve)
            }
        };
        d.p = ui.painter().clone();

        let mut edit_change = None;
        if editing {
            let drawn = d.m.drawn.clone();
            let palette: Vec<crate::layout::model::Comp> = if live_set { crate::layout::model::Comp::all().collect() } else { crate::layout::model::Comp::ANYTIME.to_vec() };
            let title = format!("Editing the {} layout · drag to move · drop on the tray to remove", tier.label());
            edit_change = self.editor.overlay(&mut d, rect, &layout, &palette, &drawn, &title);
        }

        // Page dots, and arrows on hover.
        let statuses: Vec<(Option<Status>, bool)> = list
            .iter()
            .map(|p| match p {
                Page::Session(id) => (snap.sessions.iter().find(|s| &s.id == id).map(|s| s.status), false),
                _ => (None, false),
            })
            .collect();
        let dot_click = if editing { None } else { render::dots(&mut d, rect, &statuses, index, self.config.smart.follow && !self.pager.held()) };
        let mut arrow = 0;
        if hovered && list.len() > 1 && !editing {
            let shown = d.m.spring("arrows", 1.0, 300.0);
            let mid = rect.center().y;
            let mut p = d.p.clone();
            p.multiply_opacity(shown * 0.9);
            let saved = std::mem::replace(&mut d.p, p);
            if ghost(&mut d, Rect::from_center_size(Pos2::new(rect.left() + 12.0, mid), Vec2::new(20.0, 34.0)), "prev", LucideIcon::ChevronLeft, "Previous (Shift + scroll)", false).clicked() {
                arrow = -1;
            }
            if ghost(&mut d, Rect::from_center_size(Pos2::new(rect.right() - 12.0, mid), Vec2::new(20.0, 34.0)), "next", LucideIcon::ChevronRight, "Next (Shift + scroll)", false).clicked() {
                arrow = 1;
            }
            d.p = saved;
        }

        // The toolbar, top right, on hover.
        let s = render::scale(tier);
        let bar_area = Rect::from_min_max(Pos2::new(rect.left() + s.pad, rect.top() + 6.0), Pos2::new(rect.right() - 6.0, rect.top() + 40.0));
        let action = if editing { None } else { widgets::chrome::toolbar(&mut d, bar_area, hovered, self.config.card.pinned, self.config.card.window_mode, tier >= TierId::Medium, views_button) };
        // The suggested views, under the toolbar.
        let mut view_pick = None;
        if let Some((id, items, active)) = views_data {
            view_pick = widgets::chrome::views(&mut d, rect, &items, active, tier).map(|p| match p {
                widgets::chrome::ViewPick::Pick(i) => (id, Some(items[i].clone())),
                widgets::chrome::ViewPick::Auto => (id, None),
            });
        }
        let busy = d.m.busy;
        d.m.sweep();

        // Celebration.
        if let (Some(c), true) = (cheer, fx.celebration && motion_on) {
            if c < 0.05 {
                let at = feet.unwrap_or(Pos2::new(rect.center().x, rect.top() + 30.0)) + Vec2::new(0.0, -14.0);
                let colors = [accent, DONE, theme::hex(0x60A5FA), theme::hex(0xFBBF24), theme::hex(0xF472B6)];
                match self.config.motion.celebration {
                    Celebration::Confetti => self.confetti.burst(at, &colors),
                    Celebration::Fireworks => {
                        for k in 0..3 {
                            self.confetti.burst(Pos2::new(rect.left() + rect.width() * (0.25 + 0.25 * k as f32), rect.top() + rect.height() * 0.35), &colors);
                        }
                    }
                    Celebration::Sparkle => self.confetti.burst(at, &[Color32::WHITE, theme::hex(0xFBBF24)]),
                    Celebration::None => {}
                }
            }
        }
        if self.cheer.as_ref().is_some_and(|(_, at)| now - at > 3.0) {
            self.cheer = None;
        }
        self.confetti.paint(ui.painter(), dt, rect);

        if let Some(i) = dot_click {
            if let Some(p) = list.get(i) {
                self.pager.pick(&list, p.clone());
            }
        }
        if arrow != 0 {
            self.pager.step(&list, arrow);
        }
        match click {
            Some(Click::Focus(id)) => {
                self.pager.pick(&list, Page::Session(id.clone()));
                self.open_session(&id);
            }
            Some(Click::Page(id)) => self.pager.pick(&list, Page::Session(id)),
            Some(Click::Snooze(id)) => {
                self.pager.snooze(&id);
                self.expanded = false;
            }
            Some(Click::Expand) => {
                self.expanded = !self.expanded;
                if let Some(s) = self.current_session_id().and_then(|id| self.snapshot().sessions.iter().find(|s| s.id == id).map(|s| (id, crate::layout::relevance::has_plan(s)))) {
                    self.engine.chose(&s.0, if s.1 { crate::layout::relevance::Section::Plan } else { crate::layout::relevance::Section::Now });
                }
            }
            Some(Click::Pin(sec)) => {
                if let Some(id) = self.current_session_id() {
                    self.engine.toggle_pin(&id, sec);
                }
            }
            None => {}
        }
        if let Some((id, pick)) = view_pick {
            self.pick_view(&ctx, id, pick.as_ref());
        }
        if let Some(change) = edit_change {
            self.apply_edit(change, live_set, tier);
        }
        if let Some(action) = action {
            use widgets::chrome::ToolbarAction as A;
            match action {
                A::Pin => {
                    self.config.card.pinned = !self.config.card.pinned;
                    self.save_card_fields();
                }
                A::Mode => {
                    self.config.card.window_mode = self.config.card.window_mode.next();
                    self.save_card_fields();
                }
                A::Layout => self.toggle_editing(),
                // Docked: the dock sizes the card; this asks for the large one.
                A::Resize if self.docked => self.expanded = !self.expanded,
                A::Resize => self.resize_to(&ctx, if tier >= TierId::Medium { COMPACT_SIZE } else { EXPANDED_SIZE }),
                A::Views => {
                    let id = self.current_session_id();
                    self.views_open = if self.views_open.is_some() { None } else { id };
                }
                A::Open => self.open_current(),
                A::Close if self.docked => self.dock.tuck(),
                A::Close => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            }
        }

        // Not while a resize settles: its corner would take a grown size as home.
        if self.anchor.is_none() && !self.docked {
            self.fit_request(&snap, editing, list.len() > 1);
        }

        let working = snap.any_working();
        let repaint = if busy || self.confetti.is_active() || self.cheer.is_some() || now < 0.6 || self.glide.is_some() {
            16
        } else if (working || snap.attention().is_some()) && motion_on {
            // Pixel sprites and the step sweep read fine at 20 fps.
            50
        } else if hovered {
            33
        } else {
            // Only the clock moves.
            500
        };
        // Docked: watch for Esc and the pointer leaving; every frame while it slides.
        let repaint = if self.docked && self.dock.animating() { 16 } else if self.docked { repaint.min(50) } else { repaint };
        ctx.request_repaint_after(Duration::from_millis(repaint));
        hit::commit(ctx.pixels_per_point());
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.engine.save();
        if self.dirty_since.is_some() {
            self.save_card_fields();
        }
    }
}
