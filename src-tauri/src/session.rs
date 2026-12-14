//! Brings a card's Claude Code session forward in WezTerm: its own pane on this computer, else a new tab ssh'd into its host.

use std::process::Command;

use crate::config;

const WEZTERM: &str = "/Applications/WezTerm.app/Contents/MacOS/wezterm";

fn wezterm(args: &[&str]) -> bool {
    Command::new(WEZTERM)
        .args(args)
        .status()
        .is_ok_and(|s| s.success())
}

fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

fn raise() {
    let _ = Command::new("open").args(["-a", "WezTerm"]).status();
}

#[tauri::command]
pub fn open_session(machine: String, pane: String, cwd: String) -> Result<(), String> {
    let hosts = config::load()?.hosts;
    let host = hosts
        .iter()
        .find(|h| h.name == machine)
        .ok_or(format!("{machine} is not a connected host"))?;

    if host.ssh.is_empty() {
        let focused = pane.chars().all(|c| c.is_ascii_digit())
            && !pane.is_empty()
            && wezterm(&["cli", "activate-pane", "--pane-id", &pane]);
        if !focused && !cwd.is_empty() {
            wezterm(&["cli", "spawn", "--cwd", &cwd]);
        }
        raise();
        return Ok(());
    }

    if host.ssh.starts_with('-') {
        return Err("bad ssh host".into());
    }
    // ponytail: always a new tab; reuse an existing ssh pane to the host if the tabs pile up.
    let remote = if cwd.is_empty() {
        "exec $SHELL -l".to_string()
    } else {
        format!("cd {} && exec $SHELL -l", quote(&cwd))
    };
    if !wezterm(&["cli", "spawn", "--", "ssh", "-t", &host.ssh, &remote]) {
        let _ = Command::new(WEZTERM)
            .args(["start", "--", "ssh", "-t", &host.ssh, &remote])
            .spawn();
    }
    raise();
    Ok(())
}
