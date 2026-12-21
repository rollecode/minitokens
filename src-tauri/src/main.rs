#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(target_os = "macos")]
mod access;
mod calls;
mod config;
#[cfg(target_os = "linux")]
mod driftwm;
mod focus;
mod hosts;
mod icons;
mod login;
mod nav;
#[cfg(not(target_os = "macos"))]
mod proc;
mod resize;
mod server;
mod session;
mod settings;
mod setup;
mod sound;
#[cfg(not(target_os = "macos"))]
mod tmux;

use std::process::Command;

use tauri::ipc::CapabilityBuilder;
use tauri::{App, LogicalSize, Manager, Url, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_window_state::StateFlags;

const LABEL: &str = "main";
#[cfg(not(target_os = "linux"))]
const SIZE: LogicalSize<f64> = LogicalSize {
    width: 300.0,
    height: 284.0,
};
// Linux keeps 60 px transparent glow room on all 4 sides so pinned windows glow without resizing.
#[cfg(target_os = "linux")]
const SIZE: LogicalSize<f64> = LogicalSize {
    width: 420.0,
    height: 404.0,
};
#[cfg(target_os = "macos")]
const OPENER: &str = "open";
#[cfg(not(target_os = "macos"))]
const OPENER: &str = "xdg-open";

fn open_in_browser(url: &Url) {
    if let Err(e) = Command::new(OPENER).arg(url.as_str()).spawn() {
        eprintln!("Cannot open {url}: {e}");
    }
}

pub fn page_url(cfg: &config::Config) -> Result<Url, String> {
    let params = [
        ("token", &cfg.token),
        ("seat", &cfg.seat),
        ("dashboard", &cfg.dashboard),
    ];
    let mut url = Url::parse_with_params(&format!("{}/mini.html", cfg.server), params)
        .map_err(|e| format!("Bad server address: {e}"))?;
    // A fragment never reaches the server or its logs.
    if !cfg.admin.is_empty() {
        url.set_fragment(Some(&format!("admin={}", cfg.admin)));
    }
    Ok(url)
}

fn setup(app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(target_os = "macos")]
    access::trusted(access::Ask::Prompt);
    let cfg = config::load()?;
    let url = page_url(&cfg)?;
    let page = url.clone();

    // The page comes from the server, so it needs these grants for its own window and the hosts.
    let remote = format!("{}/*", cfg.server);
    app.add_capability(
        CapabilityBuilder::new("server-page")
            .remote(remote)
            .window(LABEL)
            .permission("core:window:allow-start-dragging")
            .permission("core:window:allow-close")
            .permission("core:window:allow-set-size")
            .permission("core:window:allow-outer-position")
            .permission("core:window:allow-current-monitor")
            .permission("core:window:allow-primary-monitor")
            .permission("core:window:allow-set-position")
            .permission("core:window:allow-scale-factor")
            .permission("core:window:allow-set-shadow")
            .permission("allow-hosts-status")
            .permission("allow-hooks-set")
            .permission("allow-host-add")
            .permission("allow-host-remove")
            .permission("allow-play-sound")
            .permission("allow-open-session")
            .permission("allow-app-settings")
            .permission("allow-app-setting-set")
            .permission("allow-resize-window"),
    )?;

    #[cfg(target_os = "linux")]
    strip_csd_chrome();
    let blank = Url::parse("about:blank")?;
    let builder = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::External(blank))
        .title("minitokens")
        .inner_size(SIZE.width, SIZE.height)
        // GTK3 ignores window.resize() when resizable is false.
        .resizable(cfg!(not(target_os = "macos")))
        .decorations(false)
        .transparent(true)
        .shadow(true)
        .always_on_top(true)
        .visible_on_all_workspaces(true)
        .skip_taskbar(true)
        .on_navigation(move |next| {
            if nav::stays_in_window(next, &page) {
                return true;
            }
            open_in_browser(next);
            false
        })
        .initialization_script(resize::DISMISS_ON_CLOSE_SCRIPT);
    #[cfg(target_os = "linux")]
    let builder = builder.initialization_script(resize::WATCH_SCRIPT);
    let window = builder.build()?;
    #[cfg(target_os = "linux")]
    if let Ok(gtk_win) = window.gtk_window() {
        use gtk::prelude::{GtkWindowExt, WidgetExt};
        gtk_win.set_size_request(1, 1);
        if let Some(tb) = gtk_win.titlebar() {
            tb.hide();
        }
    }
    std::thread::spawn(move || {
        let Some(url) = setup::ready(&window, url) else {
            return;
        };
        if let Err(e) = window.navigate(url) {
            eprintln!("Cannot load the page: {e}");
        }
    });
    icons::apply(app.handle())?;
    Ok(())
}

#[cfg(target_os = "linux")]
fn strip_csd_chrome() {
    use gtk::prelude::CssProviderExt;
    let css = gtk::CssProvider::new();
    let _ = css.load_from_data(
        b"decoration, decoration:backdrop, window.csd decoration, window.csd decoration:backdrop { margin: 0; padding: 0; border: none; border-radius: 0; box-shadow: none; } window.csd .titlebar { min-height: 0; padding: 0; margin: 0; border: none; background: transparent; }",
    );
    if let Some(screen) = gtk::gdk::Screen::default() {
        gtk::StyleContext::add_provider_for_screen(
            &screen,
            &css,
            gtk::STYLE_PROVIDER_PRIORITY_USER,
        );
    }
}

fn main() {
    tauri::Builder::default()
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(StateFlags::POSITION)
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            hosts::hosts_status,
            hosts::hooks_set,
            hosts::host_add,
            hosts::host_remove,
            sound::play_sound,
            session::open_session,
            settings::app_settings,
            settings::app_setting_set,
            resize::resize_window
        ])
        .setup(setup)
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event
                && icons::close_to_menubar(window.app_handle())
            {
                api.prevent_close();
            }
        })
        .build(tauri::generate_context!())
        .unwrap_or_else(|e| {
            eprintln!("minitokens: {e}");
            std::process::exit(1);
        })
        .run(|app, event| {
            // Opening the app again, from the Dock or Finder, brings a closed window back.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = event
                && let Err(e) = icons::show(app)
            {
                eprintln!("Cannot show the window: {e}");
            }
            let _ = (app, event);
        });
}
