//! The app's own switches, from the settings page and the menu bar.

use serde::Serialize;
use tauri::AppHandle;

use crate::{config, login};

pub const LOGIN: &str = "login";
pub const DOCK: &str = "dock";
pub const MENUBAR: &str = "menubar";
pub const CLOSE_TO_MENUBAR: &str = "close_to_menubar";

/// Each switch and its label. Only a Mac has a Dock and a menu bar.
#[cfg(target_os = "macos")]
pub const SWITCHES: [(&str, &str); 4] = [
    (LOGIN, "Open at login"),
    (DOCK, "Show icon in Dock"),
    (MENUBAR, "Show icon in menu bar"),
    (CLOSE_TO_MENUBAR, "Close to menu bar"),
];
#[cfg(not(target_os = "macos"))]
pub const SWITCHES: [(&str, &str); 1] = [(LOGIN, "Open at login")];

pub struct Switches {
    pub login: bool,
    pub dock: bool,
    pub menubar: bool,
    pub close_to_menubar: bool,
}

impl Switches {
    pub fn get(&self, name: &str) -> bool {
        match name {
            LOGIN => self.login,
            DOCK => self.dock,
            MENUBAR => self.menubar,
            CLOSE_TO_MENUBAR => self.close_to_menubar,
            _ => false,
        }
    }
}

pub fn current() -> Switches {
    let cfg = config::load().ok();
    Switches {
        login: login::on(),
        dock: cfg.as_ref().is_some_and(|c| c.dock),
        menubar: cfg.as_ref().is_some_and(|c| c.menubar),
        close_to_menubar: cfg.as_ref().is_none_or(|c| c.close_to_menubar),
    }
}

pub fn set(app: &AppHandle, name: &str, on: bool) -> Result<(), String> {
    if !SWITCHES.iter().any(|(known, _)| *known == name) {
        return Err(format!("No setting {name}"));
    }
    if name == LOGIN {
        login::set(on)?;
    } else {
        config::save(name, &on)?;
    }
    #[cfg(target_os = "macos")]
    crate::icons::apply(app).map_err(|e| e.to_string())?;
    let _ = app;
    Ok(())
}

#[derive(Serialize)]
pub struct Switch {
    name: &'static str,
    label: &'static str,
    on: bool,
}

#[tauri::command]
pub fn app_settings() -> Vec<Switch> {
    let now = current();
    SWITCHES
        .map(|(name, label)| Switch {
            name,
            label,
            on: now.get(name),
        })
        .into()
}

// Not async: icons can only change on the main thread.
#[tauri::command]
pub fn app_setting_set(app: AppHandle, name: String, on: bool) -> Result<(), String> {
    set(&app, &name, on)
}
