use getcontext_core::git::{
    BranchHead, BranchOid, ChangeCode, Git, GitError, RenameKind, StatusEntry, Submodule,
    parse_status,
};
use std::ffi::OsStr;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, SystemTime};
use tempfile::TempDir;

struct Repo {
    git: Git,
    root: TempDir,
    repo: PathBuf,
}

impl Repo {
    fn new() -> Self {
        let git = Git::detect().expect("tests require Git 2.37 or newer");
        let root = TempDir::new().unwrap();
        let repo = root.path().join("repo with spaces");
        fs::create_dir(&repo).unwrap();
        let result = Self { git, root, repo };
        result.run(&["init", "--initial-branch=main"]);
        result
    }

    fn command(&self, cwd: &Path, args: &[&str]) -> Command {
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
        command
            .current_dir(cwd)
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
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env(
                "GIT_CONFIG_GLOBAL",
                self.root.path().join("absent-global-config"),
            );
        command
    }

    fn run_at(&self, cwd: &Path, args: &[&str]) -> Output {
        let output = self.command(cwd, args).output().unwrap();
        assert!(
            output.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        output
    }

    fn run(&self, args: &[&str]) -> Output {
        self.run_at(&self.repo, args)
    }

    fn write(&self, path: &str, contents: &str) {
        fs::write(self.repo.join(path), contents).unwrap();
    }

    fn commit(&self) {
        self.run(&["add", "-A"]);
        self.run(&["commit", "-m", "fixture"]);
    }
}

#[test]
fn status_reports_unborn_rename_index_and_worktree_changes_and_detached_head() {
    let fixture = Repo::new();
    let initial = fixture.git.status(&fixture.repo).unwrap();
    assert_eq!(initial.branch.oid, Some(BranchOid::Initial));
    assert_eq!(
        initial.branch.head,
        Some(BranchHead::Named(b"main".to_vec()))
    );
    assert!(initial.entries.is_empty());

    fixture.write("old name.txt", "same content\n");
    fixture.write("tracked.txt", "old\n");
    fixture.commit();
    fixture.run(&["config", "status.renames", "true"]);
    fixture.run(&["mv", "old name.txt", "rénamed file.txt"]);
    fixture.write("tracked.txt", "staged\n");
    fixture.run(&["add", "tracked.txt"]);
    fixture.write("tracked.txt", "then edited again\n");
    fixture.write("untracked.txt", "new\n");
    let status = fixture.git.status(&fixture.repo).unwrap();
    assert!(matches!(status.branch.oid, Some(BranchOid::Commit(_))));
    assert_eq!(status.entries.len(), 3);
    assert!(status.entries.iter().any(|entry| matches!(entry,
        StatusEntry::RenamedOrCopied { change, rename }
        if rename.kind == RenameKind::Rename && rename.source == b"old name.txt"
        && rename.similarity == 100 && change.path == "rénamed file.txt".as_bytes()
    )));
    assert!(status.entries.iter().any(|entry| matches!(entry,
        StatusEntry::Ordinary { change } if change.path == b"tracked.txt"
        && change.index == ChangeCode::Modified && change.worktree == ChangeCode::Modified
    )));
    assert!(status.entries.iter().any(|entry| matches!(entry,
        StatusEntry::Untracked { path } if path == b"untracked.txt"
    )));

    fixture.commit();
    fixture.run(&["switch", "--detach"]);
    let detached = fixture.git.status(&fixture.repo).unwrap();
    assert_eq!(detached.branch.head, Some(BranchHead::Detached));
    assert!(detached.entries.is_empty());
}

#[test]
fn conflict_and_repository_errors_are_typed() {
    let fixture = Repo::new();
    assert!(matches!(
        fixture.git.status(fixture.root.path()),
        Err(GitError::NotRepository { .. })
    ));
    fixture.write("conflict.txt", "base\n");
    fixture.commit();
    fixture.run(&["switch", "-c", "side"]);
    fixture.write("conflict.txt", "side\n");
    fixture.commit();
    fixture.run(&["switch", "main"]);
    fixture.write("conflict.txt", "main\n");
    fixture.commit();
    let merge = fixture
        .command(&fixture.repo, &["merge", "side"])
        .output()
        .unwrap();
    assert_eq!(merge.status.code(), Some(1));
    let status = fixture.git.status(&fixture.repo).unwrap();
    let [StatusEntry::Unmerged { conflict }] = status.entries.as_slice() else {
        panic!("{status:?}");
    };
    assert_eq!(conflict.path, b"conflict.txt");
    assert_eq!(
        (conflict.index, conflict.worktree),
        (ChangeCode::Unmerged, ChangeCode::Unmerged)
    );
    assert_eq!(conflict.base.mode, 0o100644);
    assert_ne!(conflict.ours.oid, conflict.theirs.oid);
}

#[test]
fn lock_and_index_remain_untouched_and_writes_are_rejected() {
    let fixture = Repo::new();
    fixture.write("tracked.txt", "original\n");
    fixture.commit();
    let index = fixture.repo.join(".git/index");
    let original = fs::read(&index).unwrap();
    let modified = fs::metadata(&index).unwrap().modified().unwrap();
    let lock = index.with_extension("lock");
    fs::write(&lock, b"agent lock").unwrap();
    change_timestamp(&fixture.repo.join("tracked.txt"));
    assert!(
        fixture
            .git
            .status(&fixture.repo)
            .unwrap()
            .entries
            .is_empty()
    );
    assert_eq!(fs::read(&lock).unwrap(), b"agent lock");
    fs::remove_file(&lock).unwrap();
    assert!(
        fixture
            .git
            .status(&fixture.repo)
            .unwrap()
            .entries
            .is_empty()
    );
    assert!(!lock.exists());
    assert_eq!(fs::read(&index).unwrap(), original);
    assert_eq!(fs::metadata(&index).unwrap().modified().unwrap(), modified);

    for args in [
        &["add", "."][..],
        &["worktree", "remove", "somewhere"],
        &["status", "--verbose"],
        &["status", "--ignore-submodules=none"],
        &["-c", "core.fsmonitor=script", "status"],
    ] {
        let args: Vec<_> = args.iter().map(OsStr::new).collect();
        assert!(matches!(
            fixture.git.read(&fixture.repo, &args),
            Err(GitError::UnsupportedRead { .. })
        ));
    }
}

#[test]
fn helpers_configured_in_the_repository_are_not_run_by_status() {
    let fixture = Repo::new();
    fixture.write(
        ".gitattributes",
        "*.txt filter=MiX.ed=driver diff=fixture\n",
    );
    fixture.write(".gitignore", "*-ran\n");
    fixture.write("tracked.txt", "before\n");
    fixture.commit();
    // Include a worktree-local config file with a mixed-case subsection containing '='.
    fixture.run(&["config", "extensions.worktreeConfig", "true"]);
    fixture.run(&["config", "--worktree", "include.path", "helper-config"]);
    fixture.write(
        ".git/helper-config",
        "[filter \"MiX.ed=driver\"]\n\tclean = echo ran > filter-ran; cat\n\trequired = true\n",
    );
    fixture.write("monitor.sh", "#!/bin/sh\necho ran > monitor-ran\nexit 1\n");
    fixture.run(&["config", "core.fsmonitor", "./monitor.sh"]);
    fixture.run(&["config", "diff.external", "echo ran > diff-ran"]);
    fixture.run(&["config", "diff.fixture.textconv", "echo ran > textconv-ran"]);
    change_timestamp(&fixture.repo.join("tracked.txt"));

    let status = fixture.git.status(&fixture.repo).unwrap();
    assert!(
        !status
            .entries
            .iter()
            .any(|entry| entry.path() == b"tracked.txt"),
        "{status:?}"
    );
    for marker in ["monitor-ran", "filter-ran", "diff-ran", "textconv-ran"] {
        assert!(!fixture.repo.join(marker).exists(), "{marker}");
    }

    // Control: Git will invoke this clean filter in an ordinary status refresh.
    fixture.run(&[
        "--no-optional-locks",
        "-c",
        "core.fsmonitor=false",
        "status",
        "--porcelain=v2",
    ]);
    assert!(fixture.repo.join("filter-ran").exists());
}

#[test]
fn status_preserves_gitlink_commit_changes_without_recursing() {
    let fixture = Repo::new();
    let origin = fixture.root.path().join("sub-origin");
    fs::create_dir(&origin).unwrap();
    fixture.run_at(&origin, &["init", "--initial-branch=main"]);
    fs::write(origin.join("file.txt"), "initial\n").unwrap();
    fixture.run_at(&origin, &["add", "."]);
    fixture.run_at(&origin, &["commit", "-m", "submodule initial"]);
    fixture.run(&[
        "-c",
        "protocol.file.allow=always",
        "submodule",
        "add",
        "--",
        origin.to_str().unwrap(),
        "sub",
    ]);
    fixture.commit();

    let sub = fixture.repo.join("sub");
    fs::write(sub.join("file.txt"), "second\n").unwrap();
    fixture.run_at(&sub, &["add", "."]);
    fixture.run_at(&sub, &["commit", "-m", "submodule second"]);
    fs::write(sub.join("file.txt"), "edited\n").unwrap();
    fs::write(sub.join("new.txt"), "new\n").unwrap();
    let status = fixture.git.status(&fixture.repo).unwrap();
    let [StatusEntry::Ordinary { change }] = status.entries.as_slice() else {
        panic!("{status:?}");
    };
    assert_eq!(change.path, b"sub");
    assert_eq!(
        change.submodule,
        Some(Submodule {
            commit_changed: true,
            tracked_changes: false,
            untracked_changes: false
        })
    );
}

#[test]
fn linked_worktree_status_ignores_inherited_repo_overrides() {
    const WORKTREE: &str = "GETCONTEXT_FIXTURE_LINKED_WORKTREE";
    // Relaunch the test with a contaminated environment so parallel tests keep
    // their own process environment and the runner sees real inherited values.
    if let Some(worktree) = std::env::var_os(WORKTREE) {
        let git = Git::detect().unwrap();
        let status = git.status(Path::new(&worktree)).unwrap();
        assert_eq!(
            status.branch.head,
            Some(BranchHead::Named(b"linked".to_vec()))
        );
        assert_eq!(status.entries.len(), 1);
        assert_eq!(status.entries[0].path(), b"only-here.txt");
        let records = git
            .read(
                Path::new(&worktree),
                &[
                    OsStr::new("worktree"),
                    OsStr::new("list"),
                    OsStr::new("--porcelain"),
                    OsStr::new("-z"),
                ],
            )
            .unwrap();
        assert!(
            records
                .split(|byte| *byte == 0)
                .any(|record| record == b"branch refs/heads/linked")
        );
        return;
    }

    let fixture = Repo::new();
    fixture.write("tracked.txt", "before\n");
    fixture.commit();
    let worktree = fixture.root.path().join("linked worktree");
    fixture.run(&[
        "worktree",
        "add",
        "-b",
        "linked",
        worktree.to_str().unwrap(),
    ]);
    fs::write(worktree.join("only-here.txt"), "only in linked worktree\n").unwrap();
    let output = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "linked_worktree_status_ignores_inherited_repo_overrides",
        ])
        .env(WORKTREE, &worktree)
        .env("GIT_DIR", fixture.repo.join(".git"))
        .env("GIT_COMMON_DIR", fixture.root.path().join("nowhere"))
        .env("GIT_WORK_TREE", &fixture.repo)
        .env("GIT_INDEX_FILE", fixture.root.path().join("absent-index"))
        .env("GIT_CONFIG_COUNT", "not a valid number")
        .env("GIT_OPTIONAL_LOCKS", "1")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn parser_preserves_every_possible_non_nul_path_byte() {
    let path: Vec<_> = (1..=255).collect();
    let hash = "a".repeat(64);
    let mut bytes = format!(
        "# future.header any value\0# branch.ab +4 -8\0# stash 2\0\
        2 C. SCMU 100644 100644 100644 {hash} {hash} C81 "
    )
    .into_bytes();
    bytes.extend_from_slice(&path);
    bytes.push(0);
    let source: Vec<_> = path.iter().rev().copied().collect();
    bytes.extend_from_slice(&source);
    bytes.extend_from_slice(b"\0! ignored\0? untracked\0");

    let status = parse_status(&bytes).unwrap();
    assert_eq!(status.branch.ahead_behind, Some([4, 8]));
    assert_eq!(status.stash_count, Some(2));
    let [
        StatusEntry::RenamedOrCopied { change, rename },
        StatusEntry::Ignored { .. },
        StatusEntry::Untracked { .. },
    ] = status.entries.as_slice()
    else {
        panic!("{status:?}");
    };
    assert_eq!(change.path, path);
    assert_eq!(rename.source, source);
    assert_eq!(rename.kind, RenameKind::Copy);
    assert_eq!(rename.similarity, 81);
    assert_eq!(
        change.submodule,
        Some(Submodule {
            commit_changed: true,
            tracked_changes: true,
            untracked_changes: true
        })
    );

    // For this valid stream, every shorter prefix ending inside a record must fail.
    let source_boundary = bytes.len() - b"! ignored\0? untracked\0".len() - source.len() - 1;
    for end in 1..bytes.len() {
        if bytes[end - 1] != 0 || end == source_boundary {
            assert!(
                parse_status(&bytes[..end]).is_err(),
                "accepted offset {end}"
            );
        }
    }
}

#[test]
fn parser_rejects_invalid_metadata_and_keeps_record_offsets() {
    let prefix = b"# branch.head (detached)\0";
    for record in [
        &b"? \0"[..],
        &b"1 invalid\0"[..],
        &b"2 invalid\0"[..],
        &b"u invalid\0"[..],
        &b"# branch.ab -1 +2\0"[..],
        &b"# stash 18446744073709551616\0"[..],
        &b"x future-entry\0"[..],
    ] {
        let input = [prefix, record].concat();
        assert_eq!(parse_status(&input).unwrap_err().offset, prefix.len());
    }
    assert_eq!(
        parse_status(b"# branch.ab +? -?\0")
            .unwrap()
            .branch
            .ahead_behind,
        None
    );
}

fn change_timestamp(path: &Path) {
    File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(SystemTime::now() + Duration::from_secs(60))
        .unwrap();
}
