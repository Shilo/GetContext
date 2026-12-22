use getcontext_core::git::Git;
use getcontext_core::git::sync::{
    SyncAction, SyncError, SyncProgress, SyncStage, Transfer, try_lock_repo_write,
};
use getcontext_core::git::write::Operation;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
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
        self.git.sync(&target, action, &Transfer::default())
    }

    fn fetch(&self) -> Result<(), SyncError> {
        self.git.fetch(&self.local, &Transfer::default())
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
    fixture.fetch().unwrap();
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
            .sync(&reviewed, SyncAction::Push, &Transfer::default()),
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
            .sync(&reviewed, SyncAction::PullFastForward, &Transfer::default()),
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
        &["remote", "set-url", "origin", "getcontext-fixture:"],
    );
    fixture.run(
        &fixture.local,
        &[
            "config",
            &format!("url.{remote}.insteadOf"),
            "getcontext-fixture:",
        ],
    );
    fixture.run(
        &fixture.local,
        &["config", &format!("url.{alternate}.insteadOf"), remote],
    );
    let reviewed = fixture.git.sync_target(&fixture.local).unwrap();
    fixture
        .git
        .sync(&reviewed, SyncAction::Push, &Transfer::default())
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
            .sync(&reviewed, SyncAction::PullFastForward, &Transfer::default()),
        Err(SyncError::CheckoutChanged),
    );
    fixture.run(
        &fixture.local,
        &["remote", "set-url", "origin", "getcontext-fixture:"],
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
            "getcontext-fixture:",
        ],
    );
    assert_eq!(
        fixture
            .git
            .sync(&reviewed, SyncAction::PullFastForward, &Transfer::default()),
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
        .sync(&reviewed, SyncAction::PullFastForward, &Transfer::default())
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
    for action in [SyncAction::PullFastForward, SyncAction::Push] {
        assert!(matches!(
            fixture.sync(action),
            Err(SyncError::Locked { path: Some(path) }) if path.ends_with(".git/index.lock")
        ));
    }
    // A fetch needs no index, so an agent's work does not hold it back.
    assert_eq!(fixture.fetch(), Ok(()));
    assert_eq!(fs::read_to_string(&lock_path).unwrap(), "agent-owned");
    fs::remove_file(lock_path).unwrap();

    let marker = fixture.local.join(".git/rebase-merge");
    fs::create_dir(&marker).unwrap();
    assert_eq!(
        fixture.sync(SyncAction::Push),
        Err(SyncError::OperationInProgress {
            operation: Operation::Rebase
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
            SyncAction::PullFastForward,
            &Transfer::default()
        ),
        Err(SyncError::AppWriteInProgress)
    );
    assert_eq!(fixture.fetch(), Ok(()));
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
            .sync(&snapshot, SyncAction::Push, &Transfer::default()),
        Err(SyncError::CheckoutChanged),
    );
    fixture.run(&fixture.local, &["switch", "main"]);
    fixture.commit(&fixture.local, "later.txt", "later");
    assert_eq!(
        fixture
            .git
            .sync(&snapshot, SyncAction::PullFastForward, &Transfer::default()),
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
        fixture
            .git
            .sync(&reviewed, SyncAction::PullFastForward, &Transfer::default()),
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
        fixture.git.publish(&target, &Transfer::default()),
        Err(SyncError::Locked {
            path: Some(fs::canonicalize(&lock).unwrap())
        })
    );
    fs::remove_file(&lock).unwrap();
    assert_eq!(
        fixture.git.publish(&target, &Transfer::default()),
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
        fixture.git.publish(&again, &Transfer::default()),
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
        fixture.git.publish(&target, &Transfer::default()),
        Err(SyncError::NoRemote)
    );
}

fn hook(path: &Path, script: &str) {
    fs::write(path, format!("#!/bin/sh\n{script}\n")).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }
}

#[test]
fn a_feature_branch_that_follows_main_is_never_pushed_to_main() {
    let fixture = Fixture::new();
    let main = fixture.run(&fixture.remote, &["rev-parse", "main"]);
    let linked = fixture._sandbox.path().join("agent worktree");
    fixture.run(&fixture.local, &["checkout", "-b", "feat", "origin/main"]);
    let worktree = linked.to_str().unwrap();
    fixture.run(
        &fixture.local,
        &["worktree", "add", "-b", "t3/feat", worktree, "origin/main"],
    );
    for (cwd, branch) in [(&fixture.local, "feat"), (&linked, "t3/feat")] {
        fixture.commit(cwd, "feature.txt", branch);
        let target = fixture.git.sync_target(cwd).unwrap();
        assert_eq!(
            target.upstream.as_ref().unwrap().remote_ref,
            b"refs/heads/main"
        );
        assert!(target.needs_publish());
        for action in [SyncAction::Push, SyncAction::ForcePush] {
            assert_eq!(
                fixture.git.sync(&target, action, &Transfer::default()),
                Err(SyncError::OtherUpstream {
                    upstream: "origin/main".into()
                })
            );
        }
        assert!(fixture.git.replaced_commits(&target).is_err());
        fixture.git.publish(&target, &Transfer::default()).unwrap();
        assert_eq!(fixture.run(&fixture.remote, &["rev-parse", "main"]), main);
        assert_eq!(
            fixture.run(&fixture.remote, &["rev-parse", branch]),
            target.head
        );
        let published = fixture.git.sync_target(cwd).unwrap();
        assert!(!published.needs_publish());
        assert_eq!(
            published.upstream.unwrap().remote_ref,
            format!("refs/heads/{branch}").into_bytes()
        );
    }
    // Pull may keep following the other branch.
    fixture.run(&fixture.local, &["checkout", "-b", "next", "origin/main"]);
    fixture.commit(&fixture.peer, "peer.txt", "peer");
    fixture.run(&fixture.peer, &["push"]);
    assert_eq!(fixture.sync(SyncAction::PullFastForward), Ok(()));
    assert!(fixture.local.join("peer.txt").is_file());
}

#[test]
fn a_branch_that_follows_a_local_branch_can_be_published() {
    let fixture = Fixture::new();
    fixture.run(
        &fixture.local,
        &["checkout", "--track", "-b", "feat", "main"],
    );
    assert_eq!(fixture.sync(SyncAction::Push), Err(SyncError::NoUpstream));
    let target = fixture.git.sync_target(&fixture.local).unwrap();
    fixture.git.publish(&target, &Transfer::default()).unwrap();
    assert_eq!(fixture.sync(SyncAction::Push), Ok(()));
}

#[test]
fn fetch_updates_every_branch_prunes_and_keeps_local_refs() {
    let fixture = Fixture::new();
    let refs = |pattern: &str| {
        fixture.run(
            &fixture.local,
            &["for-each-ref", "--format=%(refname:short)", pattern],
        )
    };
    fixture.run(&fixture.peer, &["push", "origin", "HEAD:old"]);
    fixture.fetch().unwrap();
    assert!(refs("refs/remotes").contains("origin/old"));
    fixture.run(&fixture.local, &["branch", "--track", "work", "origin/old"]);
    fixture.run(&fixture.local, &["tag", "mine"]);

    fixture.run(&fixture.peer, &["push", "origin", ":old"]);
    fixture.commit(&fixture.peer, "peer.txt", "peer");
    fixture.run(&fixture.peer, &["tag", "v1"]);
    fixture.run(&fixture.peer, &["push", "origin", "main", "HEAD:new", "v1"]);
    // Neither an upstream nor a branch is needed.
    fixture.run(&fixture.local, &["checkout", "--detach"]);
    fixture.fetch().unwrap();
    let remotes = refs("refs/remotes");
    assert!(remotes.contains("origin/new") && !remotes.contains("origin/old"));
    assert_eq!(
        fixture.run(&fixture.local, &["rev-parse", "origin/main"]),
        fixture.run(&fixture.peer, &["rev-parse", "HEAD"])
    );
    assert_eq!(refs("refs/heads"), "main\nwork");
    assert_eq!(refs("refs/tags"), "mine\nv1");

    // A mirror's refspec would delete the local branches.
    fixture.run(
        &fixture.local,
        &["config", "remote.origin.fetch", "+refs/*:refs/*"],
    );
    assert_eq!(fixture.fetch(), Err(SyncError::UnsupportedRemote));
    assert_eq!(refs("refs/heads"), "main\nwork");
}

#[test]
fn fetch_follows_the_branch_remote_and_needs_a_clear_one() {
    let fixture = Fixture::new();
    let remote = fixture.remote.to_str().unwrap();
    fixture.run(&fixture.local, &["remote", "add", "fork", remote]);
    fixture.fetch().unwrap();
    let refs = ["for-each-ref", "refs/remotes/fork"];
    assert_eq!(fixture.run(&fixture.local, &refs), "");
    fixture.run(&fixture.local, &["switch", "-c", "solo"]);
    fixture.run(&fixture.local, &["config", "remote.pushDefault", "fork"]);
    fixture.fetch().unwrap();
    assert_ne!(fixture.run(&fixture.local, &refs), "");
    fixture.run(&fixture.local, &["config", "--unset", "remote.pushDefault"]);
    fixture.run(&fixture.local, &["remote", "rename", "origin", "other"]);
    assert_eq!(fixture.fetch(), Err(SyncError::UnclearRemote));
    fixture.run(&fixture.local, &["remote", "remove", "other"]);
    fixture.run(&fixture.local, &["remote", "remove", "fork"]);
    assert_eq!(fixture.fetch(), Err(SyncError::NoRemote));
}

#[test]
fn a_gone_upstream_is_published_again() {
    let fixture = Fixture::new();
    fixture.run(&fixture.local, &["switch", "-c", "feat"]);
    fixture.run(&fixture.local, &["push", "-u", "origin", "feat"]);
    fixture.run(&fixture.peer, &["push", "origin", ":feat"]);
    fixture.fetch().unwrap();
    let status = fixture.git.status(&fixture.local).unwrap().branch;
    assert_eq!(status.upstream.as_deref(), Some(&b"origin/feat"[..]));
    assert_eq!(status.ahead_behind, None);
    fixture.commit(&fixture.local, "more.txt", "more");
    for action in [SyncAction::Push, SyncAction::ForcePush] {
        assert_eq!(fixture.sync(action), Err(SyncError::UpstreamGone));
    }
    let target = fixture.git.sync_target(&fixture.local).unwrap();
    assert!(target.needs_publish());
    fixture.git.publish(&target, &Transfer::default()).unwrap();
    assert_eq!(
        fixture.run(&fixture.remote, &["rev-parse", "feat"]),
        target.head
    );
    assert_eq!(fixture.sync(SyncAction::Push), Ok(()));
}

#[test]
fn publish_only_fast_forwards_a_branch_that_already_has_the_name() {
    let fixture = Fixture::new();
    fixture.commit(&fixture.peer, "peer.txt", "someone else");
    fixture.run(&fixture.peer, &["push", "origin", "HEAD:taken"]);
    let theirs = fixture.run(&fixture.peer, &["rev-parse", "HEAD"]);
    fixture.run(&fixture.local, &["switch", "-c", "taken"]);
    fixture.commit(&fixture.local, "mine.txt", "mine");
    let target = fixture.git.sync_target(&fixture.local).unwrap();
    assert_eq!(
        fixture.git.publish(&target, &Transfer::default()),
        Err(SyncError::NameTaken {
            branch: "taken".into(),
            remote: "origin".into()
        })
    );
    assert_eq!(
        fixture.run(&fixture.remote, &["rev-parse", "taken"]),
        theirs
    );
    // Nothing connects the two behind the user's back.
    let target = fixture.git.sync_target(&fixture.local).unwrap();
    assert!(target.upstream.is_none());

    // The agent pushed this branch itself, without an upstream.
    fixture.run(&fixture.local, &["switch", "-c", "same"]);
    fixture.run(&fixture.local, &["push", "origin", "same"]);
    fixture.commit(&fixture.local, "mine.txt", "more");
    let target = fixture.git.sync_target(&fixture.local).unwrap();
    fixture.git.publish(&target, &Transfer::default()).unwrap();
    assert_eq!(
        fixture.run(&fixture.remote, &["rev-parse", "same"]),
        target.head
    );
}

#[test]
fn a_single_branch_clone_follows_the_branch_it_published() {
    let fixture = Fixture::new();
    let clone = fixture._sandbox.path().join("single");
    let remote = format!("file://{}", fixture.remote.display()).replace('\\', "/");
    fixture.run(
        fixture._sandbox.path(),
        &["clone", "--depth=1", &remote, clone.to_str().unwrap()],
    );
    fixture.run(&clone, &["switch", "-c", "feat"]);
    let target = fixture.git.sync_target(&clone).unwrap();
    fixture.git.publish(&target, &Transfer::default()).unwrap();
    let status = fixture.git.status(&clone).unwrap().branch;
    assert_eq!(status.ahead_behind, Some([0, 0]));
    assert!(!fixture.git.sync_target(&clone).unwrap().needs_publish());
}

#[test]
fn a_force_push_replaces_only_the_commit_that_was_reviewed() {
    let fixture = Fixture::new();
    fixture.run(&fixture.local, &["switch", "-c", "feat"]);
    fixture.commit(&fixture.local, "a.txt", "first");
    fixture.run(&fixture.local, &["push", "-u", "origin", "feat"]);
    let pushed = fixture.run(&fixture.local, &["rev-parse", "HEAD"]);
    fixture.run(&fixture.local, &["commit", "--amend", "-m", "reworded"]);
    assert_eq!(fixture.sync(SyncAction::Push), Err(SyncError::PushRejected));

    let reviewed = fixture.git.sync_target(&fixture.local).unwrap();
    let replaced = fixture.git.replaced_commits(&reviewed).unwrap();
    assert_eq!(replaced.upstream, "origin/feat");
    assert_eq!(replaced.oid, pushed);
    assert!(!replaced.more);
    assert_eq!(replaced.commits.len(), 1);
    assert_eq!(replaced.commits[0].oid, pushed);
    assert_eq!(replaced.commits[0].subject, "fixture");
    assert_eq!(replaced.commits[0].author_name, "Fixture");

    // Someone pushes between the review and the click.
    fixture.run(&fixture.peer, &["fetch"]);
    fixture.run(&fixture.peer, &["switch", "feat"]);
    fixture.commit(&fixture.peer, "peer.txt", "peer");
    fixture.run(&fixture.peer, &["push"]);
    let theirs = fixture.run(&fixture.peer, &["rev-parse", "HEAD"]);
    let force = |target| {
        fixture
            .git
            .sync(target, SyncAction::ForcePush, &Transfer::default())
    };
    assert_eq!(force(&reviewed), Err(SyncError::ReviewedRemoteMoved));
    assert_eq!(fixture.run(&fixture.remote, &["rev-parse", "feat"]), theirs);
    // Even a fetch in between does not renew the old review.
    fixture.fetch().unwrap();
    assert_eq!(force(&reviewed), Err(SyncError::ReviewedRemoteMoved));
    assert_eq!(fixture.run(&fixture.remote, &["rev-parse", "feat"]), theirs);

    let reviewed = fixture.git.sync_target(&fixture.local).unwrap();
    let replaced = fixture.git.replaced_commits(&reviewed).unwrap();
    assert_eq!(replaced.commits.len(), 2);
    assert_eq!(force(&reviewed), Ok(()));
    assert_eq!(
        fixture.run(&fixture.remote, &["rev-parse", "feat"]),
        reviewed.head
    );
    assert_eq!(
        fixture
            .git
            .status(&fixture.local)
            .unwrap()
            .branch
            .ahead_behind,
        Some([0, 0])
    );
}

#[test]
fn a_rejected_push_reads_what_the_remote_has_now() {
    let fixture = Fixture::new();
    fixture.commit(&fixture.peer, "peer.txt", "peer");
    fixture.run(&fixture.peer, &["push"]);
    fixture.commit(&fixture.local, "local.txt", "local");
    assert_eq!(fixture.sync(SyncAction::Push), Err(SyncError::PushRejected));
    let counts = || {
        fixture
            .git
            .status(&fixture.local)
            .unwrap()
            .branch
            .ahead_behind
    };
    assert_eq!(counts(), Some([1, 1]));
    fixture.run(&fixture.local, &["reset", "--hard", "HEAD~1"]);
    assert_eq!(counts(), Some([0, 1]));
    assert_eq!(fixture.sync(SyncAction::Push), Err(SyncError::Behind));
}

/// Replaces the transfer program on the remote's side with a script.
fn slow_remote(fixture: &Fixture, setting: &str, script: &str) {
    fs::write(fixture.local.join("slow.sh"), format!("{script}\n")).unwrap();
    fixture.run(&fixture.local, &["config", setting, "sh ./slow.sh"]);
}

fn locks(git_dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut folders = vec![git_dir.to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap().map(Result::unwrap) {
            if entry.file_type().unwrap().is_dir() {
                folders.push(entry.path());
            } else if entry.path().extension().is_some_and(|ext| ext == "lock") {
                found.push(entry.path());
            }
        }
    }
    found
}

#[test]
fn a_slow_transfer_blocks_no_local_write_and_can_be_stopped() {
    let fixture = Fixture::new();
    fixture.commit(&fixture.peer, "peer.txt", "peer");
    fixture.run(&fixture.peer, &["push"]);
    let before = fixture.run(&fixture.local, &["rev-parse", "HEAD"]);
    slow_remote(
        &fixture,
        "remote.origin.uploadpack",
        "touch started\nsleep 60",
    );
    let target = fixture.git.sync_target(&fixture.local).unwrap();
    let cancel = AtomicBool::new(false);
    let started = Instant::now();
    std::thread::scope(|scope| {
        let pull = scope.spawn(|| {
            let transfer = Transfer {
                cancel: Some(&cancel),
                ..Transfer::default()
            };
            fixture
                .git
                .sync(&target, SyncAction::PullFastForward, &transfer)
        });
        while !fixture.local.join("started").is_file() {
            assert!(started.elapsed() < Duration::from_secs(20));
            std::thread::sleep(Duration::from_millis(20));
        }
        // A commit could run now, a second transfer could not.
        drop(try_lock_repo_write(&target.common_dir).unwrap());
        assert_eq!(fixture.fetch(), Err(SyncError::SyncInProgress));
        cancel.store(true, Ordering::Release);
        assert_eq!(
            pull.join().unwrap(),
            Err(SyncError::Cancelled { push: false })
        );
    });
    assert!(started.elapsed() < Duration::from_secs(30));
    assert_eq!(fixture.run(&fixture.local, &["rev-parse", "HEAD"]), before);
    assert_eq!(locks(&fixture.local.join(".git")), Vec::<PathBuf>::new());

    // Silence ends a transfer too. Then the repository is free again.
    let quiet = Transfer {
        stall_limit: Duration::from_secs(1),
        ..Transfer::default()
    };
    assert!(matches!(
        fixture.git.fetch(&fixture.local, &quiet),
        Err(SyncError::Stalled { push: false, .. })
    ));
    fixture.run(
        &fixture.local,
        &["config", "--unset", "remote.origin.uploadpack"],
    );
    assert_eq!(fixture.sync(SyncAction::PullFastForward), Ok(()));
}

#[test]
fn a_slow_fast_forward_is_neither_timed_out_nor_stopped() {
    let fixture = Fixture::new();
    fixture.run(
        &fixture.local,
        &["config", "filter.slow.smudge", "sleep 3; cat"],
    );
    fs::write(
        fixture.local.join(".git/info/attributes"),
        "*.slow filter=slow\n",
    )
    .unwrap();
    fixture.commit(&fixture.peer, "big.slow", "content");
    fixture.run(&fixture.peer, &["push"]);
    let target = fixture.git.sync_target(&fixture.local).unwrap();
    let cancel = AtomicBool::new(false);
    let stages = Mutex::new(Vec::new());
    // The user presses Stop as soon as the files begin to change.
    let progress = |progress: SyncProgress| {
        stages.lock().unwrap().push(progress.stage);
        if progress.stage == SyncStage::Updating && fixture.local.join(".git/index.lock").exists() {
            cancel.store(true, Ordering::Release);
        }
    };
    let transfer = Transfer {
        cancel: Some(&cancel),
        progress: Some(&progress),
        stall_limit: Duration::from_millis(1500),
    };
    assert_eq!(
        fixture
            .git
            .sync(&target, SyncAction::PullFastForward, &transfer),
        Ok(())
    );
    assert_eq!(
        fs::read_to_string(fixture.local.join("big.slow")).unwrap(),
        "content"
    );
    assert_eq!(stages.lock().unwrap()[0], SyncStage::Connecting);
    assert_eq!(locks(&fixture.local.join(".git")), Vec::<PathBuf>::new());
}

#[test]
fn a_pre_push_hook_may_take_its_time_and_its_words_are_shown() {
    let fixture = Fixture::new();
    let path = fixture.local.join(".git/hooks/pre-push");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    hook(&path, "sleep 3");
    fixture.commit(&fixture.local, "local.txt", "local");
    let stages = Mutex::new(Vec::new());
    let progress = |progress: SyncProgress| stages.lock().unwrap().push(progress.stage);
    let transfer = Transfer {
        progress: Some(&progress),
        stall_limit: Duration::from_millis(1500),
        ..Transfer::default()
    };
    let target = fixture.git.sync_target(&fixture.local).unwrap();
    assert_eq!(
        fixture.git.sync(&target, SyncAction::Push, &transfer),
        Ok(())
    );
    assert!(stages.lock().unwrap().contains(&SyncStage::Hook));

    let pushed = fixture.run(&fixture.remote, &["rev-parse", "main"]);
    hook(
        &path,
        "echo 'running tests'\nprintf '\\033[31mlint failed\\033[0m at https://me:secret@example.com/x\\n' >&2\nexit 3",
    );
    fixture.commit(&fixture.local, "local.txt", "more");
    let error = fixture.sync(SyncAction::Push).unwrap_err();
    let SyncError::HookFailed { output } = &error else {
        panic!("{error:?}")
    };
    let mut lines: Vec<_> = output.lines().collect();
    lines.sort();
    assert_eq!(
        lines,
        ["lint failed at https://***@example.com/x", "running tests"]
    );
    assert!(error.to_string().starts_with("The pre-push hook stopped"));
    assert_eq!(fixture.run(&fixture.remote, &["rev-parse", "main"]), pushed);
}

#[test]
fn a_protected_branch_says_why_it_refused() {
    let fixture = Fixture::new();
    let path = fixture.remote.join("hooks/pre-receive");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    hook(
        &path,
        "echo 'error: GH006: Protected branch update failed for refs/heads/main.' >&2\necho 'error: At least 1 approving review is required.' >&2\nexit 1",
    );
    fixture.commit(&fixture.local, "local.txt", "local");
    let error = fixture.sync(SyncAction::Push).unwrap_err();
    assert_eq!(
        error,
        SyncError::RemoteRejected {
            output: "error: GH006: Protected branch update failed for refs/heads/main.\nerror: At least 1 approving review is required.".into()
        }
    );
    assert!(error.to_string().contains("\n\nerror: GH006"));
    // Without words from the server, Git's own reason is all there is.
    fs::remove_file(&path).unwrap();
    fixture.run(
        &fixture.remote,
        &["config", "receive.denyNonFastForwards", "true"],
    );
    fixture.sync(SyncAction::Push).unwrap();
    fixture.run(&fixture.local, &["commit", "--amend", "-m", "other"]);
    assert!(matches!(
        fixture.sync(SyncAction::ForcePush),
        Err(SyncError::RemoteRejected { output }) if output.contains("non-fast-forward")
    ));
}

#[test]
fn an_unreachable_remote_is_reported_in_words() {
    let fixture = Fixture::new();
    fixture.run(
        &fixture.local,
        &["remote", "set-url", "origin", "../missing.git"],
    );
    let error = fixture.fetch().unwrap_err();
    assert!(matches!(error, SyncError::Transport { .. }), "{error:?}");
    let text = error.to_string();
    assert!(text.starts_with("Could not reach the remote."));
    assert!(!text.contains("Transport") && !text.contains("Some("));
}

#[test]
fn fetch_replaces_a_branch_by_a_folder_of_branches() {
    let fixture = Fixture::new();
    fixture.run(
        &fixture.local,
        &["update-ref", "refs/remotes/origin/a", "HEAD"],
    );
    fixture.run(&fixture.local, &["pack-refs", "--all"]);
    fixture.run(&fixture.peer, &["push", "origin", "HEAD:a/b"]);
    // Prune removes the old one first.
    assert_eq!(fixture.fetch(), Ok(()));
}

#[test]
fn a_stopped_push_says_that_it_may_have_arrived() {
    let fixture = Fixture::new();
    fixture.commit(&fixture.local, "local.txt", "local");
    slow_remote(
        &fixture,
        "remote.origin.receivepack",
        "touch started\nsleep 60",
    );
    let target = fixture.git.sync_target(&fixture.local).unwrap();
    let cancel = AtomicBool::new(false);
    let transfer = Transfer {
        cancel: Some(&cancel),
        ..Transfer::default()
    };
    std::thread::scope(|scope| {
        scope.spawn(|| {
            let started = Instant::now();
            while !fixture.local.join("started").is_file()
                && started.elapsed() < Duration::from_secs(20)
            {
                std::thread::sleep(Duration::from_millis(20));
            }
            cancel.store(true, Ordering::Release);
        });
        assert_eq!(
            fixture.git.sync(&target, SyncAction::Push, &transfer),
            Err(SyncError::Cancelled { push: true })
        );
    });
}

#[test]
#[cfg(windows)]
fn a_file_another_program_has_open_stops_the_pull_first() {
    use std::os::windows::fs::OpenOptionsExt;
    let fixture = Fixture::new();
    fixture.commit(&fixture.peer, "a.txt", "peer");
    fixture.commit(&fixture.peer, "base.txt", "peer");
    fixture.run(&fixture.peer, &["push"]);
    let open = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(fixture.local.join("base.txt"))
        .unwrap();
    let error = fixture.sync(SyncAction::PullFastForward).unwrap_err();
    assert!(error.to_string().contains("has base.txt open"), "{error}");
    assert_eq!(fixture.run(&fixture.local, &["status", "--porcelain"]), "");
    assert!(!fixture.local.join("a.txt").exists());
    drop(open);
    fixture.sync(SyncAction::PullFastForward).unwrap();
}
