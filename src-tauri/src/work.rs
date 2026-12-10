//! Recent work: one summary for each checkout, built from the status, history
//! and review marks the app already reads. Nothing here writes to a repository.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant, UNIX_EPOCH};

use igc_core::git::{BranchHead, BranchOid, ChangeCode, Git, LocalDiff, StatusEntry};
use igc_core::repositories::CheckoutIdentity;
use igc_core::store::{ReviewState, Store};
use serde::Serialize;
use tauri::{AppHandle, Manager, ipc::Channel};

use super::catalog::{for_background_checkout, raw_path};
use super::review::{blocking, path_marked, review_baseline, state_of, string_error};

const WORKERS: usize = 4;
const CHECKOUT_LIMIT: usize = 500;
const TIME_LIMIT: Duration = Duration::from_secs(60);
/// History is read as far as the unreviewed-commit list always has.
const COMMIT_LIMIT: usize = 8;
/// Files whose modification time is read to date a checkout's last change.
const DATED_FILES: usize = 400;
/// Uncommitted files that were marked before and so need their current
/// contents compared with the mark. Unmarked files need no Git read.
const COMPARED_FILES: usize = 40;

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkSummary {
    checkout_id: String,
    branch: Option<String>,
    head: Option<String>,
    /// Distinct paths with an uncommitted or recently committed version that
    /// has no review mark.
    to_review: usize,
    uncommitted: usize,
    first_uncommitted: Option<String>,
    subject: Option<String>,
    /// Seconds since the Unix epoch.
    last_changed: Option<i64>,
}

/// Which checkout lists each unreviewed commit. Checkouts of one repository
/// share most of their history, and a commit should be counted once.
#[derive(Default)]
pub struct WorkClaims(Mutex<HashMap<(String, String), String>>);

#[tauri::command]
pub async fn recent_work(
    app: AppHandle,
    checkout_ids: Vec<String>,
    updates: Channel<WorkSummary>,
) -> Result<bool, String> {
    blocking(move || {
        let baseline = {
            let store = app.state::<Mutex<Store>>();
            let store = store.lock().map_err(|_| "Review state is unavailable")?;
            review_baseline(&store)?
        };
        let mut complete = checkout_ids.len() <= CHECKOUT_LIMIT;
        let mut seen = HashSet::new();
        let mut repositories = Vec::<(String, Vec<String>)>::new();
        for id in checkout_ids.into_iter().take(CHECKOUT_LIMIT) {
            if !seen.insert(id.clone()) {
                continue;
            }
            let Ok((repository, _, _)) =
                serde_json::from_str::<(String, String, Option<String>)>(&id)
            else {
                complete = false;
                continue;
            };
            // Keep the caller's order inside a repository. It lists the main
            // checkout first, which then keeps the commits it shares.
            match repositories.iter_mut().find(|(key, _)| *key == repository) {
                Some((_, ids)) => ids.push(id),
                None => repositories.push((repository, vec![id])),
            }
        }
        {
            let claims = app.state::<WorkClaims>();
            let mut claims = claims.0.lock().map_err(|_| "Review state is unavailable")?;
            claims.retain(|_, owner| !seen.contains(owner));
        }

        let started = Instant::now();
        let queue = Mutex::new(VecDeque::from(repositories));
        let stopped = AtomicBool::new(false);
        let partial = AtomicBool::new(!complete);
        std::thread::scope(|scope| {
            for _ in 0..WORKERS {
                scope.spawn(|| {
                    loop {
                        let next = queue.lock().expect("Recent work queue").pop_front();
                        let Some((_, ids)) = next else { break };
                        for checkout_id in ids {
                            if stopped.load(Relaxed) || started.elapsed() >= TIME_LIMIT {
                                partial.store(true, Relaxed);
                                return;
                            }
                            let summary =
                                for_background_checkout(&app, &checkout_id, |git, checkout| {
                                    summarize(
                                        git,
                                        checkout,
                                        &checkout_id,
                                        &app.state::<Mutex<Store>>(),
                                        &app.state::<WorkClaims>(),
                                        baseline,
                                    )
                                });
                            match summary {
                                Ok(summary) => {
                                    if updates.send(summary).is_err() {
                                        stopped.store(true, Relaxed);
                                    }
                                }
                                Err(_) => partial.store(true, Relaxed),
                            }
                        }
                    }
                });
            }
        });
        Ok(!partial.load(Relaxed) && !stopped.load(Relaxed))
    })
    .await
}

fn summarize(
    git: &Git,
    checkout: &CheckoutIdentity,
    checkout_id: &str,
    store: &Mutex<Store>,
    claims: &WorkClaims,
    baseline: i64,
) -> Result<WorkSummary, String> {
    let root = &checkout.root;
    let repo = raw_path(&checkout.common_dir);
    let status = git.status(root).map_err(string_error)?;
    let entries: Vec<_> = status
        .entries
        .iter()
        .filter(|entry| !matches!(entry, StatusEntry::Ignored { .. }))
        .collect();

    let mut last_changed = modified(&checkout.git_dir.join("logs").join("HEAD"));
    for entry in entries.iter().take(DATED_FILES) {
        let path = root.join(String::from_utf8_lossy(entry.path()).as_ref());
        last_changed = last_changed.max(modified(&path));
    }

    let mut unreviewed = HashSet::<Vec<u8>>::new();
    let mut compared = 0;
    for entry in &entries {
        let marked = {
            let store = store.lock().map_err(|_| "Review state is unavailable")?;
            path_marked(&store, &repo, entry.path())?
        };
        // A path with no mark at all cannot be reviewed, whatever it holds now.
        let reviewed = marked && compared < COMPARED_FILES && {
            compared += 1;
            local_reviewed(git, root, store, &repo, entry)
        };
        if !reviewed {
            unreviewed.insert(entry.path().to_vec());
        }
    }

    let history = git
        .history(root, b"HEAD", 0, COMMIT_LIMIT)
        .map_err(string_error)?;
    let subject = history.commits.first().map(|commit| commit.subject.clone());
    if last_changed.is_none() {
        last_changed = history.commits.first().map(|commit| commit.authored_at);
    }
    for commit in history
        .commits
        .iter()
        .filter(|commit| commit.authored_at >= baseline)
    {
        {
            let mut claims = claims
                .0
                .lock()
                .map_err(|_| "Review state is unavailable")?;
            let owner = claims
                .entry((repo.clone(), commit.oid.clone()))
                .or_insert_with(|| checkout_id.to_owned());
            if owner != checkout_id {
                continue;
            }
        }
        let range = git
            .commit_range(root, commit.oid.as_bytes())
            .map_err(string_error)?;
        let files = git.range_files(root, &range).map_err(string_error)?;
        let store = store.lock().map_err(|_| "Review state is unavailable")?;
        for file in files {
            let reviewed = match file.review_identity() {
                Some(identity) => state_of(&store, &repo, &identity)? == ReviewState::Seen,
                None => false,
            };
            if !reviewed {
                unreviewed.insert(file.path);
            }
        }
    }

    Ok(WorkSummary {
        checkout_id: checkout_id.to_owned(),
        branch: status.branch.head.and_then(|head| match head {
            BranchHead::Named(name) => Some(String::from_utf8_lossy(&name).into_owned()),
            BranchHead::Detached => None,
        }),
        head: status.branch.oid.and_then(|oid| match oid {
            BranchOid::Commit(value) => Some(value),
            BranchOid::Initial => None,
        }),
        to_review: unreviewed.len(),
        uncommitted: entries.len(),
        first_uncommitted: entries
            .first()
            .map(|entry| String::from_utf8_lossy(entry.path()).into_owned()),
        subject,
        last_changed,
    })
}

/// Compares the diff the Changes tab opens for this file with its review
/// mark. A file that cannot be compared counts as not reviewed.
fn local_reviewed(
    git: &Git,
    root: &Path,
    store: &Mutex<Store>,
    repo: &str,
    entry: &StatusEntry,
) -> bool {
    let (scope, path, old_path) = match entry {
        StatusEntry::Untracked { path } => (LocalDiff::Untracked, path, None),
        StatusEntry::Ordinary { change } if change.worktree != ChangeCode::Unchanged => {
            (LocalDiff::Unstaged, &change.path, None)
        }
        StatusEntry::Ordinary { change } => (LocalDiff::Staged, &change.path, None),
        StatusEntry::RenamedOrCopied { change, .. } if change.worktree != ChangeCode::Unchanged => {
            (LocalDiff::Unstaged, &change.path, None)
        }
        StatusEntry::RenamedOrCopied { change, rename } => (
            LocalDiff::Staged,
            &change.path,
            Some(rename.source.as_slice()),
        ),
        StatusEntry::Unmerged { .. } | StatusEntry::Ignored { .. } => return false,
    };
    let Ok(patch) = git.local_patch(root, scope, path, old_path) else {
        return false;
    };
    let Some(identity) = patch.metadata.review_identity else {
        return false;
    };
    store
        .lock()
        .ok()
        .and_then(|store| state_of(&store, repo, &identity).ok())
        == Some(ReviewState::Seen)
}

fn modified(path: &Path) -> Option<i64> {
    let time = std::fs::symlink_metadata(path).ok()?.modified().ok()?;
    let seconds = time.duration_since(UNIX_EPOCH).ok()?.as_secs();
    i64::try_from(seconds).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use igc_core::git::ReviewIdentity;
    use igc_core::store::BlobReview;
    use std::fs;
    use std::process::Command;
    use std::time::SystemTime;

    fn now() -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs() as i64)
    }

    struct Fixture(std::path::PathBuf);

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn mark(store: &Mutex<Store>, repo: &str, identity: &ReviewIdentity) {
        let (path, oid) = super::super::review::seen_key(identity).unwrap();
        store
            .lock()
            .unwrap()
            .mark_seen(
                repo,
                &[BlobReview {
                    path: &path,
                    oid: &oid,
                }],
            )
            .unwrap();
    }

    #[test]
    fn counts_follow_review_marks_and_shared_commits_are_listed_once() {
        let git = Git::detect().unwrap();
        let world = std::env::temp_dir().join(format!(
            "igc-recent-work-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&world).unwrap();
        let fixture = Fixture(world);
        let main = fixture.0.join("main");
        let linked = fixture.0.join("linked");
        fs::create_dir(&main).unwrap();
        let run = |cwd: &Path, args: &[&str]| {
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
            let output = command.current_dir(cwd).args(args).output().unwrap();
            assert!(
                output.status.success(),
                "{args:?}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        };
        run(&main, &["init", "-b", "main"]);
        for (key, value) in [
            ("user.name", "Fixture"),
            ("user.email", "fixture@example.invalid"),
            ("core.autocrlf", "false"),
            ("core.hooksPath", "missing-hooks"),
            ("commit.gpgsign", "false"),
        ] {
            run(&main, &["config", key, value]);
        }
        fs::write(main.join("base.txt"), "base\n").unwrap();
        run(&main, &["add", "base.txt"]);
        run(&main, &["commit", "-m", "Base"]);
        run(
            &main,
            &["worktree", "add", "-b", "t3/coupons", linked.to_str().unwrap()],
        );
        fs::write(linked.join("coupon.ts"), "export const coupon = 1;\n").unwrap();
        run(&linked, &["add", "coupon.ts"]);
        run(&linked, &["commit", "-m", "Add coupons"]);
        fs::write(linked.join("base.txt"), "base\nchanged by the agent\n").unwrap();
        fs::write(linked.join("notes.md"), "not committed\n").unwrap();

        let read = |cwd: &Path, args: &[&std::ffi::OsStr]| git.read(cwd, args);
        let inventory = igc_core::repositories::inspect(&main, read).unwrap();
        // Resolve by the path Git registered, as the catalog does.
        let resolve = |inventory: &igc_core::repositories::Repository, folder: &str| {
            let tree = inventory
                .worktrees
                .iter()
                .find(|tree| tree.path.file_name().is_some_and(|name| name == folder))
                .unwrap();
            inventory.resolve_checkout(&tree.path, read).unwrap()
        };
        let main_checkout = resolve(&inventory, "main");
        let linked_checkout = resolve(&inventory, "linked");
        let repo = raw_path(&main_checkout.common_dir);
        let database = fixture.0.join("state.db");
        let store = Mutex::new(Store::open(&database).unwrap());
        let claims = WorkClaims::default();
        let summarize = |checkout: &CheckoutIdentity, id: &str| {
            claims.0.lock().unwrap().retain(|_, owner| owner != id);
            super::summarize(&git, checkout, id, &store, &claims, 0).unwrap()
        };

        // The base commit belongs to the main checkout, which is read first.
        let first = summarize(&main_checkout, "main");
        assert_eq!((first.to_review, first.uncommitted), (1, 0));
        assert_eq!(first.branch.as_deref(), Some("main"));
        assert_eq!(first.subject.as_deref(), Some("Base"));
        assert!(first.last_changed.is_some_and(|time| now() - time < 3600));

        let work = summarize(&linked_checkout, "linked");
        assert_eq!(work.branch.as_deref(), Some("t3/coupons"));
        assert_eq!(work.uncommitted, 2);
        // base.txt and notes.md are uncommitted, coupon.ts is in its commit.
        assert_eq!(work.to_review, 3);
        assert_eq!(work.first_uncommitted.as_deref(), Some("base.txt"));
        assert_eq!(work.subject.as_deref(), Some("Add coupons"));

        // Marking the diff the Changes tab shows takes the file off the count.
        let patch = git
            .local_patch(&linked, LocalDiff::Unstaged, b"base.txt", None)
            .unwrap();
        mark(&store, &repo, &patch.metadata.review_identity.unwrap());
        assert_eq!(summarize(&linked_checkout, "linked").to_review, 2);

        // A later edit to a reviewed file brings it back.
        fs::write(linked.join("base.txt"), "base\nchanged again\n").unwrap();
        assert_eq!(summarize(&linked_checkout, "linked").to_review, 3);

        // The committed file is reviewed through its commit.
        let range = git.commit_range(&linked, b"HEAD").unwrap();
        for file in git.range_files(&linked, &range).unwrap() {
            mark(&store, &repo, &file.review_identity().unwrap());
        }
        assert_eq!(summarize(&linked_checkout, "linked").to_review, 2);

        // Commits older than the first-run baseline never count.
        claims.0.lock().unwrap().clear();
        let old = super::summarize(&git, &main_checkout, "main", &store, &claims, i64::MAX).unwrap();
        assert_eq!(old.to_review, 0);

        // A checkout with no branch reports the file its name is taken from.
        drop(store);
        let detached = fixture.0.join("detached");
        run(
            &main,
            &["worktree", "add", "--detach", detached.to_str().unwrap()],
        );
        fs::write(detached.join("coupon.ts"), "export const coupon = 2;\n").unwrap();
        let store = Mutex::new(Store::open(&database).unwrap());
        let inventory = igc_core::repositories::inspect(&main, read).unwrap();
        let checkout = resolve(&inventory, "detached");
        let claims = WorkClaims::default();
        let summary = super::summarize(&git, &checkout, "detached", &store, &claims, i64::MAX).unwrap();
        assert_eq!(summary.branch, None);
        assert_eq!(summary.first_uncommitted.as_deref(), Some("coupon.ts"));
        assert_eq!((summary.to_review, summary.uncommitted), (1, 1));
    }
}
