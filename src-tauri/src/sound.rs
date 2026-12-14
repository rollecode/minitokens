use std::process::Command;

#[cfg(target_os = "macos")]
const PLAYER: &str = "afplay";
#[cfg(not(target_os = "macos"))]
const PLAYER: &str = "paplay";

/// Plays `~/.config/minitokens/sounds/<name>.wav` when there is one. The app ships no sounds of its own.
#[tauri::command]
pub fn play_sound(name: String) {
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return;
    }
    let file = crate::config::path()
        .with_file_name("sounds")
        .join(format!("{name}.wav"));
    if !file.is_file() {
        return;
    }
    // Reaped on its own thread, so finished players leave no zombie processes.
    if let Ok(mut child) = Command::new(PLAYER).arg(file).spawn() {
        std::thread::spawn(move || child.wait());
    }
}
