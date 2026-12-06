//! Skins: whole colour schemes for the card, each with a dark and a light
//! side and an accent of its own. "Stone" is the original shadcn look.

use eframe::egui::Color32;

use super::theme::{hex, mix, Tokens};
use crate::config::{AccentSource, CardPrefs, ThemeChoice};

/// surface, muted, well, fg, muted_fg, ring, destructive
type Palette = [u32; 7];

pub struct Skin {
    pub name: &'static str,
    pub about: &'static str,
    dark: Palette,
    light: Palette,
    pub accent: u32,
}

const fn s(name: &'static str, about: &'static str, dark: Palette, light: Palette, accent: u32) -> Skin {
    Skin { name, about, dark, light, accent }
}

/// The skin whose card refracts the desktop (`card::glass`).
pub const GLASS: &str = "Liquid Glass";

pub fn is_glass(prefs: &CardPrefs) -> bool {
    std::env::var("PULSE_SKIN").unwrap_or_else(|_| prefs.skin.clone()).eq_ignore_ascii_case(GLASS)
}

pub const SKINS: [Skin; 15] = [
    s("Stone", "Warm greys, Claude orange", [0, 0, 0, 0, 0, 0, 0], [0, 0, 0, 0, 0, 0, 0], 0xD97757),
    s("Graphite", "Neutral greys, blue accent", [0x1C1C1E, 0x2C2C2E, 0x111113, 0xF5F5F7, 0xA1A1AA, 0x52525B, 0xF87171], [0xFFFFFF, 0xF4F4F5, 0xE4E4E7, 0x18181B, 0x71717A, 0xA1A1AA, 0xDC2626], 0x60A5FA),
    s("Midnight", "Deep navy and indigo", [0x0F172A, 0x1E293B, 0x020617, 0xF1F5F9, 0x94A3B8, 0x475569, 0xF87171], [0xF8FAFC, 0xEEF2F7, 0xE2E8F0, 0x0F172A, 0x64748B, 0x94A3B8, 0xDC2626], 0x818CF8),
    s("Fjord", "Cool arctic blue-greys", [0x2E3440, 0x3B4252, 0x242933, 0xECEFF4, 0xA3ACBC, 0x4C566A, 0xBF616A], [0xECEFF4, 0xE5E9F0, 0xD8DEE9, 0x2E3440, 0x5E6779, 0xA3ACBC, 0xBF616A], 0x88C0D0),
    s("Dusk", "Soft violet evening", [0x1E1B2E, 0x2A2540, 0x151221, 0xF3F0FF, 0xA9A2C3, 0x4B4468, 0xFB7185], [0xFBFAFF, 0xF1EEFB, 0xE4DFF5, 0x1E1B2E, 0x6B6489, 0xB4ADCF, 0xE11D48], 0xA78BFA),
    s("Forest", "Pine greens", [0x14201A, 0x1D2E25, 0x0D1611, 0xECF5EF, 0x9DB5A6, 0x3F5A4B, 0xF87171], [0xF7FBF8, 0xECF4EE, 0xDCE9E0, 0x13231A, 0x5D7667, 0xA7BFB0, 0xDC2626], 0x4ADE80),
    s("Ocean", "Deep teal water", [0x0B1E26, 0x12303B, 0x06141A, 0xE6F6FA, 0x8FB3BF, 0x2F5563, 0xF87171], [0xF5FBFD, 0xE8F4F8, 0xD3E8EF, 0x0B2530, 0x557784, 0x9CC0CC, 0xDC2626], 0x22D3EE),
    s("Sunset", "Ember and terracotta", [0x24160F, 0x33211A, 0x170D08, 0xFFF3EC, 0xC9A493, 0x5E4033, 0xFB7185], [0xFFFAF6, 0xFCEFE6, 0xF6DFD0, 0x2A170D, 0x87665A, 0xD3B2A2, 0xE11D48], 0xFB923C),
    s("Rose", "Blush pinks", [0x241419, 0x331C23, 0x170C10, 0xFFF0F3, 0xC99DA8, 0x5E3843, 0xFB7185], [0xFFF7F9, 0xFCEBEF, 0xF6D7DF, 0x2A121A, 0x8A5D69, 0xD9AEBA, 0xE11D48], 0xF472B6),
    s("Paper", "Cream paper and ink", [0x262320, 0x312D29, 0x1B1916, 0xF2EADF, 0xB3A796, 0x5A5248, 0xE57373], [0xFBF7EF, 0xF3EDE1, 0xE7DECD, 0x2B2620, 0x7A6F60, 0xC2B6A3, 0xC0392B], 0xC2410C),
    s("Mono", "Black, white and grey only", [0x161616, 0x232323, 0x0B0B0B, 0xFAFAFA, 0x9E9E9E, 0x4A4A4A, 0xFAFAFA], [0xFFFFFF, 0xF2F2F2, 0xE3E3E3, 0x0A0A0A, 0x6B6B6B, 0xB0B0B0, 0x0A0A0A], 0x9CA3AF),
    s("High contrast", "Maximum legibility", [0x000000, 0x161616, 0x000000, 0xFFFFFF, 0xE5E5E5, 0xFFFFFF, 0xFF6B6B], [0xFFFFFF, 0xEDEDED, 0xFFFFFF, 0x000000, 0x1F1F1F, 0x000000, 0xC00000], 0xFFD400),
    s("Terminal", "Green phosphor on black", [0x0A0F0A, 0x112011, 0x050805, 0xB6FFB6, 0x5FAF5F, 0x2E5E2E, 0xFF5F5F], [0x0A0F0A, 0x112011, 0x050805, 0xB6FFB6, 0x5FAF5F, 0x2E5E2E, 0xFF5F5F], 0x39FF14),
    s("Liquid Glass", "Frosted glass that bends what's behind it", [0x141A24, 0x232B38, 0x0B0F16, 0xF4F7FB, 0xADB8C8, 0x4A5568, 0xFB7185], [0xF2F6FC, 0xE4EBF5, 0xD3DEEC, 0x0F172A, 0x4F5E76, 0x9AA8BD, 0xDC2626], 0x7DD3FC),
    s("Candy", "Bright pastel sweets", [0x231A2E, 0x30233F, 0x18101F, 0xFFF4FB, 0xC8A9D6, 0x5B4470, 0xFF6B9A], [0xFFF8FC, 0xFBEAF5, 0xF3D7EA, 0x2E1A33, 0x8A6B93, 0xD8B4E2, 0xE11D74], 0xF472B6),
];

pub fn find(name: &str) -> Option<&'static Skin> {
    SKINS.iter().find(|s| s.name.eq_ignore_ascii_case(name))
}

fn from(p: [Color32; 7], dark: bool) -> Tokens {
    let base = Tokens::new(dark);
    Tokens { dark, surface: p[0], muted: p[1], well: p[2], fg: p[3], muted_fg: p[4], ring: p[5], destructive: p[6], chart: base.chart }
}

/// The custom skin's colours, from `#rrggbb` strings (missing ones fall back to Stone).
fn custom(prefs: &CardPrefs, dark: bool) -> Tokens {
    let base = Tokens::new(dark);
    let fallback = [base.surface, base.muted, base.well, base.fg, base.muted_fg, base.ring, base.destructive];
    let mut p = fallback;
    for (i, slot) in p.iter_mut().enumerate() {
        if let Some([r, g, b]) = prefs.custom.get(i).and_then(|h| crate::config::parse_hex(h)) {
            *slot = Color32::from_rgb(r, g, b);
        }
    }
    from(p, dark)
}

/// Dark or light now, from the person's choice (and the evening schedule).
pub fn is_dark(choice: ThemeChoice) -> bool {
    match std::env::var("PULSE_THEME").as_deref() {
        Ok("light") => return false,
        Ok("dark") => return true,
        _ => {}
    }
    match choice {
        ThemeChoice::Light => false,
        ThemeChoice::Dark => true,
        ThemeChoice::System => crate::win::system_dark(),
        ThemeChoice::Schedule => evening(crate::data::model::now_ms() as i64 / 1000 + crate::data::stats::utc_offset_minutes() * 60),
    }
}

/// Dark from 19:00 to 07:00 local time.
pub fn evening(local_secs: i64) -> bool {
    let h = local_secs.rem_euclid(86_400) / 3600;
    !(7..19).contains(&h)
}

/// The tokens and accent for the card's prefs.
pub fn resolve(prefs: &CardPrefs, dark: bool) -> (Tokens, Color32) {
    let name = std::env::var("PULSE_SKIN").unwrap_or_else(|_| prefs.skin.clone());
    let skin = find(&name);
    let mut t = match skin {
        _ if name.eq_ignore_ascii_case("custom") => custom(prefs, dark),
        Some(s) if s.name != "Stone" => {
            let p = if dark { s.dark } else { s.light };
            from(p.map(hex), dark)
        }
        _ => Tokens::new(dark),
    };
    if skin.is_some_and(|s| s.name == "Terminal") {
        t.dark = true;
    }
    let skin_accent = hex(skin.map_or(0xD97757, |s| s.accent));
    let mut accent = match prefs.accent_source {
        AccentSource::Skin => skin_accent,
        AccentSource::Windows => crate::win::windows_accent().unwrap_or(skin_accent),
        AccentSource::Custom => crate::config::parse_hex(&prefs.accent).map_or(skin_accent, |[r, g, b]| Color32::from_rgb(r, g, b)),
    };
    if prefs.calm {
        accent = mix(accent, t.muted_fg, 0.55);
        t.chart = t.chart.map(|c| mix(c, t.muted_fg, 0.5));
    }
    (t, accent)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_skin_is_readable() {
        // Text must stand out from the surface in every skin and side.
        let lum = |c: Color32| 0.2126 * c.r() as f32 + 0.7152 * c.g() as f32 + 0.0722 * c.b() as f32;
        for s in SKINS.iter().skip(1) {
            for p in [s.dark, s.light] {
                let (bg, fg) = (hex(p[0]), hex(p[3]));
                assert!((lum(bg) - lum(fg)).abs() > 120.0, "{} text contrast", s.name);
            }
        }
        assert!(evening(20 * 3600) && evening(3 * 3600) && !evening(12 * 3600));
        assert!(find("high contrast").is_some());
    }
}
