use std::process::Command;

fn main() {
    // About names the commit of a release. Debug builds skip it, since a new
    // commit would rebuild the whole app.
    if std::env::var("PROFILE").as_deref() == Ok("release") {
        let git = |args: &[&str]| {
            Command::new("git")
                .args(args)
                .output()
                .ok()
                .filter(|output| output.status.success())
                .and_then(|output| String::from_utf8(output.stdout).ok())
                .map(|text| text.trim().to_owned())
                .unwrap_or_default()
        };
        // In a linked worktree `.git` is a file that no commit changes.
        let log = git(&["rev-parse", "--git-path", "logs/HEAD"]);
        println!("cargo:rerun-if-changed={log}");
        let commit = git(&["rev-parse", "--short=10", "HEAD"]);
        println!("cargo:rustc-env=GETCONTEXT_COMMIT={commit}");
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
            "mark_reviewed",
            "undo_reviewed",
            "review_page",
            "review_snapshot",
            "review_blob",
            "sync_checkout",
            "review_sync_target",
            "fetch_checkout",
            "cancel_sync",
            "replaced_commits",
            "open_checkout",
            "review_notes",
            "add_review_note",
            "remove_review_note",
            "clear_review_notes",
            "prepare_commit",
            "confirm_commit",
            "rewrite_app_commit",
            "stop_commit",
            "undo_last_commit",
            "set_commit_identity",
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
            "read_pull_request",
            "pull_request_template",
            "edit_pull_request",
            "open_pull_request",
            "scan_cleanup",
            "cancel_cleanup",
            "prepare_cleanup",
            "dismiss_cleanup",
            "apply_cleanup",
            "cleanup_history",
            "restore_cleanup_branch",
            "branches",
            "switch_branch",
            "create_branch",
            "check_out_remote_branch",
            "rename_branch",
            "delete_branch",
            "restore_branch",
            "check_branch_name",
            "discard_files",
            "undo_discard",
            "ignore_path",
            "open_in_editor",
            "reveal_file",
            "stash_list",
            "stash_changes",
            "apply_stash",
            "drop_stash",
            "restore_stash",
            "merge_preview",
            "merge",
            "merge_into_preview",
            "merge_into",
            "undo_merge",
            "operation_state",
            "resolve_conflict",
            "continue_operation",
            "skip_operation",
            "abort_operation",
            "git_status",
            "untrusted_folders",
            "trust_folder",
            "forget_repository",
            "app_info",
            "diagnostics_text",
            "report_ui_error",
            "open_app_link",
            "search_history",
            "commit_details",
            "revert_commit",
            "web_links",
            "open_web",
            "folder_kind",
            "create_repository",
            "publish_target",
            "publish_repository",
        ]),
    ))
    .expect("build Tauri app metadata");
}
