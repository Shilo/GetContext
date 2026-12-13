use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use getcontext_core::git::commit::{
    CommitBlob, CommitChange, CommitError, CommitResult, CommitSelection, CommitSnapshot,
    CommitSource, OwnedCommit,
};
use getcontext_core::git::sync::try_lock_repo_write;
use getcontext_core::git::{Git, LocalDiff, ReviewChangeKind, ReviewIdentity, ReviewIdentitySide};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, ipc::Response};

use super::catalog::for_checkout;
use super::review::{binary_response, blocking, string_error};

const COMMIT_REVIEW_DRIFT: &str =
    "The selected versions changed. Refresh Changes and review the commit again.";
const MAX_REVIEW_BYTES: usize = 2 * 1024 * 1024;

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
    /// The reviewed patch, for drafting a message from exactly what is committed.
    patch: Vec<u8>,
}

struct Receipt {
    checkout_id: String,
    owned: OwnedCommit,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectedFile {
    path: Vec<u8>,
    old_path: Option<Vec<u8>>,
    staged: bool,
    has_staged: bool,
    untracked: bool,
}

#[derive(Serialize)]
struct CommitPreview {
    id: u64,
    files: Vec<ReviewedFile>,
}

#[derive(Serialize)]
struct ReviewedFile {
    path: Vec<u8>,
    staged: bool,
    patches: Vec<ReviewedPatch>,
}

#[derive(Serialize)]
struct ReviewedPatch {
    source: LocalDiff,
    size: usize,
}

#[tauri::command]
pub async fn prepare_commit(
    app: AppHandle,
    checkout_id: String,
    files: Vec<SelectedFile>,
    expected_head: Option<String>,
    expected_branch: String,
) -> Result<Response, String> {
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
                .iter()
                .map(|file| CommitSelection {
                    path: file.path.clone(),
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
            let (files, bytes) = review_snapshot(git, &checkout.root, &snapshot, files, || {
                id == state.sequence.load(Ordering::Relaxed)
            })?;
            let patch = bytes.clone();
            let response = binary_response(&CommitPreview { id, files }, bytes)?;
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
                patch,
            });
            Ok(response)
        })
    })
    .await
}

/// The patch of a prepared commit that is still current.
pub(super) fn pending_patch(
    app: &AppHandle,
    checkout_id: &str,
    confirmation: u64,
) -> Option<Vec<u8>> {
    let state = app.state::<Commits>();
    let current = state.current.lock().ok()?;
    current
        .as_ref()
        .filter(|pending| {
            pending.id == confirmation
                && confirmation == state.sequence.load(Ordering::Relaxed)
                && pending.checkout_id == checkout_id
                && pending.created.elapsed() < Duration::from_secs(600)
        })
        .map(|pending| pending.patch.clone())
}

fn review_snapshot(
    git: &Git,
    root: &Path,
    snapshot: &CommitSnapshot,
    files: Vec<SelectedFile>,
    current: impl Fn() -> bool,
) -> Result<(Vec<ReviewedFile>, Vec<u8>), String> {
    let mut bytes = Vec::new();
    let mut covered = BTreeSet::new();
    let mut proven = BTreeMap::new();
    let mut reviewed = Vec::with_capacity(files.len());
    let started = Instant::now();
    for file in files {
        if !current() {
            return Err("The file selection has changed. Prepare the commit again.".into());
        }
        if started.elapsed() >= Duration::from_secs(20) {
            return Err("Commit review took too long. Select fewer files and try again.".into());
        }
        // Compare the chosen version directly with HEAD. With both staged
        // and unstaged changes, two sequential diffs could expose discarded
        // index content to the message writer.
        let source = if file.staged {
            LocalDiff::Staged
        } else if file.untracked {
            LocalDiff::Untracked
        } else {
            LocalDiff::Unstaged
        };
        let old_path = file.old_path.as_deref();
        let patch = if !file.staged && file.has_staged {
            git.base_patch(root, snapshot.head_oid(), &file.path, old_path)
        } else {
            git.local_patch(root, source, &file.path, old_path)
        }
        .map_err(string_error)?;
        let mut transitions = BTreeMap::new();
        if patch.metadata.too_large || patch.bytes.len() > MAX_REVIEW_BYTES - bytes.len() {
            return Err("The selected changes exceed the commit review limit. Select fewer or smaller files.".into());
        }
        if patch.metadata.binary || patch.bytes.is_empty() {
            return Err(format!(
                "The app cannot review the contents of {} for this commit.",
                String::from_utf8_lossy(&file.path)
            ));
        }
        let identity = patch.metadata.review_identity.ok_or(COMMIT_REVIEW_DRIFT)?;
        if identity.path != file.path || identity.old_path.as_deref() != old_path {
            return Err(COMMIT_REVIEW_DRIFT.into());
        }
        join_patch(&mut transitions, identity)?;
        std::str::from_utf8(&patch.bytes).map_err(|_| {
            format!(
                "The patch for {} is not UTF-8 and cannot be reviewed here.",
                String::from_utf8_lossy(&file.path)
            )
        })?;
        let patches = vec![ReviewedPatch {
            source,
            size: patch.bytes.len(),
        }];
        bytes.extend(patch.bytes);
        if !transitions
            .values()
            .any(|change| change.before != change.after)
        {
            return Err(
                "A selected version has no change from HEAD. Remove it from the selection.".into(),
            );
        }
        for (path, change) in transitions {
            if !covered.insert(path.clone()) {
                return Err(COMMIT_REVIEW_DRIFT.into());
            }
            if change.before != change.after {
                proven.insert(path, change);
            }
        }
        reviewed.push(ReviewedFile {
            path: file.path,
            staged: file.staged,
            patches,
        });
    }
    if !proven.values().eq(snapshot.changes())
        || git
            .preview_commit(root, snapshot.selection())
            .map_err(string_error)?
            != *snapshot
    {
        return Err(COMMIT_REVIEW_DRIFT.into());
    }
    Ok((reviewed, bytes))
}

// Prove the exact before and after blobs, including both sides of a rename.
fn join_patch(
    transitions: &mut BTreeMap<Vec<u8>, CommitChange>,
    identity: ReviewIdentity,
) -> Result<(), String> {
    let blob = |side: ReviewIdentitySide| CommitBlob {
        oid: side.oid,
        mode: side.mode,
    };
    let before = identity.before.map(blob);
    let after = identity.after.map(blob);
    if identity.kind == ReviewChangeKind::Renamed {
        let old_path = identity.old_path.ok_or(COMMIT_REVIEW_DRIFT)?;
        join_change(transitions, old_path, before, None)?;
        join_change(transitions, identity.path, None, after)
    } else if identity.old_path.is_some() {
        Err(COMMIT_REVIEW_DRIFT.into())
    } else {
        join_change(transitions, identity.path, before, after)
    }
}

fn join_change(
    transitions: &mut BTreeMap<Vec<u8>, CommitChange>,
    path: Vec<u8>,
    before: Option<CommitBlob>,
    after: Option<CommitBlob>,
) -> Result<(), String> {
    if let Some(change) = transitions.get_mut(&path) {
        if change.after != before {
            return Err(COMMIT_REVIEW_DRIFT.into());
        }
        change.after = after;
    } else {
        transitions.insert(
            path.clone(),
            CommitChange {
                path,
                before,
                after,
            },
        );
    }
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitReceipt {
    oid: String,
    subject: String,
    message: String,
    hook_warnings: Vec<String>,
}

#[derive(Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum CommitOutcome {
    Complete { receipt: CommitReceipt },
    IndexNeedsReview { oid: String },
    PublicationUncertain { oid: String },
}

fn receipt_from(result: CommitResult) -> (CommitReceipt, OwnedCommit) {
    let display = CommitReceipt {
        oid: result.commit.oid().into(),
        subject: result
            .message
            .lines()
            .find(|line| !line.trim().is_empty())
            .unwrap_or_default()
            .trim()
            .into(),
        message: result.message,
        hook_warnings: result
            .post_hook_errors
            .into_iter()
            .map(string_error)
            .collect(),
    };
    (display, result.commit)
}

#[tauri::command]
pub async fn confirm_commit(
    app: AppHandle,
    checkout_id: String,
    confirmation: u64,
    message: String,
) -> Result<CommitOutcome, String> {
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
                        && confirmation == state.sequence.load(Ordering::Relaxed)
                        && pending.checkout_id == checkout_id
                        && pending.created.elapsed() < Duration::from_secs(600)
                }) {
                    return Err("This selection expired. Prepare the commit again.".into());
                }
                current.take().expect("Commit preparation was checked")
            };
            let _write = try_lock_repo_write(&checkout.common_dir).map_err(string_error)?;
            let result = match git.apply_commit(&pending.snapshot, &message) {
                Ok(result) => result,
                Err(CommitError::IndexAfterCommit { oid, .. }) => {
                    return Ok(CommitOutcome::IndexNeedsReview { oid });
                }
                Err(CommitError::PublicationUncertain { oid, .. }) => {
                    return Ok(CommitOutcome::PublicationUncertain { oid });
                }
                Err(error) => return Err(string_error(error)),
            };
            let (receipt, owned) = receipt_from(result);
            *state
                .receipt
                .lock()
                .map_err(|_| "Commit state is unavailable")? = Some(Receipt {
                checkout_id: checkout_id.clone(),
                owned,
            });
            Ok(CommitOutcome::Complete { receipt })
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
                let (result, owned) = receipt_from(amended);
                current.owned = owned;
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

#[cfg(test)]
mod tests {
    use super::*;
    use getcontext_core::git::commit::CommitError;
    use std::fs;
    use std::process::Command;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct Fixture(std::path::PathBuf);

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn mixed_review_proves_each_selected_version_and_rejects_drift() {
        let git = Git::detect().unwrap();
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("igc-commit-review-{}-{nonce}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let fixture = Fixture(root);
        let root = &fixture.0;
        let run = |args: &[&str]| {
            let mut command = Command::new(git.executable());
            for (key, _) in std::env::vars_os() {
                if key
                    .to_string_lossy()
                    .to_ascii_uppercase()
                    .starts_with("GIT_")
                {
                    command.env_remove(key);
                }
            }
            let output = command.current_dir(root).args(args).output().unwrap();
            assert!(
                output.status.success(),
                "{args:?}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            output.stdout
        };
        run(&["init", "-b", "main"]);
        for (key, value) in [
            ("user.name", "Fixture"),
            ("user.email", "fixture@example.invalid"),
            ("core.autocrlf", "true"),
            ("core.hooksPath", "missing-hooks"),
            ("commit.gpgsign", "false"),
        ] {
            run(&["config", key, value]);
        }
        let path = b"mixed.txt".to_vec();
        let disk = root.join("mixed.txt");
        fs::write(&disk, b"baseline\r\n").unwrap();
        run(&["add", "mixed.txt"]);
        run(&["commit", "-m", "Base"]);
        fs::write(&disk, b"staged version\r\n").unwrap();
        run(&["add", "mixed.txt"]);
        fs::write(&disk, b"current working version\r\n").unwrap();
        let index = fs::read(root.join(".git/index")).unwrap();
        let objects = run(&["count-objects"]);
        let head = run(&["rev-parse", "HEAD"]);

        let prepare = |source| {
            git.preview_commit(
                root,
                &[CommitSelection {
                    path: path.clone(),
                    source,
                }],
            )
            .unwrap()
        };
        let review = |snapshot, staged| {
            let file = SelectedFile {
                path: path.clone(),
                old_path: None,
                staged,
                has_staged: true,
                untracked: false,
            };
            let (files, bytes) =
                review_snapshot(&git, root, snapshot, vec![file], || true).unwrap();
            (
                files.into_iter().next().unwrap().patches,
                String::from_utf8(bytes).unwrap(),
            )
        };

        let staged_snapshot = prepare(CommitSource::Staged);
        let (patches, text) = review(&staged_snapshot, true);
        assert_eq!(patches.len(), 1);
        assert!(text.contains("+staged version"));
        assert!(!text.contains("current working version"));

        let worktree_snapshot = prepare(CommitSource::Worktree);
        let (patches, text) = review(&worktree_snapshot, false);
        assert_eq!(
            patches.iter().map(|patch| patch.source).collect::<Vec<_>>(),
            [LocalDiff::Unstaged]
        );
        assert!(text.contains("+current working version"));
        assert!(text.contains("-baseline"));
        assert!(
            !text.contains("staged version"),
            "draft exposed the intermediate index"
        );
        assert_eq!(fs::read(root.join(".git/index")).unwrap(), index);
        assert_eq!(run(&["count-objects"]), objects);
        assert_eq!(run(&["rev-parse", "HEAD"]), head);

        fs::write(&disk, b"another version from the agent\r\n").unwrap();
        assert!(matches!(
            git.apply_commit(&worktree_snapshot, "Commit reviewed patch"),
            Err(CommitError::Drift)
        ));
        assert_eq!(run(&["rev-parse", "HEAD"]), head);
    }
}
