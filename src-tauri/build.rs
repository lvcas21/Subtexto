fn main() {
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "update_status",
            "check_updates",
            "download_update",
            "cancel_update",
            "install_update",
        ]),
    ))
    .expect("No se pudo preparar el escritorio");
}
