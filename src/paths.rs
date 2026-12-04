//! Where things live. `PULSE_CLAUDE_HOME` and `PULSE_APP_DIR` point the app at
//! fixtures for testing; nothing else reads environment overrides.

use std::path::{Path, PathBuf};

fn env_dir(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from)
}

pub fn home() -> PathBuf {
    env_dir("USERPROFILE").unwrap_or_default()
}

/// `~/.claude`, where Claude Code keeps sessions, transcripts and settings.
pub fn claude_home() -> PathBuf {
    env_dir("PULSE_CLAUDE_HOME").unwrap_or_else(|| home().join(".claude"))
}

/// `%APPDATA%`, for the Claude desktop app's and the taskbar widget's files.
pub fn roaming() -> PathBuf {
    env_dir("PULSE_ROAMING").or_else(|| env_dir("APPDATA")).unwrap_or_else(|| home().join("AppData").join("Roaming"))
}

/// This app's own folder: config, stats, hook events.
pub fn app_dir() -> PathBuf {
    env_dir("PULSE_APP_DIR").unwrap_or_else(|| roaming().join("ClaudePulse"))
}

pub fn config_path() -> PathBuf {
    app_dir().join("config.json")
}

/// Writes JSON through a temporary file, so readers never see half a file.
pub fn write_json_atomic<T: serde::Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let bytes = serde_json::to_vec_pretty(value).map_err(std::io::Error::other)?;
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

pub fn log(message: &str) {
    use std::io::Write;
    let path = app_dir().join("pulse.log");
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > 512 * 1024) {
        let _ = std::fs::remove_file(&path);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{} {message}", crate::data::model::now_ms());
    }
}
