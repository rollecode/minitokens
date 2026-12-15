use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::hosts::Host;

/// ~/.config/minitokens/config.toml
#[derive(Deserialize)]
pub struct Config {
    /// The token-of-time server, such as http://127.0.0.1:8790 through an ssh tunnel.
    pub server: String,
    /// The server's read token.
    pub token: String,
    /// Opened in the browser on a click. Defaults to the server itself.
    #[serde(default)]
    pub dashboard: String,
    /// The plan reading to draw, by name. Empty picks the fullest Claude plan.
    #[serde(default)]
    pub seat: String,
    /// The server's admin token, for answering questions and permission prompts from the window.
    #[serde(default)]
    pub admin: String,
    /// Hosts whose Claude Code hooks report to the server.
    #[serde(default)]
    pub hosts: Vec<Host>,
    /// Show the app in the Dock.
    #[serde(default)]
    pub dock: bool,
    /// Show an icon in the menu bar.
    #[serde(default)]
    pub menubar: bool,
    /// Closing the window keeps the app in the menu bar.
    #[serde(default = "on")]
    pub close_to_menubar: bool,
    /// No sounds while Do Not Disturb or Sleep is on.
    #[serde(default = "on")]
    pub mute_focus: bool,
    /// No sounds while another app uses the microphone or the camera.
    #[serde(default = "on")]
    pub mute_meetings: bool,
}

fn on() -> bool {
    true
}

pub fn path() -> PathBuf {
    let home = std::env::var_os("HOME").unwrap_or_default();
    PathBuf::from(home).join(".config/minitokens/config.toml")
}

pub fn load() -> Result<Config, String> {
    let path = path();
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
    let mut cfg: Config =
        toml::from_str(&text).map_err(|e| format!("Cannot parse {}: {e}", path.display()))?;
    cfg.server = cfg.server.trim_end_matches('/').to_string();
    if cfg.dashboard.is_empty() {
        cfg.dashboard = cfg.server.clone();
    }
    Ok(cfg)
}

pub fn save_hosts(hosts: &[Host]) -> Result<(), String> {
    save("hosts", hosts)
}

/// Rewrites one key and keeps every other as it was.
pub fn save<T: Serialize + ?Sized>(key: &str, value: &T) -> Result<(), String> {
    let path = path();
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
    let mut table: toml::Table =
        toml::from_str(&text).map_err(|e| format!("Cannot parse {}: {e}", path.display()))?;
    let value = toml::Value::try_from(value).map_err(|e| e.to_string())?;
    table.insert(key.into(), value);
    let out = toml::to_string(&table).map_err(|e| e.to_string())?;
    std::fs::write(&path, out).map_err(|e| format!("Cannot write {}: {e}", path.display()))
}
