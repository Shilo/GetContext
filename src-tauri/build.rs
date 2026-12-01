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
            "history",
            "review_refs",
            "range_files",
            "review_tree",
            "review_file",
            "review_patch",
            "sync_checkout",
            "open_checkout",
        ]),
    ))
    .expect("build Tauri app metadata");
}
