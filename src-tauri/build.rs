use std::process::Command;

fn main() {
    // About names the commit of a release. Debug builds skip it, since a new
    // commit would rebuild the whole app.
    if std::env::var("PROFILE").as_deref() == Ok("release") {
        println!("cargo:rerun-if-changed=../.git");
        let commit = Command::new("git")
            .args(["rev-parse", "--short=10", "HEAD"])
            .output()
            .ok()
            .filter(|output| output.status.success())
            .and_then(|output| String::from_utf8(output.stdout).ok())
            .unwrap_or_default();
        println!("cargo:rustc-env=GETCONTEXT_COMMIT={}", commit.trim());
    }
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "get_roots",
            "choose_folder",
            "add_root",
            "clone_repository",
            "remove_root",
            "get_preferences",
            "set_preference",
            "list_repositories",
            "set_repository_hidden",
            "scan_root",
            "checkout_status",
            "history",
            "review_refs",
            "range_files",
            "review_tree",
            "review_file",
            "review_patch",
            "set_viewed",
            "recent_work",
            "review_page",
            "review_snapshot",
            "review_blob",
            "sync_checkout",
            "review_sync_target",
            "open_checkout",
            "review_notes",
            "add_review_note",
            "remove_review_note",
            "clear_review_notes",
            "prepare_commit",
            "confirm_commit",
            "rewrite_app_commit",
            "ai_assist",
            "ai_options",
            "ai_route_info",
            "opencode_models",
            "save_ai_key",
            "delete_ai_key",
            "draft_commit_message",
            "draft_pull_request",
            "cancel_draft",
            "ai_review",
            "cancel_ai_review",
            "push_branch",
            "pull_request_state",
            "create_pull_request",
            "edit_pull_request",
            "open_pull_request",
            "scan_cleanup",
            "cancel_cleanup",
            "prepare_cleanup",
            "dismiss_cleanup",
            "apply_cleanup",
            "cleanup_history",
            "restore_cleanup_branch",
            "git_status",
            "untrusted_folders",
            "trust_folder",
            "forget_repository",
            "index_lock",
            "app_info",
            "diagnostics_text",
            "report_ui_error",
            "open_app_link",
        ]),
    ))
    .expect("build Tauri app metadata");
}
