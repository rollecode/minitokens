//! The Dock and menu bar icons, both off until switched on in settings.

use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{ActivationPolicy, AppHandle, Manager};

const TRAY: &str = "minitokens";
const SHOW: &str = "show";
const QUIT: &str = "quit";

pub fn set_dock(app: &AppHandle, on: bool) -> tauri::Result<()> {
    app.set_activation_policy(if on {
        ActivationPolicy::Regular
    } else {
        ActivationPolicy::Accessory
    })?;
    // Leaving the Dock also hides the window.
    show(app)
}

pub fn set_menubar(app: &AppHandle, on: bool) -> tauri::Result<()> {
    if !on {
        app.remove_tray_by_id(TRAY);
        return Ok(());
    }
    if app.tray_by_id(TRAY).is_some() {
        return Ok(());
    }
    let show_item = MenuItem::with_id(app, SHOW, "Show minitokens", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, QUIT, "Quit", true, None::<&str>)?;
    TrayIconBuilder::with_id(TRAY)
        .icon_templated(tauri::include_image!("icons/tray.png"))
        .tooltip("minitokens")
        .menu(&Menu::with_items(app, &[&show_item, &quit_item])?)
        .on_menu_event(|app, event| match event.id().as_ref() {
            SHOW => drop(show(app)),
            QUIT => app.exit(0),
            _ => {}
        })
        .build(app)?;
    Ok(())
}

fn show(app: &AppHandle) -> tauri::Result<()> {
    match app.get_webview_window(crate::LABEL) {
        Some(window) => window.show(),
        None => Ok(()),
    }
}
