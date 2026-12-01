use igc_core::git::{HistoryPage, LocalDiff, ReviewChange, ReviewRange, ReviewRefs, ReviewTree};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, ipc::Response};

use super::catalog::for_checkout;

#[tauri::command]
pub async fn history(
    app: AppHandle,
    checkout_id: String,
    revision: Option<String>,
    offset: Option<usize>,
) -> Result<HistoryPage, String> {
    blocking(move || {
        for_checkout(&app, &checkout_id, |git, checkout| {
            git.history(
                &checkout.root,
                revision.as_deref().unwrap_or("HEAD").as_bytes(),
                offset.unwrap_or_default(),
                100,
            )
            .map_err(string_error)
        })
    })
    .await
}

#[tauri::command]
pub async fn review_refs(app: AppHandle, checkout_id: String) -> Result<ReviewRefs, String> {
    blocking(move || {
        for_checkout(&app, &checkout_id, |git, checkout| {
            git.review_refs(&checkout.root).map_err(string_error)
        })
    })
    .await
}

#[derive(Serialize)]
pub struct RangeFiles {
    range: ReviewRange,
    files: Vec<ReviewChange>,
}

#[tauri::command]
pub async fn range_files(
    app: AppHandle,
    checkout_id: String,
    revision: String,
    base: Option<Vec<u8>>,
) -> Result<RangeFiles, String> {
    blocking(move || {
        for_checkout(&app, &checkout_id, |git, checkout| {
            let range = match base {
                Some(base) => git.branch_range(&checkout.root, &base, revision.as_bytes()),
                None => git.commit_range(&checkout.root, revision.as_bytes()),
            }
            .map_err(string_error)?;
            let files = git
                .range_files(&checkout.root, &range)
                .map_err(string_error)?;
            Ok(RangeFiles { range, files })
        })
    })
    .await
}

#[tauri::command]
pub async fn review_tree(
    app: AppHandle,
    checkout_id: String,
    revision: Vec<u8>,
    directory: Vec<u8>,
) -> Result<ReviewTree, String> {
    blocking(move || {
        for_checkout(&app, &checkout_id, |git, checkout| {
            git.review_tree(&checkout.root, &revision, &directory)
                .map_err(string_error)
        })
    })
    .await
}

#[tauri::command]
pub async fn review_file(
    app: AppHandle,
    checkout_id: String,
    revision: Option<Vec<u8>>,
    path: Vec<u8>,
) -> Result<Response, String> {
    blocking(move || {
        for_checkout(&app, &checkout_id, |git, checkout| {
            let result = match revision {
                Some(revision) => git.read_commit_file(&checkout.root, &revision, &path),
                None => git.read_worktree_file(&checkout.root, &path),
            }
            .map_err(string_error)?;
            binary_response(&result.metadata, result.bytes)
        })
    })
    .await
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PatchScope {
    Local { source: LocalDiff },
    Range { range: ReviewRange },
}

#[tauri::command]
pub async fn review_patch(
    app: AppHandle,
    checkout_id: String,
    scope: PatchScope,
    path: Vec<u8>,
    old_path: Option<Vec<u8>>,
) -> Result<Response, String> {
    blocking(move || {
        for_checkout(&app, &checkout_id, |git, checkout| {
            let result = match scope {
                PatchScope::Local { source } => {
                    git.local_patch(&checkout.root, source, &path, old_path.as_deref())
                }
                PatchScope::Range { range } => {
                    git.range_patch(&checkout.root, &range, &path, old_path.as_deref())
                }
            }
            .map_err(string_error)?;
            binary_response(&result.metadata, result.bytes)
        })
    })
    .await
}

// Prefix metadata with its byte count so the payload can travel as a raw IPC
// response without base64, a large JSON array, or a second Git read.
fn binary_response(metadata: &impl Serialize, bytes: Vec<u8>) -> Result<Response, String> {
    let metadata = serde_json::to_vec(metadata).map_err(string_error)?;
    let size = u32::try_from(metadata.len()).map_err(string_error)?;
    let mut response = Vec::with_capacity(4 + metadata.len() + bytes.len());
    response.extend_from_slice(&size.to_le_bytes());
    response.extend_from_slice(&metadata);
    response.extend(bytes);
    Ok(Response::new(response))
}

pub(super) async fn blocking<T: Send + 'static>(
    operation: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(operation)
        .await
        .map_err(string_error)?
}

pub(super) fn string_error(error: impl std::fmt::Display) -> String {
    error.to_string()
}
