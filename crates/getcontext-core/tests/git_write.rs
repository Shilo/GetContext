use getcontext_core::git::Git;
use getcontext_core::git::write::{HeadState, Operation, WriteError};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use tempfile::TempDir;

struct Fixture {
    git: Git,
    _sandbox: TempDir,
    root: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let sandbox = TempDir::new().unwrap();
        let root = sandbox.path().join("checkout");
        fs::create_dir(&root).unwrap();
        let fixture = Self {
            git: Git::detect().unwrap(),
            _sandbox: sandbox,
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

    fn try_run(&self, args: &[&str]) -> std::process::Output {
        let mut command = Command::new(self.git.executable());
        for (key, _) in std::env::vars_os() {
            if key.to_string_lossy().to_uppercase().starts_with("GIT_") {
                command.env_remove(key);
            }
        }
        command.current_dir(&self.root).args(args).output().unwrap()
    }

    fn run(&self, args: &[&str]) -> String {
        let output = self.try_run(args);
        assert!(
            output.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    }

    fn commit(&self, content: &str) -> String {
        fs::write(self.root.join("file.txt"), content).unwrap();
        self.run(&["add", "file.txt"]);
        self.run(&["commit", "-m", content]);
        self.run(&["rev-parse", "HEAD"])
    }

    fn git_dir(&self) -> PathBuf {
        self.root.join(".git")
    }
}

fn same_file(left: &Path, right: &Path) -> bool {
    fs::canonicalize(left).unwrap() == fs::canonicalize(right).unwrap()
}

#[test]
fn represents_branch_unborn_and_detached_heads() {
    let fixture = Fixture::new();
    let main = b"refs/heads/main".to_vec();
    let state = fixture.git.checkout_state(&fixture.root).unwrap();
    assert!(same_file(&state.root, &fixture.root));
    assert_eq!(state.head, HeadState::Unborn { name: main.clone() });
    assert_eq!(
        (state.head.oid(), state.head.branch()),
        (None, Some(&main[..]))
    );

    // An unborn branch can be written to, here by giving it a first commit.
    let mut write = fixture.git.begin_write(&state, None).unwrap();
    write
        .run(["commit", "--allow-empty", "-m", "first"])
        .unwrap()
        .checked("commit")
        .unwrap();
    // HEAD moved, and the write notices until it is told to accept that.
    assert!(matches!(
        write.run(["status"]),
        Err(WriteError::CheckoutChanged)
    ));
    let oid = fixture.run(&["rev-parse", "HEAD"]);
    assert_eq!(
        write.refresh().unwrap().head,
        HeadState::Branch {
            name: main,
            oid: oid.clone()
        }
    );
    write
        .run(["switch", "--detach"])
        .unwrap()
        .checked("leave the branch")
        .unwrap();
    assert_eq!(write.refresh().unwrap().head, HeadState::Detached { oid });
    drop(write);

    assert_eq!(
        fixture.git.checkout_state(&fixture.git_dir()),
        Err(WriteError::NotCheckout)
    );
}

#[test]
fn refuses_when_anything_differs_from_what_the_user_saw() {
    let fixture = Fixture::new();
    let first = fixture.commit("one");
    let seen = fixture.git.checkout_state(&fixture.root).unwrap();
    let refusal = || fixture.git.begin_write(&seen, None).err();
    assert_eq!(refusal(), None);

    fixture.commit("two");
    assert_eq!(refusal(), Some(WriteError::CheckoutChanged));
    fixture.run(&["reset", "--hard", &first]);
    assert_eq!(refusal(), None);
    // The same commit on another branch is not the same place.
    fixture.run(&["switch", "-c", "other"]);
    assert_eq!(refusal(), Some(WriteError::CheckoutChanged));
    fixture.run(&["switch", "main"]);

    let held = fixture.git.begin_write(&seen, None).unwrap();
    assert_eq!(refusal(), Some(WriteError::AppWriteInProgress));
    drop(held);

    for lock in [
        "index.lock",
        "HEAD.lock",
        "refs/heads/main.lock",
        "config.lock",
    ] {
        let path = fixture.git_dir().join(lock);
        fs::write(&path, "agent").unwrap();
        let error = refusal().unwrap();
        assert!(
            matches!(&error, WriteError::Locked { path: Some(found) } if same_file(found, &path)),
            "{error:?}"
        );
        assert!(
            error
                .to_string()
                .contains(Path::new(lock).file_name().unwrap().to_str().unwrap())
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), "agent");
        fs::remove_file(&path).unwrap();
    }
    assert_eq!(refusal(), None);
}

#[test]
fn works_on_a_given_operation_only() {
    let fixture = Fixture::new();
    fixture.commit("base");
    fixture.run(&["switch", "-c", "side"]);
    fixture.commit("side");
    fixture.run(&["switch", "main"]);
    let main = fixture.commit("main");
    let seen = fixture.git.checkout_state(&fixture.root).unwrap();
    let begin = |allowed| fixture.git.begin_write(&seen, allowed);

    // Without an operation there is nothing to finish.
    assert_eq!(
        begin(Some(Operation::Merge)).unwrap_err(),
        WriteError::CheckoutChanged
    );
    let mut write = begin(None).unwrap();
    let merge = write.run(["merge", "side"]).unwrap();
    assert_eq!(merge.code, Some(1));
    assert!(merge.output.contains("CONFLICT"), "{}", merge.output);
    write.refresh().unwrap();
    assert_eq!(write.operation(), Some(Operation::Merge));
    drop(write);

    let refused = WriteError::OperationInProgress {
        operation: Operation::Merge,
    };
    assert_eq!(begin(None).unwrap_err(), refused);
    assert_eq!(begin(Some(Operation::Rebase)).unwrap_err(), refused);
    let write = begin(Some(Operation::Merge)).unwrap();
    write
        .run(["merge", "--abort"])
        .unwrap()
        .checked("abort the merge")
        .unwrap();
    drop(write);
    assert_eq!(fixture.run(&["rev-parse", "HEAD"]), main);
    assert!(begin(None).is_ok());
}

#[test]
fn names_every_operation() {
    let fixture = Fixture::new();
    fixture.commit("base");
    fixture.run(&["switch", "-c", "side"]);
    fixture.commit("side one");
    fixture.commit("side two");
    fixture.run(&["switch", "main"]);
    fixture.commit("main");
    let detect = || Operation::detect(&fixture.git_dir()).unwrap();
    for (start, abort, operation) in [
        (&["merge", "side"][..], "merge", Operation::Merge),
        (&["rebase", "side"], "rebase", Operation::Rebase),
        (&["rebase", "--apply", "side"], "rebase", Operation::Rebase),
        (
            &["cherry-pick", "main..side"],
            "cherry-pick",
            Operation::CherryPick,
        ),
    ] {
        assert!(!fixture.try_run(start).status.success(), "{start:?}");
        assert_eq!(detect(), Some(operation), "{start:?}");
        fixture.run(&[abort, "--abort"]);
        assert_eq!(detect(), None);
    }
    // After the user commits a resolution, only the to-do list is left.
    fixture.try_run(&["cherry-pick", "main..side"]);
    fixture.run(&["commit", "-am", "resolved"]);
    assert!(!fixture.git_dir().join("CHERRY_PICK_HEAD").exists());
    assert_eq!(detect(), Some(Operation::CherryPick));
    fixture.run(&["cherry-pick", "--quit"]);
    fixture.run(&["bisect", "start"]);
    assert_eq!(detect(), Some(Operation::Bisect));
    fs::create_dir_all(fixture.git_dir().join("rebase-apply")).unwrap();
    fs::write(fixture.git_dir().join("rebase-apply/applying"), "").unwrap();
    assert_eq!(detect(), Some(Operation::Patch));
}

#[test]
fn hooks_run_without_the_limits_of_background_reads() {
    let fixture = Fixture::new();
    fixture.commit("base");
    let hooks = fixture.git_dir().join("hooks");
    fs::create_dir_all(&hooks).unwrap();
    let path = hooks.join("post-checkout");
    fs::write(
        &path,
        "#!/bin/sh\necho \"locks=$GIT_OPTIONAL_LOCKS lazy=$GIT_NO_LAZY_FETCH protocol=$GIT_ALLOW_PROTOCOL\"\necho 'token ghp_0123456789abcdef0123'\n",
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let seen = fixture.git.checkout_state(&fixture.root).unwrap();
    let write = fixture.git.begin_write(&seen, None).unwrap();
    let output = write.run(["switch", "-c", "next"]).unwrap().output;
    assert!(
        output.contains("locks= lazy= protocol=file:git:http:https:ssh"),
        "{output}"
    );
    assert!(output.contains("token ***"));
}

#[test]
fn takes_input_and_reads_without_locks() {
    let fixture = Fixture::new();
    let oid = fixture.commit("base");
    let seen = fixture.git.checkout_state(&fixture.root).unwrap();
    let write = fixture.git.begin_write(&seen, None).unwrap();
    write
        .run_with_input(
            ["update-ref", "--stdin"],
            Some(format!("create refs/heads/made {oid}\n").into_bytes()),
        )
        .unwrap()
        .checked("create the branch")
        .unwrap();
    let read = |name| write.query(["rev-parse", "--verify", "-q", name]).unwrap();
    assert_eq!(
        read("refs/heads/made"),
        Some(format!("{oid}\n").into_bytes())
    );
    assert_eq!(read("refs/heads/absent"), None);
    let failed = write.run(["switch", "absent"]).unwrap();
    assert!(!failed.success());
    let error = failed.checked("switch branches").unwrap_err().to_string();
    assert!(error.starts_with("Git could not switch branches.\n\nfatal: "));
}

#[test]
fn a_helper_never_asks_on_the_console_nobody_sees() {
    let fixture = Fixture::new();
    fixture.commit("one");
    let state = fixture.git.checkout_state(&fixture.root).unwrap();
    let write = fixture.git.begin_write(&state, None).unwrap();
    let shown = write
        .run([
            "-c",
            "alias.asks=!echo \"$SSH_ASKPASS_REQUIRE ${SSH_ASKPASS:+set}\"",
            "asks",
        ])
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&shown.stdout).trim(), "force set");
}
