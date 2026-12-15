use std::process::Command;

#[cfg(target_os = "macos")]
const PLAYERS: &[&str] = &["afplay"];
#[cfg(not(target_os = "macos"))]
const PLAYERS: &[&str] = &["pw-play", "paplay", "aplay"];

/// Plays `~/.config/minitokens/sounds/<name>.wav` when there is one, nothing mutes it and the window shows. The app ships no sounds of its own.
#[tauri::command(async)]
pub fn play_sound(window: tauri::WebviewWindow, name: String) {
    if !window.is_visible().unwrap_or(true) {
        return;
    }
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return;
    }
    let file = crate::config::path()
        .with_file_name("sounds")
        .join(format!("{name}.wav"));
    if !file.is_file() {
        return;
    }
    #[cfg(target_os = "macos")]
    if muted() {
        return;
    }
    // Reaped on its own thread, so finished players leave no zombie processes.
    for player in PLAYERS {
        if let Ok(mut child) = Command::new(player).arg(&file).spawn() {
            std::thread::spawn(move || child.wait());
            return;
        }
    }
}

#[cfg(target_os = "macos")]
fn muted() -> bool {
    let now = crate::settings::current();
    (now.mute_focus && crate::focus::on()) || (now.mute_meetings && crate::calls::on())
}
