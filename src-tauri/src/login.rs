//! Opening at login: a launch agent on a Mac, an autostart entry on Linux. Both name the app by its
//! path, so replacing the app with a new build keeps them.

use std::path::{Path, PathBuf};

fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
}

#[cfg(target_os = "macos")]
fn file() -> PathBuf {
    home().join("Library/LaunchAgents/com.rollecode.minitokens.plist")
}

#[cfg(not(target_os = "macos"))]
fn file() -> PathBuf {
    home().join(".config/autostart/minitokens.desktop")
}

#[cfg(target_os = "macos")]
fn app_path() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let bundle = exe
        .ancestors()
        .find(|p| p.extension().is_some_and(|x| x == "app"));
    bundle
        .map(Path::to_path_buf)
        .ok_or("Not running from an .app".into())
}

/// An AppImage runs from a temporary mount, so its own file is named in the environment.
#[cfg(not(target_os = "macos"))]
fn app_path() -> Result<PathBuf, String> {
    if let Some(image) = std::env::var_os("APPIMAGE") {
        return Ok(image.into());
    }
    std::env::current_exe().map_err(|e| e.to_string())
}

#[cfg(target_os = "macos")]
fn entry(app: &Path) -> String {
    let app = app
        .display()
        .to_string()
        .replace('&', "&amp;")
        .replace('<', "&lt;");
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>com.rollecode.minitokens</string>
  <key>AssociatedBundleIdentifiers</key><string>com.rollecode.minitokens</string>
  <key>ProgramArguments</key>
  <array><string>/usr/bin/open</string><string>-g</string><string>{app}</string></array>
  <key>RunAtLoad</key><true/>
</dict>
</plist>
"#
    )
}

#[cfg(not(target_os = "macos"))]
fn entry(app: &Path) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName=minitokens\nExec=\"{}\"\n",
        app.display()
    )
}

pub fn on() -> bool {
    file().exists()
}

pub fn set(on: bool) -> Result<(), String> {
    let file = file();
    if !on {
        return match std::fs::remove_file(&file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                Err(format!("Cannot remove {}: {e}", file.display()))
            }
            _ => Ok(()),
        };
    }
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(&file, entry(&app_path()?))
        .map_err(|e| format!("Cannot write {}: {e}", file.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entry_names_the_app() {
        let text = entry(Path::new("/Applications/minitokens.app"));
        assert!(text.contains("/Applications/minitokens.app"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn entry_escapes_the_path() {
        assert!(entry(Path::new("/A & B/m.app")).contains("/A &amp; B/m.app"));
    }
}
