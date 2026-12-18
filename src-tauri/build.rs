const COMMANDS: &[&str] = &[
    "hosts_status",
    "hooks_set",
    "host_add",
    "host_remove",
    "play_sound",
    "open_session",
    "app_settings",
    "app_setting_set",
    "resize_window",
];

fn main() {
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS)),
    )
    .expect("tauri build");
}
