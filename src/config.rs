//! Everything the person can change, in `%APPDATA%\ClaudePulse\config.json`.
//! Every process reads it; the settings window writes it and the card and
//! agent pick changes up within half a second.

use serde::{Deserialize, Serialize};

use crate::layout::model::Layouts;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowMode {
    /// Above every other window.
    #[default]
    OnTop,
    /// A regular window: others can cover it.
    Normal,
    /// Sits on the desktop below every window, like a desktop widget.
    Desktop,
}

impl WindowMode {
    pub const ALL: [WindowMode; 3] = [WindowMode::OnTop, WindowMode::Normal, WindowMode::Desktop];
    pub fn label(self) -> &'static str {
        match self {
            WindowMode::OnTop => "Always on top",
            WindowMode::Normal => "Normal window",
            WindowMode::Desktop => "Desktop widget",
        }
    }
    pub fn next(self) -> Self {
        match self {
            WindowMode::OnTop => WindowMode::Normal,
            WindowMode::Normal => WindowMode::Desktop,
            WindowMode::Desktop => WindowMode::OnTop,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeChoice {
    #[default]
    System,
    Light,
    Dark,
    /// Dark from 19:00 to 07:00.
    Schedule,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccentSource {
    /// The skin's own accent.
    #[default]
    Skin,
    /// Windows' accent colour.
    Windows,
    /// `accent`.
    Custom,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Backdrop {
    #[default]
    Solid,
    /// Windows 11 acrylic behind a translucent card.
    Acrylic,
    /// Windows 11 Mica (tinted by the wallpaper).
    Mica,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GlassQuality {
    /// Painted frosted glass; nothing is copied from the screen.
    Off,
    /// Refracts the desktop, refreshed when the card moves and every few seconds.
    #[default]
    Low,
    /// Refreshed twice a second, so video behind the card keeps up.
    High,
}

impl GlassQuality {
    pub fn label(self) -> &'static str {
        match self {
            GlassQuality::Off => "Off",
            GlassQuality::Low => "Low",
            GlassQuality::High => "High",
        }
    }
}

/// The Liquid Glass skin's settings.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GlassCfg {
    pub quality: GlassQuality,
    /// How far the edges bend what's behind them (0..1).
    pub refraction: f32,
}

impl Default for GlassCfg {
    fn default() -> Self {
        Self { quality: GlassQuality::Low, refraction: 0.6 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CardPrefs {
    /// Physical-pixel rect of the card's home position.
    pub rect: Option<[i32; 4]>,
    pub pinned: bool,
    pub window_mode: WindowMode,
    pub theme: ThemeChoice,
    pub backdrop: Backdrop,
    /// 0.3 ..= 1.0
    pub opacity: f32,
    /// Accent colour for progress (hex, e.g. "#D97757"); empty = Claude orange.
    pub accent: String,
    /// Text and spacing scale, 0.8 ..= 1.4.
    pub scale: f32,
    /// Round corners (Windows 11).
    pub rounded: bool,
    /// Colour scheme (see `card::skins`), or "Custom".
    pub skin: String,
    pub accent_source: AccentSource,
    /// The custom skin: surface, muted, well, text, muted text, ring, destructive.
    pub custom: Vec<String>,
    /// No motion, softer colours.
    pub calm: bool,
    /// Only the progress and the title; only the attention sound.
    pub focus: bool,
    /// Tucked into a screen corner, out when the pointer rests there.
    pub dock: Dock,
    pub glass: GlassCfg,
}

impl Default for CardPrefs {
    fn default() -> Self {
        Self {
            rect: None,
            pinned: false,
            window_mode: WindowMode::OnTop,
            theme: ThemeChoice::System,
            backdrop: Backdrop::Solid,
            opacity: 1.0,
            accent: String::new(),
            scale: 1.0,
            rounded: true,
            skin: "Stone".into(),
            accent_source: AccentSource::Skin,
            custom: Vec::new(),
            calm: false,
            focus: false,
            dock: Dock::default(),
            glass: GlassCfg::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Corner {
    #[default]
    Off,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Corner {
    pub const ALL: [Corner; 5] = [Corner::Off, Corner::TopLeft, Corner::TopRight, Corner::BottomLeft, Corner::BottomRight];
    pub fn label(self) -> &'static str {
        match self {
            Corner::Off => "Off",
            Corner::TopLeft => "Top left",
            Corner::TopRight => "Top right",
            Corner::BottomLeft => "Bottom left",
            Corner::BottomRight => "Bottom right",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DockSize {
    /// Large when a session needs you, medium while one works, small otherwise.
    #[default]
    Smart,
    Small,
    Medium,
    Large,
}

impl DockSize {
    pub const ALL: [DockSize; 4] = [DockSize::Smart, DockSize::Small, DockSize::Medium, DockSize::Large];
    pub fn label(self) -> &'static str {
        match self {
            DockSize::Smart => "Smart",
            DockSize::Small => "Small",
            DockSize::Medium => "Medium",
            DockSize::Large => "Large",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Dock {
    pub corner: Corner,
    /// Seconds the pointer rests in the corner before the card comes out.
    pub hold: f32,
    pub size: DockSize,
    /// The tucked card knocks when a session needs you.
    pub knock: bool,
}

impl Default for Dock {
    fn default() -> Self {
        Self { corner: Corner::Off, hold: 0.5, size: DockSize::Smart, knock: true }
    }
}

impl Dock {
    pub fn on(&self) -> bool {
        self.corner != Corner::Off
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LaunchMode {
    /// When the window of a working session is minimized or left in the background.
    #[default]
    WhenAway,
    /// Whenever any session is working.
    WhileWorking,
    /// Always visible, like a desktop widget.
    Always,
    /// Only from the tray, the hotkey or the menu.
    Manual,
}

impl LaunchMode {
    pub const ALL: [LaunchMode; 4] = [LaunchMode::WhenAway, LaunchMode::WhileWorking, LaunchMode::Always, LaunchMode::Manual];
    pub fn label(self) -> &'static str {
        match self {
            LaunchMode::WhenAway => "When I leave a working session",
            LaunchMode::WhileWorking => "Whenever Claude is working",
            LaunchMode::Always => "Always",
            LaunchMode::Manual => "Only when I open it",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Launch {
    pub mode: LaunchMode,
    /// Seconds a working session's window must be away before the card shows.
    pub away_delay: u32,
    /// Show the card when a session needs permission or an answer.
    pub attention_popups: bool,
    pub start_with_windows: bool,
    /// Close the card once you're back in the session's window (unless pinned).
    pub hide_on_return: bool,
}

impl Default for Launch {
    fn default() -> Self {
        Self { mode: LaunchMode::WhenAway, away_delay: 3, attention_popups: true, start_with_windows: true, hide_on_return: true }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FullscreenMode {
    Off,
    /// Drop behind the fullscreen app.
    #[default]
    Behind,
    /// Hide until fullscreen ends.
    Hide,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Smart {
    /// Slide away when the text cursor, the focused control or a resting mouse is under the card.
    pub dodge: bool,
    pub fullscreen: FullscreenMode,
    /// Come above everything (fullscreen too) when a session needs you.
    pub pop_over: bool,
    /// Don't pop over while Windows' Do Not Disturb or a presentation is on.
    pub respect_quiet: bool,
    /// Ctrl + hover: faint and click-through.
    pub see_through: bool,
    /// Dim after two idle minutes.
    pub auto_dim: bool,
    /// Faintest the card fades to when left alone (0.4..1).
    pub rest_opacity: f32,
    /// Seconds untouched before fading starts.
    pub rest_after: f32,
    /// Moves to free space when windows cover it (nothing maximized).
    pub find_space: bool,
    /// Snap to screen edges while dragging.
    pub snap: bool,
    /// Follow the session that needs you or just started working.
    pub follow: bool,
    /// When to jump to a session that needs you.
    pub jump: Jump,
    /// A session that needs you shows what it asks for, large.
    pub attention_view: bool,
    /// Show the command, file or question (secrets masked), not just the tool.
    pub show_details: bool,
    /// Pop over again at 2 and 5 minutes while a request waits.
    pub nudge: bool,
    /// Grow the card to show every question and choice, then shrink back.
    pub grow_to_fit: bool,
    /// Learn which sections you want first from the views and pins you pick.
    pub learn: bool,
    /// Bumped by Settings' Reset learning; the card forgets what it learned when it changes.
    pub learn_epoch: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Jump {
    #[default]
    Always,
    /// Not while a page the person picked holds.
    UnlessPicked,
    Never,
}

impl Jump {
    pub fn label(self) -> &'static str {
        match self {
            Jump::Always => "Always",
            Jump::UnlessPicked => "Unless I picked a page",
            Jump::Never => "Never",
        }
    }
}

impl Default for Smart {
    fn default() -> Self {
        Self {
            dodge: true,
            fullscreen: FullscreenMode::Behind,
            pop_over: true,
            respect_quiet: true,
            see_through: true,
            auto_dim: true,
            rest_opacity: 0.4,
            rest_after: 8.0,
            find_space: true,
            snap: true,
            follow: true,
            jump: Jump::Always,
            attention_view: true,
            show_details: true,
            nudge: true,
            grow_to_fit: true,
            learn: true,
            learn_epoch: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MotionPreset {
    Off,
    Subtle,
    #[default]
    Full,
    Custom,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mascot {
    #[default]
    Robot,
    Cat,
    Ghost,
    Slime,
    Astronaut,
    Duck,
    Comet,
    Dot,
    None,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Celebration {
    #[default]
    Confetti,
    Fireworks,
    Sparkle,
    None,
}

/// Each animation on its own switch.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Effects {
    pub mascot_walk: bool,
    pub celebration: bool,
    pub shimmer: bool,
    pub odometer: bool,
    pub row_slide: bool,
    pub pulse: bool,
    pub page_slide: bool,
    pub tweens: bool,
    pub appear: bool,
}

impl Default for Effects {
    fn default() -> Self {
        Self::all(true)
    }
}

impl Effects {
    pub fn all(on: bool) -> Self {
        Self { mascot_walk: on, celebration: on, shimmer: on, odometer: on, row_slide: on, pulse: on, page_slide: on, tweens: on, appear: on }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MotionPrefs {
    pub preset: MotionPreset,
    /// 0.5 ..= 2.0
    pub speed: f32,
    pub mascot: Mascot,
    pub celebration: Celebration,
    /// Used when `preset` is Custom.
    pub custom: Effects,
    /// 0.75 ..= 3.0: how big the character is.
    pub mascot_scale: f32,
    pub mascot_color: MascotColor,
    /// `#rrggbb`, used when `mascot_color` is Fixed.
    pub mascot_fixed: String,
    /// Little characters for running subagents.
    pub minions: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MascotColor {
    /// The colour of the work it's doing.
    #[default]
    Work,
    Accent,
    Fixed,
}

impl Mascot {
    pub const ALL: [Mascot; 9] = [Mascot::Robot, Mascot::Cat, Mascot::Ghost, Mascot::Slime, Mascot::Astronaut, Mascot::Duck, Mascot::Comet, Mascot::Dot, Mascot::None];
    pub fn label(self) -> &'static str {
        match self {
            Mascot::Robot => "Pip the robot",
            Mascot::Cat => "Byte the cat",
            Mascot::Ghost => "Blip the ghost",
            Mascot::Slime => "Gloop the slime",
            Mascot::Astronaut => "Nova the astronaut",
            Mascot::Duck => "Quack the duck",
            Mascot::Comet => "Comet",
            Mascot::Dot => "Dot",
            Mascot::None => "None",
        }
    }
}

impl Default for MotionPrefs {
    fn default() -> Self {
        Self {
            preset: MotionPreset::Full,
            speed: 1.0,
            mascot: Mascot::Robot,
            celebration: Celebration::Confetti,
            custom: Effects::default(),
            mascot_scale: 1.0,
            mascot_color: MascotColor::Work,
            mascot_fixed: "#D97757".into(),
            minions: true,
        }
    }
}

impl MotionPrefs {
    /// The effects in force.
    pub fn effects(&self) -> Effects {
        match self.preset {
            MotionPreset::Off => Effects::all(false),
            MotionPreset::Full => Effects::all(true),
            MotionPreset::Subtle => Effects { mascot_walk: true, tweens: true, page_slide: true, appear: true, ..Effects::all(false) },
            MotionPreset::Custom => self.custom,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hotkeys {
    pub toggle: String,
    pub next: String,
    pub prev: String,
    pub mode: String,
    pub peek: String,
    /// Edit the layout on the card.
    pub edit: String,
}

impl Default for Hotkeys {
    fn default() -> Self {
        Self { toggle: "Win+Alt+P".into(), next: "Win+Alt+]".into(), prev: "Win+Alt+[".into(), mode: "Win+Alt+O".into(), peek: "Win+Alt+Space".into(), edit: "Win+Alt+E".into() }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DataPrefs {
    /// Ask Anthropic for plan usage every 5 minutes (when no other app does).
    pub usage_polling: bool,
}

impl Default for DataPrefs {
    fn default() -> Self {
        Self { usage_polling: true }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub version: u32,
    pub card: CardPrefs,
    pub launch: Launch,
    pub smart: Smart,
    pub motion: MotionPrefs,
    pub layouts: Layouts,
    /// Auto picks components from what the session is doing; Custom uses `layouts`.
    pub layout_mode: LayoutMode,
    pub hotkeys: Hotkeys,
    pub data: DataPrefs,
    /// Until (unix ms) attention pop-ups are paused.
    pub quiet_until: u64,
    pub sound: SoundPrefs,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SoundPrefs {
    pub on: bool,
    pub pack: crate::sound::Pack,
    /// 0..1
    pub volume: f32,
    /// Events turned off (the chatty ones start off: see `Event::chatty`).
    pub off: Vec<crate::sound::Event>,
    /// Chatty events turned on.
    pub extra: Vec<crate::sound::Event>,
    /// Quiet from..to (hours, 0..24); equal means none.
    pub quiet_from: u8,
    pub quiet_to: u8,
    /// Only when the session's window isn't the one in front.
    pub only_away: bool,
}

impl Default for SoundPrefs {
    fn default() -> Self {
        Self { on: true, pack: crate::sound::Pack::Chimes, volume: 0.6, off: Vec::new(), extra: Vec::new(), quiet_from: 0, quiet_to: 0, only_away: true }
    }
}

impl SoundPrefs {
    pub fn wants(&self, e: crate::sound::Event) -> bool {
        self.on && if e.chatty() { self.extra.contains(&e) } else { !self.off.contains(&e) }
    }

    pub fn set(&mut self, e: crate::sound::Event, on: bool) {
        let list = if e.chatty() { &mut self.extra } else { &mut self.off };
        list.retain(|x| *x != e);
        if on == e.chatty() {
            list.push(e);
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayoutMode {
    /// Chooses what to show from what the session is doing and the space.
    #[default]
    Auto,
    /// The layouts the person set up (or a preset).
    Custom,
}

pub const VERSION: u32 = 3;

/// Brings a config written by an older Pulse up to date.
pub fn migrate(config: &mut Config) {
    if config.version < 2 {
        // 0.2 fades the card when left alone (asked for); 0.1 only dimmed after two idle minutes.
        config.smart.auto_dim = true;
        if !config.card.accent.is_empty() {
            config.card.accent_source = AccentSource::Custom;
        }
        // Acrylic and Mica were hidden in 0.1.1; they drew a grey card.
        config.card.backdrop = Backdrop::Solid;
        // An untouched 0.1 layout moves to Auto; one the person edited stays theirs.
        let live = &config.layouts.live;
        if *live == crate::layout::model::presets::legacy_default() || *live == crate::layout::model::presets::live_default() {
            config.layouts.live = crate::layout::model::presets::live_default();
            config.layout_mode = LayoutMode::Auto;
        } else {
            config.layout_mode = LayoutMode::Custom;
        }
    }
    if config.version < 3 {
        // 0.2.2: the smallest card shows the file Claude is on, not a 4 pt colour bar.
        // Only a compact tier still holding that old body changes; the header stays the person's.
        let compact = &mut config.layouts.live.tiers[0];
        if compact.rows == [crate::layout::model::Row::single(crate::layout::model::Height::Px(4.0), crate::layout::model::Comp::MixBar, false)] {
            compact.rows = vec![crate::layout::model::Row::single(crate::layout::model::Height::Px(18.0), crate::layout::model::Comp::File, false)];
        }
    }
    config.version = VERSION;
}

pub fn load() -> Config {
    let mut config: Config = match std::fs::read(crate::paths::config_path()) {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|_| {
            // Unreadable (an older Pulse can't read a newer file): keep it before defaults overwrite it.
            let _ = std::fs::write(crate::paths::config_path().with_extension("json.bad"), &bytes);
            Config::default()
        }),
        Err(_) => Config { version: VERSION, ..Config::default() },
    };
    migrate(&mut config);
    config.card.opacity = config.card.opacity.clamp(0.3, 1.0);
    config.card.scale = config.card.scale.clamp(0.8, 1.4);
    config.motion.speed = config.motion.speed.clamp(0.5, 2.0);
    config.layouts.repair();
    config
}

pub fn save(config: &Config) {
    if let Err(e) = crate::paths::write_json_atomic(&crate::paths::config_path(), config) {
        crate::paths::log(&format!("config save failed: {e}"));
    }
}

/// The config file's modification time, to notice edits from other processes.
pub fn stamp() -> Option<std::time::SystemTime> {
    std::fs::metadata(crate::paths::config_path()).and_then(|m| m.modified()).ok()
}

/// Reloads the config when another process saved it.
pub struct Watch {
    seen: Option<std::time::SystemTime>,
    checked: std::time::Instant,
}

impl Watch {
    pub fn new() -> Self {
        Self { seen: stamp(), checked: std::time::Instant::now() }
    }

    /// Some(new config) when the file changed since the last check.
    pub fn poll(&mut self) -> Option<Config> {
        if self.checked.elapsed() < std::time::Duration::from_millis(400) {
            return None;
        }
        self.checked = std::time::Instant::now();
        let now = stamp();
        if now != self.seen {
            self.seen = now;
            return Some(load());
        }
        None
    }

    /// After saving ourselves, don't reload our own write.
    pub fn saved(&mut self) {
        self.seen = stamp();
    }
}

/// Parses "#RRGGBB".
pub fn parse_hex(s: &str) -> Option<[u8; 3]> {
    let s = s.trim().trim_start_matches('#');
    if s.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(s, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_round_trip_and_old_files_fill_in() {
        let c = Config::default();
        let text = serde_json::to_string(&c).unwrap();
        let back: Config = serde_json::from_str(&text).unwrap();
        assert_eq!(back, c);
        let partial: Config = serde_json::from_str(r#"{"card":{"pinned":true}}"#).unwrap();
        assert!(partial.card.pinned);
        assert_eq!(partial.card.opacity, 1.0, "missing fields take defaults");
        assert!(partial.smart.dodge);
        assert!(!partial.card.dock.on(), "no dock in an older config means off");
    }

    #[test]
    fn motion_presets() {
        let mut m = MotionPrefs::default();
        assert!(m.effects().shimmer);
        m.preset = MotionPreset::Off;
        assert!(!m.effects().tweens);
        m.preset = MotionPreset::Custom;
        m.custom.shimmer = false;
        assert!(!m.effects().shimmer && m.effects().odometer);
    }

    #[test]
    fn version_1_configs_move_forward() {
        use crate::layout::model::presets;
        let mut untouched = Config { version: 1, ..Config::default() };
        untouched.layouts.live = presets::legacy_default();
        untouched.card.backdrop = Backdrop::Mica;
        migrate(&mut untouched);
        assert_eq!((untouched.version, untouched.card.backdrop, untouched.layout_mode), (VERSION, Backdrop::Solid, LayoutMode::Auto));
        assert_eq!(untouched.layouts.live, presets::live_default());
        let mut edited = Config { version: 1, ..Config::default() };
        edited.layouts.live = presets::ticker();
        migrate(&mut edited);
        assert_eq!(edited.layout_mode, LayoutMode::Custom, "a layout the person made stays theirs");
        assert_eq!(edited.layouts.live, presets::ticker());
    }

    #[test]
    fn version_2_compact_body_gets_the_file() {
        use crate::layout::model::{presets, Comp, Height, ProgressStyle, Row};
        let mut c = Config { version: 2, layout_mode: LayoutMode::Custom, ..Config::default() };
        c.layouts.live.tiers[0].rows = vec![Row::single(Height::Px(4.0), Comp::MixBar, false)];
        c.layouts.live.tiers[0].header.progress = ProgressStyle::Segments;
        c.layouts.live.tiers[1] = presets::zen().tiers[1].clone();
        migrate(&mut c);
        assert_eq!(c.layouts.live.tiers[0].items(), vec![Comp::File]);
        assert_eq!(c.layouts.live.tiers[0].header.progress, ProgressStyle::Segments, "the person's header stays");
        assert_eq!(c.layouts.live.tiers[1], presets::zen().tiers[1], "other tiers are untouched");
        let mut edited = Config { version: 2, ..Config::default() };
        edited.layouts.live.tiers[0].rows = vec![Row::single(Height::Px(30.0), Comp::Plan, false)];
        let before = edited.layouts.live.clone();
        migrate(&mut edited);
        assert_eq!(edited.layouts.live, before, "an edited compact tier stays");
        assert!(Config::default().smart.grow_to_fit);
    }

    #[test]
    fn hex_colours() {
        assert_eq!(parse_hex("#D97757"), Some([0xD9, 0x77, 0x57]));
        assert_eq!(parse_hex("nope"), None);
    }
}
