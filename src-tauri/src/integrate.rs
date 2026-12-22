use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard};

use getcontext_core::git::Git;
use getcontext_core::git::branches::Seen;
use getcontext_core::git::integrate::{
    ConflictSide, IntegrateError, IntoPreview, MergeMode, MergePreview, MergeSource, MergeState,
    MergeUndo, Merged, OperationState, Progress,
};
use getcontext_core::git::write::CheckoutState;
use getcontext_core::store::Store;
use serde::Serialize;
use tauri::{AppHandle, Manager};

use super::catalog::{checkout_key, for_checkout, for_checkout_write, shown_path, watch_sources};
use super::review::{blocking, string_error};

/// Merges that can be undone in this run, oldest first.
static UNDOS: LazyLock<Mutex<VecDeque<(String, MergeUndo)>>> = LazyLock::new(Mutex::default);
static NEXT_UNDO: AtomicU64 = AtomicU64::new(1);
const UNDO_LIMIT: usize = 50;

fn undos() -> MutexGuard<'static, VecDeque<(String, MergeUndo)>> {
    UNDOS.lock().unwrap_or_else(|error| error.into_inner())
}

fn keep_undo(undo: MergeUndo) -> String {
    let token = NEXT_UNDO.fetch_add(1, Ordering::Relaxed).to_string();
    let mut undos = undos();
    if undos.len() >= UNDO_LIMIT {
        undos.pop_front();
    }
    undos.push_back((token.clone(), undo));
    token
}

/// The checkout this app knows at a folder of the repository.
fn checkout_at(app: &AppHandle, common_dir: &Path, path: &str) -> Result<Option<String>, String> {
    let store = app.state::<Mutex<Store>>();
    let store = store.lock().map_err(|_| "App state is unavailable")?;
    let (_, sources) = watch_sources(&store)?;
    Ok(sources
        .iter()
        .filter(|source| source.inventory.selected.common_dir == common_dir)
        .find_map(|source| {
            let inventory = &source.inventory;
            inventory
                .worktrees
                .iter()
                .find(|tree| shown_path(&tree.path) == path)
                .map(|tree| checkout_key(inventory, tree))
        }))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeResult {
    state: MergeState,
    head: String,
    message: Option<String>,
    undo: Option<String>,
    /// Where the merge happened, if not in the checkout that was asked.
    target_checkout_id: Option<String>,
    target_path: Option<String>,
}

impl MergeResult {
    fn new(merged: Merged) -> Self {
        Self {
            state: merged.state,
            head: merged.head,
            message: merged.message,
            undo: merged.undo.map(keep_undo),
            target_checkout_id: None,
            target_path: None,
        }
    }
}

#[tauri::command]
pub async fn merge_preview(
    app: AppHandle,
    checkout_id: String,
    seen: Seen,
    source: MergeSource,
) -> Result<MergePreview, String> {
    blocking(move || {
        for_checkout(&app, &checkout_id, |git, checkout| {
            let state = git
                .seen_state(&checkout.root, &seen)
                .map_err(string_error)?;
            git.merge_preview(&state, &source).map_err(string_error)
        })
    })
    .await
}

#[tauri::command]
pub async fn merge(
    app: AppHandle,
    checkout_id: String,
    seen: Seen,
    source_oid: String,
    source_name: String,
    mode: MergeMode,
) -> Result<MergeResult, String> {
    blocking(move || {
        for_checkout_write(&app, &checkout_id, |git, checkout| {
            let state = git
                .seen_state(&checkout.root, &seen)
                .map_err(string_error)?;
            git.merge(&state, &source_oid, &source_name, mode)
                .map(MergeResult::new)
                .map_err(string_error)
        })
    })
    .await
}

#[tauri::command]
pub async fn merge_into_preview(
    app: AppHandle,
    checkout_id: String,
    seen: Seen,
    target_branch: String,
) -> Result<IntoPreview, String> {
    blocking(move || {
        let (mut preview, common_dir) = for_checkout(&app, &checkout_id, |git, checkout| {
            let state = git
                .seen_state(&checkout.root, &seen)
                .map_err(string_error)?;
            let preview = git
                .merge_into_preview(&state, &target_branch)
                .map_err(string_error)?;
            Ok((preview, checkout.common_dir.clone()))
        })?;
        if let Some(path) = &preview.target_path {
            preview.target_checkout_id = checkout_at(&app, &common_dir, path)?;
        }
        Ok(preview)
    })
    .await
}

/// `target_oid` is the commit the target was at in the preview, and `mode` is
/// a merge unless it says otherwise.
#[tauri::command]
pub async fn merge_into(
    app: AppHandle,
    checkout_id: String,
    seen: Seen,
    target_branch: String,
    target_oid: Option<String>,
    mode: Option<MergeMode>,
) -> Result<MergeResult, String> {
    blocking(move || {
        let (mut result, common_dir) = for_checkout_write(&app, &checkout_id, |git, checkout| {
            let state = git
                .seen_state(&checkout.root, &seen)
                .map_err(string_error)?;
            let (merged, folder) = git
                .merge_into(
                    &state,
                    &target_branch,
                    target_oid.as_deref(),
                    mode.unwrap_or(MergeMode::Merge),
                )
                .map_err(string_error)?;
            let mut result = MergeResult::new(merged);
            result.target_path = folder.map(|folder| shown_path(&folder));
            Ok((result, checkout.common_dir.clone()))
        })?;
        if let Some(path) = &result.target_path {
            // The merge is done. A folder the app does not list has no ID.
            result.target_checkout_id = checkout_at(&app, &common_dir, path).unwrap_or(None);
        }
        Ok(result)
    })
    .await
}

#[derive(Serialize)]
pub struct MergeUndone {
    head: String,
}

/// Takes the token from any checkout of the repository: a merge into another
/// branch is undone from where it was started.
#[tauri::command]
pub async fn undo_merge(
    app: AppHandle,
    checkout_id: String,
    token: String,
) -> Result<MergeUndone, String> {
    blocking(move || {
        for_checkout_write(&app, &checkout_id, |git, checkout| {
            let undo = undos()
                .iter()
                .find(|(known, undo)| *known == token && undo.common_dir == checkout.common_dir)
                .map(|(_, undo)| undo.clone())
                .ok_or("This merge can no longer be undone here.")?;
            let head = git.undo_merge(&undo).map_err(string_error)?;
            undos().retain(|(known, _)| *known != token);
            Ok(MergeUndone { head })
        })
    })
    .await
}

#[tauri::command]
pub async fn operation_state(
    app: AppHandle,
    checkout_id: String,
) -> Result<Option<OperationState>, String> {
    blocking(move || {
        for_checkout(&app, &checkout_id, |git, checkout| {
            git.operation_state(&checkout.root).map_err(string_error)
        })
    })
    .await
}

/// Runs a step of the operation in the checkout. `seen` is checked if given.
async fn step<T: Send + 'static>(
    app: AppHandle,
    checkout_id: String,
    seen: Option<Seen>,
    action: impl FnOnce(&Git, &CheckoutState) -> Result<T, IntegrateError> + Send + 'static,
) -> Result<T, String> {
    blocking(move || {
        for_checkout_write(&app, &checkout_id, |git, checkout| {
            let state = match &seen {
                Some(seen) => git.seen_state(&checkout.root, seen),
                None => git.checkout_state(&checkout.root),
            }
            .map_err(string_error)?;
            action(git, &state).map_err(string_error)
        })
    })
    .await
}

/// `identity` is the one of the file in `operation_state` that the user saw.
#[tauri::command]
pub async fn resolve_conflict(
    app: AppHandle,
    checkout_id: String,
    path: String,
    side: ConflictSide,
    identity: Option<String>,
    seen: Option<Seen>,
) -> Result<Option<OperationState>, String> {
    let home: PathBuf = app
        .path()
        .home_dir()
        .map_err(|_| "The app could not find your user folder, so nothing changed.")?;
    step(app, checkout_id, seen, move |git, state| {
        git.resolve_conflict(state, &path, side, identity.as_deref(), &home)
    })
    .await
}

#[tauri::command]
pub async fn continue_operation(
    app: AppHandle,
    checkout_id: String,
    seen: Option<Seen>,
) -> Result<Progress, String> {
    step(app, checkout_id, seen, Git::continue_operation).await
}

#[tauri::command]
pub async fn skip_operation(
    app: AppHandle,
    checkout_id: String,
    seen: Option<Seen>,
) -> Result<Progress, String> {
    step(app, checkout_id, seen, Git::skip_operation).await
}

#[tauri::command]
pub async fn abort_operation(
    app: AppHandle,
    checkout_id: String,
    seen: Option<Seen>,
) -> Result<Progress, String> {
    step(app, checkout_id, seen, Git::abort_operation).await
}
