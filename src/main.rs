//! Pulse for Claude Code: a live progress card for every Claude Code session
//! on Windows, from the terminal, an editor or the Claude desktop app.
//!
//! One exe, several modes:
//! - no flags: the agent (tray icon, hotkeys, decides when the card shows);
//! - `--card`: the card window;
//! - `--settings`: settings and the layout editor;
//! - `--hook`: Claude Code hook handler (opt-in; exits at once).

#![windows_subsystem = "windows"]

mod agent;
mod card;
mod config;
mod data;
mod fonts;
mod layout;
mod paths;
mod settings;
mod sound;
mod win;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    // Hooks run on every Claude Code event: answer before anything heavy loads.
    if args.iter().any(|a| a == "--hook") {
        data::hooks::run_hook();
        return;
    }
    // Same as Settings › Data sources › Add/Remove (backs up settings.json first).
    for (flag, on) in [("--add-hook", true), ("--remove-hook", false)] {
        if args.iter().any(|a| a == flag) {
            std::process::exit(if data::hooks::set_installed(on).is_ok() { 0 } else { 1 });
        }
    }
    if card::handle_cli_mode(&args) {
        return;
    }
    if settings::handle_cli_mode(&args) {
        return;
    }
    agent::run(&args);
}
