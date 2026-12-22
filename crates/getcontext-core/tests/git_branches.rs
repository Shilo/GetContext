use getcontext_core::git::Git;
use getcontext_core::git::branches::{BranchError, DeletedBranch, Seen};
use getcontext_core::git::write::{CheckoutState, HeadState, WriteError};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use tempfile::TempDir;

struct Fixture {
    git: Git,
    sandbox: TempDir,
    root: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let sandbox = TempDir::new().unwrap();
        let root = sandbox.path().join("checkout");
        fs::create_dir(&root).unwrap();
        let fixture = Self {
            git: Git::detect().unwrap(),
            sandbox,
            root,
        };
        fixture.run(&["init", "--initial-branch=main", "--template="]);
        for (key, value) in [
            ("user.name", "Fixture"),
            ("user.email", "fixture@example.invalid"),
            ("commit.gpgsign", "false"),
            ("core.autocrlf", "false"),
        ] {
            fixture.run(&["config", key, value]);
        }
        fixture
    }

    fn with_commit() -> Self {
        let fixture = Self::new();
        fixture.commit("file.txt", "one\n");
        fixture
    }

    fn command(&self, cwd: &Path, args: &[&str]) -> Command {
        let mut command = Command::new(self.git.executable());
        for (key, _) in std::env::vars_os() {
            if key.to_string_lossy().to_uppercase().starts_with("GIT_") {
                command.env_remove(key);
            }
        }
        command.current_dir(cwd).args(args);
        command
    }

    fn run_in(&self, cwd: &Path, args: &[&str]) -> String {
        let output = self.command(cwd, args).output().unwrap();
        assert!(
            output.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    }

    fn run(&self, args: &[&str]) -> String {
        self.run_in(&self.root, args)
    }

    fn write(&self, path: &str, content: &str) {
        let path = self.root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.root.join(path)).unwrap()
    }

    fn commit(&self, path: &str, content: &str) -> String {
        self.write(path, content);
        self.run(&["add", "-f", path]);
        self.run(&["commit", "-m", content.trim()]);
        self.run(&["rev-parse", "HEAD"])
    }

    fn state(&self) -> CheckoutState {
        self.git.checkout_state(&self.root).unwrap()
    }

    fn worktree(&self, branch: &str) -> PathBuf {
        let path = self.sandbox.path().join(branch.replace('/', "-"));
        self.run(&["worktree", "add", "-b", branch, path.to_str().unwrap()]);
        path
    }

    fn hook(&self, name: &str, script: &str) {
        let path = self.root.join(".git/hooks").join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
}

fn refusal<T: std::fmt::Debug>(result: Result<T, BranchError>) -> String {
    match result {
        Err(BranchError::Refused(message)) => message,
        other => panic!("{other:?}"),
    }
}

#[test]
fn lists_local_and_remote_only_branches_with_their_places() {
    let fixture = Fixture::with_commit();
    let remote = fixture.sandbox.path().join("remote.git");
    fixture.run(&["init", "--bare", "-b", "main", remote.to_str().unwrap()]);
    fixture.run(&["remote", "add", "origin", remote.to_str().unwrap()]);
    fixture.run(&["remote", "add", "team/fork", remote.to_str().unwrap()]);
    for branch in ["feat/one", "gone", "only-remote"] {
        fixture.run(&["branch", branch]);
    }
    fixture.run(&["push", "-q", "-u", "origin", "--all"]);
    fixture.run(&["remote", "set-head", "origin", "main"]);
    fixture.run(&["branch", "-D", "only-remote"]);
    fixture.run(&["push", "-q", "origin", ":gone"]);
    fixture.run(&["fetch", "-q", "team/fork"]);
    fixture.run(&["commit", "--allow-empty", "-m", "ahead ü"]);
    let tree = fixture.worktree("agent/x");

    let list = fixture.git.branches(&fixture.root).unwrap();
    assert_eq!(list.current.as_deref(), Some("main"));
    assert_eq!(list.base.as_deref(), Some("main"));
    assert!(!list.truncated);
    let named = |name: &str| {
        list.local
            .iter()
            .find(|branch| branch.name == name)
            .unwrap()
    };
    let main = named("main");
    assert_eq!(
        (main.upstream.as_deref(), main.ahead, main.behind),
        (Some("origin/main"), 1, 0)
    );
    assert_eq!(main.subject, "ahead ü");
    assert_eq!(main.oid, fixture.run(&["rev-parse", "HEAD"]));
    assert!(main.committed_at > 1_600_000_000);
    let place = |name| fs::canonicalize(named(name).checkout_path.as_ref().unwrap()).unwrap();
    assert_eq!(place("main"), fs::canonicalize(&fixture.root).unwrap());
    assert_eq!(place("agent/x"), fs::canonicalize(&tree).unwrap());
    assert!(!main.checkout_path.as_ref().unwrap().contains('/') || cfg!(unix));
    assert!(named("gone").upstream_gone && !main.upstream_gone);
    assert_eq!(named("feat/one").checkout_path, None);
    assert_eq!(named("agent/x").upstream, None);
    let mut remotes: Vec<_> = list
        .remote
        .iter()
        .map(|branch| (branch.remote.as_str(), branch.name.as_str()))
        .collect();
    remotes.sort_unstable();
    assert_eq!(
        remotes,
        [("origin", "only-remote"), ("team/fork", "only-remote")]
    );

    let unborn = Fixture::new();
    let list = unborn.git.branches(&unborn.root).unwrap();
    assert_eq!(list.current.as_deref(), Some("main"));
    assert!(list.local.is_empty() && list.base.is_none());
    fixture.run(&["switch", "-q", "--detach"]);
    assert_eq!(fixture.git.branches(&fixture.root).unwrap().current, None);
}

#[test]
fn what_the_user_saw_must_still_be_true() {
    let fixture = Fixture::with_commit();
    let head = fixture.run(&["rev-parse", "HEAD"]);
    let seen = |head: Option<&str>, branch: Option<&str>| {
        fixture.git.seen_state(
            &fixture.root,
            &Seen {
                head: head.map(str::to_owned),
                branch: branch.map(str::to_owned),
            },
        )
    };
    assert!(seen(Some(&head), Some("main")).is_ok());
    for (head, branch) in [
        (Some(head.as_str()), None),
        (Some(head.as_str()), Some("other")),
        (None, Some("main")),
        (Some("1234"), Some("main")),
    ] {
        assert_eq!(seen(head, branch), Err(WriteError::CheckoutChanged));
    }
    fixture.run(&["switch", "-q", "--detach"]);
    assert!(seen(Some(&head), None).is_ok());
}

#[test]
fn switching_carries_changes_or_names_what_blocks_it() {
    let fixture = Fixture::with_commit();
    fixture.commit("other.txt", "base\n");
    fixture.run(&["switch", "-q", "-c", "side"]);
    fixture.commit("other.txt", "side\n");
    fixture.commit("new.txt", "tracked there\n");
    fixture.commit("dir/deep.txt", "deep\n");
    fixture.run(&["switch", "-q", "main"]);

    // Files that both branches have alike travel along, staged state too.
    fixture.write("file.txt", "staged\n");
    fixture.run(&["add", "file.txt"]);
    fixture.write("file.txt", "edited\n");
    fixture.write("free.txt", "untracked\n");
    let status = fixture.run(&["status", "--porcelain"]);
    fixture.git.switch_branch(&fixture.state(), "side").unwrap();
    assert_eq!(fixture.run(&["branch", "--show-current"]), "side");
    assert_eq!(fixture.run(&["status", "--porcelain"]), status);
    fixture.git.switch_branch(&fixture.state(), "main").unwrap();

    fixture.write("other.txt", "mine\n");
    fixture.write("new.txt", "mine too\n");
    fixture.write("dir", "a file\n");
    let before = fixture.run(&["status", "--porcelain"]);
    let state = fixture.state();
    assert_eq!(
        fixture.git.switch_branch(&state, "side"),
        Err(BranchError::Blocked {
            files: vec!["dir".into(), "new.txt".into(), "other.txt".into()]
        })
    );
    assert_eq!(fixture.run(&["status", "--porcelain"]), before);
    assert_eq!(fixture.state(), state);
    assert_eq!(fixture.read("other.txt"), "mine\n");
}

/// Git's default overwrites ignored files on a switch without a word.
#[test]
fn switching_never_overwrites_an_ignored_file() {
    let fixture = Fixture::with_commit();
    fixture.run(&["switch", "-q", "-c", "side"]);
    fixture.commit("local.env", "theirs\n");
    fixture.run(&["switch", "-q", "main"]);
    fixture.commit(".gitignore", "local.env\n");
    fixture.write("local.env", "SECRET\n");
    let message = refusal(fixture.git.switch_branch(&fixture.state(), "side"));
    assert!(message.contains("local.env") && message.contains("Nothing changed"));
    assert_eq!(fixture.read("local.env"), "SECRET\n");
    assert_eq!(fixture.run(&["branch", "--show-current"]), "main");
}

#[test]
fn switching_refuses_missing_and_checked_out_branches_and_stale_views() {
    let fixture = Fixture::with_commit();
    let tree = fixture.worktree("agent");
    let state = fixture.state();
    let message = refusal(fixture.git.switch_branch(&state, "agent"));
    assert!(message.starts_with("agent is checked out in "), "{message}");
    fs::remove_dir_all(tree).unwrap();
    assert!(refusal(fixture.git.switch_branch(&state, "agent")).contains("is gone"));
    assert!(refusal(fixture.git.switch_branch(&state, "nope")).contains("no branch named nope"));
    // Never read as an option or an expression.
    assert!(refusal(fixture.git.switch_branch(&state, "-")).contains("no branch named -"));
    assert_eq!(fixture.git.switch_branch(&state, "main"), Ok(()));

    fixture.run(&["branch", "next"]);
    fixture.commit("file.txt", "two\n");
    assert_eq!(
        fixture.git.switch_branch(&state, "next"),
        Err(WriteError::CheckoutChanged.into())
    );
    let lock = fixture.root.join(".git/index.lock");
    fs::write(&lock, "").unwrap();
    assert!(matches!(
        fixture.git.switch_branch(&fixture.state(), "next"),
        Err(BranchError::Write(WriteError::Locked { path: Some(_) }))
    ));
    assert!(lock.exists());
}

#[test]
fn switching_runs_hooks_and_a_failing_one_does_not_undo_it() {
    let fixture = Fixture::with_commit();
    fixture.run(&["branch", "next"]);
    fixture.hook("post-checkout", "echo ran >> ../hook.log\nexit 1");
    assert_eq!(fixture.git.switch_branch(&fixture.state(), "next"), Ok(()));
    assert_eq!(fixture.run(&["branch", "--show-current"]), "next");
    let log = fs::read_to_string(fixture.sandbox.path().join("hook.log")).unwrap();
    assert_eq!(log, "ran\n");
}

#[cfg(windows)]
#[test]
fn a_file_another_program_holds_open_is_reported() {
    use std::os::windows::fs::OpenOptionsExt;
    let fixture = Fixture::with_commit();
    fixture.run(&["switch", "-q", "-c", "side"]);
    fixture.commit("file.txt", "side\n");
    fixture.run(&["switch", "-q", "main"]);
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(3)
        .open(fixture.root.join("file.txt"))
        .unwrap();
    let message = refusal(fixture.git.switch_branch(&fixture.state(), "side"));
    drop(held);
    assert!(
        message.starts_with("You are on side now") && message.contains("file.txt"),
        "{message}"
    );
}

#[test]
fn sparse_checkouts_and_submodules_stay_as_they_are() {
    let fixture = Fixture::with_commit();
    fixture.commit("in/a.txt", "a\n");
    fixture.commit("out/b.txt", "b\n");
    let module = fixture.sandbox.path().join("module");
    fs::create_dir(&module).unwrap();
    fixture.run_in(&module, &["init", "-q", "-b", "main"]);
    let identity = ["-c", "user.name=x", "-c", "user.email=x@example.invalid"];
    let commit = |message| {
        let args = [
            &identity[..],
            &["commit", "-q", "--allow-empty", "-m", message],
        ]
        .concat();
        fixture.run_in(&module, &args);
        fixture.run_in(&module, &["rev-parse", "HEAD"])
    };
    let first = commit("m1");
    fixture.run(&[
        "-c",
        "protocol.file.allow=always",
        "submodule",
        "--quiet",
        "add",
        module.to_str().unwrap(),
        "module",
    ]);
    fixture.run(&["commit", "-qm", "module"]);
    fixture.run(&["switch", "-q", "-c", "side"]);
    let second = commit("m2");
    fixture.run(&[
        "update-index",
        "--cacheinfo",
        &format!("160000,{second},module"),
    ]);
    fixture.run(&["commit", "-qm", "move module"]);
    fixture.run(&["switch", "-q", "main"]);
    fixture.run(&["config", "submodule.recurse", "true"]);
    fixture.run(&["sparse-checkout", "set", "in"]);
    assert!(!fixture.root.join("out").exists());

    fixture.git.switch_branch(&fixture.state(), "side").unwrap();
    assert!(!fixture.root.join("out").exists());
    let module = fixture.root.join("module");
    assert_eq!(fixture.run_in(&module, &["rev-parse", "HEAD"]), first);
}

#[test]
fn creates_branches_from_everywhere_and_never_with_an_upstream() {
    let fixture = Fixture::new();
    let create = |name: &str, start: Option<&str>, switch: bool| {
        fixture
            .git
            .create_branch(&fixture.state(), name, start, switch)
    };
    // Unborn, with a staged file.
    fixture.write("file.txt", "one\n");
    fixture.run(&["add", "file.txt"]);
    assert_eq!(create("first", None, true), Ok(()));
    assert_eq!(fixture.run(&["status", "--porcelain"]), "A  file.txt");
    assert_eq!(
        create("second", None, false),
        Err(WriteError::UnbornBranch.into())
    );
    fixture.run(&["commit", "-qm", "one"]);
    let first = fixture.run(&["rev-parse", "HEAD"]);
    let second = fixture.commit("file.txt", "two\n");

    // Detached, as Codex leaves its worktrees, with changes.
    fixture.run(&["switch", "-q", "--detach"]);
    fixture.write("file.txt", "mine\n");
    fixture.write("new.txt", "new\n");
    fixture.run(&["config", "branch.autoSetupMerge", "always"]);
    // A branch deleted without Git's own cleanup leaves its settings.
    fixture.run(&["config", "branch.topic.remote", "origin"]);
    fixture.run(&["config", "branch.topic.merge", "refs/heads/other"]);
    assert_eq!(create("topic", None, true), Ok(()));
    assert_eq!(
        fixture.state().head,
        HeadState::Branch {
            name: b"refs/heads/topic".to_vec(),
            oid: second.clone()
        }
    );
    assert_eq!(
        fixture.run(&["status", "--porcelain"]),
        "M file.txt\n?? new.txt"
    );
    assert_eq!(
        fixture.run(&["for-each-ref", "--format=%(upstream)", "refs/heads/topic"]),
        ""
    );

    // From an older commit: without a switch always, with one only when the
    // changes fit.
    assert_eq!(create("old", Some(&first), false), Ok(()));
    assert_eq!(fixture.run(&["rev-parse", "old"]), first);
    assert_eq!(
        create("older", Some(&first), true),
        Err(BranchError::Blocked {
            files: vec!["file.txt".into()]
        })
    );
    assert_eq!(fixture.run(&["branch", "--list", "older"]), "");
    for start in ["main", "HEAD~1", "--orphan", &"0".repeat(40)] {
        assert!(refusal(create("x", Some(start), true)).contains("not in the repository"));
    }
    assert!(refusal(create("old", None, true)).contains("already exists"));
}

#[test]
fn checks_out_a_remote_branch_under_its_own_name() {
    let fixture = Fixture::with_commit();
    let remote = fixture.sandbox.path().join("remote.git");
    fixture.run(&["init", "--bare", "-b", "main", remote.to_str().unwrap()]);
    fixture.run(&["remote", "add", "origin", remote.to_str().unwrap()]);
    fixture.run(&["push", "-q", "origin", "main:feat/x"]);
    fixture.run(&["fetch", "-q"]);
    fixture.write("new.txt", "mine\n");
    let check_out = |name| {
        fixture
            .git
            .check_out_remote_branch(&fixture.state(), "origin", name)
    };
    assert_eq!(check_out("feat/x"), Ok(()));
    assert_eq!(
        fixture.run(&["rev-parse", "--abbrev-ref", "@{upstream}"]),
        "origin/feat/x"
    );
    assert_eq!(fixture.read("new.txt"), "mine\n");
    assert!(refusal(check_out("feat/x")).contains("already exists"));
    assert!(refusal(check_out("nope")).contains("Fetch and try again"));
}

#[test]
fn renames_with_settings_and_changed_case() {
    let fixture = Fixture::with_commit();
    let rename = |from, to| fixture.git.rename_branch(&fixture.state(), from, to);
    fixture.run(&["branch", "Topic"]);
    fixture.run(&["config", "branch.Topic.description", "about"]);
    assert_eq!(rename("Topic", "topic"), Ok(()));
    assert_eq!(fixture.run(&["branch", "--list", "[Tt]opic"]), "topic");
    assert_eq!(
        fixture.run(&["config", "branch.topic.description"]),
        "about"
    );
    fixture.run(&["pack-refs", "--all"]);
    assert_eq!(rename("topic", "TOPIC"), Ok(()));
    assert_eq!(rename("TOPIC", "TOPIC/sub"), Ok(()));
    assert_eq!(rename("TOPIC/sub", "topic"), Ok(()));
    // The current one, and one without commits.
    assert_eq!(rename("main", "Main"), Ok(()));
    assert_eq!(fixture.run(&["symbolic-ref", "HEAD"]), "refs/heads/Main");
    let unborn = Fixture::new();
    unborn
        .git
        .rename_branch(&unborn.state(), "main", "trunk")
        .unwrap();
    assert_eq!(unborn.run(&["symbolic-ref", "HEAD"]), "refs/heads/trunk");

    fixture.worktree("agent");
    assert!(refusal(rename("agent", "other")).contains("checked out in"));
    assert!(refusal(rename("nope", "other")).contains("no branch named nope"));
    assert!(refusal(rename("topic", "agent")).contains("already exists"));
}

#[test]
fn explains_names_that_cannot_be_used() {
    let fixture = Fixture::with_commit();
    fixture.run(&["branch", "feat"]);
    fixture.run(&["branch", "fix/one"]);
    let problem = |name: &str| fixture.git.check_branch_name(&fixture.root, name).unwrap();
    for name in ["ok", "fix/two", "feature", "ünïcode", "a#b", "fix-one"] {
        assert_eq!(problem(name), None, "{name}");
    }
    for (name, reason) in [
        ("", "Enter a name"),
        ("a b", "does not allow"),
        ("a..b", "does not allow"),
        ("-x", "does not allow"),
        ("HEAD", "does not allow"),
        ("@{-1}", "does not allow"),
        ("x.lock", "does not allow"),
        ("a\nb", "does not allow"),
        ("feat", "already exists"),
        ("feat/x", "cannot have both"),
        ("fix", "cannot have both"),
    ] {
        let found = problem(name).unwrap_or_default();
        assert!(found.contains(reason), "{name:?}: {found}");
    }
    #[cfg(windows)]
    for (name, reason) in [
        ("FEAT", "only in case"),
        ("Feat/x", "cannot have both"),
        ("Fix/two", "same capital letters"),
        ("con", "Windows cannot store"),
        ("a/nul.x", "Windows cannot store"),
        ("a|b", "Windows cannot store"),
    ] {
        let found = problem(name).unwrap_or_default();
        assert!(found.contains(reason), "{name:?}: {found}");
    }
}

#[test]
fn deletes_and_restores_branches() {
    let fixture = Fixture::with_commit();
    let base = fixture.run(&["rev-parse", "HEAD"]);
    let delete =
        |name: &str, oid: &str, force| fixture.git.delete_branch(&fixture.root, name, oid, force);
    fixture.run(&["branch", "merged"]);
    fixture.run(&["config", "branch.merged.description", "one\ntwo"]);
    fixture.run(&["config", "branch.merged.x.description", "of merged.x"]);
    let deleted = delete("merged", &base, false).unwrap();
    assert_eq!(
        deleted,
        DeletedBranch {
            name: "merged".into(),
            oid: base.clone(),
            settings: vec![("branch.merged.description".into(), "one\ntwo".into())]
        }
    );
    assert_eq!(fixture.run(&["branch", "--list", "merged"]), "");
    fixture.git.restore_branch(&fixture.root, &deleted).unwrap();
    assert_eq!(fixture.run(&["rev-parse", "merged"]), base);
    assert_eq!(
        fixture.run(&["config", "branch.merged.description"]),
        "one\ntwo"
    );
    assert!(refusal(fixture.git.restore_branch(&fixture.root, &deleted)).contains("exists"));

    fixture.run(&["switch", "-q", "-c", "work"]);
    let commits: Vec<_> = (0..22)
        .map(|index| fixture.commit("file.txt", &format!("work {index}")))
        .collect();
    let tip = commits.last().unwrap();
    assert!(refusal(delete("work", tip, true)).contains("branch you are on"));
    fixture.run(&["switch", "-q", "main"]);
    let Err(BranchError::Unmerged { commits, more, .. }) = delete("work", tip, false) else {
        panic!("must list the commits");
    };
    assert_eq!((commits.len(), more), (20, true));
    assert_eq!(
        (&commits[0].oid, commits[0].subject.as_str()),
        (tip, "work 21")
    );
    // On any other branch, the commits are safe.
    fixture.run(&["branch", "work2", "work"]);
    assert!(delete("work", tip, false).is_ok());
    assert!(refusal(delete("work2", &base, true)).contains("new commits since"));
    let deleted = delete("work2", tip, true).unwrap();
    fixture.git.restore_branch(&fixture.root, &deleted).unwrap();
    assert_eq!(&fixture.run(&["rev-parse", "work2"]), tip);

    fixture.worktree("agent");
    assert!(refusal(delete("agent", &base, true)).contains("checked out in"));
    assert!(refusal(delete("nope", &base, true)).contains("no branch named"));
}

/// 300 branches, up to 39 commits behind their upstreams, and 90 worktrees.
/// Run it alone, with --nocapture, on an idle PC.
#[test]
#[ignore = "a measurement: builds a large repository"]
fn lists_a_large_repository_quickly() {
    let fixture = Fixture::with_commit();
    let mut import = String::new();
    for index in 0..3000 {
        import.push_str(&format!(
            "commit refs/heads/main\nmark :{}\ncommitter F <f@example.invalid> {} +0000\ndata 2\nc\n{}\n",
            index + 1,
            1_700_000_000 + index,
            if index == 0 { "from refs/heads/main^0\n" } else { "" }
        ));
    }
    for index in 0..300 {
        import.push_str(&format!(
            "reset refs/remotes/origin/b{index}\nfrom :{}\n\nreset refs/heads/b{index}\nfrom :{}\n\n",
            1000 + index * 3 + index % 40,
            1000 + index * 3
        ));
    }
    let mut child = fixture
        .command(&fixture.root, &["fast-import", "--quiet", "--force"])
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(import.as_bytes())
        .unwrap();
    assert!(child.wait().unwrap().success());
    let mut config = String::from(
        "[remote \"origin\"]\n\turl = x\n\tfetch = +refs/heads/*:refs/remotes/origin/*\n",
    );
    for index in 0..300 {
        config.push_str(&format!(
            "[branch \"b{index}\"]\n\tremote = origin\n\tmerge = refs/heads/b{index}\n"
        ));
    }
    let path = fixture.root.join(".git/config");
    let old = fs::read_to_string(&path).unwrap();
    fs::write(path, old + &config).unwrap();
    fixture.run(&["reset", "-q", "--hard"]);
    for index in 0..90 {
        let path = fixture.sandbox.path().join(format!("t{index}"));
        fixture.run(&[
            "worktree",
            "add",
            "-q",
            path.to_str().unwrap(),
            &format!("b{index}"),
        ]);
    }
    let median = |action: &dyn Fn()| {
        let mut times: Vec<Duration> = (0..9)
            .map(|_| {
                let started = Instant::now();
                action();
                started.elapsed()
            })
            .collect();
        times.sort();
        times[4]
    };
    let list = || {
        let list = fixture.git.branches(&fixture.root).unwrap();
        assert_eq!(list.local.len(), 301);
        assert!(list.local.iter().any(|branch| branch.behind > 0));
        assert_eq!(
            list.local
                .iter()
                .filter(|branch| branch.checkout_path.is_some())
                .count(),
            91
        );
    };
    let loose = median(&list);
    fixture.run(&["pack-refs", "--all"]);
    println!(
        "branches: {loose:?} with loose refs, {:?} packed; starting Git takes {:?}",
        median(&list),
        median(&|| {
            fixture.run(&["--version"]);
        })
    );
}

/// Only a repository made by hand can hold such a name.
#[test]
fn a_branch_name_is_never_read_as_an_option() {
    let fixture = Fixture::with_commit();
    fixture.run(&["switch", "-qc", "victim"]);
    let victim = fixture.commit("work.txt", "work\n");
    fixture.run(&["switch", "-q", "main"]);
    let name = "--force-create=victim";
    fixture.run(&["update-ref", &format!("refs/heads/{name}"), "HEAD"]);
    let message = refusal(fixture.git.switch_branch(&fixture.state(), name));
    assert!(message.contains(name), "{message}");
    assert_eq!(fixture.run(&["rev-parse", "victim"]), victim);
}

#[test]
fn a_bare_repository_does_not_occupy_its_branch() {
    let fixture = Fixture::with_commit();
    let bare = fixture.sandbox.path().join("bare.git");
    let tree = fixture.sandbox.path().join("tree");
    fixture.run(&["clone", "-q", "--bare", ".", bare.to_str().unwrap()]);
    let add = [
        "worktree",
        "add",
        "-q",
        "-b",
        "feat",
        tree.to_str().unwrap(),
    ];
    fixture.run_in(&bare, &add);
    let oid = fixture.run(&["rev-parse", "main"]);
    let state = || fixture.git.checkout_state(&tree).unwrap();

    // Its HEAD still needs the branch.
    fixture
        .git
        .delete_branch(&tree, "main", &oid, true)
        .unwrap_err();
    fixture.git.switch_branch(&state(), "main").unwrap();
    assert_eq!(state().head.branch(), Some(&b"refs/heads/main"[..]));
}
