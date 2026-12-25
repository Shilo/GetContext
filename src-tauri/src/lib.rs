use std::path::Path;
use std::sync::Mutex;

use getcontext_core::discovery::chosen_folder;
use getcontext_core::store::{Root, Store};
use serde::{Deserialize, Serialize};
use tauri::{Manager, State, WebviewWindow, WindowEvent};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_window_state::StateFlags;

mod actions;
mod ai;
mod ai_review;
mod branches;
mod catalog;
mod cleanup_view;
mod clone;
mod commit;
mod diagnostics;
mod github;
mod history;
mod integrate;
mod live;
mod mark_folders;
mod next_step;
mod notes;
mod page;
mod review;
mod setup;
mod shell;
mod startup;
mod work;
mod worktree_files;

fn app_data(app: &tauri::App) -> Result<std::path::PathBuf, Box<dyn std::error::Error>> {
    #[cfg(any(debug_assertions, feature = "fixture-profile"))]
    if let Some(path) = std::env::var_os("GETCONTEXT_TEST_APP_DATA") {
        let path = std::path::PathBuf::from(path).canonicalize()?;
        let temp = std::env::temp_dir().canonicalize()?;
        let fixture = path.parent() == Some(&temp)
            && path
                .file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with("getcontext-native-"));
        if !fixture {
            return Err("Test app data must be an existing getcontext-native directory inside the system temp folder".into());
        }
        return Ok(path);
    }
    Ok(app.path().app_data_dir()?)
}

#[tauri::command]
async fn get_roots(store: State<'_, Mutex<Store>>) -> Result<Vec<Root>, String> {
    store
        .lock()
        .map_err(|_| "App state is unavailable".to_owned())?
        .roots()
        .map_err(|error| format!("Cannot load root folders: {error}"))
}

#[tauri::command]
async fn choose_folder(
    window: WebviewWindow,
    for_clone: Option<bool>,
) -> Result<Option<String>, String> {
    let dialog = window
        .dialog()
        .file()
        .set_parent(&window)
        .set_title(if for_clone == Some(true) {
            "Choose where to save the clone"
        } else {
            "Choose a folder to scan"
        });
    let selection = tauri::async_runtime::spawn_blocking(move || dialog.blocking_pick_folder())
        .await
        .map_err(|error| format!("Cannot open the folder picker: {error}"))?;

    selection
        .map(|folder| {
            folder
                .into_path()
                .map_err(|error| format!("Cannot use the selected folder: {error}"))?
                .into_os_string()
                .into_string()
                .map_err(|_| "The selected folder path is not valid Unicode".to_owned())
        })
        .transpose()
}

#[tauri::command]
async fn add_root(store: State<'_, Mutex<Store>>, path: String) -> Result<Root, String> {
    let path = tauri::async_runtime::spawn_blocking(move || chosen_folder(Path::new(&path)))
        .await
        .map_err(|error| format!("Cannot check the selected folder: {error}"))?
        .map_err(|issue| format!("This folder can’t be added. {issue}"))?;
    store
        .lock()
        .map_err(|_| "App state is unavailable".to_owned())?
        .add_root(&path)
        .map_err(|error| format!("Cannot save the selected folder: {error}"))
}

#[tauri::command]
async fn remove_root(app: tauri::AppHandle, id: i64) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let removed = app
            .state::<Mutex<Store>>()
            .lock()
            .map_err(|_| "App state is unavailable".to_owned())?
            .remove_root(id)
            .map_err(|error| format!("Cannot remove the folder from the client: {error}"))?;
        live::refresh_plan(&app);
        Ok(removed)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
enum Preference {
    Theme,
    ColorblindDiff,
    NativeTitleBar,
    Sidebar,
    SelectedCheckout,
    CloneParent,
    /// The draft route whose notice (recipient and billing) the user accepted.
    AiNotice,
    /// "off" when the user turned off AI help.
    AiDrafts,
    /// The review route whose notice the user accepted.
    AiReviewNotice,
    /// The route that writes commit messages and pull requests.
    AiDraftRoute,
    /// The route that reviews and gives a reading order.
    AiReviewRoute,
}

impl Preference {
    fn key(self) -> &'static str {
        match self {
            Self::Theme => "theme",
            Self::ColorblindDiff => "colorblindDiff",
            Self::NativeTitleBar => "nativeTitleBar",
            Self::Sidebar => "sidebar",
            Self::SelectedCheckout => "selectedCheckout",
            Self::CloneParent => "cloneParent",
            Self::AiNotice => "aiNotice",
            Self::AiDrafts => "aiDrafts",
            Self::AiReviewNotice => "aiReviewNotice",
            Self::AiDraftRoute => "aiDraftRoute",
            Self::AiReviewRoute => "aiReviewRoute",
        }
    }

    fn accepts(self, value: &str) -> bool {
        match self {
            Self::Theme => matches!(value, "light" | "dark" | "system"),
            Self::ColorblindDiff | Self::NativeTitleBar => {
                matches!(value, "true" | "false")
            }
            Self::Sidebar => matches!(value, "open" | "collapsed"),
            Self::AiDrafts => matches!(value, "on" | "off"),
            // The routes whose notice was accepted, one per line.
            Self::AiNotice | Self::AiReviewNotice => value.len() <= 2048 && !value.contains('\0'),
            Self::AiDraftRoute => getcontext_core::ai::Route::from_key(value).is_some(),
            Self::AiReviewRoute => {
                getcontext_core::ai::Route::from_key(value).is_some_and(|route| {
                    route.supports(getcontext_core::ai::Capability::ReviewFindings)
                })
            }
            Self::SelectedCheckout | Self::CloneParent => {
                value.len() <= 32_768 && !value.contains('\0')
            }
        }
    }
}

#[tauri::command]
async fn get_preferences(
    store: State<'_, Mutex<Store>>,
) -> Result<std::collections::BTreeMap<&'static str, String>, String> {
    let store = store.lock().map_err(|_| "App state is unavailable")?;
    let mut choices = std::collections::BTreeMap::new();
    for key in [
        Preference::Theme,
        Preference::ColorblindDiff,
        Preference::NativeTitleBar,
        Preference::Sidebar,
        Preference::SelectedCheckout,
        Preference::CloneParent,
        Preference::AiNotice,
        Preference::AiDrafts,
        Preference::AiReviewNotice,
        Preference::AiDraftRoute,
        Preference::AiReviewRoute,
    ] {
        if let Some(value) = store
            .setting(key.key())
            .map_err(|error| error.to_string())?
        {
            choices.insert(key.key(), value);
        }
    }
    Ok(choices)
}

#[tauri::command]
async fn set_preference(
    store: State<'_, Mutex<Store>>,
    preference: Preference,
    value: String,
) -> Result<(), String> {
    if !preference.accepts(&value) {
        return Err("Invalid preference value".into());
    }
    store
        .lock()
        .map_err(|_| "App state is unavailable")?
        .set_setting(preference.key(), &value)
        .map_err(|error| format!("Cannot save the preference: {error}"))
}

/// A second copy would compete for the database and watch everything twice.
/// Development and test builds run beside the installed app.
fn single_instance() -> bool {
    !cfg!(any(debug_assertions, feature = "fixture-profile"))
        || std::env::var_os("GETCONTEXT_TEST_SINGLE_INSTANCE").is_some()
}

fn show_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

pub fn run() {
    let mut builder = tauri::Builder::default();
    if single_instance() {
        // First, so a second launch ends before it opens anything.
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _, _| {
            show_window(app);
        }));
    }
    builder
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let app_data_dir = app_data(app)?;
            diagnostics::start(&app_data_dir);
            let Some(store) = startup::open_store(&app_data_dir) else {
                std::process::exit(0);
            };
            #[cfg(windows)]
            getcontext_core::ai::remember_sessions_in(app_data_dir.join("opencode-sessions.txt"));
            app.manage(Mutex::new(store));
            app.manage(catalog::Catalog::default());
            app.manage(cleanup_view::actions::Plans::default());
            app.manage(commit::Commits::default());
            app.manage(mark_folders::ListedFolders::default());
            app.manage(ai::DraftRequests::default());
            app.manage(ai::ReviewRequests::default());
            app.handle().plugin(
                tauri_plugin_window_state::Builder::default()
                    .with_state_flags(
                        StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED,
                    )
                    .with_filename(app_data_dir.join("window.json").to_string_lossy())
                    .build(),
            )?;
            // Without live updates the app still works, with manual refresh.
            if let Err(error) = live::start(app.handle()) {
                diagnostics::note("watch", &error.to_string());
            }
            if let Err(error) = startup::open_window(app) {
                startup::explain_no_window(&error);
                std::process::exit(1);
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if matches!(event, WindowEvent::Resized(_) | WindowEvent::Focused(_)) {
                let minimized = window.is_minimized().unwrap_or(false);
                live::set_visible(window.app_handle(), !minimized);
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_roots,
            choose_folder,
            add_root,
            clone::clone_repository,
            remove_root,
            get_preferences,
            set_preference,
            catalog::list_repositories,
            catalog::set_repository_hidden,
            catalog::scan_root,
            catalog::checkout_status,
            review::history,
            review::review_refs,
            review::range_files,
            review::review_tree,
            review::review_file,
            review::review_patch,
            review::set_viewed,
            work::recent_work,
            mark_folders::mark_reviewed,
            mark_folders::undo_reviewed,
            page::review_page,
            page::review_snapshot,
            page::review_blob,
            actions::sync_checkout,
            actions::review_sync_target,
            actions::fetch_checkout,
            actions::cancel_sync,
            actions::replaced_commits,
            actions::open_checkout,
            notes::review_notes,
            notes::add_review_note,
            notes::remove_review_note,
            notes::clear_review_notes,
            commit::prepare_commit,
            commit::confirm_commit,
            commit::rewrite_app_commit,
            commit::stop_commit,
            commit::undo_last_commit,
            commit::set_commit_identity,
            ai::ai_assist,
            ai::ai_options,
            ai::ai_route_info,
            ai::opencode_models,
            ai::save_ai_key,
            ai::delete_ai_key,
            next_step::draft_commit_message,
            next_step::draft_pull_request,
            next_step::cancel_draft,
            next_step::push_branch,
            next_step::pull_request_state,
            next_step::create_pull_request,
            next_step::read_pull_request,
            next_step::pull_request_template,
            next_step::edit_pull_request,
            next_step::open_pull_request,
            ai_review::ai_review,
            ai_review::cancel_ai_review,
            cleanup_view::scan_cleanup,
            cleanup_view::cancel_cleanup,
            cleanup_view::actions::prepare_cleanup,
            cleanup_view::actions::dismiss_cleanup,
            cleanup_view::actions::apply_cleanup,
            cleanup_view::actions::cleanup_history,
            cleanup_view::actions::restore_cleanup_branch,
            branches::branches,
            branches::switch_branch,
            branches::create_branch,
            branches::check_out_remote_branch,
            branches::rename_branch,
            branches::delete_branch,
            branches::restore_branch,
            branches::check_branch_name,
            worktree_files::discard_files,
            worktree_files::undo_discard,
            worktree_files::ignore_path,
            worktree_files::open_in_editor,
            worktree_files::reveal_file,
            worktree_files::stash_list,
            worktree_files::stash_changes,
            worktree_files::apply_stash,
            worktree_files::drop_stash,
            worktree_files::restore_stash,
            integrate::merge_preview,
            integrate::merge,
            integrate::merge_into_preview,
            integrate::merge_into,
            integrate::undo_merge,
            integrate::operation_state,
            integrate::resolve_conflict,
            integrate::continue_operation,
            integrate::skip_operation,
            integrate::abort_operation,
            shell::git_status,
            shell::untrusted_folders,
            shell::trust_folder,
            shell::forget_repository,
            shell::app_info,
            shell::diagnostics_text,
            shell::report_ui_error,
            shell::open_app_link,
            history::search_history,
            history::commit_details,
            history::revert_commit,
            history::web_links,
            history::open_web,
            setup::folder_kind,
            setup::create_repository,
            setup::publish_target,
            setup::publish_repository,
        ])
        .build(tauri::generate_context!())
        .expect("build GetContext")
        .run(|app, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                live::stop(app);
                getcontext_core::git::stop_starting_processes();
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A command in the handler but missing from the build allowlist or the
    /// window's capability is refused at runtime ("not allowed").
    #[test]
    fn every_handled_command_is_allowed_for_the_window() {
        let source = include_str!("lib.rs");
        let start = source.find("generate_handler![").unwrap();
        let end = start + source[start..].find("])").unwrap();
        let handled: Vec<&str> = source[start + "generate_handler![".len()..end]
            .split(',')
            .map(|name| name.trim().rsplit("::").next().unwrap())
            .filter(|name| !name.is_empty())
            .collect();
        assert!(handled.len() > 40);
        let build = include_str!("../build.rs");
        let capability = include_str!("../capabilities/main.json");
        for name in handled {
            assert!(
                build.contains(&format!("\"{name}\"")),
                "{name} is missing from build.rs"
            );
            let permission = format!("\"allow-{}\"", name.replace('_', "-"));
            assert!(
                capability.contains(&permission),
                "{permission} is missing from capabilities/main.json"
            );
        }
    }

    #[test]
    fn sidebar_choice_is_saved_and_read_back_after_reopening() {
        let path = std::env::temp_dir().join(format!(
            "getcontext-preferences-{}-{}.db",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let key = Preference::Sidebar.key();
        {
            let store = Store::open(&path).unwrap();
            // Nothing saved means a first run, which opens the sidebar.
            assert_eq!(store.setting(key).unwrap(), None);
            assert!(Preference::Sidebar.accepts("collapsed"));
            assert!(Preference::Sidebar.accepts("open"));
            assert!(!Preference::Sidebar.accepts("true"));
            store.set_setting(key, "collapsed").unwrap();
        }
        let reopened = Store::open(&path).unwrap();
        assert_eq!(reopened.setting(key).unwrap().as_deref(), Some("collapsed"));
        drop(reopened);
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
        }
    }
}
