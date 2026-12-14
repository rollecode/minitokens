//! Brings a card's Claude Code session forward: its own WezTerm pane on this computer when it has one,
//! else a new terminal in its folder, or ssh'd into its host.

use std::process::Command;

use crate::config;

#[cfg(target_os = "macos")]
const WEZTERM: &str = "/Applications/WezTerm.app/Contents/MacOS/wezterm";
#[cfg(not(target_os = "macos"))]
const WEZTERM: &str = "wezterm";
/// Used on Linux when WezTerm is not running.
#[cfg(not(target_os = "macos"))]
const FALLBACK_TERMINAL: &str = "foot";

fn wezterm(args: &[&str]) -> bool {
    Command::new(WEZTERM)
        .args(args)
        .status()
        .is_ok_and(|s| s.success())
}

fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

#[cfg(target_os = "macos")]
fn raise() {
    let _ = Command::new("open").args(["-a", "WezTerm"]).status();
}

#[cfg(not(target_os = "macos"))]
fn raise() {}

/// A new terminal running `cmd` (or a shell when empty) in `cwd`: a WezTerm tab when WezTerm runs, else a new window.
fn spawn(cwd: &str, cmd: &[&str]) {
    let mut args = vec!["cli", "spawn"];
    if !cwd.is_empty() {
        args.extend(["--cwd", cwd]);
    }
    if !cmd.is_empty() {
        args.push("--");
        args.extend(cmd);
    }
    if wezterm(&args) {
        raise();
        return;
    }
    new_window(cwd, cmd);
}

#[cfg(target_os = "macos")]
fn new_window(cwd: &str, cmd: &[&str]) {
    let mut args = vec!["start"];
    if !cwd.is_empty() {
        args.extend(["--cwd", cwd]);
    }
    if !cmd.is_empty() {
        args.push("--");
        args.extend(cmd);
    }
    let _ = Command::new(WEZTERM).args(args).spawn();
    raise();
}

#[cfg(not(target_os = "macos"))]
fn new_window(cwd: &str, cmd: &[&str]) {
    let terminal = std::env::var("TERMINAL").unwrap_or_else(|_| FALLBACK_TERMINAL.into());
    let mut c = Command::new(terminal);
    if !cwd.is_empty() {
        c.current_dir(cwd);
    }
    let _ = c.args(cmd).spawn();
}

#[tauri::command]
pub fn open_session(machine: String, pane: String, cwd: String) -> Result<(), String> {
    let hosts = config::load()?.hosts;
    let host = hosts
        .iter()
        .find(|h| h.name == machine)
        .ok_or(format!("{machine} is not a connected host"))?;

    if host.ssh.is_empty() {
        let digits = !pane.is_empty() && pane.chars().all(|c| c.is_ascii_digit());
        if digits && wezterm(&["cli", "activate-pane", "--pane-id", &pane]) {
            raise();
            return Ok(());
        }
        spawn(&cwd, &[]);
        return Ok(());
    }

    if host.ssh.starts_with('-') {
        return Err("bad ssh host".into());
    }
    // ponytail: always a new terminal; reuse an existing ssh pane to the host if they pile up.
    let remote = if cwd.is_empty() {
        "exec $SHELL -l".to_string()
    } else {
        format!("cd {} && exec $SHELL -l", quote(&cwd))
    };
    spawn("", &["ssh", "-t", &host.ssh, &remote]);
    Ok(())
}
