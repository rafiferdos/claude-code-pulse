//! Fonts and base style for every egui window: Segoe UI (and its Semibold),
//! a small built-in fallback, and the Lucide icon font subset by build.rs.

use eframe::egui::{self, FontData, FontDefinitions, FontFamily};

const LUCIDE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/lucide-subset.ttf"));
const FALLBACK: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/ui-fallback.ttf"));

fn windows_font(file: &str) -> Option<Vec<u8>> {
    let dir = std::env::var_os("WINDIR")?;
    std::fs::read(std::path::Path::new(&dir).join("Fonts").join(file)).ok()
}

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::empty();
    fonts.font_data.insert("ui-fallback".into(), FontData::from_static(FALLBACK).into());
    fonts.font_data.insert("lucide".into(), FontData::from_static(LUCIDE).into());
    let mut proportional = Vec::new();
    if let Some(bytes) = windows_font("segoeui.ttf") {
        fonts.font_data.insert("segoe-ui".into(), FontData::from_owned(bytes).into());
        proportional.push("segoe-ui".to_string());
    }
    // Symbols and emoji in titles.
    if let Some(bytes) = windows_font("seguisym.ttf") {
        fonts.font_data.insert("segoe-symbol".into(), FontData::from_owned(bytes).into());
    }
    proportional.push("ui-fallback".into());
    if fonts.font_data.contains_key("segoe-symbol") {
        proportional.push("segoe-symbol".into());
    }
    let mut mono = Vec::new();
    if let Some(bytes) = windows_font("consola.ttf") {
        fonts.font_data.insert("consolas".into(), FontData::from_owned(bytes).into());
        mono.push("consolas".to_string());
    }
    mono.extend(proportional.iter().cloned());
    fonts.families.insert(FontFamily::Proportional, proportional);
    fonts.families.insert(FontFamily::Monospace, mono);
    fonts.families.insert(FontFamily::Name("lucide".into()), vec!["lucide".into()]);
    ctx.set_fonts(fonts);
    crate::card::theme::add_semibold(ctx);
}

/// Gives a window the exe's icon for the taskbar and Alt+Tab.
pub fn set_window_icon(hwnd: windows::Win32::Foundation::HWND) {
    use windows::Win32::UI::WindowsAndMessaging::{SendMessageW, ICON_BIG, ICON_SMALL, WM_SETICON};
    let (large, small) = crate::win::app_icons();
    unsafe {
        for (kind, icon) in [(ICON_SMALL, small), (ICON_BIG, large)] {
            if !icon.is_invalid() {
                let _ = SendMessageW(hwnd, WM_SETICON, Some(windows::Win32::Foundation::WPARAM(kind as usize)), Some(windows::Win32::Foundation::LPARAM(icon.0 as isize)));
            }
        }
    }
}
