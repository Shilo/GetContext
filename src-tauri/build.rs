fn main() {
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "get_roots",
            "choose_folder",
            "add_root",
            "remove_root",
            "get_preferences",
            "set_preference",
        ]),
    ))
    .expect("build Tauri app metadata");
}
