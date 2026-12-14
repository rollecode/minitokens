use std::path::PathBuf;

use serde::Deserialize;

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
