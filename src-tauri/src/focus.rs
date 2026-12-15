//! Whether macOS Do Not Disturb or Sleep is on: sounds stay quiet while one is.
//! Other Focus modes (Work, Personal) keep sounds, as Work runs all workday.
use std::{fs::File, io::ErrorKind, path::PathBuf, process::Command};

const ACCESS: &str = "x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles";

const QUIET: [&str; 2] = [
    "com.apple.donotdisturb.mode.default",
    "com.apple.sleep.sleep-mode",
];

/// macOS lists the Focus modes in force here; an ended one leaves this list.
fn assertions() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("HOME")?).join("Library/DoNotDisturb/DB/Assertions.json"))
}

/// macOS keeps the file behind Full Disk Access.
pub fn allowed() -> bool {
    let Some(path) = assertions() else {
        return false;
    };
    !File::open(path).is_err_and(|e| e.kind() == ErrorKind::PermissionDenied)
}

/// Opens the Full Disk Access list when minitokens is off in it.
pub fn request() {
    if !allowed() {
        let _ = Command::new("open").arg(ACCESS).status();
    }
}

pub fn on() -> bool {
    let Some(text) = assertions().and_then(|p| std::fs::read_to_string(p).ok()) else {
        return false;
    };
    active(&text)
}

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

#[cfg(test)]
mod tests {
    use super::active;

    fn with(mode: &str) -> String {
        format!(
            r#"{{"data":[{{"storeAssertionRecords":[{{"assertionDetails":{{"assertionDetailsModeIdentifier":"{mode}"}}}}]}}]}}"#
        )
    }

    #[test]
    fn only_do_not_disturb_and_sleep_are_quiet() {
        assert!(active(&with("com.apple.donotdisturb.mode.default")));
        assert!(active(&with("com.apple.sleep.sleep-mode")));
        assert!(!active(&with("com.apple.focus.work")));
        assert!(!active(r#"{"data":[{"storeAssertionRecords":[]}]}"#));
        assert!(!active("not json"));
    }
}
