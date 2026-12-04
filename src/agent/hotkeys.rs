//! Global hotkeys, written like "Win+Alt+P".

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN};

use crate::config::Hotkeys;

pub const TOGGLE: i32 = 1;
pub const NEXT: i32 = 2;
pub const PREV: i32 = 3;
pub const MODE: i32 = 4;
pub const PEEK: i32 = 5;
pub const EDIT: i32 = 6;

/// (modifiers, virtual key) for "Ctrl+Shift+K" and the like; None if unknown.
pub fn parse(s: &str) -> Option<(HOT_KEY_MODIFIERS, u32)> {
    let mut mods = HOT_KEY_MODIFIERS(0);
    let mut key = None;
    for part in s.split('+').map(str::trim).filter(|p| !p.is_empty()) {
        match part.to_ascii_lowercase().as_str() {
            "win" | "windows" | "super" => mods |= MOD_WIN,
            "alt" => mods |= MOD_ALT,
            "ctrl" | "control" => mods |= MOD_CONTROL,
            "shift" => mods |= MOD_SHIFT,
            other => {
                key = Some(match other {
                    "space" => 0x20,
                    "[" => 0xDB,
                    "]" => 0xDD,
                    ";" => 0xBA,
                    "," => 0xBC,
                    "." => 0xBE,
                    "/" => 0xBF,
                    "`" => 0xC0,
                    "left" => 0x25,
                    "up" => 0x26,
                    "right" => 0x27,
                    "down" => 0x28,
                    "home" => 0x24,
                    "end" => 0x23,
                    "pageup" => 0x21,
                    "pagedown" => 0x22,
                    f if f.len() >= 2 && f.len() <= 3 && f.starts_with('f') && f[1..].chars().all(|c| c.is_ascii_digit()) => {
                        let n: u32 = f[1..].parse().ok()?;
                        if !(1..=24).contains(&n) {
                            return None;
                        }
                        0x6F + n
                    }
                    c if c.len() == 1 && c.chars().all(|c| c.is_ascii_alphanumeric()) => c.to_ascii_uppercase().chars().next()? as u32,
                    _ => return None,
                })
            }
        }
    }
    // A bare key would steal ordinary typing.
    (mods.0 != 0).then_some(())?;
    Some((mods, key?))
}

/// Registers every hotkey; returns a line per one that failed.
pub fn register(hwnd: HWND, keys: &Hotkeys) -> Vec<String> {
    let mut errors = Vec::new();
    for (id, name, combo) in [(TOGGLE, "Show/hide card", &keys.toggle), (NEXT, "Next session", &keys.next), (PREV, "Previous session", &keys.prev), (MODE, "Window mode", &keys.mode), (PEEK, "Peek", &keys.peek), (EDIT, "Edit layout", &keys.edit)] {
        if combo.trim().is_empty() {
            continue;
        }
        match parse(combo) {
            Some((mods, vk)) => {
                if unsafe { RegisterHotKey(Some(hwnd), id, mods | MOD_NOREPEAT, vk) }.is_err() {
                    errors.push(format!("{name}: {combo} is taken by another app"));
                }
            }
            None => errors.push(format!("{name}: \"{combo}\" isn't a key combination")),
        }
    }
    errors
}

pub fn unregister(hwnd: HWND) {
    for id in [TOGGLE, NEXT, PREV, MODE, PEEK, EDIT] {
        unsafe {
            let _ = UnregisterHotKey(Some(hwnd), id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_combinations() {
        assert_eq!(parse("Win+Alt+P"), Some((MOD_WIN | MOD_ALT, 'P' as u32)));
        assert_eq!(parse("ctrl + shift + ]"), Some((MOD_CONTROL | MOD_SHIFT, 0xDD)));
        assert_eq!(parse("Win+Alt+Space").unwrap().1, 0x20);
        assert_eq!(parse("Alt+F4").unwrap().1, 0x73);
        assert_eq!(parse("Win+Alt+F").unwrap().1, 'F' as u32, "the letter F is a key, not an F-key");
        assert_eq!(parse("P"), None, "a key needs a modifier");
        assert_eq!(parse("Win+Banana"), None);
    }
}
