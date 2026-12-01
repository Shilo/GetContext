use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use igc_core::git::commit::{CommitSelection, CommitSnapshot, CommitSource, OwnedCommit};
use igc_core::git::sync::try_lock_repo_write;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use super::catalog::for_checkout;
use super::review::{blocking, string_error};

#[derive(Default)]
pub struct Commits {
    current: Mutex<Option<Pending>>,
    receipt: Mutex<Option<Receipt>>,
    sequence: AtomicU64,
}

struct Pending {
    id: u64,
    checkout_id: String,
    created: Instant,
    snapshot: CommitSnapshot,
}

struct Receipt {
    checkout_id: String,
    owned: OwnedCommit,
}

#[derive(Deserialize)]
pub struct SelectedFile {
    path: Vec<u8>,
    staged: bool,
}

#[derive(Serialize)]
pub struct CommitPreview {
    id: u64,
    files: usize,
}

#[tauri::command]
pub async fn prepare_commit(
    app: AppHandle,
    checkout_id: String,
    files: Vec<SelectedFile>,
    expected_head: Option<String>,
    expected_branch: String,
) -> Result<CommitPreview, String> {
    let id = app
        .state::<Commits>()
        .sequence
        .fetch_add(1, Ordering::Relaxed)
        + 1;
    blocking(move || {
        for_checkout(&app, &checkout_id, |git, checkout| {
            if files.is_empty() || files.len() > 10_000 {
                return Err("Select files to commit.".into());
            }
            let selected: Vec<_> = files
                .into_iter()
                .map(|file| CommitSelection {
                    path: file.path,
                    source: if file.staged {
                        CommitSource::Staged
                    } else {
                        CommitSource::Worktree
                    },
                })
                .collect();
            let snapshot = git
                .preview_commit(&checkout.root, &selected)
                .map_err(string_error)?;
            if snapshot.head_oid() != expected_head.as_deref()
                || snapshot.branch_ref().strip_prefix("refs/heads/") != Some(&expected_branch)
            {
                return Err("The checkout changed. Refresh the review before committing.".into());
            }
            let state = app.state::<Commits>();
            let files = selected.len();
            let mut current = state
                .current
                .lock()
                .map_err(|_| "Commit state is unavailable")?;
            if id != state.sequence.load(Ordering::Relaxed) {
                return Err("The file selection has changed. Prepare the commit again.".into());
            }
            *current = Some(Pending {
                id,
                checkout_id: checkout_id.clone(),
                created: Instant::now(),
                snapshot,
            });
            Ok(CommitPreview { id, files })
        })
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitReceipt {
    oid: String,
    subject: String,
    hook_warnings: Vec<String>,
}

#[tauri::command]
pub async fn confirm_commit(
    app: AppHandle,
    checkout_id: String,
    confirmation: u64,
    message: String,
) -> Result<CommitReceipt, String> {
    blocking(move || {
        for_checkout(&app, &checkout_id, |git, checkout| {
            let state = app.state::<Commits>();
            let pending = {
                let mut current = state
                    .current
                    .lock()
                    .map_err(|_| "Commit state is unavailable")?;
                if !current.as_ref().is_some_and(|pending| {
                    pending.id == confirmation
                        && pending.checkout_id == checkout_id
                        && pending.created.elapsed() < Duration::from_secs(600)
                }) {
                    return Err("This selection expired. Prepare the commit again.".into());
                }
                current.take().expect("Commit preparation was checked")
            };
            let _write = try_lock_repo_write(&checkout.common_dir).map_err(string_error)?;
            let result = git
                .apply_commit(&pending.snapshot, &message)
                .map_err(string_error)?;
            let receipt = CommitReceipt {
                oid: result.commit.oid().into(),
                subject: message
                    .lines()
                    .find(|line| !line.trim().is_empty())
                    .unwrap_or_default()
                    .trim()
                    .into(),
                hook_warnings: result
                    .post_hook_errors
                    .into_iter()
                    .map(string_error)
                    .collect(),
            };
            *state
                .receipt
                .lock()
                .map_err(|_| "Commit state is unavailable")? = Some(Receipt {
                checkout_id: checkout_id.clone(),
                owned: result.commit,
            });
            Ok(receipt)
        })
    })
    .await
}

#[tauri::command]
pub async fn rewrite_app_commit(
    app: AppHandle,
    checkout_id: String,
    oid: String,
    message: Option<String>,
) -> Result<Option<CommitReceipt>, String> {
    blocking(move || {
        for_checkout(&app, &checkout_id, |git, checkout| {
            let state = app.state::<Commits>();
            let _write = try_lock_repo_write(&checkout.common_dir).map_err(string_error)?;
            let mut receipt = state
                .receipt
                .lock()
                .map_err(|_| "Commit state is unavailable")?;
            let Some(current) = receipt
                .as_mut()
                .filter(|current| current.checkout_id == checkout_id && current.owned.oid() == oid)
            else {
                return Err("This commit is no longer available to edit or undo.".into());
            };
            if let Some(message) = message {
                let amended = git
                    .amend_commit_message(&current.owned, &message)
                    .map_err(string_error)?;
                let result = CommitReceipt {
                    oid: amended.commit.oid().into(),
                    subject: message
                        .lines()
                        .find(|line| !line.trim().is_empty())
                        .unwrap_or_default()
                        .trim()
                        .into(),
                    hook_warnings: amended
                        .post_hook_errors
                        .into_iter()
                        .map(string_error)
                        .collect(),
                };
                current.owned = amended.commit;
                Ok(Some(result))
            } else {
                git.undo_commit(&current.owned).map_err(string_error)?;
                receipt.take();
                Ok(None)
            }
        })
    })
    .await
}
