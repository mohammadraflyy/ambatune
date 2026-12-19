fn main() {
    // Declaring the app commands makes them permission-gated, so capabilities/default.json decides who may call them.
    let manifest = tauri_build::AppManifest::new().commands(&["discord_update", "discord_clear", "server_error", "server_url", "set_close_to_tray", "tray_set_tooltip"]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest)).expect("failed to run tauri-build");
}
