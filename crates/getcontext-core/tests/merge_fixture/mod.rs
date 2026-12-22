//! Real repositories for the tests of merges and unfinished operations.
#![allow(dead_code)]

use getcontext_core::git::Git;
use getcontext_core::git::integrate::{
    IntegrateError, MergeMode, MergePreview, MergeSource, Merged, OperationState,
};
use getcontext_core::git::write::CheckoutState;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use tempfile::TempDir;

pub struct Fixture {
    pub git: Git,
    pub sandbox: TempDir,
    pub root: PathBuf,
}

impl Fixture {
    /// A repository on `main` with one commit, in a folder with a space and a
    /// letter outside ASCII.
    pub fn new() -> Self {
        let sandbox = TempDir::new().unwrap();
        let root = sandbox.path().join("main ü");
        fs::create_dir(&root).unwrap();
        let fixture = Self {
            git: Git::detect().unwrap(),
            sandbox,
            root,
        };
        fixture.init(&fixture.root);
        fixture.commit(&[("file.txt", "1\n2\n3\n4\n5\n"), ("other.txt", "other\n")]);
        fixture
    }

    pub fn init(&self, root: &Path) {
        self.run_in(root, &["init", "--initial-branch=main", "--template="]);
        for (key, value) in [
            ("user.name", "Fixture"),
            ("user.email", "fixture@example.invalid"),
            ("commit.gpgsign", "false"),
            ("core.autocrlf", "false"),
            ("merge.conflictStyle", "merge"),
            ("rerere.enabled", "false"),
        ] {
            self.run_in(root, &["config", key, value]);
        }
    }

    pub fn command(&self, cwd: &Path, args: &[&str]) -> Command {
        let mut command = Command::new(self.git.executable());
        for (key, _) in std::env::vars_os() {
            if key.to_string_lossy().to_uppercase().starts_with("GIT_") {
                command.env_remove(key);
            }
        }
        command
            .env("GIT_EDITOR", ":")
            .current_dir(cwd)
            .args(["-c", "core.quotepath=off"])
            .args(args);
        command
    }

    pub fn run_in(&self, cwd: &Path, args: &[&str]) -> String {
        let output = self.command(cwd, args).output().unwrap();
        assert!(
            output.status.success(),
            "{args:?}: {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout)
            .unwrap()
            .trim_end()
            .to_owned()
    }

    pub fn run(&self, args: &[&str]) -> String {
        self.run_in(&self.root, args)
    }

    /// A command that is expected to stop, as with conflicts.
    pub fn stops_in(&self, cwd: &Path, args: &[&str]) {
        let output = self.command(cwd, args).output().unwrap();
        assert!(!output.status.success(), "{args:?} did not stop");
    }

    pub fn stops(&self, args: &[&str]) {
        self.stops_in(&self.root, args);
    }

    pub fn write_in(&self, cwd: &Path, path: &str, content: impl AsRef<[u8]>) {
        let path = cwd.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    pub fn write(&self, path: &str, content: impl AsRef<[u8]>) {
        self.write_in(&self.root, path, content);
    }

    pub fn read(&self, path: &str) -> String {
        fs::read_to_string(self.root.join(path)).unwrap()
    }

    pub fn commit_in(&self, cwd: &Path, files: &[(&str, &str)]) -> String {
        for (path, content) in files {
            self.write_in(cwd, path, content);
            self.run_in(cwd, &["add", "-f", "--", path]);
        }
        let message = format!("change {}", files[0].0);
        self.run_in(cwd, &["commit", "-q", "--allow-empty", "-m", &message]);
        self.head_in(cwd)
    }

    pub fn commit(&self, files: &[(&str, &str)]) -> String {
        self.commit_in(&self.root, files)
    }

    pub fn head_in(&self, cwd: &Path) -> String {
        self.run_in(cwd, &["rev-parse", "HEAD"])
    }

    pub fn head(&self) -> String {
        self.head_in(&self.root)
    }

    pub fn status_in(&self, cwd: &Path) -> String {
        self.run_in(cwd, &["status", "--porcelain"])
    }

    pub fn status(&self) -> String {
        self.status_in(&self.root)
    }

    /// Commits on a new branch and comes back.
    pub fn branch(&self, name: &str, files: &[(&str, &str)]) -> String {
        self.run(&["switch", "-q", "-c", name]);
        let oid = self.commit(files);
        self.run(&["switch", "-q", "main"]);
        oid
    }

    pub fn worktree(&self, branch: &str) -> PathBuf {
        let path = self.sandbox.path().join(branch.replace('/', " "));
        self.run(&[
            "worktree",
            "add",
            "-q",
            "-b",
            branch,
            path.to_str().unwrap(),
        ]);
        path
    }

    pub fn hook(&self, name: &str, script: &str) {
        let path = self.root.join(".git/hooks").join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        }
    }

    pub fn state_in(&self, cwd: &Path) -> CheckoutState {
        self.git.checkout_state(cwd).unwrap()
    }

    pub fn state(&self) -> CheckoutState {
        self.state_in(&self.root)
    }

    pub fn preview(&self, branch: &str) -> MergePreview {
        let source = MergeSource::Branch {
            name: branch.into(),
        };
        self.git.merge_preview(&self.state(), &source).unwrap()
    }

    pub fn merge(&self, branch: &str, mode: MergeMode) -> Result<Merged, IntegrateError> {
        let oid = self.run(&["rev-parse", branch]);
        self.git.merge(&self.state(), &oid, branch, mode)
    }

    pub fn operation(&self) -> OperationState {
        self.git.operation_state(&self.root).unwrap().unwrap()
    }
}

#[track_caller]
pub fn refusal<T: std::fmt::Debug>(result: Result<T, IntegrateError>, part: &str) -> String {
    let message = result.unwrap_err().to_string();
    assert!(message.contains(part), "{message}");
    message
}
