//! The agent: a small background process with a tray icon. It watches the
//! sessions, decides when the card appears and goes, handles the global
//! hotkeys and keeps the start-with-Windows setting. It draws nothing itself.

pub mod hotkeys;

use std::collections::HashMap;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::{Duration, Instant};

use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_WARNING, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DispatchMessageW, GetCursorPos, GetMessageW, IsIconic, KillTimer, PostQuitMessage,
    RegisterClassW, RegisterWindowMessageW, SetForegroundWindow, SetTimer, TrackPopupMenu, TranslateMessage, HMENU, MF_CHECKED, MF_POPUP, MF_SEPARATOR, MF_STRING, MSG,
    TPM_RETURNCMD, TPM_RIGHTBUTTON, WINDOW_EX_STYLE, WM_APP, WM_COMMAND, WM_DESTROY, WM_HOTKEY, WM_LBUTTONUP, WM_RBUTTONUP, WM_TIMER, WNDCLASSW, WS_OVERLAPPED,
};

use crate::card::{self, command};
use crate::config::{self, Config, LaunchMode, WindowMode};
use crate::data::model::{now_ms, Source, Status};
use crate::data::{Feed, FeedSettings};

pub const AGENT_MUTEX: &str = "Local\\ClaudePulse";
const WM_TRAY: u32 = WM_APP + 1;
/// The person clicked the tray balloon.
const NIN_BALLOONUSERCLICK: u32 = 0x0405;
const TIMER: usize = 1;

mod ids {
    pub const SHOW: u32 = 100;
    pub const HIDE: u32 = 101;
    pub const OVERVIEW: u32 = 102;
    pub const SETTINGS: u32 = 103;
    pub const LAYOUT: u32 = 104;
    pub const PAUSE: u32 = 105;
    pub const RESUME: u32 = 106;
    pub const QUIT: u32 = 107;
    pub const MODE: u32 = 110;
    pub const LAUNCH: u32 = 120;
}

static TASKBAR_CREATED: AtomicIsize = AtomicIsize::new(0);

/// `claude-pulse.exe` with no mode flag. `--show` asks a running agent's card
/// to open (or starts everything when nothing runs).
pub fn run(args: &[String]) {
    let show = args.iter().any(|a| a == "--show");
    let Some(_instance) = crate::win::claim(AGENT_MUTEX) else {
        // Already running: a second start (say, from the Start menu) opens the card.
        if !card::send(command::PEEK) {
            crate::win::launch(&["--card", "--asked"]);
        }
        return;
    };
    let config = config::load();
    if !std::path::Path::new(&crate::paths::config_path()).exists() {
        config::save(&config);
    }
    if config.launch.start_with_windows != crate::win::autostart_enabled() {
        crate::win::set_autostart(config.launch.start_with_windows);
    }
    let Some(hwnd) = create_window() else { return };
    let mut agent = Agent::new(hwnd, config);
    agent.tray(NIM_ADD);
    agent.hotkeys();
    if show || agent.config.launch.mode == LaunchMode::Always {
        crate::win::launch(&["--card", "--asked"]);
    } else if agent.config.card.dock.on() {
        // Tucked into its corner, ready for the pointer.
        crate::win::launch(&["--card"]);
    }
    unsafe {
        SetTimer(Some(hwnd), TIMER, 500, None);
        AGENT.with(|a| *a.borrow_mut() = Some(agent));
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let _ = KillTimer(Some(hwnd), TIMER);
    }
    AGENT.with(|a| {
        if let Some(agent) = a.borrow_mut().take() {
            agent.tray(NIM_DELETE);
        }
    });
}

thread_local! {
    static AGENT: std::cell::RefCell<Option<Agent>> = const { std::cell::RefCell::new(None) };
}

fn create_window() -> Option<HWND> {
    let class = crate::win::wide("ClaudePulse.Agent");
    let title = crate::win::wide("Pulse for Claude Code agent");
    unsafe {
        let instance = GetModuleHandleW(None).ok()?;
        let wc = WNDCLASSW { lpfnWndProc: Some(procedure), hInstance: instance.into(), lpszClassName: PCWSTR(class.as_ptr()), ..Default::default() };
        RegisterClassW(&wc);
        let created = crate::win::wide("TaskbarCreated");
        TASKBAR_CREATED.store(RegisterWindowMessageW(PCWSTR(created.as_ptr())) as isize, Ordering::Relaxed);
        CreateWindowExW(WINDOW_EX_STYLE(0), PCWSTR(class.as_ptr()), PCWSTR(title.as_ptr()), WS_OVERLAPPED, 0, 0, 0, 0, None, None, Some(instance.into()), None).ok()
    }
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let handled = match msg {
        WM_TIMER if wparam.0 == TIMER => AGENT.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(|a| a.tick()))).is_some(),
        WM_HOTKEY => AGENT.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(|a| a.hotkey(wparam.0 as i32)))).is_some(),
        WM_TRAY => {
            let event = (lparam.0 & 0xFFFF) as u32;
            if event == WM_LBUTTONUP {
                AGENT.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(|a| a.toggle())));
            } else if event == NIN_BALLOONUSERCLICK {
                AGENT.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(|a| a.open_card())));
            } else if event == WM_RBUTTONUP {
                AGENT.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(|a| a.menu())));
            }
            true
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            true
        }
        m if m as isize == TASKBAR_CREATED.load(Ordering::Relaxed) && m != 0 => {
            // Explorer restarted: the tray icon must be added again.
            AGENT.with(|a| a.try_borrow().ok().and_then(|a| a.as_ref().map(|a| a.tray(NIM_ADD))));
            true
        }
        WM_COMMAND => false,
        _ => false,
    };
    if handled {
        LRESULT(0)
    } else {
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }
}

struct Agent {
    hwnd: HWND,
    config: Config,
    watch: config::Watch,
    feed: Feed,
    /// Session id → the window it lives in, refreshed every few seconds.
    hosts: HashMap<String, (Option<HWND>, Instant)>,
    away_since: Option<Instant>,
    auto_shown: bool,
    last_attention: Vec<String>,
    sounds: crate::sound::Tracker,
    idle_since: Option<Instant>,
    hotkey_errors: Vec<String>,
    tip: String,
    /// Session id → reminders already given for its current request (0–2).
    nudged: HashMap<String, u8>,
}

impl Agent {
    fn new(hwnd: HWND, config: Config) -> Self {
        let feed = Feed::start(FeedSettings { usage_polling: false, stats: false }, || {});
        Self {
            hwnd,
            watch: config::Watch::new(),
            feed,
            hosts: HashMap::new(),
            away_since: None,
            auto_shown: false,
            last_attention: Vec::new(),
            sounds: Default::default(),
            idle_since: None,
            hotkey_errors: Vec::new(),
            tip: String::new(),
            nudged: HashMap::new(),
            config,
        }
    }

    fn tray(&self, action: windows::Win32::UI::Shell::NOTIFY_ICON_MESSAGE) {
        let mut nid = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: self.hwnd, uID: 1, ..Default::default() };
        nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        nid.uCallbackMessage = WM_TRAY;
        nid.hIcon = crate::win::app_icons().1;
        let tip: Vec<u16> = if self.tip.is_empty() { "Pulse for Claude Code".to_string() } else { self.tip.clone() }.encode_utf16().take(127).collect();
        nid.szTip[..tip.len()].copy_from_slice(&tip);
        unsafe {
            if !Shell_NotifyIconW(action, &nid).as_bool() && action == NIM_ADD {
                let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
            }
        }
    }

    /// A Windows notification from the tray, for when the card can't be seen.
    fn balloon(&self, title: &str, body: &str) {
        let mut nid = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: self.hwnd, uID: 1, ..Default::default() };
        nid.uFlags = NIF_INFO;
        nid.dwInfoFlags = NIIF_WARNING;
        let put = |dst: &mut [u16], s: &str| {
            let v: Vec<u16> = s.encode_utf16().take(dst.len() - 1).collect();
            dst[..v.len()].copy_from_slice(&v);
        };
        put(&mut nid.szInfoTitle, title);
        put(&mut nid.szInfo, body);
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    fn hotkeys(&mut self) {
        self.hotkey_errors = hotkeys::register(self.hwnd, &self.config.hotkeys);
        let _ = crate::paths::write_json_atomic(&crate::paths::app_dir().join("hotkeys-status.json"), &self.hotkey_errors);
    }

    fn hotkey(&mut self, id: i32) {
        match id {
            hotkeys::TOGGLE => self.toggle(),
            hotkeys::NEXT => self.send_or_open(command::NEXT),
            hotkeys::PREV => self.send_or_open(command::PREV),
            hotkeys::MODE if !card::send(command::CYCLE_MODE) => {
                self.config.card.window_mode = self.config.card.window_mode.next();
                config::save(&self.config);
                self.watch.saved();
            }
            hotkeys::PEEK => self.send_or_open(command::PEEK),
            hotkeys::EDIT => self.send_or_open(command::EDIT),
            _ => {}
        }
    }

    fn send_or_open(&mut self, cmd: usize) {
        if !card::send(cmd) {
            self.open_card();
        }
    }

    fn open_card(&mut self) {
        self.auto_shown = false;
        crate::win::launch(&["--card", "--asked"]);
    }

    fn toggle(&mut self) {
        if crate::win::running(card::CARD_MUTEX) {
            // A corner-tucked card comes out or goes back; it never closes.
            card::send(if self.config.card.dock.on() { command::PEEK } else { command::CLOSE });
        } else {
            self.open_card();
        }
    }

    fn host(&mut self, id: &str, pid: u32, project: &str, source: Source) -> Option<HWND> {
        let fresh = self.hosts.get(id).is_some_and(|(_, at)| at.elapsed() < Duration::from_secs(8));
        if !fresh {
            let hwnd = crate::win::host_window(pid, project, source == Source::Desktop);
            self.hosts.insert(id.to_string(), (hwnd, Instant::now()));
        }
        self.hosts.get(id).and_then(|(h, _)| *h)
    }

    /// Plays `e` unless something says to keep quiet.
    fn ring(&mut self, e: crate::sound::Event, session: Option<&str>, snap: &crate::data::Snapshot) {
        let prefs = &self.config.sound;
        if !prefs.wants(e) || self.config.quiet_until > now_ms() || card::smart::quiet_time() {
            return;
        }
        if self.config.card.focus && !e.urgent() {
            return;
        }
        let hour = ((now_ms() as i64 / 1000 + crate::data::stats::utc_offset_minutes() * 60).rem_euclid(86_400) / 3600) as u8;
        if crate::sound::in_quiet_hours(hour, prefs.quiet_from, prefs.quiet_to) {
            return;
        }
        let (pack, volume, only_away) = (prefs.pack, prefs.volume, prefs.only_away);
        if only_away {
            if let Some(s) = session.and_then(|id| snap.sessions.iter().find(|s| s.id == id)) {
                let host = self.host(&s.id, s.pid, &s.project, s.source);
                if host.is_some() && host == crate::win::foreground() {
                    return;
                }
            }
        }
        crate::sound::play(pack, e, volume);
    }

    fn tick(&mut self) {
        if let Some(next) = self.watch.poll() {
            let keys_changed = next.hotkeys != self.config.hotkeys;
            if next.launch.start_with_windows != self.config.launch.start_with_windows {
                crate::win::set_autostart(next.launch.start_with_windows);
            }
            // The hot corner just turned on: the card goes to its corner.
            if next.card.dock.on() && !self.config.card.dock.on() && !crate::win::running(card::CARD_MUTEX) {
                crate::win::launch(&["--card"]);
            }
            self.config = next;
            if keys_changed {
                hotkeys::unregister(self.hwnd);
                self.hotkeys();
            }
        }
        self.feed.poll();
        let snap = self.feed.snap.clone();
        let card_open = crate::win::running(card::CARD_MUTEX);

        // Tray tooltip: how things stand.
        let working = snap.sessions.iter().filter(|s| s.status == Status::Working).count();
        let needs = snap.sessions.iter().filter(|s| s.needs_you()).count();
        let tip = match (snap.sessions.len(), working, needs) {
            (0, _, _) => "Pulse for Claude Code: no sessions".to_string(),
            (n, w, 0) => format!("Pulse for Claude Code: {n} session{}, {w} working", if n == 1 { "" } else { "s" }),
            (n, _, k) => format!("Pulse for Claude Code: {n} session{}, {k} need{} you", if n == 1 { "" } else { "s" }, if k == 1 { "s" } else { "" }),
        };
        if tip != self.tip {
            self.tip = tip;
            self.tray(NIM_MODIFY);
        }

        let limits: Vec<(&'static str, f32)> = snap.limits.iter().map(|l| (l.label, l.percent)).collect();
        for (id, e) in self.sounds.update(&snap.sessions, &limits) {
            self.ring(e, id.as_deref(), &snap);
        }

        // A session newly needs the person.
        let needing: Vec<String> = snap.sessions.iter().filter(|s| s.needs_you()).map(|s| s.id.clone()).collect();
        let new_need = needing.iter().any(|id| !self.last_attention.contains(id));
        self.last_attention = needing;
        let quiet = self.config.quiet_until > now_ms();
        if new_need && self.config.launch.attention_popups && !quiet {
            let focused_on_it = snap.sessions.iter().filter(|s| s.needs_you()).any(|s| {
                let host = self.host(&s.id, s.pid, &s.project, s.source);
                host.is_some() && host == crate::win::foreground()
            });
            if !focused_on_it {
                if card_open {
                    card::send(command::ATTENTION);
                } else {
                    crate::win::launch(&["--card", "--attention"]);
                }
            }
        }
        // The card steps aside for fullscreen, so say it where Windows will.
        if new_need && !quiet && card::smart::fullscreen_app(card::find_card().unwrap_or_default()) {
            if let Some(s) = snap.sessions.iter().find(|s| s.needs_you()) {
                let what = s.ask.as_ref().map_or(s.status.label().to_string(), |a| a.headline.clone());
                self.balloon("Claude needs you", &format!("{} · {what}", s.project));
            }
        }
        // Still waiting after 2 and 5 minutes: remind once at each.
        self.nudged.retain(|id, _| snap.sessions.iter().any(|s| &s.id == id && s.needs_you()));
        let mut rings = Vec::new();
        if self.config.smart.nudge && !quiet {
            for s in snap.sessions.iter().filter(|s| s.needs_you() && s.waiting_since > 0) {
                let waited = now_ms().saturating_sub(s.waiting_since);
                let stage = if waited > 300_000 { 2 } else if waited > 120_000 { 1 } else { 0 };
                let given = self.nudged.entry(s.id.clone()).or_insert(stage);
                if stage > *given {
                    *given = stage;
                    rings.push(s.id.clone());
                    if card_open {
                        card::send(command::ATTENTION);
                    } else {
                        crate::win::launch(&["--card", "--attention"]);
                    }
                }
            }
        }

        for id in rings {
            self.ring(crate::sound::Event::Nudge, Some(&id), &snap);
        }

        match self.config.launch.mode {
            LaunchMode::WhenAway => self.when_away(&snap, card_open),
            LaunchMode::WhileWorking => {
                if working > 0 {
                    self.idle_since = None;
                    if !card_open {
                        self.auto_shown = true;
                        crate::win::launch(&["--card"]);
                    }
                } else if card_open && self.auto_shown && needs == 0 && self.idle_since.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(60) {
                    card::send(command::AUTO_CLOSE);
                    self.auto_shown = false;
                }
            }
            LaunchMode::Always | LaunchMode::Manual => {}
        }
    }

    /// Show the card when you leave a working session's window; hide it when you come back.
    fn when_away(&mut self, snap: &crate::data::Snapshot, card_open: bool) {
        let fg = crate::win::foreground();
        let working: Vec<_> = snap.sessions.iter().filter(|s| s.status == Status::Working).map(|s| (s.id.clone(), s.pid, s.project.clone(), s.source)).collect();
        let mut away_from_work = false;
        let mut back = false;
        for (id, pid, project, source) in &working {
            let host = self.host(id, *pid, project, *source);
            match host {
                Some(h) if Some(h) == fg && !unsafe { IsIconic(h).as_bool() } => back = true,
                Some(_) => away_from_work = true,
                None => {}
            }
        }
        // Back in any session's window counts as back, working or not.
        if !back && fg.is_some() {
            let all: Vec<_> = snap.sessions.iter().map(|s| (s.id.clone(), s.pid, s.project.clone(), s.source)).collect();
            back = all.iter().any(|(id, pid, project, source)| self.host(id, *pid, project, *source) == fg);
        }
        if fg.is_some_and(|h| crate::win::class_name(h) == "ClaudePulse.Card" || Some(h) == card::find_card()) {
            // Clicking the card is not leaving.
            return;
        }
        if back {
            self.away_since = None;
            if card_open && self.auto_shown && self.config.launch.hide_on_return {
                card::send(command::AUTO_CLOSE);
                self.auto_shown = false;
            }
            return;
        }
        if away_from_work {
            let since = *self.away_since.get_or_insert_with(Instant::now);
            if !card_open && since.elapsed() >= Duration::from_secs(self.config.launch.away_delay as u64) {
                self.auto_shown = true;
                crate::win::launch(&["--card"]);
            }
        } else {
            self.away_since = None;
        }
    }

    fn menu(&mut self) {
        let card_open = crate::win::running(card::CARD_MUTEX);
        unsafe {
            let Ok(menu) = CreatePopupMenu() else { return };
            let add = |m: HMENU, id: u32, label: &str, checked: bool| {
                let text = crate::win::wide(label);
                let flags = if checked { MF_STRING | MF_CHECKED } else { MF_STRING };
                let _ = AppendMenuW(m, flags, id as usize, PCWSTR(text.as_ptr()));
            };
            if card_open {
                add(menu, ids::HIDE, "Hide card", false);
            } else {
                add(menu, ids::SHOW, "Show card", false);
            }
            if self.feed.snap.sessions.len() > 1 {
                add(menu, ids::OVERVIEW, "All sessions", false);
            }
            if let Ok(sub) = CreatePopupMenu() {
                for (i, mode) in WindowMode::ALL.iter().enumerate() {
                    add(sub, ids::MODE + i as u32, mode.label(), self.config.card.window_mode == *mode);
                }
                let label = crate::win::wide("Window");
                let _ = AppendMenuW(menu, MF_POPUP, sub.0 as usize, PCWSTR(label.as_ptr()));
            }
            if let Ok(sub) = CreatePopupMenu() {
                for (i, mode) in LaunchMode::ALL.iter().enumerate() {
                    add(sub, ids::LAUNCH + i as u32, mode.label(), self.config.launch.mode == *mode);
                }
                let label = crate::win::wide("Show the card");
                let _ = AppendMenuW(menu, MF_POPUP, sub.0 as usize, PCWSTR(label.as_ptr()));
            }
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            add(menu, ids::LAYOUT, "Edit layout…", false);
            add(menu, ids::SETTINGS, "Settings…", false);
            if self.config.quiet_until > now_ms() {
                add(menu, ids::RESUME, "Resume alerts", false);
            } else {
                add(menu, ids::PAUSE, "Pause alerts for 1 hour", false);
            }
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            add(menu, ids::QUIT, "Quit Pulse", false);
            let mut p = POINT::default();
            let _ = GetCursorPos(&mut p);
            let _ = SetForegroundWindow(self.hwnd);
            let chosen = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, Some(0), self.hwnd, None).0 as u32;
            let _ = DestroyMenu(menu);
            self.choose(chosen);
        }
    }

    fn save(&mut self) {
        // Merge onto the file, as the card and settings write it too.
        let mut on_disk = config::load();
        on_disk.card.window_mode = self.config.card.window_mode;
        on_disk.launch.mode = self.config.launch.mode;
        on_disk.quiet_until = self.config.quiet_until;
        config::save(&on_disk);
        self.config = on_disk;
        self.watch.saved();
    }

    fn choose(&mut self, id: u32) {
        match id {
            ids::SHOW => self.open_card(),
            ids::HIDE => {
                card::send(command::CLOSE);
            }
            ids::OVERVIEW if !card::send(command::OVERVIEW) => self.open_card(),
            ids::SETTINGS => crate::win::launch(&["--settings"]),
            ids::LAYOUT => crate::win::launch(&["--settings", "--page", "layout"]),
            ids::PAUSE => {
                self.config.quiet_until = now_ms() + 3_600_000;
                self.save();
            }
            ids::RESUME => {
                self.config.quiet_until = 0;
                self.save();
            }
            ids::QUIT => {
                card::send(command::CLOSE);
                unsafe {
                    PostQuitMessage(0);
                }
            }
            m if (ids::MODE..ids::MODE + 3).contains(&m) => {
                self.config.card.window_mode = WindowMode::ALL[(m - ids::MODE) as usize];
                self.save();
            }
            m if (ids::LAUNCH..ids::LAUNCH + 4).contains(&m) => {
                self.config.launch.mode = LaunchMode::ALL[(m - ids::LAUNCH) as usize];
                self.save();
                if self.config.launch.mode == LaunchMode::Always && !crate::win::running(card::CARD_MUTEX) {
                    self.open_card();
                }
            }
            _ => {}
        }
    }
}
