use std::path::PathBuf;

use serde::Deserialize;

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

/// Rewrites the `[[hosts]]` list and keeps every other key as it was.
pub fn save_hosts(hosts: &[Host]) -> Result<(), String> {
    let path = path();
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
    let mut table: toml::Table =
        toml::from_str(&text).map_err(|e| format!("Cannot parse {}: {e}", path.display()))?;
    let value = toml::Value::try_from(hosts).map_err(|e| e.to_string())?;
    table.insert("hosts".into(), value);
    let out = toml::to_string(&table).map_err(|e| e.to_string())?;
    std::fs::write(&path, out).map_err(|e| format!("Cannot write {}: {e}", path.display()))
}
