//! What goes where on the card, per size tier, as the person arranged it.
//!
//! A tier is a header (progress row plus the hero: kicker, title, now-line and
//! clock) followed by rows. A row holds cells side by side; a cell holds one or
//! more components stacked. Anything switched off takes no space at all.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TierId {
    Compact,
    Small,
    Medium,
    Large,
}

impl TierId {
    pub const ALL: [TierId; 4] = [TierId::Compact, TierId::Small, TierId::Medium, TierId::Large];
    pub fn label(self) -> &'static str {
        match self {
            TierId::Compact => "Compact",
            TierId::Small => "Small",
            TierId::Medium => "Medium",
            TierId::Large => "Large",
        }
    }
    pub fn index(self) -> usize {
        self as usize
    }
    /// A typical window size for previews.
    pub fn sample_size(self) -> [f32; 2] {
        match self {
            TierId::Compact => [330.0, 140.0],
            TierId::Small => [460.0, 250.0],
            TierId::Medium => [700.0, 380.0],
            TierId::Large => [900.0, 520.0],
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressStyle {
    /// The rail with step dots, the mascot and the finish flag.
    #[default]
    Track,
    /// One segment per step.
    Segments,
    /// A ring with step ticks and the percentage.
    Ring,
    /// Numbered step chips.
    Chips,
    /// A thin line.
    Line,
    /// Percentage and step count as text with a bar.
    Percent,
    /// No progress row at all.
    None,
}

impl ProgressStyle {
    pub const ALL: [ProgressStyle; 7] =
        [ProgressStyle::Track, ProgressStyle::Segments, ProgressStyle::Ring, ProgressStyle::Chips, ProgressStyle::Line, ProgressStyle::Percent, ProgressStyle::None];
    pub fn label(self) -> &'static str {
        match self {
            ProgressStyle::Track => "Track with mascot",
            ProgressStyle::Segments => "Segmented bar",
            ProgressStyle::Ring => "Ring",
            ProgressStyle::Chips => "Step chips",
            ProgressStyle::Line => "Thin line",
            ProgressStyle::Percent => "Percent",
            ProgressStyle::None => "Hidden",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Header {
    pub progress: ProgressStyle,
    /// "Step 3 of 5 · project".
    pub kicker: bool,
    pub title: bool,
    /// What is happening right now.
    pub now_line: bool,
    pub clock: bool,
}

impl Default for Header {
    fn default() -> Self {
        Self { progress: ProgressStyle::Track, kicker: true, title: true, now_line: true, clock: true }
    }
}

impl Header {
    pub fn off() -> Self {
        Self { progress: ProgressStyle::None, kicker: false, title: false, now_line: false, clock: false }
    }
    pub fn has_hero(&self) -> bool {
        self.kicker || self.title || self.now_line || self.clock
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind", content = "value")]
pub enum Height {
    /// As tall as the components want.
    Auto,
    /// Fixed points.
    Px(f32),
    /// A share of the space left over.
    Fill(f32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Comp {
    // Live session
    Stats,
    Plan,
    Activity,
    WorkMix,
    KindBars,
    MixBar,
    Files,
    Context,
    Limits,
    LimitsCompact,
    System,
    SystemMini,
    Agents,
    Sessions,
    Pace,
    LastError,
    Summary,
    Progress,
    // Any time
    Today,
    Week,
    DayBars,
    Heatmap,
    Recent,
    Projects,
    Models,
    Streak,
    NextReset,
    Clock,
    Buddy,
    Squad,
    Now,
    Ask,
    Timeline,
    Errors,
    LimitForecast,
    ContextForecast,
    Git,
    Waiting,
    FocusTime,
    File,
}

impl Comp {
    pub const LIVE: &'static [Comp] = &[
        Comp::Stats,
        Comp::Plan,
        Comp::Activity,
        Comp::WorkMix,
        Comp::KindBars,
        Comp::MixBar,
        Comp::Files,
        Comp::Context,
        Comp::Limits,
        Comp::LimitsCompact,
        Comp::System,
        Comp::SystemMini,
        Comp::Agents,
        Comp::Sessions,
        Comp::Pace,
        Comp::LastError,
        Comp::Summary,
        Comp::Progress,
        Comp::Buddy,
        Comp::Squad,
        Comp::Now,
        Comp::Ask,
        Comp::Timeline,
        Comp::Errors,
        Comp::ContextForecast,
        Comp::Git,
        Comp::File,
    ];
    pub const ANYTIME: &'static [Comp] = &[Comp::Today, Comp::Week, Comp::DayBars, Comp::Heatmap, Comp::Recent, Comp::Projects, Comp::Models, Comp::Streak, Comp::NextReset, Comp::Clock, Comp::LimitForecast, Comp::Waiting, Comp::FocusTime];

    pub fn all() -> impl Iterator<Item = Comp> {
        Self::LIVE.iter().chain(Self::ANYTIME).copied()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Cell {
    /// Stacked top to bottom, sharing the cell's height.
    pub items: Vec<Comp>,
    pub weight: f32,
    /// Drawn on a card panel with a heading.
    pub framed: bool,
}

impl Default for Cell {
    fn default() -> Self {
        Self { items: vec![Comp::Activity], weight: 1.0, framed: true }
    }
}

impl Cell {
    pub fn one(c: Comp, weight: f32, framed: bool) -> Self {
        Self { items: vec![c], weight, framed }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Row {
    pub height: Height,
    pub cells: Vec<Cell>,
}

impl Default for Row {
    fn default() -> Self {
        Self { height: Height::Auto, cells: vec![Cell::default()] }
    }
}

impl Row {
    pub fn new(height: Height, cells: Vec<Cell>) -> Self {
        Self { height, cells }
    }
    pub fn single(height: Height, c: Comp, framed: bool) -> Self {
        Self { height, cells: vec![Cell::one(c, 1.0, framed)] }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[derive(Default)]
pub struct TierLayout {
    pub header: Header,
    pub rows: Vec<Row>,
    /// What stays when space runs out, most important first. Items not
    /// listed rank after it, in the order they appear.
    pub priority: Vec<Comp>,
}


impl TierLayout {
    pub fn new(header: Header, rows: Vec<Row>) -> Self {
        Self { header, rows, priority: Vec::new() }
    }

    /// Every item, in the order it appears (rows, then cells, then stack).
    pub fn items(&self) -> Vec<Comp> {
        let mut out = Vec::new();
        for row in &self.rows {
            for cell in &row.cells {
                for c in &cell.items {
                    if !out.contains(c) {
                        out.push(*c);
                    }
                }
            }
        }
        out
    }

    /// 0 = most important.
    pub fn rank(&self, c: Comp) -> usize {
        if let Some(i) = self.priority.iter().position(|p| *p == c) {
            return i;
        }
        self.priority.len() + self.items().iter().position(|p| *p == c).unwrap_or(999)
    }

    /// The items in priority order (the listed ones, then the rest).
    pub fn ordered(&self) -> Vec<Comp> {
        let mut all = self.items();
        all.sort_by_key(|c| self.rank(*c));
        all
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TierSet {
    /// Smallest window [width, height] that counts as Small, Medium, Large.
    pub thresholds: [[f32; 2]; 3],
    pub tiers: [TierLayout; 4],
}

impl TierSet {
    pub fn tier(&self, size: [f32; 2]) -> TierId {
        let fits = |t: [f32; 2]| size[0] >= t[0] && size[1] >= t[1];
        if fits(self.thresholds[2]) {
            TierId::Large
        } else if fits(self.thresholds[1]) {
            TierId::Medium
        } else if fits(self.thresholds[0]) {
            TierId::Small
        } else {
            TierId::Compact
        }
    }

    pub fn get(&self, tier: TierId) -> &TierLayout {
        &self.tiers[tier.index()]
    }
}

impl Default for TierSet {
    fn default() -> Self {
        presets::live_default()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layouts {
    /// While a session runs.
    pub live: TierSet,
    /// When no session runs.
    pub idle: TierSet,
}

impl Default for Layouts {
    fn default() -> Self {
        Self { live: presets::live_default(), idle: presets::idle_default() }
    }
}

impl Layouts {
    /// Keeps a hand-edited file usable: sane weights and thresholds.
    pub fn repair(&mut self) {
        for set in [&mut self.live, &mut self.idle] {
            for t in &mut set.thresholds {
                t[0] = t[0].clamp(200.0, 4000.0);
                t[1] = t[1].clamp(80.0, 3000.0);
            }
            for tier in &mut set.tiers {
                for row in &mut tier.rows {
                    row.cells.retain(|c| !c.items.is_empty());
                    for cell in &mut row.cells {
                        cell.weight = if cell.weight.is_finite() { cell.weight.clamp(0.1, 10.0) } else { 1.0 };
                    }
                    if let Height::Px(h) = &mut row.height {
                        *h = h.clamp(4.0, 2000.0);
                    }
                    if let Height::Fill(w) = &mut row.height {
                        *w = w.clamp(0.1, 10.0);
                    }
                }
                tier.rows.retain(|r| !r.cells.is_empty());
            }
        }
    }
}

pub mod presets {
    use super::*;
    use Comp::*;

    const THRESHOLDS: [[f32; 2]; 3] = [[340.0, 150.0], [520.0, 260.0], [780.0, 420.0]];

    /// The original card, as it shipped before layouts were editable.
    fn t(header: Header, rows: Vec<Row>) -> TierLayout {
        TierLayout::new(header, rows)
    }
    fn set(tiers: [TierLayout; 4]) -> TierSet {
        TierSet { thresholds: THRESHOLDS, tiers }
    }
    fn one(h: Height, c: Comp) -> Row {
        Row::single(h, c, false)
    }
    fn framed(h: Height, cells: &[(Comp, f32)]) -> Row {
        Row::new(h, cells.iter().map(|(c, w)| Cell::one(*c, *w, true)).collect())
    }
    fn plain(h: Height, cells: &[(Comp, f32)]) -> Row {
        Row::new(h, cells.iter().map(|(c, w)| Cell::one(*c, *w, false)).collect())
    }
    const FILL: Height = Height::Fill(1.0);
    fn px(h: f32) -> Height {
        Height::Px(h)
    }
    fn hdr(progress: ProgressStyle, kicker: bool, title: bool, now_line: bool, clock: bool) -> Header {
        Header { progress, kicker, title, now_line, clock }
    }

    /// The plan leads; what's happening now is one line under it.
    pub fn live_default() -> TierSet {
        let h = Header { now_line: false, ..Header::default() };
        set([
            // A slim progress row leaves room for the file at 330×140.
            t(Header { progress: ProgressStyle::Segments, ..Header::default() }, vec![one(px(18.0), File)]),
            t(h, vec![one(px(22.0), Now), one(FILL, Plan), plain(px(34.0), &[(LimitsCompact, 1.0), (SystemMini, 1.0)])]),
            t(h, vec![one(px(22.0), Stats), one(px(22.0), Now), framed(FILL, &[(Plan, 1.5), (Agents, 1.0)]), framed(px(118.0), &[(WorkMix, 1.15), (Files, 1.0), (Limits, 1.0)])]),
            t(h, vec![one(px(22.0), Stats), one(px(22.0), Now), framed(FILL, &[(Plan, 1.4), (Squad, 1.1), (Buddy, 1.0)]), framed(px(124.0), &[(WorkMix, 1.4), (Files, 1.0), (Limits, 1.0), (System, 1.1)])]),
        ])
    }

    /// The 0.1 default, kept to recognise configs that never changed it.
    pub fn legacy_default() -> TierSet {
        TierSet {
            thresholds: THRESHOLDS,
            tiers: [
                TierLayout::new(Header::default(), vec![Row::single(Height::Px(4.0), MixBar, false)]),
                TierLayout {
                    priority: Vec::new(),
                    header: Header::default(),
                    rows: vec![
                        Row::single(Height::Px(20.0), Stats, false),
                        Row::single(Height::Fill(1.0), Activity, false),
                        Row::new(Height::Px(34.0), vec![Cell::one(LimitsCompact, 1.0, false), Cell::one(SystemMini, 1.0, false)]),
                        Row::single(Height::Px(4.0), MixBar, false),
                    ],
                },
                TierLayout {
                    priority: Vec::new(),
                    header: Header::default(),
                    rows: vec![
                        Row::single(Height::Px(22.0), Stats, false),
                        Row::new(Height::Fill(1.0), vec![Cell::one(Plan, 1.0, true), Cell::one(Activity, 1.25, true)]),
                        Row::new(Height::Px(118.0), vec![Cell::one(WorkMix, 1.15, true), Cell::one(Files, 1.0, true), Cell::one(Limits, 1.0, true)]),
                    ],
                },
                TierLayout {
                    priority: Vec::new(),
                    header: Header::default(),
                    rows: vec![
                        Row::single(Height::Px(22.0), Stats, false),
                        Row::single(Height::Px(16.0), Pace, false),
                        Row::new(
                            Height::Fill(1.0),
                            vec![Cell::one(Plan, 1.0, true), Cell::one(Activity, 1.3, true), Cell { items: vec![Agents, Sessions], weight: 1.15, framed: true }],
                        ),
                        Row::new(Height::Px(124.0), vec![Cell::one(WorkMix, 1.4, true), Cell::one(Files, 1.0, true), Cell::one(Limits, 1.0, true), Cell::one(System, 1.1, true)]),
                    ],
                },
            ],
        }
    }

    /// No session running: usage, today, history.
    pub fn idle_default() -> TierSet {
        let quiet = Header { progress: ProgressStyle::None, kicker: true, title: true, now_line: true, clock: false };
        TierSet {
            thresholds: THRESHOLDS,
            tiers: [
                TierLayout::new(quiet, vec![Row::single(Height::Auto, LimitsCompact, false)]),
                TierLayout {
                    priority: Vec::new(),
                    header: quiet,
                    rows: vec![
                        Row::single(Height::Auto, Today, false),
                        Row::new(Height::Fill(1.0), vec![Cell::one(DayBars, 1.3, false), Cell::one(LimitsCompact, 1.0, false)]),
                    ],
                },
                TierLayout {
                    priority: Vec::new(),
                    header: quiet,
                    rows: vec![
                        Row::single(Height::Auto, Today, false),
                        Row::new(Height::Fill(1.0), vec![Cell::one(DayBars, 1.3, true), Cell::one(Limits, 1.0, true)]),
                        Row::new(Height::Fill(1.0), vec![Cell::one(Recent, 1.3, true), Cell::one(Projects, 1.0, true)]),
                    ],
                },
                TierLayout {
                    priority: Vec::new(),
                    header: quiet,
                    rows: vec![
                        Row::single(Height::Auto, Today, false),
                        Row::new(Height::Fill(1.0), vec![Cell::one(DayBars, 1.4, true), Cell::one(Heatmap, 1.4, true), Cell { items: vec![Limits, Streak], weight: 1.0, framed: true }]),
                        Row::new(Height::Fill(1.0), vec![Cell::one(Recent, 1.4, true), Cell::one(Projects, 1.0, true), Cell::one(Models, 1.0, true), Cell::one(System, 1.0, true)]),
                    ],
                },
            ],
        }
    }

    /// Every tier: just the progress and what's happening now.
    pub fn focus() -> TierSet {
        let mut set = live_default();
        for tier in &mut set.tiers {
            tier.header.now_line = true;
            tier.rows.clear();
        }
        set
    }

    /// No progress row; numbers and lists only.
    pub fn info_only() -> TierSet {
        let mut set = live_default();
        for tier in &mut set.tiers {
            tier.header.progress = ProgressStyle::None;
        }
        set
    }

    /// Thin line, title and clock; two panels from Medium up.
    pub fn minimal() -> TierSet {
        let h = hdr(ProgressStyle::Line, false, true, true, true);
        set([
            t(h, vec![]),
            t(h, vec![one(FILL, Plan)]),
            t(h, vec![framed(FILL, &[(Plan, 1.0), (Activity, 1.0)])]),
            t(h, vec![framed(FILL, &[(Plan, 1.0), (Activity, 1.0)])]),
        ])
    }

    /// Everything, everywhere it fits.
    pub fn dashboard() -> TierSet {
        let mut set = legacy_default();
        set.tiers[0].header.progress = ProgressStyle::Segments;
        set.tiers[1].rows.insert(1, Row::single(Height::Px(18.0), Pace, false));
        set.tiers[2].rows.insert(1, Row::single(Height::Px(16.0), Pace, false));
        set.tiers[2].rows[2].cells.push(Cell::one(Agents, 1.0, true));
        set
    }

    /// The plan, big, at every size.
    pub fn plan_first() -> TierSet {
        let h = hdr(ProgressStyle::Segments, true, true, false, true);
        set([
            t(h, vec![one(px(20.0), Now)]),
            t(h, vec![one(FILL, Plan), one(px(22.0), Now)]),
            t(h, vec![framed(FILL, &[(Plan, 1.0)]), one(px(22.0), Now)]),
            t(h, vec![framed(FILL, &[(Plan, 2.0), (Agents, 1.0)]), one(px(22.0), Now)]),
        ])
    }

    /// A running ticker of what Claude does.
    pub fn ticker() -> TierSet {
        let h = hdr(ProgressStyle::Line, false, true, false, true);
        set([
            t(h, vec![one(px(22.0), Now)]),
            t(h, vec![one(px(22.0), Now), one(FILL, Activity)]),
            t(h, vec![one(px(22.0), Now), framed(FILL, &[(Activity, 1.4), (Timeline, 1.0)])]),
            t(h, vec![one(px(22.0), Now), framed(FILL, &[(Activity, 1.4), (Timeline, 1.2), (Errors, 1.0)])]),
        ])
    }

    /// The character, the title and the clock. Nothing else.
    pub fn zen() -> TierSet {
        let h = hdr(ProgressStyle::Track, false, true, false, true);
        set([t(h, vec![]), t(h, vec![]), t(h, vec![one(FILL, Buddy)]), t(h, vec![one(FILL, Buddy)])])
    }

    /// Your character on stage, telling you what's going on.
    pub fn buddy() -> TierSet {
        let h = hdr(ProgressStyle::Line, true, true, false, true);
        set([
            t(h, vec![]),
            t(h, vec![one(FILL, Buddy)]),
            t(h, vec![one(FILL, Buddy), one(px(22.0), Now)]),
            t(h, vec![plain(FILL, &[(Buddy, 1.6), (Plan, 1.0)]), one(px(22.0), Now)]),
        ])
    }

    /// Subagents front and centre.
    pub fn squad() -> TierSet {
        let h = Header { now_line: false, ..Header::default() };
        set([
            t(Header::default(), vec![]),
            t(h, vec![one(px(22.0), Now), one(FILL, Squad)]),
            t(h, vec![one(px(22.0), Now), framed(FILL, &[(Squad, 1.4), (Plan, 1.0)])]),
            t(h, vec![one(px(22.0), Now), framed(FILL, &[(Squad, 1.5), (Plan, 1.0)]), framed(px(110.0), &[(Agents, 1.0), (Timeline, 1.0)])]),
        ])
    }

    /// Everything that matters on a big screen.
    pub fn mission_control() -> TierSet {
        let h = Header { now_line: false, ..Header::default() };
        set([
            t(Header::default(), vec![one(px(4.0), MixBar)]),
            t(h, vec![one(px(22.0), Stats), one(px(22.0), Now), plain(FILL, &[(Plan, 1.0), (Activity, 1.0)])]),
            t(h, vec![one(px(22.0), Stats), one(px(22.0), Now), framed(FILL, &[(Plan, 1.0), (Activity, 1.0), (Squad, 1.0)]), framed(px(84.0), &[(Timeline, 1.0)])]),
            t(h, vec![
                one(px(22.0), Stats),
                one(px(22.0), Now),
                framed(FILL, &[(Plan, 1.0), (Activity, 1.1), (Squad, 1.0)]),
                framed(px(84.0), &[(Timeline, 2.0), (Errors, 1.0)]),
                framed(px(92.0), &[(Limits, 1.0), (LimitForecast, 1.2), (ContextForecast, 1.2), (System, 1.0)]),
            ]),
        ])
    }

    /// Your plan limits and how fast you're using them.
    pub fn usage_watch() -> TierSet {
        let h = hdr(ProgressStyle::Line, false, true, false, false);
        set([
            t(h, vec![one(FILL, LimitsCompact)]),
            t(h, vec![one(px(34.0), LimitsCompact), one(FILL, LimitForecast), one(px(22.0), ContextForecast)]),
            t(h, vec![framed(FILL, &[(Limits, 1.0), (LimitForecast, 1.2)]), framed(px(90.0), &[(ContextForecast, 1.0), (FocusTime, 1.0)])]),
            t(h, vec![framed(FILL, &[(Limits, 1.0), (LimitForecast, 1.3), (Context, 1.0)]), framed(px(96.0), &[(ContextForecast, 1.0), (FocusTime, 1.0), (System, 1.0)])]),
        ])
    }

    /// A thin bar for the edge of the screen.
    pub fn strip() -> TierSet {
        let h = hdr(ProgressStyle::Segments, false, true, false, true);
        set([t(h, vec![]), t(h, vec![one(px(22.0), Now)]), t(h, vec![one(px(22.0), Now)]), t(h, vec![one(px(22.0), Now)])])
    }

    /// A big clock with the step underneath.
    pub fn big_clock() -> TierSet {
        let h = hdr(ProgressStyle::Track, true, true, false, true);
        set([t(h, vec![]), t(h, vec![one(px(22.0), Now)]), t(h, vec![one(px(22.0), Now), one(FILL, Plan)]), t(h, vec![one(px(22.0), Now), framed(FILL, &[(Plan, 1.0), (Buddy, 1.0)])])])
    }

    /// Numbers for people who like numbers.
    pub fn nerd() -> TierSet {
        let h = Header { now_line: false, ..Header::default() };
        set([
            t(h, vec![one(px(22.0), Stats)]),
            t(h, vec![one(px(22.0), Stats), one(px(18.0), Pace), one(FILL, Timeline)]),
            t(h, vec![one(px(22.0), Stats), one(px(18.0), Pace), framed(FILL, &[(Timeline, 1.4), (KindBars, 1.0)]), framed(px(96.0), &[(ContextForecast, 1.0), (Errors, 1.0)])]),
            t(h, vec![
                one(px(22.0), Stats),
                one(px(18.0), Pace),
                framed(FILL, &[(Timeline, 1.6), (WorkMix, 1.2), (KindBars, 1.0)]),
                framed(px(100.0), &[(ContextForecast, 1.0), (Errors, 1.0), (Files, 1.0), (System, 1.0)]),
            ]),
        ])
    }

    /// When each tool ran, at a glance.
    pub fn timeline() -> TierSet {
        let h = Header { now_line: false, ..Header::default() };
        set([
            t(h, vec![one(px(22.0), Now)]),
            t(h, vec![one(px(22.0), Now), one(FILL, Timeline)]),
            t(h, vec![one(px(22.0), Now), framed(FILL, &[(Timeline, 1.0)]), framed(px(90.0), &[(Plan, 1.0), (Errors, 1.0)])]),
            t(h, vec![one(px(22.0), Now), framed(FILL, &[(Timeline, 2.0), (Plan, 1.0)]), framed(px(96.0), &[(Errors, 1.0), (Files, 1.0), (Limits, 1.0)])]),
        ])
    }

    /// The ring, the title and who's waiting on you.
    pub fn glance() -> TierSet {
        let h = hdr(ProgressStyle::Ring, true, false, true, false);
        set([
            t(h, vec![]),
            t(h, vec![one(px(34.0), LimitsCompact)]),
            t(h, vec![framed(px(96.0), &[(Limits, 1.0), (FocusTime, 1.0)])]),
            t(h, vec![framed(px(100.0), &[(Limits, 1.0), (FocusTime, 1.0), (LimitForecast, 1.2)])]),
        ])
    }

    /// Quiet: a thin line, the title and the plan.
    pub fn calm() -> TierSet {
        let h = hdr(ProgressStyle::Line, false, true, false, false);
        set([t(h, vec![]), t(h, vec![one(FILL, Plan)]), t(h, vec![one(FILL, Plan)]), t(h, vec![one(FILL, Plan)])])
    }

    pub const NAMES: [&str; 18] = [
        "Default", "Minimal", "Focus", "Info only", "Dashboard", "Plan first", "Ticker", "Zen", "Buddy", "Squad", "Mission control", "Usage watch", "Strip", "Big clock", "Nerd stats", "Timeline", "Glance", "Calm",
    ];

    pub fn about(name: &str) -> &'static str {
        match name {
            "Default" => "The plan leads, with what's happening now in one line",
            "Minimal" => "A thin line, the title and two panels",
            "Focus" => "Only the progress and the title",
            "Info only" => "Numbers and lists, no progress row",
            "Dashboard" => "Everything, everywhere it fits",
            "Plan first" => "The plan, big, at every size",
            "Ticker" => "A running list of what Claude does",
            "Zen" => "Your character, the title and the clock",
            "Buddy" => "Your character on stage, telling you what's going on",
            "Squad" => "Subagents front and centre",
            "Mission control" => "Everything that matters, for a big screen",
            "Usage watch" => "Plan limits and how fast you're using them",
            "Strip" => "A thin bar for the edge of the screen",
            "Big clock" => "The elapsed time, large, with the step",
            "Nerd stats" => "Timeline, pace, mix and context",
            "Timeline" => "When each tool ran, at a glance",
            "Glance" => "A ring, the title and who's waiting on you",
            "Calm" => "A thin line, the title and the plan",
            _ => "",
        }
    }

    pub fn by_name(name: &str) -> Option<TierSet> {
        Some(match name {
            "Default" => live_default(),
            "Minimal" => minimal(),
            "Focus" => focus(),
            "Info only" => info_only(),
            "Dashboard" => dashboard(),
            "Plan first" => plan_first(),
            "Ticker" => ticker(),
            "Zen" => zen(),
            "Buddy" => buddy(),
            "Squad" => squad(),
            "Mission control" => mission_control(),
            "Usage watch" => usage_watch(),
            "Strip" => strip(),
            "Big clock" => big_clock(),
            "Nerd stats" => nerd(),
            "Timeline" => timeline(),
            "Glance" => glance(),
            "Calm" => calm(),
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiers_follow_window_size() {
        let set = presets::live_default();
        assert_eq!(set.tier([320.0, 130.0]), TierId::Compact);
        assert_eq!(set.tier([460.0, 250.0]), TierId::Small);
        assert_eq!(set.tier([700.0, 360.0]), TierId::Medium);
        assert_eq!(set.tier([960.0, 520.0]), TierId::Large);
        assert_eq!(set.tier([960.0, 200.0]), TierId::Small, "short and wide stays small");
    }

    #[test]
    fn layouts_survive_json_and_repair() {
        let l = Layouts::default();
        let back: Layouts = serde_json::from_str(&serde_json::to_string(&l).unwrap()).unwrap();
        assert_eq!(back, l);
        let mut bad = l.clone();
        bad.live.tiers[2].rows[1].cells[0].weight = f32::NAN;
        bad.live.tiers[2].rows.push(Row { height: Height::Px(10.0), cells: vec![Cell { items: vec![], weight: 1.0, framed: false }] });
        bad.repair();
        assert_eq!(bad.live.tiers[2].rows[1].cells[0].weight, 1.0);
        assert_eq!(bad.live.tiers[2].rows.len(), l.live.tiers[2].rows.len(), "empty rows are dropped");
        for name in presets::NAMES {
            assert!(presets::by_name(name).is_some());
        }
    }
}
