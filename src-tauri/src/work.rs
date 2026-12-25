//! Recent work: one summary for each checkout. Its count of files to review
//! is the one-page Review's, so a row and the page always agree. Nothing here
//! writes to a repository.

use std::collections::{HashSet, VecDeque};
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant, UNIX_EPOCH};

use getcontext_core::cleanup::volume;
use getcontext_core::git::{Branch, BranchHead, BranchOid, Git, StatusEntry};
use getcontext_core::repositories::CheckoutIdentity;
use getcontext_core::store::{ReviewState, Store};
use serde::Serialize;
use tauri::{AppHandle, Manager, ipc::Channel};

use super::catalog::for_background_checkout;
use super::mark_folders::{Listed, ListedFolders};
use super::page::{PageFile, PageSection, build_page, is_nested_repository, listed_once};
use super::review::{blocking, now_millis, review_baseline, string_error};

const WORKERS: usize = 4;
const CHECKOUT_LIMIT: usize = 500;
const TIME_LIMIT: Duration = Duration::from_secs(60);
/// Files whose modification time is read to date a checkout's last change.
const DATED_FILES: usize = 400;
/// More commits than this are not counted.
const UNPUSHED_LIMIT: usize = 1000;

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkSummary {
    pub(super) checkout_id: String,
    /// Milliseconds since the Unix epoch, just before the folder was read.
    /// Marking the whole folder leaves out what was written later.
    pub(super) read_at: i64,
    branch: Option<String>,
    pub(super) head: Option<String>,
    /// Files on the checkout's Review page that are not generated and have
    /// no review mark for their current version.
    to_review: usize,
    revised: usize,
    note_count: i64,
    uncommitted: usize,
    first_uncommitted: Option<String>,
    /// Commits that are on no remote branch yet. 0 without a remote.
    unpushed: usize,
    subject: Option<String>,
    /// Seconds since the Unix epoch.
    last_changed: Option<i64>,
}

impl WorkSummary {
    /// Says how many of these are left to review.
    pub(super) fn count(&mut self, files: &[PageFile]) {
        let revised = |file: &&PageFile| file.state == ReviewState::ChangedSinceSeen;
        self.to_review = files.len();
        self.revised = files.iter().filter(revised).count();
    }
}

#[tauri::command]
pub async fn recent_work(
    app: AppHandle,
    checkout_ids: Vec<String>,
    updates: Channel<WorkSummary>,
) -> Result<bool, String> {
    blocking(move || {
        let store = app.state::<Mutex<Store>>();
        let baseline = {
            let store = store.lock().map_err(|_| "Review state is unavailable")?;
            review_baseline(&store)?
        };
        let kept = app.state::<ListedFolders>();
        let (repositories, complete) = by_repository(checkout_ids);
        let read = each_folder(repositories, &updates, TIME_LIMIT, |id| {
            for_background_checkout(&app, id, |git, checkout| {
                let listed = read_folder(git, checkout, id, &store, baseline)?;
                let summary = listed.summary.clone();
                kept.keep(listed);
                Ok(summary)
            })
        });
        Ok(complete && read)
    })
    .await
}

/// Folders under the repository they belong to, and whether every ID was
/// understood. Its order inside a repository stays, main checkout first.
pub(super) fn by_repository(checkout_ids: Vec<String>) -> (Vec<(String, Vec<String>)>, bool) {
    let mut complete = checkout_ids.len() <= CHECKOUT_LIMIT;
    let mut seen = HashSet::new();
    let mut repositories = Vec::<(String, Vec<String>)>::new();
    for id in checkout_ids.into_iter().take(CHECKOUT_LIMIT) {
        if !seen.insert(id.clone()) {
            continue;
        }
        let Ok((repository, _, _)) = serde_json::from_str::<(String, String, Option<String>)>(&id)
        else {
            complete = false;
            continue;
        };
        match repositories.iter_mut().find(|(key, _)| *key == repository) {
            Some((_, ids)) => ids.push(id),
            None => repositories.push((repository, vec![id])),
        }
    }
    (repositories, complete)
}

/// Goes through folders a few groups at a time and sends what `read` says
/// about each. Returns false when some could not be read.
pub(super) fn each_folder(
    groups: Vec<(String, Vec<String>)>,
    updates: &Channel<WorkSummary>,
    limit: Duration,
    read: impl Fn(&str) -> Result<WorkSummary, String> + Sync,
) -> bool {
    let started = Instant::now();
    let queue = Mutex::new(network_last(groups, |key| volume::remote(Path::new(key))));
    let stopped = AtomicBool::new(false);
    let partial = AtomicBool::new(false);
    std::thread::scope(|scope| {
        for _ in 0..WORKERS {
            scope.spawn(|| {
                loop {
                    let next = queue.lock().expect("Recent work queue").pop_front();
                    let Some(ids) = next else { break };
                    for checkout_id in ids {
                        if stopped.load(Relaxed) || started.elapsed() >= limit {
                            partial.store(true, Relaxed);
                            return;
                        }
                        match read(&checkout_id) {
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
    !partial.load(Relaxed) && !stopped.load(Relaxed)
}

/// One entry for each repository, and one for everything on network folders.
/// Those are slow, so a single worker reads them after the rest.
fn network_last(
    repositories: Vec<(String, Vec<String>)>,
    remote: impl Fn(&str) -> bool,
) -> VecDeque<Vec<String>> {
    let (network, local): (Vec<_>, Vec<_>) =
        repositories.into_iter().partition(|(key, _)| remote(key));
    let mut queue: VecDeque<_> = local.into_iter().map(|(_, ids)| ids).collect();
    let network: Vec<_> = network.into_iter().flat_map(|(_, ids)| ids).collect();
    if !network.is_empty() {
        queue.push_back(network);
    }
    queue
}

/// Reads a folder for the list, with the files it counts.
pub(super) fn read_folder(
    git: &Git,
    checkout: &CheckoutIdentity,
    checkout_id: &str,
    store: &Mutex<Store>,
    baseline: i64,
) -> Result<Listed, String> {
    let read_at = now_millis();
    let root = &checkout.root;
    let (status, has_remote) = git.status_with_remote(root).map_err(string_error)?;
    let entries: Vec<_> = listed_once(&status)
        .filter(|entry| {
            !matches!(entry, StatusEntry::Ignored { .. }) && !is_nested_repository(entry)
        })
        .collect();

    let mut last_changed = modified(&checkout.git_dir.join("logs").join("HEAD"));
    for entry in entries.iter().take(DATED_FILES) {
        let path = root.join(String::from_utf8_lossy(entry.path()).as_ref());
        last_changed = last_changed.max(modified(&path));
    }

    let page = build_page(git, checkout, store, baseline, &status)?;
    let latest = git.history(root, b"HEAD", 0, 1).map_err(string_error)?;
    let subject = latest.commits.first().map(|commit| commit.subject.clone());
    if last_changed.is_none() {
        last_changed = latest.commits.first().map(|commit| commit.authored_at);
    }

    let unpushed = if has_remote {
        unpushed(git, root, &status.branch)?
    } else {
        0
    };

    let files: Vec<PageFile> = page
        .sections
        .into_iter()
        .flat_map(PageSection::into_files)
        .filter(PageFile::to_review)
        .collect();
    let mut summary = WorkSummary {
        checkout_id: checkout_id.to_owned(),
        read_at,
        unpushed,
        branch: status.branch.head.clone().and_then(|head| match head {
            BranchHead::Named(name) => Some(String::from_utf8_lossy(&name).into_owned()),
            BranchHead::Detached => None,
        }),
        head: status.branch.oid.clone().and_then(|oid| match oid {
            BranchOid::Commit(value) => Some(value),
            BranchOid::Initial => None,
        }),
        to_review: 0,
        revised: 0,
        note_count: store
            .lock()
            .map_err(|_| "App state is unavailable")?
            .note_count(checkout_id)
            .map_err(string_error)?,
        uncommitted: entries.len(),
        first_uncommitted: entries
            .first()
            .map(|entry| String::from_utf8_lossy(entry.path()).into_owned()),
        subject,
        last_changed,
    };
    summary.count(&files);
    Ok(Listed {
        checkout: checkout.clone(),
        before: page.before,
        files,
        summary,
    })
}

/// The status already has the count when the branch follows a remote branch of
/// its own. Any other branch, such as a new one that follows the base branch,
/// takes one more read.
fn unpushed(git: &Git, root: &Path, branch: &Branch) -> Result<usize, String> {
    if !matches!(branch.oid, Some(BranchOid::Commit(_))) {
        return Ok(0);
    }
    if let (Some(BranchHead::Named(name)), Some(upstream), Some([ahead, _])) =
        (&branch.head, &branch.upstream, branch.ahead_behind)
        && upstream
            .strip_suffix(&name[..])
            .is_some_and(|remote| remote.ends_with(b"/"))
    {
        return Ok(usize::try_from(ahead)
            .unwrap_or(usize::MAX)
            .min(UNPUSHED_LIMIT));
    }
    git.unpushed(root, UNPUSHED_LIMIT).map_err(string_error)
}

fn modified(path: &Path) -> Option<i64> {
    let time = std::fs::symlink_metadata(path).ok()?.modified().ok()?;
    let seconds = time.duration_since(UNIX_EPOCH).ok()?.as_secs();
    i64::try_from(seconds).ok()
}

#[cfg(test)]
mod tests {
    use super::super::mark_folders;
    use super::super::page::{PageSource, ReviewPage};
    use super::*;
    use getcontext_core::git::{LocalDiff, ReviewIdentity};
    use getcontext_core::store::BlobReview;
    use std::fs;
    use std::process::Command;
    use std::time::SystemTime;

    use super::super::catalog::raw_path;

    fn now() -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs() as i64)
    }

    struct Fixture(std::path::PathBuf);

    impl Fixture {
        fn new(name: &str) -> Self {
            let world = std::env::temp_dir().join(format!(
                "getcontext-{name}-{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            fs::create_dir(&world).unwrap();
            Self(world)
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            if !self.0.join("linked").exists() && !self.0.join("detached").exists() {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
    }

    #[test]
    fn slow_network_folders_never_hold_up_the_others() {
        let row = |key: &str, ids: &[&str]| {
            (
                key.to_owned(),
                ids.iter().map(|id| (*id).to_owned()).collect(),
            )
        };
        let queue = network_last(
            vec![
                row("//nas/a", &["1", "2"]),
                row("C:/b", &["3"]),
                row("//nas/c", &["4"]),
            ],
            |key| key.starts_with("//"),
        );
        assert_eq!(queue, [vec!["3"], vec!["1", "2", "4"]]);
    }

    fn run_git(git: &Git, cwd: &Path, args: &[&str]) -> String {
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
        let output = command
            .current_dir(cwd)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env(
                "GIT_CONFIG_GLOBAL",
                if cfg!(windows) { "NUL" } else { "/dev/null" },
            )
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout)
            .unwrap()
            .replace("\r\n", "\n")
    }

    #[test]
    fn marking_a_folder_takes_what_was_listed_and_its_undo_brings_that_back() {
        let git = Git::detect().unwrap();
        let fixture = Fixture::new("mark-folder");
        let root = fixture.0.join("work");
        fs::create_dir(&root).unwrap();
        let run = |args: &[&str]| run_git(&git, &root, args);
        let write = |path: &str, text: &str| fs::write(root.join(path), text).unwrap();
        run(&["init", "-b", "main"]);
        for (key, value) in [
            ("user.name", "Fixture"),
            ("user.email", "fixture@example.invalid"),
            ("core.autocrlf", "false"),
            ("core.hooksPath", "missing-hooks"),
            ("commit.gpgsign", "false"),
            ("filter.art.clean", "cat"),
        ] {
            run(&["config", key, value]);
        }
        write(".gitattributes", "*.art filter=art\n");
        write("base.txt", "base\n");
        write("both.txt", "base\n");
        run(&["add", "."]);
        run(&["commit", "-m", "Base"]);
        run(&["switch", "-c", "side"]);
        write("both.txt", "side\n");
        run(&["commit", "-am", "Side"]);
        run(&["switch", "-c", "agent", "main"]);
        write("both.txt", "agent\n");
        write("cart.ts", "export const cart = 1;\n");
        write("package-lock.json", "{}\n");
        run(&["add", "."]);
        run(&["commit", "-m", "Add a cart"]);
        run(&["-c", "alias.conflict=!git merge side || true", "conflict"]);
        write("base.txt", "base\nedited\n");
        // More than are compared one by one, and one Git cannot name here.
        for index in 0..60 {
            write(
                &format!("new-{index}.ts"),
                &format!("export default {index};\n"),
            );
        }
        write("logo.art", "drawn\n");

        let read = |cwd: &Path, args: &[&std::ffi::OsStr]| git.read(cwd, args);
        let inventory = getcontext_core::repositories::inspect(&root, read).unwrap();
        let tree = &inventory.worktrees[0].path;
        let checkout = inventory.resolve_checkout(tree, read).unwrap();
        let store = Mutex::new(Store::open(&fixture.0.join("state.db")).unwrap());
        let list = || read_folder(&git, &checkout, "agent", &store, 0).unwrap();
        let summary = || list().summary;
        let page = || {
            let status = git.status(&checkout.root).unwrap();
            build_page(&git, &checkout, &store, 0, &status).unwrap()
        };
        let mark = |mut listed: Listed, batch: i64, read_at: Option<i64>| {
            let git = || Ok(git.clone());
            let marked = mark_folders::mark(git, &store, &mut listed, batch, read_at);
            let (marked, unnamed) = marked.unwrap();
            (listed.summary.to_review, marked, unnamed)
        };
        let left = |page: &ReviewPage| {
            let files = page.sections.iter().flat_map(PageSection::files);
            files
                .filter(|file| file.to_review())
                .map(|file| String::from_utf8_lossy(&file.path).into_owned())
                .collect::<Vec<_>>()
        };

        // The conflict, the edit, the commit's file, 60 new ones and the art.
        let listed = list();
        assert_eq!(listed.summary.to_review, 64);
        let read_at = Some(listed.summary.read_at);
        std::thread::sleep(Duration::from_millis(50));
        write("late.ts", "export const late = 1;\n");
        write("new-9.ts", "export default 'nine';\n");
        // The conflict and the file written since are left of what was listed.
        let (rest, marked, unnamed) = mark(listed, 5, None);
        assert_eq!((rest, marked), (2, 62));
        let after = ["both.txt", "late.ts", "new-9.ts"];
        assert_eq!(left(&page()), after);
        // Git's names come later. By then this was undone, and stays so.
        store.lock().unwrap().undo_marks(5).unwrap();
        mark_folders::name_folder(&git, &store, &unnamed.unwrap(), 5).unwrap();
        assert_eq!(summary().to_review, 65);
        // The same when the folder has to be read again to mark it.
        let (rest, marked, unnamed) = mark(list(), 1, read_at);
        assert_eq!((rest, marked), (3, 62));
        assert_eq!(left(&page()), after);
        mark_folders::name_folder(&git, &store, &unnamed.unwrap(), 1).unwrap();
        assert_eq!(left(&page()), after);
        assert_eq!(summary().to_review, 3);

        // Only the file that is written again comes back.
        write("new-7.ts", "export default 'seven';\n");
        assert_eq!(
            file(&page(), "new-7.ts").state,
            ReviewState::ChangedSinceSeen
        );
        assert_eq!(summary().to_review, 4);

        // Git reads the same contents after a checkout wrote them anew, and
        // once they are committed.
        let base = fs::read(root.join("base.txt")).unwrap();
        fs::remove_file(root.join("base.txt")).unwrap();
        assert_eq!(
            file(&page(), "base.txt").state,
            ReviewState::ChangedSinceSeen
        );
        fs::write(root.join("base.txt"), base).unwrap();
        assert_eq!(file(&page(), "base.txt").state, ReviewState::Seen);
        write("both.txt", "agent and side\n");
        run(&["config", "--unset", "filter.art.clean"]);
        run(&["add", "."]);
        run(&["commit", "-m", "Everything"]);
        let committed = page();
        assert_eq!(file(&committed, "new-8.ts").source, PageSource::Committed);
        // The art has a name in Git for the first time.
        assert_eq!(
            left(&committed),
            ["both.txt", "late.ts", "logo.art", "new-7.ts", "new-9.ts"]
        );
        let (rest, marked, unnamed) = mark(list(), 3, None);
        assert_eq!((rest, marked, unnamed.is_none()), (0, 5, true));
        assert_eq!(page().to_review, 0);
        store.lock().unwrap().undo_marks(3).unwrap();
        assert_eq!(page(), committed);
        store.lock().unwrap().undo_marks(1).unwrap();
        assert_eq!(summary().to_review, 65);
    }

    /// Marks as the page does: the identity and the blob that was read.
    fn mark(store: &Mutex<Store>, repo: &str, identity: &ReviewIdentity) {
        let (path, oid) = super::super::review::seen_key(identity).unwrap();
        let reviewed = identity.after.as_ref().map(|side| side.oid.as_str());
        store
            .lock()
            .unwrap()
            .mark_seen_at(
                repo,
                &BlobReview {
                    path: &path,
                    oid: &oid,
                },
                reviewed,
                now(),
            )
            .unwrap();
    }

    fn titles(page: &super::super::page::ReviewPage) -> Vec<(String, Vec<String>)> {
        page.sections
            .iter()
            .map(|section| {
                let title = match section {
                    PageSection::Uncommitted { .. } => "Uncommitted".to_owned(),
                    PageSection::Commit { commit, .. } => commit.subject.clone(),
                    PageSection::Earlier { .. } => "Earlier".to_owned(),
                };
                let files = section
                    .files()
                    .iter()
                    .map(|file| String::from_utf8_lossy(&file.path).into_owned())
                    .collect();
                (title, files)
            })
            .collect()
    }

    fn file<'a>(
        page: &'a super::super::page::ReviewPage,
        path: &str,
    ) -> &'a super::super::page::PageFile {
        page.sections
            .iter()
            .flat_map(PageSection::files)
            .find(|file| file.path == path.as_bytes())
            .unwrap()
    }

    #[test]
    fn the_page_and_recent_work_count_the_same_files_against_the_base_branch() {
        let git = Git::detect().unwrap();
        let fixture = Fixture::new("recent-work");
        let main = fixture.0.join("main");
        let linked = fixture.0.join("linked");
        fs::create_dir(&main).unwrap();
        let run = |cwd: &Path, args: &[&str]| run_git(&git, cwd, args);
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
            &[
                "worktree",
                "add",
                "-b",
                "t3/coupons",
                linked.to_str().unwrap(),
            ],
        );
        fs::write(linked.join("coupon.ts"), "export const coupon = 1;\n").unwrap();
        fs::write(linked.join("package-lock.json"), "{}\n").unwrap();
        run(&linked, &["add", "coupon.ts", "package-lock.json"]);
        run(&linked, &["commit", "-m", "Add coupons"]);
        fs::write(linked.join("cart.ts"), "export const cart = 1;\n").unwrap();
        run(&linked, &["add", "cart.ts"]);
        run(&linked, &["commit", "-m", "Add a cart"]);
        fs::write(linked.join("base.txt"), "base\nchanged by the agent\n").unwrap();
        fs::write(linked.join("notes.md"), "not committed\n").unwrap();

        let read = |cwd: &Path, args: &[&std::ffi::OsStr]| git.read(cwd, args);
        let inventory = getcontext_core::repositories::inspect(&main, read).unwrap();
        // Resolve by the path Git registered, as the catalog does.
        let resolve = |inventory: &getcontext_core::repositories::Repository, folder: &str| {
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
        let summarize = |checkout: &CheckoutIdentity, id: &str| {
            read_folder(&git, checkout, id, &store, 0).unwrap().summary
        };
        let page = |checkout: &CheckoutIdentity| {
            let status = git.status(&checkout.root).unwrap();
            build_page(&git, checkout, &store, 0, &status).unwrap()
        };

        // On the base branch, the recent commits are the work.
        let first = summarize(&main_checkout, "main");
        assert_eq!((first.to_review, first.uncommitted), (1, 0));
        assert_eq!(first.branch.as_deref(), Some("main"));
        assert_eq!(first.subject.as_deref(), Some("Base"));
        assert!(first.last_changed.is_some_and(|time| now() - time < 3600));
        assert_eq!(page(&main_checkout).base, None);

        // A branch is measured against main: Uncommitted first, then each
        // commit, newest first. The lockfile folds and is not counted.
        let work_page = page(&linked_checkout);
        assert_eq!(work_page.base.as_deref(), Some("main"));
        assert_eq!(
            titles(&work_page),
            [
                (
                    "Uncommitted".into(),
                    vec!["base.txt".into(), "notes.md".into()]
                ),
                ("Add a cart".into(), vec!["cart.ts".into()]),
                (
                    "Add coupons".into(),
                    vec!["coupon.ts".into(), "package-lock.json".into()]
                ),
            ]
        );
        assert!(file(&work_page, "package-lock.json").generated);
        assert_eq!(file(&work_page, "notes.md").source, PageSource::Untracked);
        assert_eq!(work_page.to_review, 4);
        // A second edit to a file that Git already lists as changed shows.
        let stamp = file(&work_page, "notes.md").stamp.clone();
        assert!(stamp.is_some() && file(&work_page, "cart.ts").stamp.is_none());
        assert_eq!(file(&page(&linked_checkout), "notes.md").stamp, stamp);
        let notes = linked_checkout.root.join("notes.md");
        let text = fs::read(&notes).unwrap();
        fs::write(&notes, "other text").unwrap();
        assert_ne!(file(&page(&linked_checkout), "notes.md").stamp, stamp);
        fs::write(&notes, text).unwrap();
        let work = summarize(&linked_checkout, "linked");
        assert_eq!(work.branch.as_deref(), Some("t3/coupons"));
        assert_eq!(work.uncommitted, 2);
        assert_eq!(work.to_review, work_page.to_review);
        assert_eq!(work.first_uncommitted.as_deref(), Some("base.txt"));
        assert_eq!(work.subject.as_deref(), Some("Add a cart"));

        // Taken out of the index and still on disk: Git lists it twice, the app once.
        run(&linked, &["rm", "--cached", "--quiet", "base.txt"]);
        let twice = page(&linked_checkout);
        assert_eq!(file(&twice, "base.txt").status, "deleted");
        assert_eq!(titles(&twice)[0].1, ["base.txt", "notes.md"]);
        assert_eq!(summarize(&linked_checkout, "linked").uncommitted, 2);
        run(&linked, &["reset", "--quiet"]);

        // Marking the diff the page shows takes the file off both counts.
        let before = work_page.before.clone();
        let patch = git
            .base_patch(&linked, before.as_deref(), b"base.txt", None)
            .unwrap();
        mark(&store, &repo, &patch.metadata.review_identity.unwrap());
        let marked = page(&linked_checkout);
        assert_eq!(file(&marked, "base.txt").state, ReviewState::Seen);
        assert_eq!(marked.to_review, 3);
        assert_eq!(summarize(&linked_checkout, "linked").to_review, 3);

        // A reviewed uncommitted file stays reviewed when the agent commits it.
        run(&linked, &["add", "base.txt"]);
        run(&linked, &["commit", "-m", "Change base"]);
        let committed = page(&linked_checkout);
        assert_eq!(titles(&committed)[1].0, "Change base");
        assert_eq!(file(&committed, "base.txt").source, PageSource::Committed);
        assert_eq!(file(&committed, "base.txt").state, ReviewState::Seen);
        assert_eq!(committed.to_review, 3);

        // Without a remote there is nothing to push. A new branch counts the
        // commits no remote has, one with its own remote branch those ahead.
        let unpushed = || summarize(&linked_checkout, "linked").unpushed;
        assert_eq!(unpushed(), 0);
        run(
            &main,
            &["remote", "add", "origin", "https://example.invalid/r"],
        );
        run(&main, &["update-ref", "refs/remotes/origin/main", "main"]);
        assert_eq!(unpushed(), 3);
        run(&linked, &["branch", "--set-upstream-to=origin/main"]);
        assert_eq!(unpushed(), 3);
        run(
            &main,
            &[
                "update-ref",
                "refs/remotes/origin/t3/coupons",
                "t3/coupons~1",
            ],
        );
        run(&linked, &["branch", "--set-upstream-to=origin/t3/coupons"]);
        assert_eq!(unpushed(), 1);
        run(&linked, &["branch", "--unset-upstream"]);
        run(&main, &["remote", "remove", "origin"]);

        // A repository in a folder of this one is named, but not a file.
        let nested = linked.join("tools");
        fs::create_dir(&nested).unwrap();
        run(&nested, &["init", "-b", "main"]);
        fs::write(nested.join("own.txt"), "its own\n").unwrap();
        let with_nested = page(&linked_checkout);
        assert_eq!(with_nested.nested_repositories, [b"tools/".to_vec()]);
        assert_eq!(titles(&with_nested), titles(&committed));
        let summary = summarize(&linked_checkout, "linked");
        assert_eq!((summary.to_review, summary.uncommitted), (3, 1));
        assert_eq!(summary.first_uncommitted.as_deref(), Some("notes.md"));
        fs::remove_dir_all(&nested).unwrap();
        assert!(page(&linked_checkout).nested_repositories.is_empty());

        // An edit after the review brings the file back. Git has the reviewed
        // version, as it was committed, so the page can show only what is new.
        fs::write(linked.join("base.txt"), "base\nchanged again\n").unwrap();
        let edited = page(&linked_checkout);
        let again = file(&edited, "base.txt");
        assert_eq!(again.state, ReviewState::ChangedSinceSeen);
        assert_eq!(again.source, PageSource::Base);
        assert!(again.reviewed_blob.is_some());
        assert_eq!(edited.to_review, 4);
        assert_eq!(summarize(&linked_checkout, "linked").to_review, 4);

        // Reviewed while uncommitted and edited again: Git never had the
        // reviewed version, so there is nothing to compare with.
        let patch = git
            .local_patch(&linked, LocalDiff::Untracked, b"notes.md", None)
            .unwrap();
        mark(&store, &repo, &patch.metadata.review_identity.unwrap());
        fs::write(linked.join("notes.md"), "not committed, edited\n").unwrap();
        let notes = page(&linked_checkout);
        assert_eq!(
            file(&notes, "notes.md").state,
            ReviewState::ChangedSinceSeen
        );
        assert_eq!(file(&notes, "notes.md").reviewed_blob, None);

        let summary = read_folder(&git, &linked_checkout, "linked", &store, 0)
            .unwrap()
            .summary;
        assert!(summary.revised > 0);
        // Commits older than the first-run baseline never count on main.
        let status = git.status(&main_checkout.root).unwrap();
        let old = build_page(&git, &main_checkout, &store, i64::MAX, &status).unwrap();
        assert_eq!(old.to_review, 0);
        assert!(old.sections.is_empty());

        // A checkout with no branch is measured against main as well.
        drop(store);
        let detached = fixture.0.join("detached");
        run(
            &main,
            &["worktree", "add", "--detach", detached.to_str().unwrap()],
        );
        fs::write(detached.join("coupon.ts"), "export const coupon = 2;\n").unwrap();
        let store = Mutex::new(Store::open(&database).unwrap());
        let inventory = getcontext_core::repositories::inspect(&main, read).unwrap();
        let checkout = resolve(&inventory, "detached");
        let summary = read_folder(&git, &checkout, "detached", &store, i64::MAX)
            .unwrap()
            .summary;
        assert_eq!(summary.branch, None);
        assert_eq!(summary.first_uncommitted.as_deref(), Some("coupon.ts"));
        assert_eq!((summary.to_review, summary.uncommitted), (1, 1));

        assert_eq!(
            run(&detached, &["status", "--porcelain", "--ignored"]),
            "?? coupon.ts\n"
        );
        assert_eq!(
            fs::read(detached.join("coupon.ts")).unwrap(),
            b"export const coupon = 2;\n"
        );
        fs::remove_file(detached.join("coupon.ts")).unwrap();
        assert_eq!(
            run(&linked, &["status", "--porcelain", "--ignored"]),
            " M base.txt\n?? notes.md\n"
        );
        assert_eq!(
            fs::read(linked.join("notes.md")).unwrap(),
            b"not committed, edited\n"
        );
        assert_eq!(
            fs::read(linked.join("base.txt")).unwrap(),
            b"base\nchanged again\n"
        );
        fs::remove_file(linked.join("notes.md")).unwrap();
        run(&linked, &["restore", "--", "base.txt"]);

        // A merge resolution has no single owning patch in the commit log.
        // Even a baseline after this merge must not silently mark it reviewed.
        run(&main, &["switch", "-c", "side"]);
        run(&main, &["commit", "--allow-empty", "-m", "Side"]);
        run(&main, &["switch", "main"]);
        run(&linked, &["merge", "--no-ff", "--no-commit", "side"]);
        fs::write(
            linked.join("resolution.ts"),
            "export const merged = true;\n",
        )
        .unwrap();
        run(&linked, &["add", "resolution.ts"]);
        run(&linked, &["commit", "-m", "Merge side"]);
        let status = git.status(&linked).unwrap();
        let merged = build_page(&git, &linked_checkout, &store, i64::MAX, &status).unwrap();
        let resolution = file(&merged, "resolution.ts");
        let unread = (resolution.state, resolution.before_baseline);
        drop(store);
        for path in [&detached, &linked, &main] {
            assert!(run(path, &["status", "--porcelain", "--ignored"]).is_empty());
            assert!(run(path, &["stash", "list"]).is_empty());
            assert!(
                run(
                    path,
                    &["rev-list", "HEAD", "--not", "--branches", "--remotes"]
                )
                .is_empty()
            );
            if path != &main {
                run(&main, &["worktree", "remove", path.to_str().unwrap()]);
            }
        }
        assert_eq!(unread, (ReviewState::Unseen, false));
    }
}
