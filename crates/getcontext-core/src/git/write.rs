//! The shared base of every write the app makes in a checkout.
//!
//! A write starts from a [`CheckoutState`]: which folder, which repository and
//! where HEAD was when the user looked. [`Git::begin_write`] checks that all of
//! it is still true, takes the app's repository write guard, and refuses while
//! another tool holds a Git lock or an operation (merge, rebase, ...) is under
//! way. The returned [`CheckoutWrite`] runs Git commands in that checkout.
//!
//! ```no_run
//! # use getcontext_core::git::{Git, write::WriteError};
//! # fn f(git: &Git, root: &std::path::Path) -> Result<(), WriteError> {
//! let reviewed = git.checkout_state(root)?; // when the action is shown
//! let mut write = git.begin_write(&reviewed, None)?; // on the click
//! write.run(["switch", "--create", "feature", "--no-track"])?.checked("switch branches")?;
//! write.refresh()?; // HEAD moved: later commands expect the new place
//! # Ok(()) }
//! ```
//!
//! Rules this module keeps, so that callers do not have to:
//! - A local Git command is never stopped by a timer. Killing Git while it
//!   writes files leaves a half-updated folder and a lock behind.
//! - Locks are reported, never deleted.
//! - Output kept for messages is redacted and bounded.

use super::runner::{Finished, run_local};
use super::text::shown_output;
use super::turns::{Writing, writing};
use super::{Git, GitError, background_command, os_string, run};
use serde::Serialize;
use std::collections::HashSet;
use std::ffi::OsStr;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{LazyLock, Mutex};
use std::thread;
use std::time::{Duration, Instant};

static WRITE_REPOS: LazyLock<Mutex<HashSet<PathBuf>>> = LazyLock::new(Mutex::default);
/// Waits between looks at a lock that another tool holds only for a moment,
/// such as an agent's `git add`.
const LOCK_RETRIES: [u64; 5] = [15, 35, 70, 150, 300];

/// Where HEAD points. A detached HEAD and a branch without commits are
/// ordinary states here; an action that cannot work in one refuses it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HeadState {
    /// `name` is the full ref (`refs/heads/...`), as raw Git bytes.
    Branch {
        name: Vec<u8>,
        oid: String,
    },
    Unborn {
        name: Vec<u8>,
    },
    Detached {
        oid: String,
    },
}

impl HeadState {
    /// The full ref of the current branch, with or without commits.
    pub fn branch(&self) -> Option<&[u8]> {
        match self {
            Self::Branch { name, .. } | Self::Unborn { name } => Some(name),
            Self::Detached { .. } => None,
        }
    }

    /// The current commit.
    pub fn oid(&self) -> Option<&str> {
        match self {
            Self::Branch { oid, .. } | Self::Detached { oid } => Some(oid),
            Self::Unborn { .. } => None,
        }
    }
}

/// A checkout's identity and HEAD at one moment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckoutState {
    pub root: PathBuf,
    /// This checkout's own Git directory. Differs from `common_dir` in a
    /// linked worktree.
    pub git_dir: PathBuf,
    pub common_dir: PathBuf,
    pub head: HeadState,
}

/// A Git operation that stopped halfway and waits to be finished or aborted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Operation {
    Merge,
    Rebase,
    /// `git am`.
    Patch,
    CherryPick,
    Revert,
    Bisect,
    Other,
}

impl Operation {
    /// Reads the marker files Git keeps in the checkout's Git directory.
    pub fn detect(git_dir: &Path) -> Result<Option<Self>, WriteError> {
        let has = |name: &str| exists(&git_dir.join(name));
        // A rebase also leaves CHERRY_PICK_HEAD, so it is looked for first.
        if has("rebase-merge")? {
            return Ok(Some(Self::Rebase));
        }
        if has("rebase-apply")? {
            return Ok(Some(if has("rebase-apply/applying")? {
                Self::Patch
            } else {
                Self::Rebase
            }));
        }
        for (marker, operation) in [
            ("MERGE_HEAD", Self::Merge),
            ("CHERRY_PICK_HEAD", Self::CherryPick),
            ("REVERT_HEAD", Self::Revert),
        ] {
            if has(marker)? {
                return Ok(Some(operation));
            }
        }
        if has("sequencer")? {
            // Between two commits of a series only the to-do list says which
            // command it belongs to.
            let todo = fs::read(git_dir.join("sequencer/todo")).unwrap_or_default();
            let todo = String::from_utf8_lossy(&todo);
            let command = todo
                .lines()
                .find(|line| !line.trim().is_empty() && !line.starts_with('#'))
                .and_then(|line| line.split_whitespace().next());
            return Ok(Some(match command {
                Some("pick" | "p") => Self::CherryPick,
                Some("revert") => Self::Revert,
                _ => Self::Other,
            }));
        }
        Ok(has("BISECT_START")?.then_some(Self::Bisect))
    }

    /// As used in a sentence: "Finish or abort the {name} first."
    pub fn name(self) -> &'static str {
        match self {
            Self::Merge => "merge",
            Self::Rebase => "rebase",
            Self::Patch => "patch series (git am)",
            Self::CherryPick => "cherry-pick",
            Self::Revert => "revert",
            Self::Bisect => "bisect",
            Self::Other => "Git operation",
        }
    }
}

/// Why a write did not happen, or how far it got. `Display` is the finished
/// sentence for the user; Git, hook or server output follows after a blank
/// line where it helps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WriteError {
    NotCheckout,
    DubiousOwnership,
    DetachedHead,
    UnbornBranch,
    CheckoutChanged,
    NoRemote,
    UnclearRemote,
    UnsupportedRemote,
    NoUpstream,
    UnsupportedUpstream,
    UpstreamGone,
    /// A push would go to a branch with another name, such as the base branch.
    OtherUpstream {
        upstream: String,
    },
    OperationInProgress {
        operation: Operation,
    },
    AppWriteInProgress,
    SyncInProgress,
    /// A Git lock file exists. It is named so that a leftover can be found.
    Locked {
        path: Option<PathBuf>,
    },
    Diverged,
    LocalChanges,
    /// The remote branch has commits this branch lacks, and the other way.
    PushRejected,
    /// The remote branch has everything on this branch and more.
    Behind,
    /// The remote branch moved after the user reviewed what a force push
    /// replaces.
    ReviewedRemoteMoved,
    /// Publishing found other commits under the same branch name.
    NameTaken {
        branch: String,
        remote: String,
    },
    /// The push arrived, but the upstream could not be recorded.
    UpstreamNotSet {
        reason: Box<WriteError>,
    },
    HookFailed {
        output: String,
    },
    RemoteRejected {
        output: String,
    },
    Authentication {
        output: String,
    },
    HostKeyVerification,
    Transport {
        output: String,
    },
    PathTooLong,
    /// Another program keeps this file open. Found before anything changed.
    FileOpen {
        path: String,
    },
    /// Windows lets this account read this file at most.
    FileDenied {
        path: String,
    },
    /// The user stopped the transfer.
    Cancelled {
        push: bool,
    },
    /// Neither Git nor the remote showed progress for `minutes`.
    Stalled {
        push: bool,
        minutes: u64,
    },
    /// A read that prepares the write took too long.
    Timeout,
    Io {
        step: &'static str,
    },
    GitFailed {
        step: &'static str,
        output: String,
    },
}

impl fmt::Display for WriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let detailed = |f: &mut fmt::Formatter<'_>, sentence: &str, output: &str| {
            f.write_str(sentence)?;
            if !output.is_empty() {
                write!(f, "\n\n{output}")?;
            }
            Ok(())
        };
        match self {
            Self::NotCheckout => f.write_str(
                "This folder is no longer a Git repository. Refresh the repository list.",
            ),
            Self::DubiousOwnership => f.write_str(
                "Git does not trust this folder because another account owns it. Add it to Git's safe.directory setting in a terminal, then try again.",
            ),
            Self::DetachedHead => {
                f.write_str("This folder is on no branch. Check out or create a branch first.")
            }
            Self::UnbornBranch => {
                f.write_str("This branch has no commits yet. Commit something first.")
            }
            Self::CheckoutChanged => {
                f.write_str("This folder changed since you looked. Refresh the review and try again.")
            }
            Self::NoRemote => f.write_str(
                "This repository has no remote. Publish the repository or add a remote first.",
            ),
            Self::UnclearRemote => f.write_str(
                "This repository has several remotes, and Git's settings do not say which one this branch uses. Set remote.pushDefault to the right one in a terminal, then try again.",
            ),
            Self::UnsupportedRemote => f.write_str(
                "This remote is set up in a way the app cannot sync safely. Use Git in a terminal for it.",
            ),
            Self::NoUpstream => {
                f.write_str("This branch is not on a remote yet. Publish it first.")
            }
            Self::UnsupportedUpstream => f.write_str(
                "This branch follows a branch the app cannot sync with. Push or pull it in a terminal.",
            ),
            Self::UpstreamGone => f.write_str(
                "The remote branch this one follows no longer exists. Publish this branch to create it again.",
            ),
            Self::OtherUpstream { upstream } => write!(
                f,
                "This branch follows {upstream}, which has a different name, so nothing was pushed. Publish it to push to a remote branch of its own.",
            ),
            Self::OperationInProgress { operation } => {
                write!(f, "Finish or abort the {} first.", operation.name())
            }
            Self::AppWriteInProgress => f.write_str(
                "GetContext is still working in this repository. Try again in a moment.",
            ),
            Self::SyncInProgress => f.write_str(
                "GetContext is already syncing this repository. Try again when it finishes.",
            ),
            Self::Locked { path } => {
                f.write_str("Another tool is using Git here. Try again when it finishes.")?;
                let Some(path) = path else { return Ok(()) };
                write!(
                    f,
                    " If no Git command is running, one that was interrupted left this file behind, and you can delete it: {}",
                    shown_path(path)
                )?;
                let age = fs::symlink_metadata(path)
                    .and_then(|metadata| metadata.modified())
                    .ok()
                    .and_then(|modified| modified.elapsed().ok());
                match age.map(|age| age.as_secs() / 60) {
                    None | Some(0) => Ok(()),
                    Some(1) => f.write_str(" (1 minute old)"),
                    Some(minutes @ 2..120) => write!(f, " ({minutes} minutes old)"),
                    Some(minutes) => write!(f, " ({} hours old)", minutes / 60),
                }
            }
            Self::Diverged => f.write_str(
                "This branch and its remote branch both have new commits, so it cannot simply catch up. Nothing in this folder changed.",
            ),
            Self::LocalChanges => f.write_str(
                "Uncommitted changes or untracked files here would be overwritten, so nothing changed. Commit them or set them aside first.",
            ),
            Self::PushRejected => f.write_str(
                "This branch and its remote branch both have new commits, so nothing was pushed.",
            ),
            Self::Behind => f.write_str(
                "There is nothing to push: the remote branch already has these commits and newer ones. Pull to catch up.",
            ),
            Self::ReviewedRemoteMoved => f.write_str(
                "The remote branch changed after you reviewed it, so nothing was replaced. Look at its new commits before you try again.",
            ),
            Self::NameTaken { branch, remote } => write!(
                f,
                "{remote} already has a branch named {branch} with commits this one does not have, so nothing was pushed. Rename this branch and publish it again. If it is the same work, connect them in a terminal: git branch --set-upstream-to={remote}/{branch}",
            ),
            Self::UpstreamNotSet { reason } => write!(
                f,
                "The branch was pushed, but this branch could not be connected to it. Publish it again to finish. {reason}",
            ),
            Self::HookFailed { output } => {
                let sentence = if output.is_empty() {
                    "The pre-push hook stopped the push and gave no reason. Nothing was pushed."
                } else {
                    "The pre-push hook stopped the push. Nothing was pushed."
                };
                detailed(f, sentence, output)
            }
            Self::RemoteRejected { output } => detailed(
                f,
                "The remote refused this push, for example because of branch protection or another server rule. Nothing was pushed.",
                output,
            ),
            Self::Authentication { output } => detailed(
                f,
                "The remote did not accept your sign-in, or this account has no access. Check your Git credentials and try again.",
                output,
            ),
            Self::HostKeyVerification => f.write_str(
                "Git does not know this server's SSH host key, or the key changed. Connect to the server once in a terminal to check it, then try again.",
            ),
            Self::Transport { output } => detailed(
                f,
                "Could not reach the remote. Check your connection and the remote's address, then try again.",
                output,
            ),
            Self::PathTooLong => f.write_str(
                "A path in this folder is too long for Git on Windows. Turn on Git's core.longpaths setting or use a shorter folder.",
            ),
            Self::FileOpen { path } => write!(
                f,
                "Another program has {path} open, so nothing changed. Close it there and try again.",
            ),
            Self::FileDenied { path } => write!(
                f,
                "Windows does not let the app replace {path}, so nothing changed. Check the permissions of that file and try again.",
            ),
            Self::Cancelled { push: false } => f.write_str("Stopped. Your files did not change."),
            Self::Cancelled { push: true } => f.write_str(
                "Stopped. The push may already have reached the remote. Fetch to check.",
            ),
            Self::Stalled {
                push: false,
                minutes,
            } => write!(
                f,
                "There was no progress for {minutes} minutes, so the transfer was stopped. Your files did not change. Check your connection and try again.",
            ),
            Self::Stalled { push: true, minutes } => write!(
                f,
                "There was no progress for {minutes} minutes, so the push was stopped. It may already have reached the remote. Fetch to check, then try again.",
            ),
            Self::Timeout => f.write_str(
                "Git took too long to read this folder, so nothing changed. Try again in a moment.",
            ),
            Self::Io { step } => write!(
                f,
                "The app could not {step}. Check that the folder and Git are available, then try again.",
            ),
            Self::GitFailed { step, output } => {
                detailed(f, &format!("Git could not {step}."), output)
            }
        }
    }
}

impl std::error::Error for WriteError {}

/// Repository-wide application write guard, shared by linked worktrees.
/// Every app write takes it with the verified common Git directory. External
/// tools still use Git's own locks.
#[derive(Debug)]
pub struct RepoWriteGuard(PathBuf);

impl Drop for RepoWriteGuard {
    fn drop(&mut self) {
        write_repos().remove(&self.0);
    }
}

pub fn try_lock_repo_write(common_dir: &Path) -> Result<RepoWriteGuard, WriteError> {
    let key = canonicalize(common_dir)?;
    if !write_repos().insert(key.clone()) {
        return Err(WriteError::AppWriteInProgress);
    }
    Ok(RepoWriteGuard(key))
}

/// For the local end of a transfer that already succeeded: a short app write
/// in another worktree should not fail it.
pub(super) fn wait_lock_repo_write(common_dir: &Path) -> Result<RepoWriteGuard, WriteError> {
    let started = Instant::now();
    loop {
        match try_lock_repo_write(common_dir) {
            Err(WriteError::AppWriteInProgress) if started.elapsed() < Duration::from_secs(15) => {
                thread::sleep(Duration::from_millis(50));
            }
            result => return result,
        }
    }
}

fn write_repos() -> std::sync::MutexGuard<'static, HashSet<PathBuf>> {
    WRITE_REPOS
        .lock()
        .unwrap_or_else(|error| error.into_inner())
}

/// What a write command left behind.
#[derive(Debug, Clone)]
pub struct WriteOutput {
    /// None when the process was ended by something else.
    pub code: Option<i32>,
    pub stdout: Vec<u8>,
    /// The last lines Git and its hooks printed, redacted and bounded.
    pub output: String,
    problem: Option<WriteError>,
}

impl WriteOutput {
    pub fn success(&self) -> bool {
        self.code == Some(0)
    }

    /// Turns a failure into an error. `step` completes "Git could not ...".
    /// Merge-like commands exit with 1 for conflicts: look at `code` first.
    pub fn checked(self, step: &'static str) -> Result<Self, WriteError> {
        if self.success() {
            return Ok(self);
        }
        Err(self.problem.unwrap_or(WriteError::GitFailed {
            step,
            output: self.output,
        }))
    }
}

/// An open write in one checkout. It holds the repository write guard until
/// it is dropped, so keep it for local steps only, never across a transfer.
#[derive(Debug)]
pub struct CheckoutWrite<'a> {
    git: &'a Git,
    state: CheckoutState,
    allowed: Option<Operation>,
    /// Ends before the guard does.
    _turn: Writing,
    _guard: RepoWriteGuard,
}

impl Git {
    /// Reads a checkout's identity and HEAD. `cwd` must be its root folder.
    pub fn checkout_state(&self, cwd: &Path) -> Result<CheckoutState, WriteError> {
        let started = Instant::now();
        let reported = self
            .write_query(
                cwd,
                [
                    "rev-parse",
                    "--path-format=absolute",
                    "--show-toplevel",
                    "--absolute-git-dir",
                    "--git-common-dir",
                ],
                started,
            )?
            .ok_or(WriteError::NotCheckout)?;
        let paths: Vec<_> = git_lines(&reported)
            .map(|path| {
                let value = os_string(path).ok_or(WriteError::NotCheckout)?;
                canonicalize(Path::new(&value))
            })
            .collect::<Result<_, _>>()?;
        let [root, git_dir, common_dir]: [PathBuf; 3] =
            paths.try_into().map_err(|_| WriteError::NotCheckout)?;
        if canonicalize(cwd)? != root {
            return Err(WriteError::NotCheckout);
        }
        self.check_old_partial_clone(&root, started)
            .map_err(read_error)?;
        let branch = self.write_query(&root, ["symbolic-ref", "-q", "HEAD"], started)?;
        let oid = self
            .write_query(
                &root,
                ["rev-parse", "--verify", "-q", "HEAD^{commit}"],
                started,
            )?
            .map(|bytes| object_id(git_line(&bytes)))
            .transpose()?;
        let head = match (branch, oid) {
            (Some(name), oid) => {
                let name = git_line(&name).to_vec();
                if !name.starts_with(b"refs/heads/") {
                    return Err(WriteError::NotCheckout);
                }
                match oid {
                    Some(oid) => HeadState::Branch { name, oid },
                    None => HeadState::Unborn { name },
                }
            }
            (None, Some(oid)) => HeadState::Detached { oid },
            (None, None) => return Err(WriteError::NotCheckout),
        };
        Ok(CheckoutState {
            root,
            git_dir,
            common_dir,
            head,
        })
    }

    /// Opens a write in the checkout the user saw. Refuses when its folder,
    /// repository, branch or commit differ from `expected`, while the app or
    /// another tool writes here, and while any operation other than `allowed`
    /// is in progress. With `allowed` set, that operation must be in progress:
    /// it is for finishing or aborting it.
    pub fn begin_write(
        &self,
        expected: &CheckoutState,
        allowed: Option<Operation>,
    ) -> Result<CheckoutWrite<'_>, WriteError> {
        let guard = try_lock_repo_write(&expected.common_dir)?;
        self.open_write(expected, allowed, guard)
    }

    pub(super) fn open_write(
        &self,
        expected: &CheckoutState,
        allowed: Option<Operation>,
        guard: RepoWriteGuard,
    ) -> Result<CheckoutWrite<'_>, WriteError> {
        let write = CheckoutWrite {
            git: self,
            state: expected.clone(),
            allowed,
            _turn: writing(&guard.0),
            _guard: guard,
        };
        write.recheck()?;
        Ok(write)
    }

    /// A lock-free local read. None is Git's quiet "no such value" (exit 1).
    pub(super) fn write_query(
        &self,
        cwd: &Path,
        args: impl IntoIterator<Item = impl AsRef<OsStr>>,
        started: Instant,
    ) -> Result<Option<Vec<u8>>, WriteError> {
        let mut command = background_command(&self.executable, cwd);
        command.args(args);
        let output = run(&mut command, "read", started).map_err(read_error)?;
        if output.status.code() == Some(1) && output.stdout.is_empty() && output.stderr.is_empty() {
            return Ok(None);
        }
        output.checked("read", cwd).map(Some).map_err(read_error)
    }

    /// A Git command the user asked for, pinned to one checkout. Unlike
    /// background reads it may take locks, run hooks and signing helpers, use
    /// the network and fetch missing objects of a partial clone.
    pub(super) fn user_command(&self, state: &CheckoutState) -> Result<Command, WriteError> {
        let mut command = user_command(&self.executable, &state.root);
        command.env("GIT_DIR", git_directory(&state.git_dir)?);
        command.env("GIT_COMMON_DIR", git_directory(&state.common_dir)?);
        command.env("GIT_WORK_TREE", git_directory(&state.root)?);
        Ok(command)
    }

    /// A look at a checkout for something the user asked for. Like
    /// [`Self::user_command`] it may run filters and merge drivers and has no
    /// time limit, but it takes no locks and leaves the index alone.
    pub(super) fn user_read(
        &self,
        state: &CheckoutState,
        args: impl IntoIterator<Item = impl AsRef<OsStr>>,
        input: Option<Vec<u8>>,
    ) -> Result<WriteOutput, WriteError> {
        let mut command = self.user_command(state)?;
        command.env("GIT_OPTIONAL_LOCKS", "0").args(args);
        Ok(written(run_local(&mut command, input, &mut |_| {})?))
    }
}

impl CheckoutWrite<'_> {
    pub fn state(&self) -> &CheckoutState {
        &self.state
    }

    /// Checks again that nothing moved. [`Self::run`] does this before every
    /// command. Git's own locking is a separate step, so an external tool can
    /// still act between this check and Git's start.
    pub fn recheck(&self) -> Result<(), WriteError> {
        let mut retries = LOCK_RETRIES.into_iter();
        loop {
            let actual =
                self.git
                    .checkout_state(&self.state.root)
                    .map_err(|error| match error {
                        WriteError::NotCheckout => WriteError::CheckoutChanged,
                        other => other,
                    })?;
            if actual != self.state {
                return Err(WriteError::CheckoutChanged);
            }
            let operation = Operation::detect(&self.state.git_dir)?;
            if operation != self.allowed {
                return Err(match operation {
                    Some(operation) => WriteError::OperationInProgress { operation },
                    None => WriteError::CheckoutChanged,
                });
            }
            match (check_locks(&self.state, &[]), retries.next()) {
                (Err(WriteError::Locked { .. }), Some(delay)) => {
                    thread::sleep(Duration::from_millis(delay));
                }
                (result, _) => return result,
            }
        }
    }

    /// Runs one Git command here without a time limit and returns however it
    /// ended. Global options such as `-c name=value` may come first.
    /// Editors are never opened: Git keeps its default message.
    pub fn run(
        &self,
        args: impl IntoIterator<Item = impl AsRef<OsStr>>,
    ) -> Result<WriteOutput, WriteError> {
        self.run_with_input(args, None)
    }

    /// Like [`Self::run`], with bytes for Git's standard input, for commands
    /// that take paths or refs there.
    pub fn run_with_input(
        &self,
        args: impl IntoIterator<Item = impl AsRef<OsStr>>,
        input: Option<Vec<u8>>,
    ) -> Result<WriteOutput, WriteError> {
        self.recheck()?;
        self.run_now(None, args, input)
    }

    /// Like [`Self::run_with_input`] right after the caller has looked: that
    /// look takes longer than an agent needs to write a file. With `index`,
    /// Git uses that file in place of the checkout's own index.
    pub(super) fn run_now(
        &self,
        index: Option<&Path>,
        args: impl IntoIterator<Item = impl AsRef<OsStr>>,
        input: Option<Vec<u8>>,
    ) -> Result<WriteOutput, WriteError> {
        let mut command = self.git.user_command(&self.state)?;
        no_console_prompt(&mut command);
        if let Some(index) = index {
            command.env("GIT_INDEX_FILE", index);
        }
        command.args(args);
        Ok(written(run_local(&mut command, input, &mut |_| {})?))
    }

    /// A read in this checkout. It takes no locks. None is Git's quiet "no
    /// such value".
    pub fn query(
        &self,
        args: impl IntoIterator<Item = impl AsRef<OsStr>>,
    ) -> Result<Option<Vec<u8>>, WriteError> {
        self.git.write_query(&self.state.root, args, Instant::now())
    }

    /// Accepts the place HEAD has now, and the operation that is in progress
    /// now, as the expected ones. Call it after a command of your own that
    /// moved HEAD or that started, finished or aborted an operation.
    pub fn refresh(&mut self) -> Result<&CheckoutState, WriteError> {
        let actual = self.git.checkout_state(&self.state.root)?;
        if (&actual.git_dir, &actual.common_dir) != (&self.state.git_dir, &self.state.common_dir) {
            return Err(WriteError::CheckoutChanged);
        }
        self.allowed = Operation::detect(&actual.git_dir)?;
        self.state = actual;
        Ok(&self.state)
    }

    /// The operation in progress that this write works on.
    pub fn operation(&self) -> Option<Operation> {
        self.allowed
    }
}

fn written(finished: Finished) -> WriteOutput {
    let Finished {
        status,
        stdout,
        output,
        ..
    } = finished;
    WriteOutput {
        code: status.code(),
        stdout,
        problem: classify_local(&output),
        output: shown_output(&output),
    }
}

/// `background_command` without its read-only limits, which Git would pass on
/// to hooks. Automatic maintenance stays off: it can outlive the command.
pub(super) fn user_command(executable: &Path, cwd: &Path) -> Command {
    let mut command = Command::new(executable);
    command.current_dir(cwd);
    for (name, _) in std::env::vars_os() {
        if name
            .to_string_lossy()
            .get(..4)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("GIT_"))
        {
            command.env_remove(name);
        }
    }
    for name in [
        "GIT_ASKPASS",
        "GIT_SSH",
        "GIT_SSH_COMMAND",
        "GIT_SSH_VARIANT",
        "GIT_SSL_CAINFO",
        "GIT_SSL_CAPATH",
        "GIT_SSL_CERT",
        "GIT_SSL_KEY",
        "GIT_SSL_CERT_PASSWORD_PROTECTED",
    ] {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    command.envs([
        ("GIT_TERMINAL_PROMPT", "0"),
        ("GIT_ALLOW_PROTOCOL", "file:git:http:https:ssh"),
        // `:` is Git's own no-op editor.
        ("GIT_EDITOR", ":"),
        ("GIT_SEQUENCE_EDITOR", ":"),
        ("GIT_TRACE2", "0"),
        ("GIT_TRACE2_EVENT", "0"),
        ("GIT_TRACE2_PERF", "0"),
        ("LC_ALL", "C"),
        ("LANGUAGE", "C"),
    ]);
    command.args([
        "--no-pager",
        "-c",
        "gc.auto=0",
        "-c",
        "maintenance.auto=false",
        "-c",
        "core.fsmonitor=false",
        "-c",
        "core.quotepath=off",
    ]);
    command
}

/// Helpers get a console that nobody sees, and Windows' own ssh-keygen would
/// ask for the passphrase of a signing key there and wait forever. The program
/// the user set in SSH_ASKPASS asks instead. Without one, signing fails.
pub(super) fn no_console_prompt(command: &mut Command) {
    command.env("SSH_ASKPASS_REQUIRE", "force");
    // Windows' OpenSSH needs a program to be named. This one only fails.
    if std::env::var_os("SSH_ASKPASS").is_none_or(|program| program.is_empty()) {
        command.env("SSH_ASKPASS", "false");
    }
}

/// Failures that read the same after any local command.
pub(super) fn classify_local(raw: &str) -> Option<WriteError> {
    let output = raw.to_ascii_lowercase();
    if output.contains("another git process")
        || (output.contains(".lock") && output.contains("file exists"))
        // Git says the same about a ref that cannot exist beside another one,
        // such as `a/b` beside `a`. No waiting helps there.
        || (output.contains("cannot lock ref") && !output.contains("cannot create"))
    {
        let path = raw
            .split('\'')
            .find(|part| part.ends_with(".lock"))
            .map(PathBuf::from)
            .filter(|path| path.is_absolute());
        return Some(WriteError::Locked { path });
    }
    if output.contains("would be overwritten by") || output.contains("you have local changes") {
        return Some(WriteError::LocalChanges);
    }
    if output.contains("'$git_dir' too big") || output.contains("filename too long") {
        return Some(WriteError::PathTooLong);
    }
    None
}

/// Looks for lock files another tool holds in this checkout or its repository.
/// `refs` are further refs the write touches, besides the current branch.
pub(super) fn check_locks(state: &CheckoutState, refs: &[&[u8]]) -> Result<(), WriteError> {
    let common = [
        "packed-refs.lock",
        "config.lock",
        "shallow.lock",
        "reftable/tables.list.lock",
    ]
    .map(|name| state.common_dir.join(name));
    let own = [
        "index.lock",
        "HEAD.lock",
        "ORIG_HEAD.lock",
        "config.worktree.lock",
    ]
    .map(|name| state.git_dir.join(name));
    for path in own.into_iter().chain(common) {
        if exists(&path)? {
            return Err(WriteError::Locked { path: Some(path) });
        }
    }
    for name in state.head.branch().into_iter().chain(refs.iter().copied()) {
        let mut name = os_string(name).ok_or(WriteError::NotCheckout)?;
        name.push(".lock");
        for path in [
            state.common_dir.join(&name),
            state.common_dir.join("logs").join(&name),
        ] {
            if exists(&path)? {
                return Err(WriteError::Locked { path: Some(path) });
            }
        }
    }
    Ok(())
}

pub(super) fn exists(path: &Path) -> Result<bool, WriteError> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(_) => Err(WriteError::Io {
            step: "check the state of this repository",
        }),
    }
}

pub(super) fn canonicalize(path: &Path) -> Result<PathBuf, WriteError> {
    fs::canonicalize(path).map_err(|error| match error.kind() {
        io::ErrorKind::NotFound => WriteError::NotCheckout,
        _ => WriteError::Io {
            step: "open this folder",
        },
    })
}

fn git_directory(path: &Path) -> Result<PathBuf, WriteError> {
    #[cfg(windows)]
    {
        let directory = PathBuf::from(shown_path(path));
        if path.to_str().is_none() || !directory.is_absolute() || canonicalize(&directory)? != path
        {
            return Err(WriteError::CheckoutChanged);
        }
        Ok(directory)
    }
    #[cfg(not(windows))]
    Ok(path.to_owned())
}

pub(super) fn shown_path(path: &Path) -> String {
    let raw = path.to_string_lossy();
    if let Some(unc) = raw.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{unc}");
    }
    raw.strip_prefix(r"\\?\").unwrap_or(&raw).to_owned()
}

pub(super) fn git_lines(bytes: &[u8]) -> impl Iterator<Item = &[u8]> {
    bytes
        .strip_suffix(b"\n")
        .unwrap_or(bytes)
        .split(|byte| *byte == b'\n')
        .map(|line| line.strip_suffix(b"\r").unwrap_or(line))
}

pub(super) fn git_line(bytes: &[u8]) -> &[u8] {
    let line = bytes.strip_suffix(b"\n").unwrap_or(bytes);
    line.strip_suffix(b"\r").unwrap_or(line)
}

pub(super) fn object_id(bytes: &[u8]) -> Result<String, WriteError> {
    if matches!(bytes.len(), 40 | 64) && bytes.iter().all(u8::is_ascii_hexdigit) {
        return Ok(String::from_utf8_lossy(bytes).into_owned());
    }
    Err(WriteError::GitFailed {
        step: "read a commit in this folder",
        output: String::new(),
    })
}

pub(super) fn read_error(error: GitError) -> WriteError {
    const STEP: &str = "read this folder";
    match error {
        GitError::NotRepository { .. } => WriteError::NotCheckout,
        GitError::DubiousOwnership { .. } => WriteError::DubiousOwnership,
        GitError::Failed { stderr, .. } if stderr.contains("must be run in a work tree") => {
            WriteError::NotCheckout
        }
        GitError::Failed { stderr, .. } => WriteError::GitFailed {
            step: STEP,
            output: shown_output(&stderr),
        },
        GitError::Timeout { .. } => WriteError::Timeout,
        GitError::Io { .. } => WriteError::Io {
            step: "start Git in this folder",
        },
        other => WriteError::GitFailed {
            step: STEP,
            output: shown_output(&other.to_string()),
        },
    }
}
