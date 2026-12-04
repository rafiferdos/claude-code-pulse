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
    if card::handle_cli_mode(&args) {
        return;
    }
    if settings::handle_cli_mode(&args) {
        return;
    }
    agent::run(&args);
}
