fn main() {
    // The app's commands are allowed to the window in capabilities/, not by default.
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "status",
            "connect",
            "sign_out",
            "api",
            "outbox_status",
            "download",
            "open_external",
            "events_open",
            "events_close",
        ]),
    ))
    .expect("tauri build");
}
