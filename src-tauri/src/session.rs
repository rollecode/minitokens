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

/// The pane's tty and title, from `wezterm cli list`.
#[cfg(target_os = "macos")]
fn pane_info(pane: &str) -> Option<(String, String)> {
    let out = Command::new(WEZTERM)
        .args(["cli", "list", "--format", "json"])
        .output()
        .ok()?;
    let panes: Vec<serde_json::Value> = serde_json::from_slice(&out.stdout).ok()?;
    let found = panes
        .iter()
        .find(|p| p["pane_id"].to_string().as_str() == pane)?;
    Some((
        found["tty_name"].as_str()?.to_string(),
        found["title"].as_str().unwrap_or("").to_string(),
    ))
}

/// OSC 2 on the pane's own tty: WezTerm shows it as the pane's, and so the window's, title.
#[cfg(target_os = "macos")]
fn set_title(tty: &str, title: &str) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().write(true).open(tty) {
        let _ = write!(f, "\x1b]2;{title}\x07");
    }
}

/// Switches to the pane and raises its own window: `activate-pane` alone stays inside the window,
/// and activating WezTerm brings back whichever window was used last.
#[cfg(target_os = "macos")]
fn focus_pane(pane: &str) -> bool {
    let Some((tty, title)) = pane_info(pane) else {
        return false;
    };
    if !wezterm(&["cli", "activate-pane", "--pane-id", pane]) {
        return false;
    }
    if !crate::access::trusted(crate::access::Ask::Quiet) {
        crate::access::request();
        raise();
        return true;
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let marker = format!("minitokens-{nanos}");
    set_title(&tty, &marker);
    std::thread::sleep(std::time::Duration::from_millis(150));
    // Raised first, so activating brings this window and not every WezTerm window.
    let script = format!(
        r#"tell application "System Events" to tell (first process whose bundle identifier is "com.github.wez.wezterm")
  perform action "AXRaise" of (first window whose name contains "{marker}")
  set frontmost to true
end tell"#
    );
    let raised = Command::new("osascript")
        .args(["-e", &script])
        .status()
        .is_ok_and(|s| s.success());
    set_title(&tty, &title);
    if !raised {
        raise();
    }
    true
}

#[cfg(not(target_os = "macos"))]
fn focus_pane(pane: &str) -> bool {
    wezterm(&["cli", "activate-pane", "--pane-id", pane])
}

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
        if digits && focus_pane(&pane) {
            return Ok(());
        }
        #[cfg(not(target_os = "macos"))]
        if crate::tmux::open(&pane, &cwd) {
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
