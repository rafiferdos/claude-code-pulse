//! Compact "Spotlight + dots": the one section worth a look right now fills
//! the card's last line, and a dot for each other section that changed
//! lately sits at its right end. Hover a dot to peek, click to pin.

use eframe::egui::{Pos2, Rect, Stroke, Vec2};
use lucide_icons::Icon as LucideIcon;

use super::render::Click;
use super::widgets::{icon, row_hover, Draw};
use crate::layout::relevance::Section;

const DOT_STEP: f32 = 12.0;
/// A freshly changed dot pulses for this long.
const PULSE_MS: u64 = 3_000;
/// Cross-fade length, seconds.
pub const FADE: f32 = 0.22;

pub struct State {
    pub shown: Section,
    /// Fading out while `shown` fades in (`k` < 1).
    pub prev: Option<Section>,
    pub k: f32,
    /// Other sections that changed lately, newest first.
    pub dots: Vec<(Section, u64)>,
    pub pinned: Option<Section>,
}

/// Draws the spotlight row in `rect`; `line` paints one section's one-liner.
pub fn draw(d: &mut Draw, rect: Rect, st: &State, mut line: impl FnMut(&mut Draw, Rect, Section)) -> Option<Click> {
    let cy = rect.center().y;
    let mut click = None;
    let mut peek = None;
    let mut right = rect.right();

    for (i, (sec, age)) in st.dots.iter().enumerate() {
        let center = Pos2::new(right - DOT_STEP / 2.0 - 1.0, cy);
        right -= DOT_STEP;
        let hit = Rect::from_center_size(center, Vec2::new(DOT_STEP, rect.height()));
        let tip = format!("{} changed {}s ago. Click to pin.", sec.label(), age / 1000);
        let r = row_hover(d, hit, &format!("spot-dot-{i}")).on_hover_text(tip);
        if r.hovered() {
            peek = Some(*sec);
        }
        if r.clicked() && !d.preview {
            click = Some(Click::Pin(*sec));
        }
        let color = d.t.chart[sec.index() % d.t.chart.len()];
        let fresh = *age < PULSE_MS;
        let mut radius = 3.0;
        if fresh && d.m.fx.pulse {
            let f = 1.0 - *age as f32 / PULSE_MS as f32;
            radius += 1.6 * f;
            d.m.busy = true;
        } else if fresh {
            d.p.circle_stroke(center, 5.0, Stroke::new(1.0, color));
        }
        d.p.circle_filled(center, radius, color);
    }
    if let Some(sec) = st.pinned {
        right -= 14.0;
        let at = Rect::from_center_size(Pos2::new(right + 7.0, cy), Vec2::new(14.0, rect.height()));
        let r = row_hover(d, at, "spot-pin").on_hover_text(format!("{} is pinned. Click to unpin.", sec.label()));
        if r.clicked() && !d.preview {
            click = Some(Click::Pin(sec));
        }
        icon(&d.p, at.center(), LucideIcon::Pin, 10.0, d.t.fg);
    }

    let area = Rect::from_min_max(rect.min, Pos2::new((right - 4.0).max(rect.left() + 60.0), rect.bottom()));
    if let Some(sec) = peek {
        line(d, area, sec);
    } else if let (Some(prev), true) = (st.prev, st.k < 1.0) {
        let saved = d.p.clone();
        d.p.multiply_opacity(1.0 - st.k);
        line(d, area.translate(Vec2::new(0.0, -4.0 * st.k)), prev);
        d.p = saved.clone();
        d.p.multiply_opacity(st.k);
        line(d, area.translate(Vec2::new(0.0, 4.0 * (1.0 - st.k))), st.shown);
        d.p = saved;
        d.m.busy = true;
    } else {
        line(d, area, st.shown);
    }
    click
}
