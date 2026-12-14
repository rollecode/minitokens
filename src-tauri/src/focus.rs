//! Whether a macOS Focus, Do Not Disturb included, is on: sounds stay quiet while one is.
use std::path::PathBuf;

/// macOS lists the Focus modes in force here; an ended one leaves this list.
fn assertions() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("HOME")?).join("Library/DoNotDisturb/DB/Assertions.json"))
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
    json["data"].as_array().into_iter().flatten().any(|d| {
        d["storeAssertionRecords"]
            .as_array()
            .is_some_and(|a| !a.is_empty())
    })
}

#[cfg(test)]
mod tests {
    use super::active;

    #[test]
    fn a_focus_in_force_is_on() {
        assert!(active(
            r#"{"data":[{"storeAssertionRecords":[{"assertionDetails":{}}]}]}"#
        ));
        assert!(!active(
            r#"{"data":[{"storeAssertionRecords":[],"storeInvalidationRecords":[{}]}]}"#
        ));
        assert!(!active(r#"{"data":[{}]}"#));
        assert!(!active("not json"));
    }
}
