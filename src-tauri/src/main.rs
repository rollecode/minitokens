#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(target_os = "macos")]
mod access;
#[cfg(target_os = "macos")]
mod calls;
mod config;
#[cfg(target_os = "macos")]
mod focus;
mod hosts;
#[cfg(target_os = "macos")]
mod icons;
mod login;
mod server;
mod session;
mod settings;
mod sound;

use std::process::Command;

use tauri::ipc::CapabilityBuilder;
use tauri::{App, LogicalSize, Manager, Url, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_window_state::StateFlags;

const LABEL: &str = "main";
const SIZE: LogicalSize<f64> = LogicalSize {
    width: 300.0,
    height: 284.0,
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

fn page_url(cfg: &config::Config) -> Result<Url, String> {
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
    let origin = url.origin();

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
            .permission("allow-app-setting-set"),
    )?;

    let blank = Url::parse("about:blank")?;
    let window = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::External(blank))
        .title("minitokens")
        .inner_size(SIZE.width, SIZE.height)
        .resizable(false)
        .decorations(false)
        .transparent(true)
        .shadow(true)
        .always_on_top(true)
        .visible_on_all_workspaces(true)
        .skip_taskbar(true)
        .on_navigation(move |next| {
            if next.origin() == origin || next.scheme() == "about" {
                return true;
            }
            open_in_browser(next);
            false
        })
        .build()?;
    std::thread::spawn(move || {
        server::wait(&url);
        if let Err(e) = window.navigate(url) {
            eprintln!("Cannot load the page: {e}");
        }
    });
    #[cfg(target_os = "macos")]
    icons::apply(app.handle())?;
    Ok(())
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
            settings::app_setting_set
        ])
        .setup(setup)
        .on_window_event(|window, event| {
            #[cfg(target_os = "macos")]
            if let tauri::WindowEvent::CloseRequested { api, .. } = event
                && icons::close_to_menubar(window.app_handle())
            {
                api.prevent_close();
            }
            let _ = (window, event);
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
