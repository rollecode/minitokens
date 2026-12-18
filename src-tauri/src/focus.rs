//! Whether Do Not Disturb is on: sounds stay quiet while it is.
use std::process::Command;
#[cfg(target_os = "macos")]
use std::{fs::File, io::ErrorKind, path::PathBuf};

#[cfg(target_os = "macos")]
const ACCESS: &str = "x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles";

#[cfg(target_os = "macos")]
const QUIET: [&str; 2] = [
    "com.apple.donotdisturb.mode.default",
    "com.apple.sleep.sleep-mode",
];

/// macOS lists the Focus modes in force here; an ended one leaves this list.
#[cfg(target_os = "macos")]
fn assertions() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("HOME")?).join("Library/DoNotDisturb/DB/Assertions.json"))
}

/// macOS keeps the file behind Full Disk Access.
#[cfg(target_os = "macos")]
pub fn allowed() -> bool {
    let Some(path) = assertions() else {
        return false;
    };
    !File::open(path).is_err_and(|e| e.kind() == ErrorKind::PermissionDenied)
}

#[cfg(not(target_os = "macos"))]
pub fn allowed() -> bool {
    true
}

/// Opens the Full Disk Access list when minitokens is off in it.
#[cfg(target_os = "macos")]
pub fn request() {
    if !allowed() {
        let _ = Command::new("open").arg(ACCESS).status();
    }
}

#[cfg(target_os = "macos")]
pub fn on() -> bool {
    let Some(text) = assertions().and_then(|p| std::fs::read_to_string(p).ok()) else {
        return false;
    };
    active(&text)
}

#[cfg(target_os = "macos")]
fn active(text: &str) -> bool {
    let Ok(json) = serde_json::from_str::<serde_json::Value>(text) else {
        return false;
    };
    let records = json["data"].as_array().into_iter().flatten();
    records
        .flat_map(|d| d["storeAssertionRecords"].as_array().into_iter().flatten())
        .filter_map(|r| r["assertionDetails"]["assertionDetailsModeIdentifier"].as_str())
        .any(|mode| QUIET.contains(&mode))
}

#[cfg(not(target_os = "macos"))]
fn run(cmd: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(cmd).args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

#[cfg(not(target_os = "macos"))]
fn mako_quiet(modes: &str) -> bool {
    modes
        .lines()
        .map(str::trim)
        .any(|m| m == "do-not-disturb" || m == "dnd")
}

#[cfg(not(target_os = "macos"))]
pub fn on() -> bool {
    let bool_probes: [(&str, &[&str], &str); 4] = [
        (
            "dms",
            &["ipc", "call", "notifications", "getDoNotDisturb"],
            "true",
        ),
        ("swaync-client", &["-D"], "true"),
        ("dunstctl", &["is-paused"], "true"),
        (
            "gsettings",
            &["get", "org.gnome.desktop.notifications", "show-banners"],
            "false",
        ),
    ];
    for (cmd, args, quiet) in bool_probes {
        if let Some(out) = run(cmd, args) {
            return out == quiet;
        }
    }
    run("makoctl", &["mode"]).is_some_and(|out| mako_quiet(&out))
}

#[cfg(test)]
mod tests {
    #[cfg(target_os = "macos")]
    #[test]
    fn only_do_not_disturb_and_sleep_are_quiet() {
        use super::active;
        let with = |mode: &str| {
            format!(
                r#"{{"data":[{{"storeAssertionRecords":[{{"assertionDetails":{{"assertionDetailsModeIdentifier":"{mode}"}}}}]}}]}}"#
            )
        };
        assert!(active(&with("com.apple.donotdisturb.mode.default")));
        assert!(active(&with("com.apple.sleep.sleep-mode")));
        assert!(!active(&with("com.apple.focus.work")));
        assert!(!active(r#"{"data":[{"storeAssertionRecords":[]}]}"#));
        assert!(!active("not json"));
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn mako_mode_detects_dnd() {
        use super::mako_quiet;
        assert!(mako_quiet("default\ndo-not-disturb\n"));
        assert!(mako_quiet("dnd"));
        assert!(!mako_quiet("default\n"));
    }
}
