//! The Dock and menu bar icons, and what closing the window does.

use objc2::rc::Retained;
use objc2::runtime::NSObjectProtocol;
use objc2::{MainThreadMarker, msg_send, sel};
use objc2_app_kit::NSStatusItem;
use tauri::menu::{CheckMenuItem, IconMenuItem, Menu, MenuItem, NativeIcon, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{ActivationPolicy, AppHandle, Manager, WebviewWindow};

use crate::settings::{self, SWITCHES};

const TRAY: &str = "minitokens";
const SHOW: &str = "show";
const SETTINGS: &str = "settings";
const QUIT: &str = "quit";
/// The page opens its settings on this event.
const OPEN_SETTINGS: &str = "window.dispatchEvent(new Event('minitokens-settings'))";

fn window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(crate::LABEL)
}

/// Brings the Dock and the menu bar in line with the settings.
pub fn apply(app: &AppHandle) -> tauri::Result<()> {
    let now = settings::current();
    // Leaving the Dock also hides the window, so it is shown again unless it was closed.
    let open = window(app).is_some_and(|w| w.is_visible().unwrap_or(true));
    app.set_activation_policy(if now.dock {
        ActivationPolicy::Regular
    } else {
        ActivationPolicy::Accessory
    })?;
    if open && let Some(w) = window(app) {
        w.show()?;
    }
    // A closed window needs the icon to come back, whatever the setting.
    if !now.menubar && open {
        app.remove_tray_by_id(TRAY);
        return Ok(());
    }
    let menu = menu(app, &now)?;
    let tray = match app.tray_by_id(TRAY) {
        Some(tray) => {
            tray.set_menu(Some(menu))?;
            tray
        }
        None => TrayIconBuilder::with_id(TRAY)
            .icon_templated(tauri::include_image!("icons/tray.png"))
            .tooltip("minitokens")
            .menu(&menu)
            .on_menu_event(|app, event| picked(app, event.id().as_ref()))
            .build(app)?,
    };
    tray.with_inner_tray_icon(|inner| show_gear(inner.ns_status_item()))
}

/// macOS 27 hides menu item images unless an item asks for its own to show.
fn show_gear(status_item: Option<Retained<NSStatusItem>>) {
    const VISIBLE: isize = 1;
    let setter = sel!(setPreferredImageVisibility:);
    let Some(main) = MainThreadMarker::new() else {
        return;
    };
    let Some(menu) = status_item.and_then(|item| item.menu(main)) else {
        return eprintln!("No menu bar menu to show the gear in");
    };
    for item in menu.itemArray() {
        if item.image().is_some() && item.respondsToSelector(setter) {
            let _: () = unsafe { msg_send![&item, setPreferredImageVisibility: VISIBLE] };
        }
    }
}

fn menu(app: &AppHandle, now: &settings::Switches) -> tauri::Result<Menu<tauri::Wry>> {
    let menu = Menu::new(app)?;
    let line = || PredefinedMenuItem::separator(app);
    menu.append(&MenuItem::with_id(
        app,
        SHOW,
        "Show minitokens",
        true,
        None::<&str>,
    )?)?;
    menu.append(&line()?)?;
    for (name, label) in SWITCHES {
        let on = now.get(name);
        menu.append(&CheckMenuItem::with_id(
            app,
            name,
            label,
            true,
            on,
            None::<&str>,
        )?)?;
    }
    menu.append(&line()?)?;
    let gear = Some(NativeIcon::SmartBadge);
    menu.append(&IconMenuItem::with_id_and_native_icon(
        app,
        SETTINGS,
        "Settings",
        true,
        gear,
        Some("Cmd+,"),
    )?)?;
    menu.append(&MenuItem::with_id(app, QUIT, "Quit", true, None::<&str>)?)?;
    Ok(menu)
}

fn picked(app: &AppHandle, id: &str) {
    let done = match id {
        SHOW => show(app),
        SETTINGS => show(app).and_then(|()| window(app).map_or(Ok(()), |w| w.eval(OPEN_SETTINGS))),
        QUIT => {
            app.exit(0);
            Ok(())
        }
        name => {
            let on = !settings::current().get(name);
            if let Err(e) = settings::set(app, name, on) {
                eprintln!("Cannot switch {name}: {e}");
            }
            Ok(())
        }
    };
    if let Err(e) = done {
        eprintln!("Menu bar {id}: {e}");
    }
}

pub fn show(app: &AppHandle) -> tauri::Result<()> {
    if let Some(w) = window(app) {
        w.show()?;
        w.set_focus()?;
    }
    apply(app)
}

/// Hides the window into the menu bar. False when the setting is off, so closing quits.
pub fn close_to_menubar(app: &AppHandle) -> bool {
    if !settings::current().close_to_menubar {
        return false;
    }
    let hidden = window(app).is_some_and(|w| w.hide().is_ok());
    // Without its icon a hidden window could not come back, so then closing quits.
    hidden && apply(app).is_ok()
}
