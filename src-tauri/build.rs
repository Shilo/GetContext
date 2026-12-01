fn main() {
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "get_roots",
            "choose_folder",
            "add_root",
            "remove_root",
            "get_preferences",
            "set_preference",
            "list_repositories",
            "scan_root",
            "checkout_status",
        ]),
    ))
    .expect("build Tauri app metadata");
}
