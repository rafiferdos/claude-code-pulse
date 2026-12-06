//! Windows plumbing shared by every mode: processes, windows, monitors.
//! Process and focus logic adapted from Claude Code Usage Monitor (MIT,
//! Code Zeno Pty Ltd).

use std::collections::HashMap;
use std::path::Path;

use windows::core::{BOOL, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, FILETIME, HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows::Win32::System::Console::{AttachConsole, FreeConsole, GetConsoleWindow};
use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
use windows::Win32::System::Threading::{
    CreateMutexW, GetProcessTimes, OpenMutexW, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    SYNCHRONIZATION_SYNCHRONIZE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetAncestor, GetClassNameW, GetCursorPos, GetForegroundWindow, GetWindow, GetWindowRect, GetWindowTextLengthW, GetWindowTextW,
    GetWindowThreadProcessId, IsIconic, IsWindowVisible, SetForegroundWindow, ShowWindow, GA_ROOTOWNER, GW_OWNER, SW_RESTORE,
};

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn wide_text(read: impl FnOnce(&mut [u16]) -> i32) -> String {
    let mut buffer = [0u16; 256];
    let length = read(&mut buffer).max(0) as usize;
    String::from_utf16_lossy(&buffer[..length])
}

// ---------------------------------------------------------------------------
// Single instance
// ---------------------------------------------------------------------------

/// Holds a named mutex for the life of the process; `None` if another process has it.
pub struct Instance(#[allow(dead_code)] windows::Win32::Foundation::HANDLE);

pub fn claim(name: &str) -> Option<Instance> {
    let name = wide(name);
    unsafe {
        let handle = CreateMutexW(None, true, PCWSTR(name.as_ptr())).ok()?;
        if windows::Win32::Foundation::GetLastError() == windows::Win32::Foundation::ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(handle);
            return None;
        }
        Some(Instance(handle))
    }
}

pub fn running(name: &str) -> bool {
    let name = wide(name);
    unsafe {
        match OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, PCWSTR(name.as_ptr())) {
            Ok(handle) => {
                let _ = CloseHandle(handle);
                true
            }
            Err(_) => false,
        }
    }
}

/// Starts this exe again with `args`, with no console and outside any job.
pub fn launch(args: &[&str]) {
    if let Ok(exe) = std::env::current_exe() {
        let _ = spawn_detached(&exe, args);
    }
}

pub fn spawn_detached(exe: &Path, args: &[&str]) -> std::io::Result<()> {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
    let launch = |flags: u32| {
        Command::new(exe)
            .args(args)
            .current_dir(exe.parent().unwrap_or(Path::new(".")))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(flags)
            .spawn()
            .map(drop)
    };
    let base = DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP;
    launch(base | CREATE_BREAKAWAY_FROM_JOB).or_else(|_| launch(base))
}

// ---------------------------------------------------------------------------
// Processes
// ---------------------------------------------------------------------------

pub struct ProcessInfo {
    pub parent: u32,
    pub name: String,
}

pub fn process_table() -> HashMap<u32, ProcessInfo> {
    let mut table = HashMap::new();
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return table };
        let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut ok = Process32FirstW(snapshot, &mut entry).is_ok();
        while ok {
            let length = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
            table.insert(
                entry.th32ProcessID,
                ProcessInfo { parent: entry.th32ParentProcessID, name: String::from_utf16_lossy(&entry.szExeFile[..length]).to_ascii_lowercase() },
            );
            ok = Process32NextW(snapshot, &mut entry).is_ok();
        }
        let _ = CloseHandle(snapshot);
    }
    table
}

/// Creation time as a FILETIME tick count (what Claude Code stores as `procStart`).
pub fn process_created(pid: u32) -> Option<u64> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut created, mut exited, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
        let result = GetProcessTimes(handle, &mut created, &mut exited, &mut kernel, &mut user);
        let _ = CloseHandle(handle);
        result.ok()?;
        Some((u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime))
    }
}

/// The process exists and, when `created` is known, is the same one (pids get reused).
pub fn process_alive(pid: u32, created: u64) -> bool {
    pid != 0 && process_created(pid).is_some_and(|actual| created == 0 || actual == created)
}

pub fn process_file_name(pid: u32) -> Option<String> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buffer = [0u16; 520];
        let mut length = buffer.len() as u32;
        let result = QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, PWSTR(buffer.as_mut_ptr()), &mut length);
        let _ = CloseHandle(handle);
        result.ok()?;
        let path = String::from_utf16_lossy(&buffer[..length as usize]);
        Some(path.rsplit('\\').next().unwrap_or("").to_ascii_lowercase())
    }
}

// ---------------------------------------------------------------------------
// Windows
// ---------------------------------------------------------------------------

unsafe extern "system" fn find_claude(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let found = &mut *(lparam.0 as *mut Option<HWND>);
    let unowned = GetWindow(hwnd, GW_OWNER).map_or(true, |owner| owner.is_invalid());
    if !unowned || !IsWindowVisible(hwnd).as_bool() {
        return BOOL(1);
    }
    // Electron's main window; the Claude Code CLI is also claude.exe but has none.
    if wide_text(|b| GetClassNameW(hwnd, b)) != "Chrome_WidgetWin_1" || wide_text(|b| GetWindowTextW(hwnd, b)) != "Claude" {
        return BOOL(1);
    }
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if process_file_name(pid).as_deref() == Some("claude.exe") {
        *found = Some(hwnd);
        return BOOL(0);
    }
    BOOL(1)
}

/// The Claude desktop app's main window and whether it is minimized.
pub fn claude_window() -> Option<(HWND, bool)> {
    let mut found: Option<HWND> = None;
    unsafe {
        let _ = EnumWindows(Some(find_claude), LPARAM(&mut found as *mut _ as isize));
    }
    found.map(|hwnd| (hwnd, unsafe { IsIconic(hwnd).as_bool() }))
}

pub fn bring_forward(hwnd: HWND) -> bool {
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        SetForegroundWindow(hwnd).as_bool()
    }
}

pub fn open_claude() {
    if let Some((hwnd, _)) = claude_window() {
        bring_forward(hwnd);
    }
}

struct WindowSearch {
    pid: u32,
    windows: Vec<(HWND, String)>,
}

unsafe extern "system" fn collect_window(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let search = &mut *(lparam.0 as *mut WindowSearch);
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == search.pid && IsWindowVisible(hwnd).as_bool() && GetWindow(hwnd, GW_OWNER).map_or(true, |owner| owner.is_invalid()) {
        let length = GetWindowTextLengthW(hwnd);
        if length > 0 {
            let mut buffer = vec![0u16; length as usize + 1];
            let copied = GetWindowTextW(hwnd, &mut buffer);
            search.windows.push((hwnd, String::from_utf16_lossy(&buffer[..copied as usize])));
        }
    }
    BOOL(1)
}

fn top_level_windows(pid: u32) -> Vec<(HWND, String)> {
    let mut search = WindowSearch { pid, windows: Vec::new() };
    unsafe {
        let _ = EnumWindows(Some(collect_window), LPARAM(&mut search as *mut WindowSearch as isize));
    }
    search.windows
}

/// The classic console window, or the Windows Terminal window owning the pseudo-console.
fn console_host_window(pid: u32) -> Option<HWND> {
    unsafe {
        let _ = FreeConsole();
        if AttachConsole(pid).is_err() {
            return None;
        }
        let console = GetConsoleWindow();
        let _ = FreeConsole();
        if console.is_invalid() {
            return None;
        }
        [GetAncestor(console, GA_ROOTOWNER), console].into_iter().find(|w| !w.is_invalid() && IsWindowVisible(*w).as_bool())
    }
}

const SHELL_PROCESSES: [&str; 6] = ["explorer.exe", "svchost.exe", "services.exe", "wininit.exe", "sihost.exe", "userinit.exe"];

/// The window a session lives in: its terminal, editor, or the Claude app.
pub fn host_window(pid: u32, project: &str, desktop: bool) -> Option<HWND> {
    if desktop {
        return claude_window().map(|(h, _)| h);
    }
    if let Some(window) = console_host_window(pid) {
        return Some(window);
    }
    let project = project.to_lowercase();
    let table = process_table();
    let mut pid = pid;
    for _ in 0..10 {
        let info = table.get(&pid)?;
        if SHELL_PROCESSES.contains(&info.name.as_str()) {
            return None;
        }
        let windows = top_level_windows(pid);
        let best = windows.iter().find(|(_, title)| !project.is_empty() && title.to_lowercase().contains(&project)).or_else(|| windows.first());
        if let Some((hwnd, _)) = best {
            return Some(*hwnd);
        }
        if info.parent == 0 || info.parent == pid {
            return None;
        }
        pid = info.parent;
    }
    None
}

/// Brings a session's window forward, off the UI thread (console attach can block briefly).
pub fn focus_session(pid: u32, project: String, desktop: bool) {
    std::thread::spawn(move || {
        if let Some(hwnd) = host_window(pid, &project, desktop) {
            bring_forward(hwnd);
        }
    });
}

pub fn cursor() -> Option<[i32; 2]> {
    let mut p = POINT::default();
    unsafe { GetCursorPos(&mut p).ok()? };
    Some([p.x, p.y])
}

pub fn window_rect(hwnd: HWND) -> Option<[i32; 4]> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut r).ok()? };
    Some([r.left, r.top, r.right - r.left, r.bottom - r.top])
}

fn monitor_info(monitor: windows::Win32::Graphics::Gdi::HMONITOR) -> MONITORINFO {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe {
        let _ = GetMonitorInfoW(monitor, &mut info);
    }
    info
}

/// The work area (screen minus taskbar) of the monitor `hwnd` is on.
pub fn monitor_work(hwnd: HWND) -> RECT {
    monitor_info(unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) }).rcWork
}

/// The whole monitor `hwnd` is on.
pub fn monitor_full(hwnd: HWND) -> RECT {
    monitor_info(unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) }).rcMonitor
}

pub fn work_at(point: [i32; 2]) -> RECT {
    monitor_info(unsafe { MonitorFromPoint(POINT { x: point[0], y: point[1] }, MONITOR_DEFAULTTONEAREST) }).rcWork
}

/// Visible app windows (not minimized, cloaked, tool or shell windows),
/// each with whether it is maximized.
pub fn app_windows(exclude: HWND) -> Vec<(RECT, bool)> {
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS};
    use windows::Win32::UI::WindowsAndMessaging::{GetWindowLongPtrW, IsZoomed, GWL_EXSTYLE, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW};
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        unsafe { (*(l.0 as *mut Vec<HWND>)).push(h) };
        BOOL(1)
    }
    let mut all: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut all as *mut _ as isize));
    }
    all.into_iter()
        .filter(|&h| h != exclude)
        .filter_map(|h| unsafe {
            if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() || GetWindowTextLengthW(h) == 0 {
                return None;
            }
            let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
            if ex & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) != 0 {
                return None;
            }
            let mut cloaked = 0u32;
            if DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut _, 4).is_ok() && cloaked != 0 {
                return None;
            }
            if matches!(class_name(h).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") {
                return None;
            }
            let mut r = RECT::default();
            if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as *mut _, size_of::<RECT>() as u32).is_err() {
                GetWindowRect(h, &mut r).ok()?;
            }
            (r.right > r.left && r.bottom > r.top).then(|| (r, IsZoomed(h).as_bool()))
        })
        .collect()
}

pub fn foreground() -> Option<HWND> {
    let h = unsafe { GetForegroundWindow() };
    (!h.is_invalid()).then_some(h)
}

pub fn class_name(hwnd: HWND) -> String {
    wide_text(|b| unsafe { GetClassNameW(hwnd, b) })
}

/// Follows Windows' app theme; `PULSE_THEME=light|dark` overrides it.
/// Windows' accent colour (the one in Settings › Personalisation › Colours).
pub fn windows_accent() -> Option<eframe::egui::Color32> {
    let mut argb = 0u32;
    let mut opaque = windows::core::BOOL::default();
    unsafe { windows::Win32::Graphics::Dwm::DwmGetColorizationColor(&mut argb, &mut opaque) }.ok()?;
    Some(eframe::egui::Color32::from_rgb((argb >> 16) as u8, (argb >> 8) as u8, argb as u8))
}

pub fn system_dark() -> bool {
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
    let key = wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let value = wide("AppsUseLightTheme");
    let mut data: u32 = 1;
    let mut size = 4u32;
    let ok = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), PCWSTR(value.as_ptr()), RRF_RT_REG_DWORD, None, Some(&mut data as *mut _ as *mut _), Some(&mut size))
    };
    ok.is_ok() && data == 0
}

/// The Windows build number (e.g. 26100), or 0 if it can't be read.
pub fn build_number() -> u32 {
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
    let key = wide(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
    let value = wide("CurrentBuildNumber");
    let mut buf = [0u16; 16];
    let mut size = (buf.len() * 2) as u32;
    let ok = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, PCWSTR(key.as_ptr()), PCWSTR(value.as_ptr()), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as *mut _), Some(&mut size)) };
    if ok.is_err() {
        return 0;
    }
    String::from_utf16_lossy(&buf).trim_end_matches('\0').trim().parse().unwrap_or(0)
}

/// The exe's icon, large and small.
pub fn app_icons() -> (windows::Win32::UI::WindowsAndMessaging::HICON, windows::Win32::UI::WindowsAndMessaging::HICON) {
    use windows::Win32::UI::Shell::ExtractIconExW;
    use windows::Win32::UI::WindowsAndMessaging::HICON;
    let Ok(exe) = std::env::current_exe() else { return (HICON::default(), HICON::default()) };
    let path = wide(&exe.to_string_lossy());
    let (mut large, mut small) = (HICON::default(), HICON::default());
    unsafe {
        ExtractIconExW(PCWSTR(path.as_ptr()), 0, Some(&mut large), Some(&mut small), 1);
    }
    (large, small)
}

/// Starts this exe at sign-in (HKCU Run), or stops doing so.
pub fn set_autostart(on: bool) {
    use windows::Win32::System::Registry::{RegCloseKey, RegCreateKeyW, RegDeleteValueW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, REG_SZ};
    let key_path = wide(r"Software\Microsoft\Windows\CurrentVersion\Run");
    let name = wide("ClaudePulse");
    unsafe {
        let mut key = HKEY::default();
        if RegCreateKeyW(HKEY_CURRENT_USER, PCWSTR(key_path.as_ptr()), &mut key).is_err() {
            return;
        }
        if on {
            if let Ok(exe) = std::env::current_exe() {
                let value = wide(&format!("\"{}\"", exe.display()));
                let bytes = std::slice::from_raw_parts(value.as_ptr() as *const u8, value.len() * 2);
                let _ = RegSetValueExW(key, PCWSTR(name.as_ptr()), Some(0), REG_SZ, Some(bytes));
            }
        } else {
            let _ = RegDeleteValueW(key, PCWSTR(name.as_ptr()));
        }
        let _ = RegCloseKey(key);
    }
}

pub fn autostart_enabled() -> bool {
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};
    let key = wide(r"Software\Microsoft\Windows\CurrentVersion\Run");
    let name = wide("ClaudePulse");
    let mut size = 0u32;
    unsafe { RegGetValueW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), PCWSTR(name.as_ptr()), RRF_RT_REG_SZ, None, None, Some(&mut size)).is_ok() }
}
