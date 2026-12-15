//! The app's own switches: open at login, the Dock icon and the menu bar icon.

use serde::Serialize;
use tauri::AppHandle;

use crate::{config, login};

/// A switch this system does not have is None, so the page leaves it out.
#[derive(Serialize)]
pub struct Settings {
    login: bool,
    dock: Option<bool>,
    menubar: Option<bool>,
}

#[tauri::command]
pub fn app_settings() -> Result<Settings, String> {
    let cfg = config::load()?;
    let mac = cfg!(target_os = "macos");
    Ok(Settings {
        login: login::on(),
        dock: mac.then_some(cfg.dock),
        menubar: mac.then_some(cfg.menubar),
    })
}

// Not async: icons can only change on the main thread.
#[tauri::command]
pub fn app_setting_set(app: AppHandle, name: String, on: bool) -> Result<(), String> {
    match name.as_str() {
        "login" => login::set(on),
        #[cfg(target_os = "macos")]
        "dock" => {
            config::save("dock", &on)?;
            crate::icons::set_dock(&app, on).map_err(|e| e.to_string())
        }
        #[cfg(target_os = "macos")]
        "menubar" => {
            config::save("menubar", &on)?;
            crate::icons::set_menubar(&app, on).map_err(|e| e.to_string())
        }
        _ => {
            let _ = app;
            Err(format!("No setting {name}"))
        }
    }
}
