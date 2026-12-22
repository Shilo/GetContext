use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use getcontext_core::ai::MAX_DIFF_BYTES;
use getcontext_core::git::commit::{
    CommitError, CommitPreview, CommitResult, CommitSelection, CommitSource, CommitStep,
    CommitWatch, FileProblem, Identity, OwnedCommit, PatchContent, UndoneCommit,
};
use getcontext_core::git::sync::{SyncError, try_lock_repo_write};
use getcontext_core::git::{Git, LocalDiff, ReviewChangeKind};
use getcontext_core::secrets::looks_secret;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, ipc::Channel, ipc::Response};

use super::catalog::for_checkout_write;
use super::review::{binary_response, blocking, string_error};

/// How long a preparation can wait for the click.
const PREPARED_FOR: Duration = Duration::from_secs(600);
const MAX_FILES: usize = 10_000;

/// Per checkout: the preparation on screen, the last commit the app made, and
/// the commit running now. Work in one folder never expires another's.
#[derive(Default)]
pub struct Commits {
    sequence: AtomicU64,
    newest: Mutex<HashMap<String, (u64, Arc<AtomicBool>)>>,
    prepared: Mutex<HashMap<String, Prepared>>,
    receipts: Mutex<HashMap<String, OwnedCommit>>,
    running: Mutex<HashMap<String, Arc<AtomicBool>>>,
}

struct Prepared {
    id: u64,
    created: Instant,
    preview: Arc<CommitPreview>,
    /// What a message writer gets: only the files in this commit.
    draft: Arc<str>,
}

impl Commits {
    /// Starts a preparation and ends the one it replaces.
    fn begin(&self, checkout_id: &str) -> (u64, Arc<AtomicBool>) {
        let id = self.sequence.fetch_add(1, Ordering::Relaxed) + 1;
        let stop = Arc::new(AtomicBool::new(false));
        let mut newest = held(&self.newest);
        // Requests can arrive out of order; the newest number wins.
        match newest.get(checkout_id) {
            Some((other, _)) if *other > id => stop.store(true, Ordering::Release),
            _ => {
                if let Some((_, old)) =
                    newest.insert(checkout_id.to_owned(), (id, Arc::clone(&stop)))
                {
                    old.store(true, Ordering::Release);
                }
            }
        }
        (id, stop)
    }

    /// Keeps a finished preparation, unless a newer one has started.
    fn keep(&self, checkout_id: &str, id: u64, preview: CommitPreview, draft: String) -> bool {
        let newest = held(&self.newest);
        if newest
            .get(checkout_id)
            .is_none_or(|(newest, _)| *newest != id)
        {
            return false;
        }
        let mut prepared = held(&self.prepared);
        prepared.retain(|_, other| other.created.elapsed() < PREPARED_FOR);
        prepared.insert(
            checkout_id.to_owned(),
            Prepared {
                id,
                created: Instant::now(),
                preview: Arc::new(preview),
                draft: draft.into(),
            },
        );
        true
    }

    fn current<T>(
        &self,
        checkout_id: &str,
        confirmation: u64,
        read: impl FnOnce(&Prepared) -> T,
    ) -> Option<T> {
        let newest = held(&self.newest);
        if newest.get(checkout_id)?.0 != confirmation {
            return None;
        }
        held(&self.prepared)
            .get(checkout_id)
            .filter(|prepared| {
                prepared.id == confirmation && prepared.created.elapsed() < PREPARED_FOR
            })
            .map(read)
    }

    /// Marks the checkout's commit as running until the guard is dropped.
    fn run(&self, checkout_id: &str) -> Running<'_> {
        let stop = Arc::new(AtomicBool::new(false));
        held(&self.running).insert(checkout_id.to_owned(), Arc::clone(&stop));
        Running {
            commits: self,
            checkout_id: checkout_id.to_owned(),
            stop,
        }
    }
}

struct Running<'a> {
    commits: &'a Commits,
    checkout_id: String,
    stop: Arc<AtomicBool>,
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        held(&self.commits.running).remove(&self.checkout_id);
    }
}

fn held<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn write_error(error: SyncError) -> String {
    match error {
        SyncError::AppWriteInProgress => {
            "GetContext is still working in this repository. Try again in a moment.".into()
        }
        error => error.to_string(),
    }
}

#[derive(Deserialize)]
pub struct SelectedFile {
    path: Vec<u8>,
    staged: bool,
}

/// A prepared commit, followed by the text of its patches. When some files
/// can't be committed there is no `id`, only the `problems`.
#[derive(Serialize, Default)]
struct PreviewResponse {
    id: Option<u64>,
    files: Vec<ReviewedFile>,
    unchanged: Vec<Vec<u8>>,
    problems: Vec<FileProblem>,
    message: Option<String>,
    identity: Option<Identity>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ReviewedFile {
    path: Vec<u8>,
    old_path: Option<Vec<u8>>,
    staged: bool,
    /// A new file whose name says it holds secrets: committing it asks first.
    secret_added: bool,
    content: &'static str,
    size: Option<u64>,
    patches: Vec<ReviewedPatch>,
}

#[derive(Serialize)]
struct ReviewedPatch {
    source: LocalDiff,
    size: usize,
}

fn describe(id: u64, preview: &CommitPreview) -> (PreviewResponse, Vec<u8>) {
    let mut bytes = Vec::new();
    let files = preview
        .files
        .iter()
        .map(|file| {
            let (content, patches) = match &file.content {
                PatchContent::Text(text) => {
                    bytes.extend_from_slice(text.as_bytes());
                    let patch = ReviewedPatch {
                        source: file.source,
                        size: text.len(),
                    };
                    ("text", vec![patch])
                }
                PatchContent::Binary => ("binary", Vec::new()),
                PatchContent::TooLarge => ("tooLarge", Vec::new()),
                PatchContent::NotUtf8 => ("notUtf8", Vec::new()),
            };
            ReviewedFile {
                path: file.path.clone(),
                old_path: file.old_path.clone(),
                staged: file.source == LocalDiff::Staged,
                secret_added: matches!(
                    file.kind,
                    ReviewChangeKind::Added | ReviewChangeKind::Copied
                ) && looks_secret(&file.path),
                content,
                size: file.after_size.or(file.before_size),
                patches,
            }
        })
        .collect();
    let response = PreviewResponse {
        id: Some(id),
        files,
        unchanged: preview.unchanged.clone(),
        problems: Vec::new(),
        message: preview.message.clone(),
        identity: preview.missing_identity.clone(),
    };
    (response, bytes)
}

fn draft_input(git: &Git, preview: &CommitPreview) -> String {
    // The style examples are a help, not a condition.
    let subjects = preview.snapshot.recent_subjects(git).unwrap_or_default();
    preview.draft_input(&subjects, MAX_DIFF_BYTES)
}

const REPLACED: &str = "The file selection has changed. Prepare the commit again.";

#[tauri::command]
pub async fn prepare_commit(
    app: AppHandle,
    checkout_id: String,
    files: Vec<SelectedFile>,
    expected_head: Option<String>,
    expected_branch: String,
) -> Result<Response, String> {
    let (id, stop) = app.state::<Commits>().begin(&checkout_id);
    blocking(move || {
        if files.is_empty() || files.len() > MAX_FILES {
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
        for_checkout_write(&app, &checkout_id, |git, checkout| {
            let preview = match git.prepare_commit(&checkout.root, &selected, &stop) {
                Ok(preview) => preview,
                Err(_) if stop.load(Ordering::Acquire) => return Err(REPLACED.into()),
                Err(CommitError::Files { problems }) => {
                    let response = PreviewResponse {
                        problems,
                        ..PreviewResponse::default()
                    };
                    return binary_response(&response, Vec::new());
                }
                Err(error) => return Err(string_error(error)),
            };
            if preview.snapshot.head_oid() != expected_head.as_deref()
                || preview.snapshot.branch_ref().strip_prefix("refs/heads/")
                    != Some(&expected_branch)
            {
                return Err(
                    "This folder changed since you looked. Refresh the review before committing."
                        .into(),
                );
            }
            let (response, bytes) = describe(id, &preview);
            let draft = draft_input(git, &preview);
            if !app
                .state::<Commits>()
                .keep(&checkout_id, id, preview, draft)
            {
                return Err(REPLACED.into());
            }
            binary_response(&response, bytes)
        })
    })
    .await
}

/// What a message writer gets for a prepared commit that is still current.
pub(super) fn pending_patch(
    app: &AppHandle,
    checkout_id: &str,
    confirmation: u64,
) -> Option<Vec<u8>> {
    app.state::<Commits>()
        .current(checkout_id, confirmation, |prepared| {
            prepared.draft.as_bytes().to_vec()
        })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitReceipt {
    oid: String,
    subject: String,
    message: String,
    hook_warnings: Vec<String>,
}

/// How a confirmed commit ended. `hookChanged` is followed by the patches of
/// its preview.
#[derive(Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
enum CommitOutcome {
    Complete {
        receipt: CommitReceipt,
    },
    HookChanged {
        reason: String,
        output: String,
        paths: Vec<Vec<u8>>,
        /// The version the hook staged. Without it, the files changed on disk.
        preview: Option<PreviewResponse>,
    },
    /// A hook refused the commit. `reason` is the message; the rest is what
    /// an agent needs to fix the cause.
    HookRefused {
        reason: String,
        hook: &'static str,
        output: String,
        code: Option<i32>,
    },
    IndexNeedsReview {
        oid: String,
    },
    PublicationUncertain {
        oid: String,
    },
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
    progress: Channel<CommitStep>,
) -> Result<Response, String> {
    blocking(move || {
        let state = app.state::<Commits>();
        let preview = state
            .current(&checkout_id, confirmation, |prepared| {
                Arc::clone(&prepared.preview)
            })
            .ok_or("This selection expired. Prepare the commit again.")?;
        for_checkout_write(&app, &checkout_id, |git, checkout| {
            let _write = try_lock_repo_write(&checkout.common_dir).map_err(write_error)?;
            // One click makes one commit, however it ends.
            held(&state.prepared).remove(&checkout_id);
            let running = state.run(&checkout_id);
            let watch = CommitWatch {
                stop: &running.stop,
                step: &|step| {
                    let _ = progress.send(step);
                },
            };
            let applied = git.apply_commit_watched(&preview.snapshot, &message, &watch);
            let outcome = match applied {
                Ok(result) => {
                    let (receipt, owned) = receipt_from(result);
                    held(&state.receipts).insert(checkout_id.clone(), owned);
                    CommitOutcome::Complete { receipt }
                }
                Err(CommitError::HookChanged {
                    hook,
                    output,
                    changed,
                    formatted,
                }) => {
                    let reason = CommitError::HookChanged {
                        hook,
                        output: String::new(),
                        changed: changed.clone(),
                        formatted: None,
                    }
                    .to_string();
                    let formatted = formatted
                        .and_then(|snapshot| git.preview_formatted(*snapshot).ok())
                        .and_then(|preview| {
                            let (id, _) = state.begin(&checkout_id);
                            let described = describe(id, &preview);
                            let draft = draft_input(git, &preview);
                            state
                                .keep(&checkout_id, id, preview, draft)
                                .then_some(described)
                        });
                    let (preview, bytes) = formatted.unzip();
                    return binary_response(
                        &CommitOutcome::HookChanged {
                            reason,
                            output,
                            paths: changed,
                            preview,
                        },
                        bytes.unwrap_or_default(),
                    );
                }
                Err(error @ CommitError::HookFailed { .. }) => {
                    let reason = error.to_string();
                    let CommitError::HookFailed { hook, output, code } = error else {
                        unreachable!()
                    };
                    CommitOutcome::HookRefused {
                        reason,
                        hook,
                        output,
                        code,
                    }
                }
                Err(CommitError::IndexAfterCommit { oid, .. }) => {
                    CommitOutcome::IndexNeedsReview { oid }
                }
                Err(CommitError::PublicationUncertain { oid, .. }) => {
                    CommitOutcome::PublicationUncertain { oid }
                }
                Err(error) => return Err(string_error(error)),
            };
            binary_response(&outcome, Vec::new())
        })
    })
    .await
}

/// Ends the hook or signature the checkout's commit is waiting for.
#[tauri::command]
pub fn stop_commit(app: AppHandle, checkout_id: String) {
    if let Some(stop) = held(&app.state::<Commits>().running).get(&checkout_id) {
        stop.store(true, Ordering::Release);
    }
}

#[tauri::command]
pub async fn rewrite_app_commit(
    app: AppHandle,
    checkout_id: String,
    oid: String,
    message: Option<String>,
    progress: Channel<CommitStep>,
) -> Result<Option<CommitReceipt>, String> {
    blocking(move || {
        let state = app.state::<Commits>();
        for_checkout_write(&app, &checkout_id, |git, checkout| {
            let _write = try_lock_repo_write(&checkout.common_dir).map_err(write_error)?;
            // Taken out while hooks run, and put back if nothing changed.
            let owned = {
                let mut receipts = held(&state.receipts);
                match receipts.remove(&checkout_id) {
                    Some(owned) if owned.oid() == oid => owned,
                    other => {
                        if let Some(other) = other {
                            receipts.insert(checkout_id.clone(), other);
                        }
                        return Err("This commit is no longer available to edit or undo.".into());
                    }
                }
            };
            let running = state.run(&checkout_id);
            let watch = CommitWatch {
                stop: &running.stop,
                step: &|step| {
                    let _ = progress.send(step);
                },
            };
            let result = match &message {
                Some(message) => git
                    .amend_commit_message_watched(&owned, message, &watch)
                    .map(Some),
                None => git.undo_commit(&owned).map(|()| None),
            };
            match result {
                Ok(Some(amended)) => {
                    let (receipt, owned) = receipt_from(amended);
                    held(&state.receipts).insert(checkout_id.clone(), owned);
                    Ok(Some(receipt))
                }
                Ok(None) => Ok(None),
                Err(error) => {
                    held(&state.receipts).insert(checkout_id.clone(), owned);
                    Err(string_error(error))
                }
            }
        })
    })
    .await
}

/// Takes back the newest commit, whoever made it, if it is only on this PC.
/// Returns its message for the commit form.
#[tauri::command]
pub async fn undo_last_commit(
    app: AppHandle,
    checkout_id: String,
    expected_head: String,
) -> Result<UndoneCommit, String> {
    blocking(move || {
        for_checkout_write(&app, &checkout_id, |git, checkout| {
            let _write = try_lock_repo_write(&checkout.common_dir).map_err(write_error)?;
            let undone = git
                .undo_last_commit(&checkout.root, &expected_head)
                .map_err(string_error)?;
            held(&app.state::<Commits>().receipts).remove(&checkout_id);
            Ok(undone)
        })
    })
    .await
}

/// Saves the commit author in this repository's own Git config.
#[tauri::command]
pub async fn set_commit_identity(
    app: AppHandle,
    checkout_id: String,
    name: String,
    email: String,
) -> Result<(), String> {
    blocking(move || {
        for_checkout_write(&app, &checkout_id, |git, checkout| {
            let _write = try_lock_repo_write(&checkout.common_dir).map_err(write_error)?;
            git.set_commit_identity(&checkout.root, &name, &email)
                .map_err(string_error)
        })
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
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
        let root = std::env::temp_dir().join(format!(
            "getcontext-commit-review-{}-{nonce}",
            std::process::id()
        ));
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

        let review = |source| {
            let selection = [CommitSelection {
                path: path.clone(),
                source,
            }];
            let preview = git
                .prepare_commit(root, &selection, &AtomicBool::new(false))
                .unwrap();
            let (response, bytes) = describe(1, &preview);
            assert_eq!(response.files.len(), 1);
            let patches = response.files.into_iter().next().unwrap().patches;
            (preview, patches, String::from_utf8(bytes).unwrap())
        };

        let (_, patches, text) = review(CommitSource::Staged);
        assert_eq!(patches.len(), 1);
        assert!(text.contains("+staged version"));
        assert!(!text.contains("current working version"));

        let (worktree, patches, text) = review(CommitSource::Worktree);
        assert_eq!(
            patches.iter().map(|patch| patch.source).collect::<Vec<_>>(),
            [LocalDiff::Unstaged]
        );
        assert!(text.contains("+current working version"));
        assert!(text.contains("-baseline"));
        for exposed in [&text, &draft_input(&git, &worktree)] {
            assert!(
                !exposed.contains("staged version"),
                "draft exposed the intermediate index"
            );
        }
        assert_eq!(fs::read(root.join(".git/index")).unwrap(), index);
        assert_eq!(run(&["count-objects"]), objects);
        assert_eq!(run(&["rev-parse", "HEAD"]), head);

        // A new secret file is flagged for the form, and never drafted from.
        fs::write(root.join(".env"), b"TOKEN=hunter2\n").unwrap();
        let selection = [b".env".to_vec(), path.clone()].map(|path| CommitSelection {
            path,
            source: CommitSource::Worktree,
        });
        let preview = git
            .prepare_commit(root, &selection, &AtomicBool::new(false))
            .unwrap();
        let (response, _) = describe(1, &preview);
        let flags: Vec<_> = response
            .files
            .iter()
            .map(|file| (file.path == b".env", file.secret_added))
            .collect();
        assert_eq!(flags, [(true, true), (false, false)]);
        assert!(!draft_input(&git, &preview).contains("hunter2"));

        fs::write(&disk, b"another version from the agent\r\n").unwrap();
        assert!(matches!(
            git.apply_commit(&worktree.snapshot, "Commit reviewed patch"),
            Err(CommitError::Drift)
        ));
        assert_eq!(run(&["rev-parse", "HEAD"]), head);
    }

    #[test]
    fn each_checkout_keeps_its_own_preparation() {
        let commits = Commits::default();
        let (first, first_stop) = commits.begin("a");
        let (other, other_stop) = commits.begin("b");
        assert!(!first_stop.load(Ordering::Acquire));
        let (second, second_stop) = commits.begin("a");
        assert!(
            first_stop.load(Ordering::Acquire),
            "a newer selection ends the older one"
        );
        assert!(!second_stop.load(Ordering::Acquire) && !other_stop.load(Ordering::Acquire));
        assert!(first < other && other < second);
        assert!(commits.current("a", second, |_| ()).is_none());

        let running = commits.run("a");
        held(&commits.running)["a"].store(true, Ordering::Release);
        assert!(running.stop.load(Ordering::Acquire));
        drop(running);
        assert!(held(&commits.running).is_empty());
    }
}
