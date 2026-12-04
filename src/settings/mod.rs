//! Settings. Until the settings window lands, this opens the config file,
//! which the card and agent reload as soon as it is saved.
pub fn handle_cli_mode(args: &[String]) -> bool {
    if !args.iter().any(|a| a == "--settings") {
        return false;
    }
    let path = crate::paths::config_path();
    if !path.exists() {
        crate::config::save(&crate::config::load());
    }
    let _ = std::process::Command::new("notepad.exe").arg(path).spawn();
    true
}
