use super::*;
use disposition::Step;
use std::time::Duration;

struct Fixture {
    git: Git,
    dir: PathBuf,
    root: PathBuf,
    linked: PathBuf,
    now: SystemTime,
}

impl Fixture {
    fn git(&self, wd: &Path, args: &[&str]) -> String {
        let out = command(&self.git, wd)
            .env("GIT_CONFIG_GLOBAL", "NUL")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .args([
                "-c",
                "user.name=Fixture",
                "-c",
                "user.email=fixture@example.invalid",
                "-c",
                "core.autocrlf=true",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{args:?} {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    }
    fn new(cli: bool) -> Self {
        let dir = tempfile::Builder::new()
            .prefix("getcontext-linked-test-")
            .tempdir()
            .unwrap()
            .keep();
        let root = dir.join("repo");
        let linked = if cli {
            root.join(".claude/worktrees/test")
        } else {
            dir.join("other checkout")
        };
        let f = Self {
            git: Git::detect().unwrap(),
            root,
            linked,
            dir,
            now: SystemTime::now() + Duration::from_secs(90000),
        };
        f.git(&f.dir, &["init", "--template=", "-b", "main", "repo"]);
        fs::write(f.root.join(".gitignore"), b".env\n.claude/\n").unwrap();
        fs::create_dir(f.root.join("src")).unwrap();
        fs::write(f.root.join("src/a"), b"tracked\n").unwrap();
        f.git(&f.root, &["add", "."]);
        f.git(&f.root, &["commit", "-m", "first"]);
        f.git(
            &f.root,
            &[
                "worktree",
                "add",
                "-b",
                if cli { "worktree-test" } else { "topic" },
                f.linked.to_str().unwrap(),
            ],
        );
        f
    }
    fn reg(&self) -> Registration {
        registrations(&self.git, &self.root).unwrap().pop().unwrap()
    }
    fn item(&self) -> TreeItem {
        inspect_at(&self.git, &self.root, &self.reg(), self.now)
    }
    fn clean(&self) -> TreeItem {
        let item = self.item();
        assert!(item.eligible, "{}", item.reason);
        assert_eq!(item.base.as_deref(), Some("main"));
        assert!(!serde_json::to_string(&item).unwrap().contains("proof"));
        item
    }
}

#[test]
fn noncommit_in_private_history_is_never_treated_as_merged() {
    let f = Fixture::new(false);
    f.clean();
    let admin = PathBuf::from(
        f.git(&f.linked, &["rev-parse", "--absolute-git-dir"])
            .trim(),
    );
    let original = admin.join("ORIG_HEAD");
    let blob = f.git(&f.root, &["rev-parse", "HEAD:src/a"]);
    fs::write(&original, blob).unwrap();
    let eligible = f.item().eligible;
    fs::write(original, f.git(&f.root, &["rev-parse", "HEAD"])).unwrap();
    drop(f);
    assert!(!eligible);
}

#[test]
fn split_index_stays_untouched_by_cleanup_reads() {
    let f = Fixture::new(false);
    f.git(&f.linked, &["update-index", "--split-index"]);
    let admin = PathBuf::from(
        f.git(&f.linked, &["rev-parse", "--absolute-git-dir"])
            .trim(),
    );
    let shared = fs::read_dir(&admin)
        .unwrap()
        .flatten()
        .find(|e| e.file_name().to_string_lossy().starts_with("sharedindex."))
        .unwrap()
        .path();
    let old = SystemTime::now() - Duration::from_secs(172800);
    fs::File::options()
        .write(true)
        .open(&shared)
        .unwrap()
        .set_modified(old)
        .unwrap();
    let before = shared.metadata().unwrap().modified().unwrap();
    let blocked = crate::cleanup::preflight::independent_index(&admin).is_err();
    let eligible = f.item().eligible;
    let unchanged = shared.metadata().unwrap().modified().unwrap() == before;
    drop(f);
    assert!(blocked && !eligible && unchanged);
}

impl Drop for Fixture {
    fn drop(&mut self) {
        // Preserve a failed test's unexpected state for manual inspection.
        if std::thread::panicking() {
            eprintln!("Inspect fixture at {}", self.dir.display());
            return;
        }
        assert!(self.git(&self.root, &["stash", "list"]).is_empty());
        assert!(
            self.git(
                &self.root,
                &[
                    "rev-list",
                    "--reflog",
                    "--all",
                    "--not",
                    "--branches",
                    "--remotes"
                ]
            )
            .is_empty()
        );
        for reg in registrations(&self.git, &self.root).unwrap().iter().skip(1) {
            assert!(reg.path.starts_with(&self.dir));
            assert!(
                self.git(&reg.path, &["status", "--ignored", "--porcelain"])
                    .is_empty()
            );
            self.git(
                &self.root,
                &["worktree", "remove", "--", reg.path.to_str().unwrap()],
            );
            assert!(absent(&reg.path));
        }
        if self.root.join(".claude").exists() {
            fs::remove_dir(self.root.join(".claude/worktrees")).unwrap();
            fs::remove_dir(self.root.join(".claude")).unwrap();
        }
        assert!(
            self.git(&self.root, &["status", "--ignored", "--porcelain"])
                .is_empty()
        );
        fs::remove_dir_all(&self.dir).unwrap();
    }
}

#[test]
fn removes_only_merged_checkout_and_preserves_branch() {
    let f = Fixture::new(false);
    let main = registrations(&f.git, &f.root).unwrap().remove(0);
    assert!(!inspect_at(&f.git, &f.root, &main, f.now).eligible);
    fs::write(f.linked.join("src/new"), b"reviewed\n").unwrap();
    f.git(&f.linked, &["add", "src/new"]);
    f.git(&f.linked, &["commit", "-m", "reviewed"]);
    assert!(!f.item().eligible);
    f.git(&f.root, &["merge", "--ff-only", "topic"]);
    f.git(&f.root, &["commit", "--allow-empty", "-m", "later"]);
    assert!(
        !super::super::inspect(&f.git, &f.root, &f.reg())
            .unwrap()
            .eligible
    );
    let item = f.clean();
    let head = f.git(&f.root, &["rev-parse", "topic"]);
    remove_at(&f.git, &item, f.now, |_| {}).unwrap();
    assert!(absent(&f.linked));
    assert!(absent(&item.proof.as_ref().unwrap().admin));
    assert_eq!(registrations(&f.git, &f.root).unwrap().len(), 1);
    assert_eq!(head, f.git(&f.root, &["rev-parse", "topic"]));
    assert!(remove_at(&f.git, &item, f.now, |_| {}).is_err());
    f.git(
        &f.root,
        &["worktree", "add", f.linked.to_str().unwrap(), "topic"],
    );
    assert_eq!(f.git(&f.linked, &["rev-parse", "HEAD"]), head);
    assert_eq!(fs::read(f.linked.join("src/new")).unwrap(), b"reviewed\r\n");
}

#[test]
fn resolved_conflict_blocks_a_clean_checkout() {
    use std::io::Write;
    use std::process::Stdio;
    let f = Fixture::new(false);
    let before = f.clean();
    let oid = f.git(&f.linked, &["rev-parse", "HEAD:src/a"]);
    let mut cmd = command(&f.git, &f.linked)
        .args(["update-index", "--index-info"])
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = cmd.stdin.take().unwrap();
    writeln!(input, "0 {}\tsrc/a", "0".repeat(oid.trim().len())).unwrap();
    for stage in 1..=3 {
        writeln!(input, "100644 {} {stage}\tsrc/a", oid.trim()).unwrap();
    }
    drop(input);
    assert!(cmd.wait().unwrap().success());
    f.git(&f.linked, &["add", "src/a"]);
    assert!(f.git(&f.linked, &["status", "--porcelain"]).is_empty());
    assert!(f.item().reason.contains("conflict recovery"));
    assert!(remove_at(&f.git, &before, f.now, |_| {}).is_err());
    assert!(!f.git(&f.linked, &["ls-files", "--resolve-undo"]).is_empty());
    f.git(&f.linked, &["update-index", "--clear-resolve-undo"]);
    f.clean();
}

#[test]
fn claude_cli_layout_stays_protected() {
    let f = Fixture::new(true);
    let item = f.item();
    assert!(!item.eligible && item.reason.contains("Claude"));
    assert!(remove_at(&f.git, &item, f.now, |_| panic!("unexpected removal")).is_err());
    assert_eq!(f.reg().path, f.linked);
}

#[test]
fn hidden_and_late_changes_block_removal() {
    let f = Fixture::new(false);
    let item = f.clean();
    for name in [".env", "notes", "src/a:private"] {
        let file = f.linked.join(name);
        fs::write(&file, b"unique").unwrap();
        assert!(
            remove_at(&f.git, &item, f.now, |_| panic!("unexpected removal")).is_err(),
            "{name}"
        );
        assert_eq!(fs::read(&file).unwrap(), b"unique");
        fs::remove_file(file).unwrap();
    }
    let alias = f.dir.join("alias");
    fs::hard_link(f.linked.join("src/a"), &alias).unwrap();
    assert!(!f.item().eligible);
    fs::remove_file(alias).unwrap();
    f.git(&f.linked, &["update-index", "--assume-unchanged", "src/a"]);
    assert!(!f.item().eligible);
    f.git(
        &f.linked,
        &["update-index", "--no-assume-unchanged", "src/a"],
    );
    let operation = f.item().proof.unwrap().admin.join("MERGE_HEAD");
    fs::write(&operation, "unfinished").unwrap();
    assert!(!f.item().eligible);
    fs::remove_file(operation).unwrap();
    let item = f.clean();
    f.git(&f.root, &["commit", "--allow-empty", "-m", "base moved"]);
    assert!(remove_at(&f.git, &item, f.now, |_| panic!("unexpected removal")).is_err());
    f.git(&f.linked, &["commit", "--allow-empty", "-m", "unique"]);
    assert!(!f.item().eligible);
}

#[test]
fn rejects_managed_sessions() {
    for name in [
        "CLAUDE/topic",
        "worktree-test",
        "codex/topic",
        "t3code/a",
        "t3-abcdef01",
        "grok/test",
        "cursor/topic",
        "opencode/test",
        "copilot/test",
    ] {
        assert!(
            lifecycle(
                Path::new(r"C:\repo"),
                Path::new(r"C:\linked"),
                &format!("refs/heads/{name}")
            )
            .is_err()
        );
    }
    for name in [
        ".t3",
        ".codex",
        ".cursor",
        ".t3-worktrees",
        ".claude",
        ".claude-worktrees",
        ".copilot",
        ".grok",
        "opencode",
    ] {
        let path = PathBuf::from(r"C:\user")
            .join(name)
            .join("worktrees/app/checkout");
        assert!(lifecycle(Path::new(r"C:\repo"), &path, "refs/heads/topic").is_err());
    }
}

#[test]
fn refuses_same_content_replacement() {
    let f = Fixture::new(false);
    let item = f.clean();
    let file = f.linked.join("src/a");
    let contents = fs::read(&file).unwrap();
    let original = f.dir.join("saved");
    fs::rename(&file, &original).unwrap();
    fs::write(&file, &contents).unwrap();
    assert!(remove_at(&f.git, &item, f.now, |_| panic!("unexpected removal")).is_err());
    assert_eq!(fs::read(&file).unwrap(), contents);
    fs::remove_file(original).unwrap();
}

#[test]
fn rejects_dirty_staged_busy_nested_locked_and_detached_worktrees() {
    let f = Fixture::new(false);
    let reg = f.reg();
    let mut locked = reg.clone();
    locked.locked = true;
    assert!(!inspect_at(&f.git, &f.root, &locked, f.now).eligible);
    let nested = f.linked.join("src/.git");
    fs::create_dir(&nested).unwrap();
    assert!(!f.item().eligible);
    fs::remove_dir(nested).unwrap();
    let saved = f.dir.join("saved-src");
    let original = f.linked.join("src");
    fs::rename(&original, &saved).unwrap();
    match std::os::windows::fs::symlink_dir(&saved, &original) {
        Ok(()) => {
            let eligible = f.item().eligible;
            fs::remove_dir(&original).unwrap();
            assert!(!eligible);
            assert_eq!(fs::read(saved.join("a")).unwrap(), b"tracked\r\n");
        }
        Err(e) if e.raw_os_error() == Some(1314) => (), // Developer Mode is optional
        Err(e) => panic!("{e}"),
    }
    fs::rename(saved, original).unwrap();
    let path = f.linked.join("src/a");
    let writer = File::options().write(true).open(&path).unwrap();
    assert!(!f.item().eligible);
    drop(writer);
    let contents = fs::read(&path).unwrap();
    fs::write(&path, b"changed\n").unwrap();
    assert!(!f.item().eligible);
    f.git(&f.linked, &["add", "src/a"]);
    fs::write(&path, contents).unwrap();
    assert!(!f.item().eligible);
    f.git(&f.linked, &["add", "src/a"]);
    f.git(&f.linked, &["switch", "--detach"]);
    assert!(!f.item().eligible);
}

#[test]
fn requires_one_unambiguous_base_and_a_nonpermanent_topic() {
    let f = Fixture::new(false);
    let item = f.clean();
    f.git(&f.root, &["branch", "trunk"]);
    assert!(!f.item().eligible);
    assert!(remove_at(&f.git, &item, f.now, |_| panic!("unexpected removal")).is_err());
    f.git(&f.root, &["branch", "-m", "trunk", "other"]);
    f.git(
        &f.root,
        &["update-ref", "refs/remotes/upstream/other", "main"],
    );
    f.git(
        &f.root,
        &[
            "symbolic-ref",
            "refs/remotes/upstream/HEAD",
            "refs/remotes/upstream/other",
        ],
    );
    assert!(!f.item().eligible);
    f.git(
        &f.root,
        &["update-ref", "refs/remotes/upstream/main", "main"],
    );
    f.git(
        &f.root,
        &[
            "symbolic-ref",
            "refs/remotes/upstream/HEAD",
            "refs/remotes/upstream/main",
        ],
    );
    f.clean();
    f.git(&f.linked, &["branch", "-m", "release/next"]);
    assert!(!f.item().eligible);
    for name in [
        "Main",
        "develop",
        "staging",
        "production",
        "stable",
        "backup/saved",
    ] {
        assert!(lifecycle(&f.root, &f.linked, &format!("refs/heads/{name}")).is_err());
    }
    assert!(base_ref("refs/heads/develop 123 \n").is_err());
}

#[test]
fn refuses_swaps_and_content_changes_between_proof_and_exclusive_opens() {
    let f = Fixture::new(false);
    let file = f.linked.join("src/a");
    let contents = fs::read(&file).unwrap();
    let item = f.clean();
    let scratch = f.dir.join("scratch");
    fs::create_dir(&scratch).unwrap();
    let saved = scratch.join("saved");
    let result = remove_at(&f.git, &item, f.now, |step| {
        if step == Step::Reopen {
            fs::rename(&file, &saved).unwrap();
            fs::write(&file, "unique").unwrap();
        }
    });
    assert!(result.is_err());
    assert_eq!(fs::read(&file).unwrap(), b"unique");
    fs::remove_file(&file).unwrap();
    fs::rename(&saved, &file).unwrap();
    let item = f.clean();
    let time = fs::metadata(&file).unwrap().modified().unwrap();
    let result = remove_at(&f.git, &item, f.now, |step| {
        if step == Step::Reopen {
            fs::write(&file, b"changed\r\n").unwrap();
            File::options()
                .write(true)
                .open(&file)
                .unwrap()
                .set_modified(time)
                .unwrap();
        }
    });
    assert!(result.is_err());
    assert_eq!(fs::read(&file).unwrap(), b"changed\r\n");
    fs::write(&file, contents).unwrap();
}

#[test]
fn exclusive_handles_block_writes_and_renames_and_keep_a_late_lock() {
    let f = Fixture::new(false);
    let item = f.clean();
    let proof = item.proof.as_ref().unwrap();
    let lock = proof.admin.join("index.lock");
    let scratch = f.dir.join("scratch");
    fs::create_dir(&scratch).unwrap();
    let result = remove_at(&f.git, &item, f.now, |step| {
        if step == Step::Prepared {
            for path in [
                f.linked.join("src/a"),
                f.linked.join(".git"),
                proof.admin.join("HEAD"),
                proof.admin.join("index"),
                proof.admin.join("gitdir"),
                f.root.join(".git/refs/heads/topic"),
            ] {
                assert!(fs::write(&path, "changed").is_err());
                assert!(fs::rename(&path, scratch.join("saved")).is_err());
            }
            for path in [&f.linked, &proof.admin, &f.linked.join("src")] {
                assert!(fs::rename(path, scratch.join("saved")).is_err());
            }
            fs::write(&lock, "unique").unwrap();
        }
    });
    assert!(result.is_err());
    assert_eq!(fs::read(&lock).unwrap(), b"unique");
    assert_eq!(fs::read(f.linked.join("src/a")).unwrap(), b"tracked\r\n");
    assert_eq!(f.reg(), proof.registration);
    fs::remove_file(lock).unwrap();
}

#[test]
fn ignored_file_after_last_empty_check_stops_directory_disposition() {
    let f = Fixture::new(false);
    let item = f.clean();
    let src = f.linked.join("src");
    let extra = src.join(".env");
    let result = remove_at(&f.git, &item, f.now, |step| {
        if step == Step::BeforeDisposition(&src) {
            fs::write(&extra, "unique").unwrap();
        }
    });
    let error = result.unwrap_err();
    assert!(
        error.contains("Removal incomplete") && error.contains("Windows refused"),
        "{error}"
    );
    assert_eq!(fs::read(&extra).unwrap(), b"unique");
    assert_eq!(f.reg(), item.proof.unwrap().registration);
    assert!(absent(&src.join("a")));
    fs::remove_file(extra).unwrap();
    f.git(&f.linked, &["restore", "src/a"]);
}

#[test]
fn recreated_name_is_never_retried() {
    let f = Fixture::new(false);
    let item = f.clean();
    let file = f.linked.join("src/a");
    let result = remove_at(&f.git, &item, f.now, |step| {
        if step == Step::Removed(&file) {
            fs::write(&file, "replacement").unwrap();
        }
    });
    assert!(result.unwrap_err().contains("Removal incomplete"));
    assert_eq!(fs::read(&file).unwrap(), b"replacement");
    assert_eq!(f.reg(), item.proof.unwrap().registration);
    f.git(&f.linked, &["restore", "src/a"]);
}

#[test]
fn late_junction_is_not_followed_or_unlinked() {
    let f = Fixture::new(false);
    let item = f.clean();
    let saved = f.dir.join("precious");
    fs::create_dir(&saved).unwrap();
    fs::write(saved.join("secret"), "unique").unwrap();
    let src = f.linked.join("src");
    let link = src.join("alias");
    let result = remove_at(&f.git, &item, f.now, |step| {
        if step == Step::BeforeDisposition(&src) {
            let out = Command::new("cmd.exe")
                .args([
                    "/d",
                    "/c",
                    "mklink",
                    "/J",
                    r"other checkout\src\alias",
                    "precious",
                ])
                .current_dir(&f.dir)
                .output()
                .unwrap();
            assert!(out.status.success(), "{out:?}");
        }
    });
    assert!(result.is_err());
    assert_eq!(fs::read(link.join("secret")).unwrap(), b"unique");
    fs::remove_dir(&link).unwrap();
    assert_eq!(fs::read(saved.join("secret")).unwrap(), b"unique");
    fs::remove_file(saved.join("secret")).unwrap();
    fs::remove_dir(saved).unwrap();
    f.git(&f.linked, &["restore", "src/a"]);
}

#[test]
fn late_admin_lock_keeps_the_registration_metadata_after_checkout_removal() {
    let f = Fixture::new(false);
    let item = f.clean();
    let proof = item.proof.as_ref().unwrap();
    let pointer = fs::read(f.linked.join(".git")).unwrap();
    let lock = proof.admin.join("HEAD.lock");
    let result = remove_at(&f.git, &item, f.now, |step| {
        if step == Step::Removed(&f.linked) {
            fs::write(&lock, "unique").unwrap();
        }
    });
    let error = result.unwrap_err();
    assert!(
        error.contains("Folder gone: true") && error.contains("Metadata gone: false"),
        "{error}"
    );
    assert_eq!(fs::read(&lock).unwrap(), b"unique");
    assert_eq!(
        fs::read(proof.admin.join("HEAD")).unwrap(),
        b"ref: refs/heads/topic\n"
    );
    assert!(proof.admin.join("gitdir").is_file());
    // Restore only this synthetic fixture for ordinary git worktree remove.
    fs::remove_file(lock).unwrap();
    fs::create_dir(&f.linked).unwrap();
    fs::write(f.linked.join(".git"), pointer).unwrap();
    assert_eq!(f.reg(), proof.registration);
    f.git(&f.linked, &["restore", "."]);
}

#[test]
fn new_admin_data_after_the_last_empty_check_is_never_removed() {
    let f = Fixture::new(false);
    let item = f.clean();
    let admin = &item.proof.as_ref().unwrap().admin;
    let extra = admin.join("private");
    let result = remove_at(&f.git, &item, f.now, |step| {
        if step == Step::BeforeDisposition(admin) {
            fs::write(&extra, "unique").unwrap();
        }
    });
    assert!(result.unwrap_err().contains("Windows refused"));
    assert_eq!(fs::read(&extra).unwrap(), b"unique");
    assert_eq!(
        f.git(&f.root, &["rev-parse", "topic"]),
        f.git(&f.root, &["rev-parse", "main"])
    );
    fs::remove_file(extra).unwrap();
    fs::remove_dir(admin).unwrap();
}

#[test]
fn late_stream_is_blocked_or_preserved_after_hashing() {
    let f = Fixture::new(false);
    let item = f.clean();
    let file = f.linked.join("src/a");
    let stream = f.linked.join("src/a:private");
    let mut written = None;
    let result = remove_at(&f.git, &item, f.now, |step| {
        if step == Step::BeforeDisposition(&file) {
            written = Some(fs::write(&stream, b"unique").is_ok());
        }
    });
    if written.unwrap() {
        assert!(result.is_err());
        assert_eq!(fs::read(&stream).unwrap(), b"unique");
        assert_eq!(fs::read(file).unwrap(), b"tracked\r\n");
        fs::remove_file(stream).unwrap();
    } else {
        result.unwrap();
    }
}

#[test]
fn replaced_admin_file_after_git_checks_vetoes_all_deletion() {
    let f = Fixture::new(false);
    let item = f.clean();
    let admin = &item.proof.as_ref().unwrap().admin;
    let index = admin.join("index");
    let saved = admin.join("saved");
    let result = remove_at(&f.git, &item, f.now, |step| {
        if step == Step::Reopen {
            fs::rename(&index, &saved).unwrap();
            fs::write(&index, b"new index").unwrap();
        }
    });
    assert!(result.is_err());
    assert_eq!(fs::read(&index).unwrap(), b"new index");
    assert_eq!(fs::read(f.linked.join("src/a")).unwrap(), b"tracked\r\n");
    fs::remove_file(&index).unwrap();
    fs::rename(saved, index).unwrap();
}
