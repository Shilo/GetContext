use getcontext_core::git::Git;
use getcontext_core::git::sync::{SyncAction, SyncCredentials, SyncError, try_lock_repo_write};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use tempfile::TempDir;

struct Fixture {
    git: Git,
    _sandbox: TempDir,
    remote: PathBuf,
    local: PathBuf,
    peer: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let git = Git::detect().unwrap();
        let sandbox = TempDir::new().unwrap();
        let remote = sandbox.path().join("remote repo.git");
        let local = sandbox.path().join("local checkout");
        let peer = sandbox.path().join("peer checkout");
        let fixture = Self {
            git,
            _sandbox: sandbox,
            remote,
            local,
            peer,
        };
        let root = fixture._sandbox.path();
        fixture.run(
            root,
            &[
                "init",
                "--bare",
                "--initial-branch=main",
                fixture.remote.to_str().unwrap(),
            ],
        );
        fixture.run(
            root,
            &[
                "clone",
                fixture.remote.to_str().unwrap(),
                fixture.local.to_str().unwrap(),
            ],
        );
        fixture.commit(&fixture.local, "base.txt", "initial");
        fixture.run(&fixture.local, &["push", "origin", "main"]);
        fixture.run(
            root,
            &[
                "clone",
                fixture.remote.to_str().unwrap(),
                fixture.peer.to_str().unwrap(),
            ],
        );
        fixture
    }

    fn run(&self, cwd: &Path, args: &[&str]) -> String {
        let mut command = Command::new(self.git.executable());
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
                self._sandbox.path().join("nonexistent"),
            )
            .args([
                "-c",
                "user.name=Fixture",
                "-c",
                "user.email=fixture@example.invalid",
                "-c",
                "commit.gpgsign=false",
                "-c",
                "core.autocrlf=false",
            ])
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
            .trim_end()
            .to_owned()
    }

    fn commit(&self, cwd: &Path, path: &str, content: &str) {
        fs::write(cwd.join(path), content).unwrap();
        self.run(cwd, &["add", "--", path]);
        self.run(cwd, &["commit", "-m", "fixture"]);
    }

    fn sync(&self, action: SyncAction) -> Result<(), SyncError> {
        let target = self.git.sync_target(&self.local)?;
        self.git.sync(&target, action, &SyncCredentials::default())
    }
}

#[test]
fn pushes_reviewed_commit_then_fetches_and_fast_forwards() {
    let fixture = Fixture::new();
    fixture.commit(&fixture.local, "local.txt", "local");
    let local_head = fixture.run(&fixture.local, &["rev-parse", "HEAD"]);
    fixture.run(&fixture.local, &["config", "remote.origin.mirror", "true"]);
    fixture.run(&fixture.local, &["config", "push.followTags", "true"]);
    fixture.run(&fixture.local, &["tag", "-m", "test tag", "private"]);
    fixture.run(&fixture.local, &["branch", "private-branch"]);
    fixture.sync(SyncAction::Push).unwrap();
    assert_eq!(
        fixture.run(&fixture.remote, &["rev-parse", "main"]),
        local_head
    );
    assert_eq!(
        fixture.run(&fixture.local, &["rev-parse", "origin/main"]),
        local_head
    );
    assert_eq!(
        fixture.run(&fixture.remote, &["for-each-ref", "--format=%(refname)"]),
        "refs/heads/main"
    );

    fixture.run(&fixture.peer, &["pull", "--ff-only"]);
    fixture.commit(&fixture.peer, "peer.txt", "peer");
    fixture.run(&fixture.peer, &["push"]);
    let peer_head = fixture.run(&fixture.peer, &["rev-parse", "HEAD"]);
    fixture.sync(SyncAction::Fetch).unwrap();
    assert_eq!(
        fixture.run(&fixture.local, &["rev-parse", "HEAD"]),
        local_head
    );
    assert_eq!(
        fixture.run(&fixture.local, &["rev-parse", "origin/main"]),
        peer_head
    );
    assert_eq!(
        fixture
            .git
            .status(&fixture.local)
            .unwrap()
            .branch
            .ahead_behind,
        Some([0, 1])
    );
    fixture.sync(SyncAction::PullFastForward).unwrap();
    assert_eq!(
        fixture.run(&fixture.local, &["rev-parse", "HEAD"]),
        peer_head
    );
    assert_eq!(
        fs::read_to_string(fixture.local.join("peer.txt")).unwrap(),
        "peer"
    );
}

#[test]
fn rejects_non_fast_forward_push_and_divergent_pull() {
    let fixture = Fixture::new();
    let original = fixture.run(&fixture.local, &["rev-parse", "HEAD"]);
    fixture.run(&fixture.local, &["update-ref", "ORIG_HEAD", &original]);
    fixture.commit(&fixture.local, "local.txt", "local");
    fixture.commit(&fixture.peer, "peer.txt", "peer");
    fixture.run(&fixture.peer, &["push"]);
    assert_eq!(fixture.sync(SyncAction::Push), Err(SyncError::PushRejected));
    let local_head = fixture.run(&fixture.local, &["rev-parse", "HEAD"]);
    fixture.run(
        &fixture.local,
        &["config", "branch.main.mergeOptions", "--no-ff"],
    );
    fixture.run(&fixture.local, &["config", "pull.rebase", "true"]);
    assert_eq!(
        fixture.sync(SyncAction::PullFastForward),
        Err(SyncError::Diverged)
    );
    assert_eq!(
        fixture.run(&fixture.local, &["rev-parse", "HEAD"]),
        local_head
    );
    assert!(!fixture.local.join(".git/MERGE_HEAD").exists());
    assert!(!fixture.local.join(".git/rebase-merge").exists());
    assert_eq!(
        fixture.run(&fixture.local, &["rev-parse", "ORIG_HEAD"]),
        original
    );
}

#[test]
fn rejects_fetch_and_push_destination_changes_since_review() {
    let fixture = Fixture::new();
    let alternate = fixture._sandbox.path().join("alternate.git");
    let alternate = alternate.to_str().unwrap();
    fixture.run(
        fixture._sandbox.path(),
        &[
            "clone",
            "--bare",
            fixture.remote.to_str().unwrap(),
            alternate,
        ],
    );
    let initial = fixture.run(&fixture.local, &["rev-parse", "HEAD"]);
    fixture.commit(&fixture.local, "local.txt", "local");
    let reviewed = fixture.git.sync_target(&fixture.local).unwrap();
    fixture.run(
        &fixture.local,
        &["remote", "set-url", "--push", "origin", alternate],
    );
    assert_eq!(
        fixture
            .git
            .sync(&reviewed, SyncAction::Push, &SyncCredentials::default()),
        Err(SyncError::CheckoutChanged),
    );
    assert_eq!(
        fixture.run(Path::new(alternate), &["rev-parse", "main"]),
        initial
    );

    let reviewed = fixture.git.sync_target(&fixture.local).unwrap();
    fixture.commit(&fixture.peer, "peer.txt", "peer");
    fixture.run(&fixture.peer, &["push", alternate, "main"]);
    fixture.run(&fixture.local, &["remote", "set-url", "origin", alternate]);
    assert_eq!(
        fixture
            .git
            .sync(&reviewed, SyncAction::Fetch, &SyncCredentials::default()),
        Err(SyncError::CheckoutChanged),
    );
    assert_eq!(
        fixture.run(&fixture.local, &["rev-parse", "origin/main"]),
        initial
    );
}

#[test]
fn pins_the_first_rewrite_and_rejects_changed_rewrite_rules() {
    let fixture = Fixture::new();
    let alternate = fixture._sandbox.path().join("alternate.git");
    let alternate = alternate.to_str().unwrap();
    let remote = fixture.remote.to_str().unwrap();
    fixture.run(
        fixture._sandbox.path(),
        &["clone", "--bare", remote, alternate],
    );
    let initial = fixture.run(&fixture.local, &["rev-parse", "HEAD"]);
    fixture.commit(&fixture.local, "local.txt", "local");
    fixture.run(
        &fixture.local,
        &["remote", "set-url", "origin", "igc-fixture:"],
    );
    fixture.run(
        &fixture.local,
        &["config", &format!("url.{remote}.insteadOf"), "igc-fixture:"],
    );
    fixture.run(
        &fixture.local,
        &["config", &format!("url.{alternate}.insteadOf"), remote],
    );
    let reviewed = fixture.git.sync_target(&fixture.local).unwrap();
    fixture
        .git
        .sync(&reviewed, SyncAction::Push, &SyncCredentials::default())
        .unwrap();
    assert_eq!(
        fixture.run(&fixture.remote, &["rev-parse", "main"]),
        reviewed.head
    );
    assert_eq!(
        fixture.run(Path::new(alternate), &["rev-parse", "main"]),
        initial
    );

    fixture.run(
        &fixture.local,
        &[
            "config",
            "--add",
            &format!("url.{remote}.insteadOf"),
            "other-spelling:",
        ],
    );
    fixture.run(
        &fixture.local,
        &["remote", "set-url", "origin", "other-spelling:"],
    );
    assert_eq!(
        fixture
            .git
            .sync(&reviewed, SyncAction::Fetch, &SyncCredentials::default()),
        Err(SyncError::CheckoutChanged),
    );
    fixture.run(
        &fixture.local,
        &["remote", "set-url", "origin", "igc-fixture:"],
    );
    fixture.run(
        &fixture.local,
        &["config", "--unset-all", &format!("url.{remote}.insteadOf")],
    );
    fixture.run(
        &fixture.local,
        &[
            "config",
            "--add",
            &format!("url.{alternate}.insteadOf"),
            "igc-fixture:",
        ],
    );
    assert_eq!(
        fixture
            .git
            .sync(&reviewed, SyncAction::Fetch, &SyncCredentials::default()),
        Err(SyncError::CheckoutChanged),
    );
}

#[test]
fn fast_forwards_the_reviewed_linked_worktree() {
    let fixture = Fixture::new();
    let linked = fixture._sandbox.path().join("linked checkout");
    fixture.run(
        &fixture.local,
        &[
            "worktree",
            "add",
            "--track",
            "-b",
            "linked",
            linked.to_str().unwrap(),
            "origin/main",
        ],
    );
    let reviewed = fixture.git.sync_target(&linked).unwrap();
    fixture.commit(&fixture.peer, "peer.txt", "peer");
    fixture.run(&fixture.peer, &["push"]);
    fixture
        .git
        .sync(
            &reviewed,
            SyncAction::PullFastForward,
            &SyncCredentials::default(),
        )
        .unwrap();
    assert_eq!(
        fixture.run(&linked, &["rev-parse", "HEAD"]),
        fixture.run(&fixture.peer, &["rev-parse", "HEAD"])
    );
    assert_eq!(
        fixture.run(&fixture.local, &["rev-parse", "HEAD"]),
        reviewed.head
    );
    assert!(!fixture.local.join("peer.txt").exists());
}

#[test]
fn distinguishes_missing_upstream_and_blocks_an_agent_lock() {
    let fixture = Fixture::new();
    let lock_path = fixture.local.join(".git/index.lock");
    fs::write(&lock_path, "agent-owned").unwrap();
    assert_eq!(fixture.sync(SyncAction::Fetch), Err(SyncError::Locked));
    assert_eq!(fs::read_to_string(&lock_path).unwrap(), "agent-owned");
    fs::remove_file(lock_path).unwrap();

    let marker = fixture.local.join(".git/rebase-merge");
    fs::create_dir(&marker).unwrap();
    assert_eq!(
        fixture.sync(SyncAction::Push),
        Err(SyncError::OperationInProgress {
            operation: "rebase"
        }),
    );
    fs::remove_dir(marker).unwrap();

    let target = fixture.git.sync_target(&fixture.local).unwrap();
    let linked = fixture._sandbox.path().join("linked checkout");
    fixture.run(
        &fixture.local,
        &[
            "worktree",
            "add",
            "--track",
            "-b",
            "linked",
            linked.to_str().unwrap(),
            "origin/main",
        ],
    );
    let linked_target = fixture.git.sync_target(&linked).unwrap();
    assert_ne!(target.git_dir, linked_target.git_dir);
    assert_eq!(target.common_dir, linked_target.common_dir);
    let guard = try_lock_repo_write(&target.common_dir).unwrap();
    assert_eq!(
        fixture.git.sync(
            &linked_target,
            SyncAction::Fetch,
            &SyncCredentials::default()
        ),
        Err(SyncError::AppWriteInProgress)
    );
    drop(guard);

    fixture.run(&fixture.remote, &["update-ref", "-d", "refs/heads/main"]);
    assert_eq!(
        fixture.sync(SyncAction::PullFastForward),
        Err(SyncError::UpstreamGone)
    );
    fixture.run(
        &fixture.local,
        &["update-ref", "-d", "refs/remotes/origin/main"],
    );
    assert_eq!(fixture.sync(SyncAction::Push), Err(SyncError::UpstreamGone));
    fixture.run(&fixture.local, &["branch", "--unset-upstream"]);
    assert_eq!(
        fixture.sync(SyncAction::PullFastForward),
        Err(SyncError::NoUpstream)
    );
}

#[test]
fn rejects_branch_and_head_drift_against_a_reviewed_snapshot() {
    let fixture = Fixture::new();
    let snapshot = fixture.git.sync_target(&fixture.local).unwrap();
    fixture.run(&fixture.local, &["switch", "-c", "other"]);
    assert_eq!(
        fixture
            .git
            .sync(&snapshot, SyncAction::Push, &SyncCredentials::default()),
        Err(SyncError::CheckoutChanged),
    );
    fixture.run(&fixture.local, &["switch", "main"]);
    fixture.commit(&fixture.local, "later.txt", "later");
    assert_eq!(
        fixture.git.sync(
            &snapshot,
            SyncAction::PullFastForward,
            &SyncCredentials::default()
        ),
        Err(SyncError::CheckoutChanged),
    );
}

#[test]
fn fast_forward_protects_ignored_files_from_overwrite() {
    let fixture = Fixture::new();
    fs::write(fixture.local.join(".git/info/exclude"), "peer.txt\n").unwrap();
    fs::write(fixture.local.join("peer.txt"), "local artifact").unwrap();
    fixture.commit(&fixture.peer, "peer.txt", "peer");
    fixture.run(&fixture.peer, &["push"]);
    assert_eq!(
        fixture.sync(SyncAction::PullFastForward),
        Err(SyncError::LocalChanges)
    );
    assert_eq!(
        fs::read_to_string(fixture.local.join("peer.txt")).unwrap(),
        "local artifact"
    );
}

#[test]
fn pull_revalidates_checkout_after_the_remote_transfer() {
    let fixture = Fixture::new();
    fixture.run(&fixture.local, &["branch", "other"]);
    fixture.commit(&fixture.peer, "peer.txt", "peer");
    fixture.run(&fixture.peer, &["push"]);
    // A fixture-only upload-pack wrapper gives the competing checkout change
    // deterministic timing, while the pull is in its network phase.
    fs::write(
        fixture.local.join("switch-on-fetch.sh"),
        "git symbolic-ref HEAD refs/heads/other || exit 1\nexec git upload-pack \"$@\"\n",
    )
    .unwrap();
    fixture.run(
        &fixture.local,
        &[
            "config",
            "remote.origin.uploadpack",
            "sh ./switch-on-fetch.sh",
        ],
    );
    let reviewed = fixture.git.sync_target(&fixture.local).unwrap();
    assert_eq!(
        fixture.git.sync(
            &reviewed,
            SyncAction::PullFastForward,
            &SyncCredentials::default()
        ),
        Err(SyncError::CheckoutChanged),
    );
    assert_eq!(
        fixture.run(&fixture.local, &["symbolic-ref", "HEAD"]),
        "refs/heads/other"
    );
    assert_eq!(
        fixture.run(&fixture.local, &["rev-parse", "HEAD"]),
        reviewed.head
    );
    assert!(!fixture.local.join("peer.txt").exists());
}

#[test]
fn publishes_a_new_branch_and_records_its_upstream() {
    let fixture = Fixture::new();
    fixture.run(&fixture.local, &["switch", "-c", "t3/feature"]);
    fixture.commit(&fixture.local, "feature.txt", "feature");
    let head = fixture.run(&fixture.local, &["rev-parse", "HEAD"]);
    let target = fixture.git.sync_target(&fixture.local).unwrap();
    assert!(target.upstream.is_none());
    // An agent's lock holds the write back, and nothing is pushed.
    let lock = fixture.local.join(".git/index.lock");
    fs::write(&lock, "").unwrap();
    assert_eq!(
        fixture.git.publish(&target, &SyncCredentials::default()),
        Err(SyncError::Locked)
    );
    fs::remove_file(&lock).unwrap();
    assert_eq!(
        fixture.git.publish(&target, &SyncCredentials::default()),
        Ok(b"origin".to_vec())
    );
    assert_eq!(
        fixture.run(&fixture.remote, &["rev-parse", "refs/heads/t3/feature"]),
        head
    );
    assert_eq!(
        fixture.run(
            &fixture.local,
            &["rev-parse", "refs/remotes/origin/t3/feature"]
        ),
        head
    );
    assert_eq!(
        fixture.run(
            &fixture.local,
            &["rev-parse", "--abbrev-ref", "@{upstream}"]
        ),
        "origin/t3/feature"
    );
    // With an upstream, the next push goes through sync and publish refuses.
    let again = fixture.git.sync_target(&fixture.local).unwrap();
    assert!(again.upstream.is_some());
    assert_eq!(
        fixture.git.publish(&again, &SyncCredentials::default()),
        Err(SyncError::CheckoutChanged)
    );
    fixture.commit(&fixture.local, "feature.txt", "more");
    assert_eq!(fixture.sync(SyncAction::Push), Ok(()));
}

#[test]
fn publish_needs_a_remote() {
    let fixture = Fixture::new();
    fixture.run(&fixture.local, &["switch", "-c", "solo"]);
    fixture.run(&fixture.local, &["remote", "remove", "origin"]);
    let target = fixture.git.sync_target(&fixture.local).unwrap();
    assert_eq!(
        fixture.git.publish(&target, &SyncCredentials::default()),
        Err(SyncError::NoUpstream)
    );
}
