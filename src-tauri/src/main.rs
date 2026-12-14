#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;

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
    Url::parse_with_params(&format!("{}/mini.html", cfg.server), params)
        .map_err(|e| format!("Bad server address: {e}"))
}

fn setup(app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    let cfg = config::load()?;
    let url = page_url(&cfg)?;
    let origin = url.origin();

    // The page comes from the server, so it needs these grants to drag and close its own window.
    let remote = format!("{}/*", cfg.server);
    app.add_capability(
        CapabilityBuilder::new("server-page")
            .remote(remote)
            .window(LABEL)
            .permission("core:window:allow-start-dragging")
            .permission("core:window:allow-close"),
    )?;

    WebviewWindowBuilder::new(app, LABEL, WebviewUrl::External(url))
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
            if next.origin() == origin {
                return true;
            }
            open_in_browser(next);
            false
        })
        .build()?;
    Ok(())
}

fn main() {
    tauri::Builder::default()
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(StateFlags::POSITION)
                .build(),
        )
        .setup(setup)
        .run(tauri::generate_context!())
        .unwrap_or_else(|e| {
            eprintln!("minitokens: {e}");
            std::process::exit(1);
        });
}
