//! Explicit, checkout-scoped commit confirmations and in-process ownership receipts.

use super::text::{shown_lines, shown_output};
use super::write::{no_console_prompt, shown_path};
use super::{
    Afterwards, BranchOid, Git, GitError, GitVersion, Output, RenameKind, StatusEntry,
    background_command, hook_command, os_string, pipe_reader, run, run_bounded, run_unlimited,
    run_with_stdin,
};
use serde::Serialize;
use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

mod draft;
#[cfg(test)]
mod everyday_tests;
mod prepare;

pub use prepare::{CommitPatch, CommitPreview, FileProblem, Identity, PatchContent};

const COMMAND_TIMEOUT: Duration = Duration::from_secs(15);
/// Selected files are read again right before the branch moves.
const VERIFY_TIMEOUT: Duration = Duration::from_secs(120);
/// Covers the repository's reference-transaction hooks.
const REF_TIMEOUT: Duration = Duration::from_secs(120);
const INDEX_RETRY: Duration = Duration::from_millis(350);
const MAX_INDEX: u64 = 64 * 1024 * 1024;
const MAX_MESSAGE: u64 = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CommitSource {
    /// Commit the current index entry, leaving any unstaged edits in place.
    Staged,
    /// Commit the entire current file, including unstaged edits or an untracked file.
    Worktree,
}

/// Select a porcelain status row by its destination path. Detected staged renames
/// include the original path automatically.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CommitSelection {
    pub path: Vec<u8>,
    pub source: CommitSource,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CommitBlob {
    pub oid: String,
    pub mode: u32,
}

/// Exact tree changes submitted to commit. A new worktree blob may not exist in
/// Git's object database until apply. The snapshot keeps no worktree file bytes.
/// Each path is listed once, so a rename is a deletion and an addition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CommitChange {
    pub path: Vec<u8>,
    pub before: Option<CommitBlob>,
    pub after: Option<CommitBlob>,
}

#[derive(Debug, Clone)]
pub struct CommitSnapshot {
    repo: Repo,
    head: Head,
    /// The live index's entries and flags, as `ls-files` prints them. File
    /// times are left out: any `git status` refreshes them.
    entries: Vec<u8>,
    selection: Vec<CommitSelection>,
    changes: Vec<CommitChange>,
    /// The index entry of every selected path after the commit.
    updates: BTreeMap<Vec<u8>, Option<CommitBlob>>,
    /// The worktree files the commit takes.
    files: Stamps,
    /// Message files of a finished `merge --squash` or `cherry-pick -n`.
    leftovers: Vec<(&'static str, Vec<u8>)>,
    missing_identity: Option<Identity>,
    /// The blobs are in the repository's object database already.
    stored: bool,
}

/// What a running commit is doing. The hook steps last as long as the hook.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "step", rename_all = "camelCase")]
pub enum CommitStep {
    /// Quick, and safe to wait for.
    Saving,
    Hook {
        hook: &'static str,
    },
    Signing,
}

/// Follows a commit and can stop it. A stop is honored until the branch moves.
pub struct CommitWatch<'a> {
    pub stop: &'a AtomicBool,
    pub step: &'a dyn Fn(CommitStep),
}

impl CommitWatch<'_> {
    fn none() -> Self {
        static NEVER: AtomicBool = AtomicBool::new(false);
        Self {
            stop: &NEVER,
            step: &|_| {},
        }
    }
}

impl CommitSnapshot {
    pub fn selection(&self) -> &[CommitSelection] {
        &self.selection
    }

    pub fn changes(&self) -> &[CommitChange] {
        &self.changes
    }

    pub fn head_oid(&self) -> Option<&str> {
        self.head.oid.as_deref()
    }

    pub fn branch_ref(&self) -> &str {
        &self.head.reference
    }
}

/// In-process capability issued only after a successful local app commit.
#[derive(Debug)]
pub struct OwnedCommit {
    repo: Repo,
    head: Head,
    parent: Option<String>,
    rewrite_allowed: AtomicBool,
    reflog: String,
}

impl OwnedCommit {
    pub fn oid(&self) -> &str {
        self.head.oid.as_deref().expect("owned commits have an oid")
    }
}

#[derive(Debug, Serialize)]
pub struct HookOutput {
    pub hook: &'static str,
    pub stdout: String,
    pub stderr: String,
}

#[derive(Debug)]
pub struct CommitResult {
    pub commit: OwnedCommit,
    /// Full message stored in the commit, including any edits made by hooks.
    pub message: String,
    pub hooks: Vec<HookOutput>,
    /// A post-publication hook failed. The commit was already published.
    pub post_hook_errors: Vec<CommitError>,
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CommitError {
    Git {
        error: GitError,
    },
    Io {
        path: PathBuf,
        message: String,
    },
    Unsupported {
        reason: String,
    },
    /// Every selected file that can't be committed here. The others can.
    Files {
        problems: Vec<FileProblem>,
    },
    IdentityMissing,
    /// A hook refused the commit.
    HookFailed {
        hook: &'static str,
        output: String,
        code: Option<i32>,
    },
    /// Signing is on, and the signed commit could not be made.
    NotSigned {
        output: String,
    },
    /// The user stopped a hook or the signature. `changed` names selected
    /// files that are different now.
    Stopped {
        step: &'static str,
        changed: Vec<Vec<u8>>,
    },
    /// A hook changed only selected files, so nothing was committed yet.
    /// `formatted` commits the version the hook staged. Without it, the hook
    /// changed the files on disk and they need a new preview.
    HookChanged {
        hook: &'static str,
        output: String,
        changed: Vec<Vec<u8>>,
        #[serde(skip)]
        formatted: Option<Box<CommitSnapshot>>,
    },
    InvalidMessage,
    NothingToCommit,
    Drift,
    Busy {
        lock: PathBuf,
    },
    RewriteUnavailable,
    PublicationUncertain {
        oid: String,
        error: GitError,
    },
    /// The commit was published, but this operation did not install its index.
    /// These facts identify the commit and the paths whose staging may need
    /// review. Other tools may have changed HEAD or the live index since then.
    IndexAfterCommit {
        oid: String,
        branch_ref: String,
        parent_oid: Option<String>,
        index_paths: Box<[Vec<u8>]>,
        message: String,
    },
}

impl fmt::Display for CommitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Git { error } => error.fmt(f),
            Self::Io { path, message } => {
                write!(f, "The app could not use {}: {message}", shown_path(path))
            }
            Self::Unsupported { reason } => f.write_str(reason),
            Self::Files { problems } => {
                f.write_str("Some files can’t be committed here:")?;
                for FileProblem { path, reason } in problems {
                    write!(f, "\n{}: {reason}", String::from_utf8_lossy(path))?;
                }
                Ok(())
            }
            Self::IdentityMissing => f.write_str(
                "Git needs your name and email before it can commit. Set them, then commit again.",
            ),
            Self::HookFailed { hook, output, .. } if output.is_empty() => write!(
                f,
                "The {hook} hook stopped this commit without saying why. Nothing was committed."
            ),
            Self::HookFailed { hook, output, .. } => {
                write!(f, "The {hook} hook stopped this commit:\n\n{output}")
            }
            Self::NotSigned { output } => {
                write!(
                    f,
                    "Git could not make the signed commit. Nothing was committed.\n\n{output}"
                )?;
                // What ssh-keygen says when nobody could enter one.
                if output.contains("incorrect passphrase supplied to decrypt private key") {
                    f.write_str("\n\nThis SSH key has a passphrase, and the app cannot ask for it. Add the key to your SSH agent, then try again.")?;
                }
                Ok(())
            }
            Self::Stopped { step, changed } => {
                write!(f, "You stopped {step}. Nothing was committed.")?;
                if !changed.is_empty() {
                    write!(
                        f,
                        " Check {}: the hook had started to change it.",
                        name_list(changed.iter().map(Vec::as_slice))
                    )?;
                }
                Ok(())
            }
            Self::HookChanged { hook, changed, .. } => write!(
                f,
                "The {hook} hook ran, and {} changed. Nothing was committed yet. Review the new version, then commit it.",
                name_list(changed.iter().map(Vec::as_slice))
            ),
            Self::InvalidMessage => {
                f.write_str("Enter a commit message. It can be up to 64 KB long.")
            }
            Self::NothingToCommit => {
                f.write_str("The selected files have nothing to commit. Git sees only differences it would not store, such as line endings.")
            }
            Self::Drift => f.write_str("This folder changed since you looked. Review the selection again."),
            // The index itself can be the file in use. Only a lock may go.
            Self::Busy { lock } if lock.extension() == Some(OsStr::new("lock")) => write!(
                f,
                "Another tool is using Git here. Try again in a moment. If no Git program is running, delete this file: {}",
                shown_path(lock)
            ),
            Self::Busy { .. } => {
                f.write_str("Another program is reading this folder’s Git index. Try again in a moment.")
            }
            Self::RewriteUnavailable => f.write_str(
                "This commit can’t be changed any more: it was pushed, or the branch moved since.",
            ),
            Self::PublicationUncertain { oid, error } => {
                write!(
                    f,
                    "The app could not tell whether commit {oid} was made. Look at the history before you try again. {error}"
                )
            }
            Self::IndexAfterCommit { oid, message, .. } => {
                write!(
                    f,
                    "Commit {oid} was made, but the staging area could not be updated: {message}"
                )
            }
        }
    }
}

impl std::error::Error for CommitError {}

impl From<GitError> for CommitError {
    fn from(error: GitError) -> Self {
        Self::Git { error }
    }
}

type Result<T> = std::result::Result<T, CommitError>;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Repo {
    root: PathBuf,
    git_dir: PathBuf,
    objects: PathBuf,
    oid_len: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Head {
    reference: String,
    oid: Option<String>,
}

/// Git compares a file's time with the time its index was written to tell
/// whether it can trust the entry. A copy must keep that time, or an edit made
/// right after the last index write goes unnoticed.
#[derive(PartialEq, Eq)]
struct LiveIndex {
    bytes: Vec<u8>,
    written: SystemTime,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum FileStamp {
    Absent,
    Link {
        target: PathBuf,
    },
    Regular {
        raw_oid: String,
        permissions: u32,
        len: u64,
    },
}

type Stamps = BTreeMap<Vec<u8>, FileStamp>;

impl Git {
    /// Apply a confirmation on a deliberate click. Failed attempts can leave
    /// unreachable objects. Ref and index publication use Git's usual ordering.
    pub fn apply_commit(&self, snapshot: &CommitSnapshot, message: &str) -> Result<CommitResult> {
        self.apply_commit_watched(snapshot, message, &CommitWatch::none())
    }

    /// Hooks and signing have no time limit. `watch` follows and stops them.
    pub fn apply_commit_watched(
        &self,
        snapshot: &CommitSnapshot,
        message: &str,
        watch: &CommitWatch<'_>,
    ) -> Result<CommitResult> {
        let message = validate_message(message.as_bytes())?;
        (watch.step)(CommitStep::Saving);
        snapshot.verify(self)?;
        let repo = &snapshot.repo;
        IndexLock::preflight(repo)?;
        let index = repo.git_dir.join("index");
        #[cfg(windows)]
        IndexLock::preflight_replace(&index)?;
        let temp = Scratch::new(&repo.git_dir)?;
        let staged = temp.path.join("commit-index");
        if !snapshot.stored {
            // Store the blobs, and prove they are the reviewed ones.
            repo.copy_index(self, repo.index()?.as_ref(), &staged)?;
            let mut paths: Vec<_> = snapshot.files.keys().cloned().collect();
            paths.sort_by_key(|path| snapshot.files[path] != FileStamp::Absent);
            let problems = repo.stage(self, &staged, None, &paths, watch.stop)?;
            if !problems.is_empty() {
                return Err(CommitError::Files { problems });
            }
            let entries = repo.index_tree(self, Some(&staged))?;
            if snapshot
                .updates
                .iter()
                .any(|(path, blob)| entries.get(path) != blob.as_ref())
            {
                return Err(CommitError::Drift);
            }
        }
        // The commit index holds HEAD and the selection. The published index is
        // the live one, so staging outside the selection is retained.
        repo.commit_index(self, &staged, snapshot, watch.stop)?;
        let tree = repo.write_tree(self, &staged, watch.stop)?;
        let paths: Vec<_> = snapshot.updates.keys().cloned().collect();
        let beside: Vec<_> = paths
            .iter()
            .filter(|path| !snapshot.files.contains_key(*path))
            .cloned()
            .collect();
        let (mut before_hooks, _) = repo.stamps(self, &beside, VERIFY_TIMEOUT)?;
        before_hooks.extend(snapshot.files.clone());
        let changed = || -> Result<Vec<Vec<u8>>> {
            let (now, _) = repo.stamps(self, &paths, VERIFY_TIMEOUT)?;
            Ok(paths
                .iter()
                .filter(|path| now.get(*path) != before_hooks.get(*path))
                .cloned()
                .collect())
        };
        let made = repo.make_commit(
            self,
            Candidate {
                temp: &temp,
                index: &staged,
                tree: &tree,
                parent: snapshot.head.oid.as_deref(),
                amend: None,
                message: &message,
                head: &snapshot.head,
                rewritable: true,
            },
            watch,
        );
        let mut result = match made {
            Ok(result) => result,
            Err(MakeError::Tree { hooks }) => {
                return Err(snapshot.hook_staged(self, &staged, &hooks)?);
            }
            Err(MakeError::Commit(CommitError::HookFailed { hook, output, code })) => {
                let changed = changed()?;
                return Err(if changed.is_empty() {
                    CommitError::HookFailed { hook, output, code }
                } else {
                    CommitError::HookChanged {
                        hook,
                        output,
                        changed,
                        formatted: None,
                    }
                });
            }
            Err(MakeError::Commit(CommitError::Stopped { step, .. })) => {
                return Err(CommitError::Stopped {
                    step,
                    changed: changed().unwrap_or_default(),
                });
            }
            Err(MakeError::Commit(error)) => return Err(error),
        };
        // A hook can fix the files on disk and leave staging them to the user.
        let changed: Vec<_> = changed()?
            .into_iter()
            .filter(|path| snapshot.files.contains_key(path))
            .collect();
        if !changed.is_empty() {
            return Err(CommitError::HookChanged {
                hook: "pre-commit",
                output: hook_text(&result.hooks),
                changed,
                formatted: None,
            });
        }

        (watch.step)(CommitStep::Saving);
        let mut index_lock = IndexLock::acquire(repo)?;
        // Another tool may have refreshed the index since the preview. Start
        // from what is there now, once its entries prove to be the same.
        let live = repo.index()?;
        let preserved = temp.path.join("next-index");
        repo.copy_index(self, live.as_ref(), &preserved)?;
        if repo.entries(self, Some(&preserved))? != snapshot.entries {
            return Err(CommitError::Drift);
        }
        repo.update_index(self, &preserved, &snapshot.updates, watch.stop)?;
        index_lock.fill(&preserved)?;
        if watch.stop.load(Ordering::Acquire) {
            return Err(CommitError::Stopped {
                step: "the commit",
                changed: Vec::new(),
            });
        }
        repo.publish(
            self,
            &snapshot.head,
            result.commit.oid(),
            &result.commit.reflog,
            |_| {
                snapshot.verify(self)?;
                if result.commit.rewrite_allowed.load(Ordering::Relaxed)
                    && repo.published(self, result.commit.oid())?
                {
                    result
                        .commit
                        .rewrite_allowed
                        .store(false, Ordering::Relaxed);
                }
                #[cfg(windows)]
                IndexLock::preflight_replace(&index)?;
                Ok(())
            },
        )?;
        repo.with_published_ref_guard(self, &result.commit.head, || {
            // Committed reference hooks run after Git releases its ref locks.
            // Keep our index.lock and check for direct changes to the index
            // before using the candidate.
            if repo.index()? != live {
                return Err(CommitError::Drift);
            }
            index_lock.install(&index)
        })
        .map_err(|error| CommitError::IndexAfterCommit {
            oid: result.commit.oid().to_owned(),
            branch_ref: snapshot.head.reference.clone(),
            parent_oid: snapshot.head.oid.clone(),
            index_paths: snapshot.updates.keys().cloned().collect(),
            message: error.to_string(),
        })?;
        repo.remove_leftovers(&snapshot.leftovers);
        repo.post_hooks(self, &temp, None, &mut result, watch);
        Ok(result)
    }

    /// Change only the message of a current locally created commit. The live
    /// index and worktree are preserved, including later edits and staging.
    pub fn amend_commit_message(&self, owned: &OwnedCommit, message: &str) -> Result<CommitResult> {
        self.amend_commit_message_watched(owned, message, &CommitWatch::none())
    }

    pub fn amend_commit_message_watched(
        &self,
        owned: &OwnedCommit,
        message: &str,
        watch: &CommitWatch<'_>,
    ) -> Result<CommitResult> {
        let message = validate_message(message.as_bytes())?;
        let repo = &owned.repo;
        owned.verify(self)?;
        IndexLock::preflight(repo)?;
        let temp = Scratch::new(&repo.git_dir)?;
        let index = temp.path.join("amend-index");
        repo.init_index(self, &index, Some(owned.oid()))?;
        let tree = repo.write_tree(self, &index, watch.stop)?;
        let made = repo.make_commit(
            self,
            Candidate {
                temp: &temp,
                index: &index,
                tree: &tree,
                parent: owned.parent.as_deref(),
                amend: Some(owned.oid()),
                message: &message,
                head: &owned.head,
                rewritable: true,
            },
            watch,
        );
        let mut result = match made {
            Ok(result) => result,
            Err(MakeError::Commit(error)) => return Err(error),
            Err(MakeError::Tree { .. }) => {
                return Err(unsupported(
                    "A commit hook changed files while the message was saved. The commit keeps its old message.",
                ));
            }
        };
        let index_lock = IndexLock::acquire(repo)?;
        owned.verify(self)?;
        repo.publish(
            self,
            &owned.head,
            result.commit.oid(),
            &result.commit.reflog,
            |_| owned.verify(self),
        )?;
        drop(index_lock);
        repo.post_hooks(self, &temp, Some(owned.oid()), &mut result, watch);
        Ok(result)
    }

    /// Soft undo of a current locally created non-root commit.
    pub fn undo_commit(&self, owned: &OwnedCommit) -> Result<()> {
        let parent = owned
            .parent
            .as_deref()
            .ok_or(CommitError::RewriteUnavailable)?;
        let repo = &owned.repo;
        let _index_lock = IndexLock::acquire(repo)?;
        owned.verify(self)?;
        repo.publish(self, &owned.head, parent, "reset (GetContext undo)", |_| {
            owned.verify(self)
        })
    }
}

/// A commit that `undo_last_commit` took back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UndoneCommit {
    pub oid: String,
    pub parent: String,
    pub message: String,
}

impl Git {
    /// Moves the branch back to the parent of its newest commit. Files and
    /// staging stay as they are, so the commit's changes become staged ones.
    /// Only a plain commit that no remote-tracking branch holds qualifies. The
    /// reflog keeps the old commit.
    pub fn undo_last_commit(&self, cwd: &Path, reviewed_head: &str) -> Result<UndoneCommit> {
        let repo = Repo::open(self, cwd)?;
        let _index_lock = IndexLock::acquire(&repo)?;
        let head = repo.head(self)?;
        if head.oid.as_deref() != Some(reviewed_head) {
            return Err(CommitError::Drift);
        }
        let verify = || {
            repo.guard(self)?;
            if repo.head(self)? != head {
                return Err(CommitError::Drift);
            }
            if repo.published(self, reviewed_head)? {
                return Err(unsupported(
                    "This commit is on a remote already. Revert it instead of undoing it.",
                ));
            }
            repo.require_merged(self)
        };
        verify()?;
        let object = repo.query(self, &["cat-file", "commit", reviewed_head])?;
        let parents: Vec<_> = object
            .split(|byte| *byte == b'\n')
            .take_while(|line| !line.is_empty())
            .filter_map(|line| line.strip_prefix(b"parent "))
            .collect();
        let parent = match parents.as_slice() {
            [parent] => String::from_utf8_lossy(parent).into_owned(),
            [] => {
                return Err(unsupported(
                    "The first commit of a branch has nothing before it to go back to.",
                ));
            }
            _ => return Err(unsupported("A merge commit can’t be undone here.")),
        };
        let kept = format!("{parent}^{{commit}}");
        if !run(
            repo.command(self).args(["cat-file", "-e", &kept]),
            "cat-file",
            Instant::now(),
        )?
        .status
        .success()
        {
            return Err(unsupported(
                "The commit before this one is not on this PC, because the clone is shallow.",
            ));
        }
        let message = repo.query(
            self,
            &[
                "show",
                "-s",
                "--no-show-signature",
                "--encoding=UTF-8",
                "--format=%B",
                reviewed_head,
            ],
        )?;
        repo.publish(self, &head, &parent, "reset (GetContext undo)", |_| {
            verify()
        })?;
        Ok(UndoneCommit {
            oid: reviewed_head.to_owned(),
            parent,
            message: String::from_utf8_lossy(&message).trim_end().to_owned(),
        })
    }
}

impl CommitSnapshot {
    fn verify(&self, git: &Git) -> Result<()> {
        let repo = &self.repo;
        let same = || -> Result<bool> {
            Ok(repo.head(git)? == self.head && repo.entries(git, None)? == self.entries)
        };
        repo.guard(git)?;
        if !same()? {
            return Err(CommitError::Drift);
        }
        let paths: Vec<_> = self.files.keys().cloned().collect();
        let (files, problems) = repo.stamps(git, &paths, VERIFY_TIMEOUT)?;
        if !problems.is_empty() || files != self.files || !same()? {
            return Err(CommitError::Drift);
        }
        Ok(())
    }

    /// The outcome when hooks left other content in the commit's index.
    fn hook_staged(&self, git: &Git, index: &Path, hooks: &[HookOutput]) -> Result<CommitError> {
        let repo = &self.repo;
        let changes = repo.changes_from_head(git, index, None, &self.head)?;
        let side = |changes: &[CommitChange]| -> BTreeMap<Vec<u8>, Option<CommitBlob>> {
            changes
                .iter()
                .map(|change| (change.path.clone(), change.after.clone()))
                .collect()
        };
        let (old, new) = (side(&self.changes), side(&changes));
        let mut changed: Vec<_> = old
            .keys()
            .chain(new.keys())
            .filter(|path| old.get(*path) != new.get(*path))
            .cloned()
            .collect();
        changed.sort();
        changed.dedup();
        let others: Vec<_> = changed
            .iter()
            .filter(|path| !self.updates.contains_key(*path))
            .map(Vec::as_slice)
            .collect();
        if !others.is_empty() {
            return Ok(CommitError::Unsupported {
                reason: format!(
                    "A commit hook also staged {}, which you did not select. Nothing was committed. Include it, or change the hook.",
                    name_list(others)
                ),
            });
        }
        if changes.is_empty() {
            return Ok(unsupported(
                "A commit hook undid every selected change, so there is nothing to commit.",
            ));
        }
        let entries = repo.index_tree(git, Some(index))?;
        let paths: Vec<_> = self.files.keys().cloned().collect();
        let (files, _) = repo.stamps(git, &paths, VERIFY_TIMEOUT)?;
        Ok(CommitError::HookChanged {
            hook: "pre-commit",
            output: hook_text(hooks),
            changed,
            formatted: Some(Box::new(Self {
                updates: self
                    .updates
                    .keys()
                    .map(|path| (path.clone(), entries.get(path).cloned()))
                    .collect(),
                changes,
                files,
                stored: true,
                ..self.clone()
            })),
        })
    }
}

impl OwnedCommit {
    fn verify(&self, git: &Git) -> Result<()> {
        self.repo.guard(git)?;
        if !self.rewrite_allowed.load(Ordering::Relaxed) {
            return Err(CommitError::RewriteUnavailable);
        }
        if self.repo.published(git, self.oid())?
            || !self.repo.head(git).is_ok_and(|head| head == self.head)
            || !self.repo.has_rewrite_reflog(git, self)?
        {
            self.rewrite_allowed.store(false, Ordering::Relaxed);
            return Err(CommitError::RewriteUnavailable);
        }
        self.repo.require_merged(git)
    }
}

/// What each file in the Git folder says is in progress. Commits wait for it.
const OPERATIONS: [(&str, &str); 8] = [
    ("MERGE_HEAD", "merge"),
    ("MERGE_AUTOSTASH", "merge"),
    ("CHERRY_PICK_HEAD", "cherry-pick"),
    ("REVERT_HEAD", "revert"),
    ("BISECT_START", "bisect"),
    ("rebase-merge", "rebase"),
    ("rebase-apply", "rebase"),
    ("sequencer", "cherry-pick or revert"),
];

impl Repo {
    fn open(git: &Git, cwd: &Path) -> Result<Self> {
        if git.version()
            < (GitVersion {
                major: 2,
                minor: 47,
            })
        {
            let GitVersion { major, minor } = git.version();
            return Err(CommitError::Unsupported {
                reason: format!(
                    "Committing here needs Git 2.47 or newer, and this PC has Git {major}.{minor}. Update Git from git-scm.com, then restart the app."
                ),
            });
        }
        let root = canonical(cwd)?;
        let answer = git_text(
            git,
            &root,
            &[
                "rev-parse",
                "--show-toplevel",
                "--absolute-git-dir",
                "--show-object-format",
                "--show-ref-format",
                "--path-format=absolute",
                "--git-path",
                "objects",
            ],
        )?;
        let [reported, git_dir, format, refs, objects] = answer.split('\n').collect::<Vec<_>>()[..]
        else {
            return Err(unsupported("Git returned an incomplete response"));
        };
        if canonical(Path::new(reported))? != root {
            return Err(unsupported("Select the worktree root before committing"));
        }
        let oid_len = match format {
            "sha1" => 40,
            "sha256" => 64,
            _ => {
                return Err(unsupported(
                    "This repository uses an object format the app does not know. Commit from a terminal.",
                ));
            }
        };
        if refs != "files" {
            return Err(unsupported(
                "This repository keeps its branches in Git’s newer reftable format, which the app can’t write yet. Commit from a terminal. Reviewing works as usual.",
            ));
        }
        Ok(Self {
            git_dir: canonical(Path::new(git_dir))?,
            objects: canonical(Path::new(objects))?,
            root,
            oid_len,
        })
    }

    fn command(&self, git: &Git) -> Command {
        let mut command = commit_command(git, &self.root);
        command
            .env("GIT_DIR", &self.git_dir)
            .env("GIT_WORK_TREE", &self.root);
        command
    }

    fn query(&self, git: &Git, args: &[&str]) -> Result<Vec<u8>> {
        let label = args[0];
        Ok(run(self.command(git).args(args), label, Instant::now())?.checked(label, &self.root)?)
    }

    fn optional(&self, git: &Git, args: &[&str]) -> Result<Option<Vec<u8>>> {
        let label = args[0];
        let output = run(self.command(git).args(args), label, Instant::now())?;
        if output.status.code() == Some(1) && output.stdout.is_empty() && output.stderr.is_empty() {
            return Ok(None);
        }
        Ok(Some(output.checked(label, &self.root)?))
    }

    fn bool_config(&self, git: &Git, key: &str) -> Result<Option<bool>> {
        match self
            .optional(git, &["config", "--type=bool", "--get", key])?
            .as_deref()
        {
            None => Ok(None),
            Some(b"true\n") => Ok(Some(true)),
            Some(b"false\n") => Ok(Some(false)),
            _ => Err(unsupported("Invalid Git boolean config")),
        }
    }

    fn guard(&self, git: &Git) -> Result<()> {
        for (name, operation) in OPERATIONS {
            if missing_metadata(&self.git_dir.join(name))?.is_some() {
                return Err(CommitError::Unsupported {
                    reason: format!("Finish or abort the {operation} in this folder first"),
                });
            }
        }
        require_regular(&self.git_dir.join("HEAD"))?;
        // The second line is there only for a split index. The commit commands'
        // own core.splitIndex setting would hide it.
        let answer = git_line(
            run(
                background_command(git.executable(), &self.root).args([
                    "rev-parse",
                    "--absolute-git-dir",
                    "--shared-index-path",
                ]),
                "rev-parse",
                Instant::now(),
            )?
            .checked("rev-parse", &self.root)?,
        )?;
        let (git_dir, shared_index) = answer.split_once('\n').unwrap_or((&answer, ""));
        if canonical(Path::new(git_dir))? != self.git_dir {
            return Err(CommitError::Drift);
        }
        if !shared_index.is_empty() {
            return Err(unsupported(
                "This folder’s Git index is split in two files, which the app can’t write. Run git update-index --no-split-index in it, then commit again.",
            ));
        }
        Ok(())
    }

    fn head(&self, git: &Git) -> Result<Head> {
        // In the files backend HEAD must point directly to a single local
        // branch. Holding the prepared transaction then pins both files.
        let reference = self
            .optional(git, &["symbolic-ref", "--quiet", "--no-recurse", "HEAD"])?
            .ok_or_else(|| {
                unsupported("This folder is on no branch. Check out a branch, then commit.")
            })
            .and_then(git_line)?;
        if !reference.starts_with("refs/heads/")
            || reference
                .bytes()
                .any(|byte| byte.is_ascii_control() || byte == b' ')
            || self
                .optional(
                    git,
                    &["symbolic-ref", "--quiet", "--no-recurse", &reference],
                )?
                .is_some()
        {
            return Err(unsupported("HEAD must point directly to a local branch"));
        }
        let oid = self
            .optional(git, &["rev-parse", "--verify", "--quiet", "HEAD"])?
            .map(|bytes| self.oid(bytes))
            .transpose()?;
        Ok(Head { reference, oid })
    }

    fn oid(&self, bytes: Vec<u8>) -> Result<String> {
        let oid = git_line(bytes)?;
        self.check_oid(&oid)?;
        Ok(oid)
    }

    fn check_oid(&self, oid: &str) -> Result<()> {
        if oid.len() == self.oid_len && oid.bytes().all(|b| b.is_ascii_hexdigit()) {
            Ok(())
        } else {
            Err(unsupported("Invalid object ID returned by Git"))
        }
    }

    fn index(&self) -> Result<Option<LiveIndex>> {
        let path = self.git_dir.join("index");
        let Some(meta) = missing_metadata(&path)? else {
            return Ok(None);
        };
        check_regular(&path, &meta)?;
        Ok(Some(LiveIndex {
            bytes: read_limited(&path, MAX_INDEX)?,
            written: meta.modified().map_err(|error| io_error(&path, error))?,
        }))
    }

    /// Every index entry with its flags, for telling a real change of the
    /// index from a refresh of its file times.
    fn entries(&self, git: &Git, index: Option<&Path>) -> Result<Vec<u8>> {
        let mut command = self.command(git);
        if let Some(index) = index {
            command.env("GIT_INDEX_FILE", index);
        }
        command.args(["ls-files", "--stage", "-v", "-z"]);
        Ok(run_bounded(
            &mut command,
            "ls-files",
            Instant::now(),
            MAX_INDEX as usize,
            None,
        )?
        .checked("ls-files", &self.root)?)
    }

    fn require_merged(&self, git: &Git) -> Result<()> {
        if self.query(git, &["ls-files", "--unmerged"])?.is_empty() {
            Ok(())
        } else {
            Err(unsupported("Resolve the conflicts in this folder first"))
        }
    }

    fn index_tree(&self, git: &Git, index: Option<&Path>) -> Result<BTreeMap<Vec<u8>, CommitBlob>> {
        let mut cmd = self.command(git);
        if let Some(index) = index {
            cmd.env("GIT_INDEX_FILE", index);
        }
        let bytes = run_bounded(
            cmd.args(["ls-files", "--stage", "-z"]),
            "ls-files",
            Instant::now(),
            MAX_INDEX as usize,
            None,
        )?
        .checked("ls-files", &self.root)?;
        let mut entries = BTreeMap::new();
        let invalid = || unsupported("Git returned an unsupported tree or index entry");
        if bytes.is_empty() {
            return Ok(entries);
        }
        for entry in bytes
            .strip_suffix(b"\0")
            .ok_or_else(invalid)?
            .split(|b| *b == 0)
        {
            let at = entry.iter().position(|b| *b == b'\t').ok_or_else(invalid)?;
            let prefix = std::str::from_utf8(&entry[..at]).map_err(|_| invalid())?;
            let pieces = prefix.split(' ').collect::<Vec<_>>();
            let [mode, oid, stage] = pieces[..] else {
                return Err(invalid());
            };
            if stage != "0" {
                return Err(unsupported("Resolve the conflicts in this folder first"));
            }
            self.check_oid(oid)?;
            let blob = CommitBlob {
                mode: u32::from_str_radix(mode, 8).map_err(|_| invalid())?,
                oid: oid.to_owned(),
            };
            if entries.insert(entry[at + 1..].to_vec(), blob).is_some() {
                return Err(invalid());
            }
        }
        Ok(entries)
    }

    fn init_index(&self, git: &Git, index: &Path, parent: Option<&str>) -> Result<()> {
        run(
            self.command(git)
                .env("GIT_INDEX_FILE", index)
                .arg("read-tree")
                .arg(parent.unwrap_or("--empty")),
            "read-tree",
            Instant::now(),
        )?
        .checked("read-tree", &self.root)?;
        Ok(())
    }

    /// Sets the selected entries of the index that will be published.
    fn update_index(
        &self,
        git: &Git,
        index: &Path,
        updates: &BTreeMap<Vec<u8>, Option<CommitBlob>>,
        stop: &AtomicBool,
    ) -> Result<()> {
        let mut expected = self.index_tree(git, Some(index))?;
        for (path, blob) in updates {
            match blob {
                Some(blob) => expected.insert(path.clone(), blob.clone()),
                None => expected.remove(path),
            };
        }
        let entries = updates
            .iter()
            .map(|(path, blob)| (path.as_slice(), blob.as_ref()));
        self.write_entries(git, index, None, entries, stop)?;
        if self.index_tree(git, Some(index))? != expected {
            return Err(unsupported(
                "The selection overlaps other staged paths. Include them too, or unstage them.",
            ));
        }
        Ok(())
    }

    fn write_entries<'a>(
        &self,
        git: &Git,
        index: &Path,
        objects: Option<&Path>,
        entries: impl Iterator<Item = (&'a [u8], Option<&'a CommitBlob>)>,
        stop: &AtomicBool,
    ) -> Result<()> {
        let zero = "0".repeat(self.oid_len);
        // Delete first, so a folder can take the place of a file.
        let (mut input, mut added) = (Vec::new(), Vec::new());
        for (path, blob) in entries {
            let lines = if let Some(blob) = blob {
                write!(&mut added, "{:o} {}\t", blob.mode, blob.oid).expect("writing to Vec");
                &mut added
            } else {
                write!(&mut input, "0 {zero}\t").expect("writing to Vec");
                &mut input
            };
            lines.extend_from_slice(path);
            lines.push(0);
        }
        input.append(&mut added);
        if input.is_empty() {
            return Ok(());
        }
        let mut command = self.index_command(git, index, objects);
        command.args(["update-index", "-z", "--index-info"]);
        self.write_index(&mut command, "update-index", Some(input), stop)?
            .checked("update-index", &self.root)?;
        Ok(())
    }

    fn write_tree(&self, git: &Git, index: &Path, stop: &AtomicBool) -> Result<String> {
        let mut command = self.index_command(git, index, None);
        command.arg("write-tree");
        let output = self
            .write_index(&mut command, "write-tree", None, stop)?
            .checked("write-tree", &self.root)?;
        self.oid(output)
    }

    /// Runs a command that writes an index, which `write-tree` also does. Git
    /// then reads every file as new as the index again, such as those of a
    /// fresh checkout, and that runs their clean filters (Git LFS, for example).
    fn write_index(
        &self,
        command: &mut Command,
        label: &'static str,
        input: Option<Vec<u8>>,
        stop: &AtomicBool,
    ) -> Result<Output> {
        run_unlimited(command, label, input, stop, Afterwards::EndTree)
            .map_err(|error| stopped(error, "the commit"))
    }

    /// A commit is published once any remote-tracking ref contains it. The
    /// app's own push updates those refs, and so does an ordinary `git push`
    /// or fetch by an agent. A push to a bare URL that updates no
    /// remote-tracking ref cannot be observed.
    fn published(&self, git: &Git, oid: &str) -> Result<bool> {
        Ok(!self
            .query(
                git,
                &[
                    "for-each-ref",
                    "--format=%(refname)",
                    "--contains",
                    oid,
                    "refs/remotes",
                ],
            )?
            .is_empty())
    }

    fn has_rewrite_reflog(&self, git: &Git, commit: &OwnedCommit) -> Result<bool> {
        let expected = format!("{}\0{}\n", commit.oid(), commit.reflog);
        for reference in ["HEAD", commit.head.reference.as_str()] {
            if self.query(
                git,
                &["reflog", "show", "-1", "--format=%H%x00%gs", reference],
            )? != expected.as_bytes()
            {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

fn commit_command(git: &Git, cwd: &Path) -> Command {
    let mut command = background_command(git.executable(), cwd);
    command.envs([("GIT_NO_REPLACE_OBJECTS", "1"), ("GIT_EDITOR", ":")]);
    command.args([
        "-c",
        "core.splitIndex=false",
        "-c",
        "core.filesRefLockTimeout=100",
        "-c",
        "core.packedRefsTimeout=100",
    ]);
    command
}

fn git_text(git: &Git, cwd: &Path, args: &[&str]) -> Result<String> {
    let label = args[0];
    git_line(run(commit_command(git, cwd).args(args), label, Instant::now())?.checked(label, cwd)?)
}

fn git_line(mut bytes: Vec<u8>) -> Result<String> {
    if bytes.pop() != Some(b'\n') {
        return Err(unsupported("Git returned an incomplete response"));
    }
    String::from_utf8(bytes)
        .map_err(|_| unsupported("Git returned unsupported path or ref encoding"))
}

fn git_path(raw: &[u8]) -> Result<OsString> {
    let invalid = || unsupported("Git returned an unsafe file path");
    let path = os_string(raw).ok_or_else(invalid)?;
    if raw.is_empty()
        || raw.split(|b| *b == b'/').any(|part| {
            part.is_empty() || part == b"." || part == b".." || part.eq_ignore_ascii_case(b".git")
        })
        || (cfg!(windows) && raw.iter().any(|b| matches!(b, b'\\' | b':' | 0)))
        || !Path::new(&path)
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
    {
        return Err(invalid());
    }
    Ok(path)
}

fn unsupported(reason: impl Into<String>) -> CommitError {
    CommitError::Unsupported {
        reason: reason.into(),
    }
}

/// Up to three names, then how many more there are.
fn name_list<'a>(paths: impl IntoIterator<Item = &'a [u8]>) -> String {
    let names: Vec<_> = paths
        .into_iter()
        .map(|path| String::from_utf8_lossy(path).into_owned())
        .collect();
    let more = names.len().saturating_sub(3);
    let shown = names[..names.len() - more].join(", ");
    if more > 0 {
        format!("{shown} and {more} more")
    } else {
        shown
    }
}

/// The end of a hook's output, as plain text to show.
fn hook_text(hooks: &[HookOutput]) -> String {
    let mut lines = Vec::new();
    for hook in hooks {
        for text in [&hook.stdout, &hook.stderr] {
            // Of a progress line, only what it ended on.
            lines.extend(text.lines().map(|line| {
                let line = line.trim_end_matches('\r');
                line.rsplit('\r').next().unwrap_or(line)
            }));
        }
    }
    shown_lines(&lines.join("\n"), 60)
}

fn io_error(path: &Path, error: io::Error) -> CommitError {
    CommitError::Io {
        path: path.to_owned(),
        message: error.to_string(),
    }
}

fn canonical(path: &Path) -> Result<PathBuf> {
    let canonical = fs::canonicalize(path).map_err(|error| io_error(path, error))?;
    #[cfg(windows)]
    {
        use std::path::Prefix;
        let mut parts = canonical.components();
        if let Some(Component::Prefix(prefix)) = parts.next() {
            match prefix.kind() {
                Prefix::VerbatimDisk(letter) => {
                    // Git for Windows does not discover repositories from a
                    // verbatim Windows current directory.
                    return Ok(
                        PathBuf::from(format!("{}:", char::from(letter))).join(parts.as_path())
                    );
                }
                Prefix::VerbatimUNC(..) | Prefix::UNC(..) => {
                    return Err(unsupported("Safe commits need a folder on a local drive"));
                }
                _ => {}
            }
        }
    }
    Ok(canonical)
}

fn missing_metadata(path: &Path) -> Result<Option<fs::Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(meta) => Ok(Some(meta)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(io_error(path, error)),
    }
}

fn require_regular(path: &Path) -> Result<fs::Metadata> {
    let meta = fs::symlink_metadata(path).map_err(|error| io_error(path, error))?;
    check_regular(path, &meta)?;
    Ok(meta)
}

fn check_regular(path: &Path, meta: &fs::Metadata) -> Result<()> {
    if !meta.is_file() || meta.is_symlink() {
        return Err(CommitError::Unsupported {
            reason: format!("{} must be an ordinary file", path.display()),
        });
    }
    Ok(())
}

#[cfg(unix)]
fn permissions(meta: &fs::Metadata) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    meta.permissions().mode() & 0o7777
}
#[cfg(not(unix))]
fn permissions(meta: &fs::Metadata) -> u32 {
    u32::from(meta.permissions().readonly())
}

fn open_file(path: &Path) -> Result<File> {
    File::open(path).map_err(|error| io_error(path, error))
}

fn read_limited(path: &Path, max: u64) -> Result<Vec<u8>> {
    let mut contents = Vec::new();
    open_file(path)?
        .take(max + 1)
        .read_to_end(&mut contents)
        .map_err(|error| io_error(path, error))?;
    if contents.len() as u64 > max {
        return Err(unsupported(
            "Git index or message exceeds the supported size",
        ));
    }
    Ok(contents)
}

fn write_file(path: &Path, bytes: &[u8]) -> Result<()> {
    fs::write(path, bytes).map_err(|error| io_error(path, error))
}

struct Candidate<'a> {
    temp: &'a Scratch,
    index: &'a Path,
    tree: &'a str,
    parent: Option<&'a str>,
    amend: Option<&'a str>,
    message: &'a [u8],
    head: &'a Head,
    rewritable: bool,
}

enum MakeError {
    /// Hooks changed what the commit would hold.
    Tree {
        hooks: Vec<HookOutput>,
    },
    Commit(CommitError),
}

impl<E: Into<CommitError>> From<E> for MakeError {
    fn from(error: E) -> Self {
        Self::Commit(error.into())
    }
}

impl Repo {
    fn make_commit(
        &self,
        git: &Git,
        candidate: Candidate<'_>,
        watch: &CommitWatch<'_>,
    ) -> std::result::Result<CommitResult, MakeError> {
        let Candidate {
            temp,
            index,
            tree,
            parent,
            amend,
            message,
            head,
            rewritable,
        } = candidate;
        let msg_path = temp.path.join("COMMIT_EDITMSG");
        write_file(&msg_path, message)?;
        let identity = match amend {
            Some(amend) => self.query(git, &["cat-file", "commit", amend])?,
            None if self.missing_identity(git)?.is_some() => {
                return Err(CommitError::IdentityMissing.into());
            }
            None => [
                b"author ".to_vec(),
                self.query(git, &["var", "GIT_AUTHOR_IDENT"])?,
            ]
            .concat(),
        };
        let (name, email, date) = author(&identity)?;
        let author = [
            ("GIT_AUTHOR_NAME", name),
            ("GIT_AUTHOR_EMAIL", email),
            ("GIT_AUTHOR_DATE", date),
        ];
        let env = author.as_slice();
        let mut hooks = Vec::new();
        for (hook, args) in [
            ("pre-commit", &[][..]),
            (
                "prepare-commit-msg",
                &[msg_path.as_os_str(), OsStr::new("message")],
            ),
            ("commit-msg", &[msg_path.as_os_str()]),
        ] {
            let call = HookCall {
                index: Some(index),
                args,
                env,
                ..HookCall::default()
            };
            hooks.push(self.hook(git, hook, call, watch)?);
        }
        if self.write_tree(git, index, watch.stop)? != tree {
            return Err(MakeError::Tree { hooks });
        }
        self.clean_message(git, &msg_path)?;
        let mut command = self.command(git);
        command.envs(author);
        if let Some(encoding) = self.optional(git, &["config", "--get", "i18n.commitEncoding"])?
            && !git_line(encoding)?.eq_ignore_ascii_case("utf-8")
        {
            return Err(unsupported(
                "This repository sets i18n.commitEncoding to something other than UTF-8, which the app does not write. Commit from a terminal.",
            )
            .into());
        }
        command.arg("commit-tree").arg(tree);
        if let Some(parent) = parent {
            command.args(["-p", parent]);
        }
        let sign = self.bool_config(git, "commit.gpgSign")? == Some(true);
        if sign {
            no_console_prompt(&mut command);
            command.arg("-S");
            (watch.step)(CommitStep::Signing);
        }
        command.arg("-F").arg(&msg_path);
        // Signing can wait for a passphrase or a security key.
        let output = run_unlimited(
            &mut command,
            "commit-tree",
            None,
            watch.stop,
            Afterwards::LeaveRunning,
        )
        .map_err(|error| stopped(error, "the signature"))?;
        if sign && !output.status.success() {
            return Err(CommitError::NotSigned {
                output: shown_output(&String::from_utf8_lossy(&output.stderr)),
            }
            .into());
        }
        let oid = self.oid(output.checked("commit-tree", &self.root)?)?;
        let object = self.query(git, &["cat-file", "commit", &oid])?;
        let message_start = object
            .windows(2)
            .position(|pair| pair == b"\n\n")
            .ok_or(CommitError::InvalidMessage)?
            + 2;
        let message = String::from_utf8(object[message_start..].to_vec())
            .map_err(|_| CommitError::InvalidMessage)?;
        hooks.retain(|hook| !hook.stdout.is_empty() || !hook.stderr.is_empty());
        Ok(CommitResult {
            commit: OwnedCommit {
                repo: self.clone(),
                head: Head {
                    reference: head.reference.clone(),
                    oid: Some(oid),
                },
                parent: parent.map(str::to_owned),
                rewrite_allowed: AtomicBool::new(rewritable),
                reflog: format!(
                    "commit ({}GetContext {})",
                    if amend.is_some() { "amend, " } else { "" },
                    temp.path
                        .file_name()
                        .expect("scratch has a name")
                        .to_string_lossy()
                        .trim_start_matches("getcontext-commit-")
                ),
            },
            message,
            hooks,
            post_hook_errors: Vec::new(),
        })
    }

    fn clean_message(&self, git: &Git, path: &Path) -> Result<()> {
        let cleanup = self
            .optional(git, &["config", "--get", "commit.cleanup"])?
            .map(git_line)
            .transpose()?;
        require_regular(path)?;
        let message = match cleanup.as_deref() {
            Some("verbatim") => read_limited(path, MAX_MESSAGE)?,
            Some("strip") | Some("scissors") | Some("whitespace") | Some("default") | None => {
                let mut command = self.command(git);
                command.arg("stripspace");
                if cleanup.as_deref() == Some("strip") {
                    command.arg("--strip-comments");
                }
                // Bound input even if a hook replaced the message.
                read_limited(path, MAX_MESSAGE)?;
                run_with_stdin(
                    &mut command,
                    "stripspace",
                    Instant::now(),
                    COMMAND_TIMEOUT,
                    Stdio::from(open_file(path)?),
                )?
                .checked("stripspace", &self.root)?
            }
            _ => return Err(unsupported("Unsupported commit cleanup configuration")),
        };
        write_file(path, &validate_message(&message)?)
    }

    fn hook(
        &self,
        git: &Git,
        hook: &'static str,
        call: HookCall<'_>,
        watch: &CommitWatch<'_>,
    ) -> Result<HookOutput> {
        let HookCall {
            index,
            stdin,
            args,
            env,
        } = call;
        (watch.step)(CommitStep::Hook { hook });
        let mut command = hook_command(git.executable(), &self.root);
        command.envs(env.iter().map(|(name, value)| (*name, value)));
        // Native git commit exports GIT_INDEX_FILE for all commit hooks.
        let live_index = self.git_dir.join("index");
        command.env("GIT_INDEX_FILE", index.unwrap_or(&live_index));
        command.args(["hook", "run", "--ignore-missing"]);
        if let Some(stdin) = stdin {
            let mut option = OsString::from("--to-stdin=");
            option.push(stdin);
            command.arg(option);
        }
        command.arg(hook).arg("--").args(args);
        let output = run_unlimited(
            &mut command,
            hook,
            None,
            watch.stop,
            Afterwards::LeaveRunning,
        )
        .map_err(|error| stopped(error, hook_name(hook)))?;
        let result = HookOutput {
            hook,
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        };
        if !output.status.success() {
            return Err(CommitError::HookFailed {
                hook,
                output: hook_text(&[result]),
                code: output.status.code(),
            });
        }
        Ok(result)
    }

    fn post_hooks(
        &self,
        git: &Git,
        temp: &Scratch,
        amended: Option<&str>,
        result: &mut CommitResult,
        watch: &CommitWatch<'_>,
    ) {
        let record = |result: &mut CommitResult, output: Result<HookOutput>| match output {
            Ok(hook) if !hook.stdout.is_empty() || !hook.stderr.is_empty() => {
                result.hooks.push(hook)
            }
            Ok(_) => {}
            // The commit is done, so neither can say that nothing happened.
            Err(CommitError::HookFailed { hook, output, .. }) => {
                result.post_hook_errors.push(unsupported(format!(
                    "Committed, but the {hook} hook failed. {output}"
                )));
            }
            Err(CommitError::Stopped { step, .. }) => {
                result
                    .post_hook_errors
                    .push(unsupported(format!("Committed. You stopped {step}.")));
            }
            Err(error) => result.post_hook_errors.push(error),
        };
        record(
            result,
            self.hook(git, "post-commit", HookCall::default(), watch),
        );
        if let Some(amended) = amended {
            let path = temp.path.join("rewrite-input");
            let bytes = format!("{amended} {}\n", result.commit.oid());
            record(
                result,
                write_file(&path, bytes.as_bytes()).and_then(|()| {
                    let call = HookCall {
                        stdin: Some(&path),
                        args: &[OsStr::new("amend")],
                        ..HookCall::default()
                    };
                    self.hook(git, "post-rewrite", call, watch)
                }),
            );
        }
    }

    fn publish(
        &self,
        git: &Git,
        head: &Head,
        next: &str,
        reflog: &str,
        verify_while_locked: impl FnOnce(Instant) -> Result<()>,
    ) -> Result<()> {
        self.check_oid(next)?;
        let zero = "0".repeat(self.oid_len);
        let old = head.oid.as_deref().unwrap_or(&zero);
        let mut command = self.command(git);
        command.args(["update-ref", "--create-reflog", "--stdin", "-m", reflog]);
        let mut tx = RefTransaction::new(&mut command)?;
        let prepare = tx.send(
            &format!("start\nupdate HEAD {next} {old}\nprepare\n"),
            "prepare: ok",
        );
        if let Err(error) = prepare {
            if self.head(git).is_ok_and(|actual| &actual != head) {
                return Err(CommitError::Drift);
            }
            return Err(error.into());
        }
        // The files backend locks both HEAD and its referent on a dereferenced
        // update. This catches a same-OID switch even if it happens just before
        // Git starts taking its own locks.
        verify_while_locked(tx.started)?;
        tx.send("commit\n", "commit: ok")
            .map_err(|error| CommitError::PublicationUncertain {
                oid: next.to_owned(),
                error,
            })
    }

    fn with_published_ref_guard(
        &self,
        git: &Git,
        head: &Head,
        install_index: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        let oid = head.oid.as_deref().expect("published commit has an oid");
        let mut command = self.command(git);
        // This transaction only verifies and locks refs. The publication
        // transaction has already run the repository's reference hooks.
        command.args(["-c", "core.hooksPath=", "update-ref", "--stdin"]);
        let mut tx = RefTransaction::new(&mut command)?;
        tx.send(
            &format!("start\nverify HEAD {oid}\nprepare\n"),
            "prepare: ok",
        )?;
        // A dereferenced verify pins both HEAD and its current branch. Also
        // require the original branch in case HEAD switched at the same OID.
        if &self.head(git)? != head {
            return Err(CommitError::Drift);
        }
        install_index()
    }
}

fn validate_message(message: &[u8]) -> Result<Vec<u8>> {
    let text = std::str::from_utf8(message).map_err(|_| CommitError::InvalidMessage)?;
    if text.len() as u64 > MAX_MESSAGE || text.contains('\0') || text.trim().is_empty() {
        return Err(CommitError::InvalidMessage);
    }
    let mut message = message.to_vec();
    if !message.ends_with(b"\n") {
        message.push(b'\n');
    }
    Ok(message)
}

fn author(commit: &[u8]) -> Result<(OsString, OsString, OsString)> {
    let invalid = || unsupported("Cannot preserve the original commit author");
    let author = commit
        .split(|byte| *byte == b'\n')
        .take_while(|line| !line.is_empty())
        .find_map(|line| line.strip_prefix(b"author "))
        .ok_or_else(invalid)?;
    let lt = author
        .iter()
        .position(|byte| *byte == b'<')
        .ok_or_else(invalid)?;
    let gt = author[lt..]
        .iter()
        .position(|byte| *byte == b'>')
        .ok_or_else(invalid)?
        + lt;
    let name =
        os_string(author[..lt].strip_suffix(b" ").ok_or_else(invalid)?).ok_or_else(invalid)?;
    let email = os_string(&author[lt + 1..gt]).ok_or_else(invalid)?;
    let mut date = OsString::from("@");
    date.push(
        os_string(author[gt + 1..].strip_prefix(b" ").ok_or_else(invalid)?).ok_or_else(invalid)?,
    );
    Ok((name, email, date))
}

#[derive(Default)]
struct HookCall<'a> {
    /// The live index when unset.
    index: Option<&'a Path>,
    stdin: Option<&'a Path>,
    args: &'a [&'a OsStr],
    env: &'a [(&'a str, OsString)],
}

fn hook_name(hook: &'static str) -> &'static str {
    match hook {
        "pre-commit" => "the pre-commit hook",
        "prepare-commit-msg" => "the prepare-commit-msg hook",
        "commit-msg" => "the commit-msg hook",
        "post-commit" => "the post-commit hook",
        _ => "a commit hook",
    }
}

fn stopped(error: GitError, step: &'static str) -> CommitError {
    match error {
        GitError::Stopped { .. } => CommitError::Stopped {
            step,
            changed: Vec::new(),
        },
        error => error.into(),
    }
}

struct Scratch {
    path: PathBuf,
}

impl Scratch {
    fn new(git_dir: &Path) -> Result<Self> {
        static SEQUENCE: AtomicU64 = AtomicU64::new(0);
        for _ in 0..16 {
            let n = SEQUENCE.fetch_add(1, Ordering::Relaxed);
            let path = git_dir.join(format!("getcontext-commit-{}-{n}", std::process::id()));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self { path }),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(io_error(&path, error)),
            }
        }
        Err(unsupported("Could not create a private commit directory"))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// Only an index lock created by this operation is closed or removed here.
struct IndexLock {
    path: PathBuf,
    file: Option<File>,
    owned: bool,
}

impl IndexLock {
    #[cfg(windows)]
    fn preflight_replace(index: &Path) -> Result<()> {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Foundation::ERROR_SHARING_VIOLATION;
        use windows_sys::Win32::Storage::FileSystem::{DELETE, FILE_READ_ATTRIBUTES};

        // A reader can allow normal index reads while preventing replacement.
        // Probe exclusive delete access without changing the live file.
        match OpenOptions::new()
            .access_mode(DELETE | FILE_READ_ATTRIBUTES)
            .share_mode(0)
            .open(index)
        {
            Ok(file) => {
                let attributes = file.metadata().map_err(|error| io_error(index, error))?;
                if attributes.permissions().readonly() {
                    return Err(unsupported("The Git index is read-only"));
                }
                Ok(())
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) if error.raw_os_error() == Some(ERROR_SHARING_VIOLATION as i32) => {
                Err(CommitError::Busy {
                    lock: index.to_owned(),
                })
            }
            Err(error) => Err(io_error(index, error)),
        }
    }

    fn preflight(repo: &Repo) -> Result<()> {
        let path = repo.git_dir.join("index.lock");
        if missing_metadata(&path)?.is_some() {
            // Wait on a preexisting lock before spawning commit hooks.
            drop(Self::acquire(repo)?);
        }
        Ok(())
    }

    fn acquire(repo: &Repo) -> Result<Self> {
        let path = repo.git_dir.join("index.lock");
        let started = Instant::now();
        for delay in [15, 30, 60, 120, 125] {
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(file) => {
                    return Ok(Self {
                        path,
                        file: Some(file),
                        owned: true,
                    });
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    let remaining = INDEX_RETRY.saturating_sub(started.elapsed());
                    if remaining.is_zero() {
                        break;
                    }
                    thread::sleep(remaining.min(Duration::from_millis(delay)));
                }
                Err(error) => return Err(io_error(&path, error)),
            }
        }
        Err(CommitError::Busy { lock: path })
    }

    fn fill(&mut self, candidate: &Path) -> Result<()> {
        let file = self.file.as_mut().expect("lock file remains open");
        let mut source = open_file(candidate)?;
        let written = source.metadata().and_then(|meta| meta.modified());
        io::copy(&mut source, file)
            .and_then(|_| file.sync_all())
            .and_then(|()| file.set_modified(written?))
            .map_err(|error| io_error(&self.path, error))
    }

    fn install(mut self, index: &Path) -> Result<()> {
        drop(self.file.take());
        fs::rename(&self.path, index).map_err(|error| io_error(index, error))?;
        self.owned = false;
        Ok(())
    }
}

impl Drop for IndexLock {
    fn drop(&mut self) {
        drop(self.file.take());
        if self.owned {
            let _ = fs::remove_file(&self.path);
        }
    }
}

struct RefTransaction {
    child: Child,
    input: Option<ChildStdin>,
    responses: Receiver<String>,
    stderr: Option<thread::JoinHandle<io::Result<Vec<u8>>>>,
    started: Instant,
}

impl RefTransaction {
    fn new(command: &mut Command) -> std::result::Result<Self, GitError> {
        let started = Instant::now();
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| ref_io("spawn", error))?;
        let input = child.stdin.take();
        let stdout = child.stdout.take().expect("stdout was piped");
        let stderr = child.stderr.take().expect("stderr was piped");
        let (send, responses) = mpsc::sync_channel(8);
        let mut tx = Self {
            child,
            input,
            responses,
            stderr: None,
            started,
        };
        thread::Builder::new()
            .spawn(move || {
                // Git flushes one acknowledgment per phase. Hook output goes to
                // stderr and must not be interpreted as a transaction response.
                for line in BufReader::new(stdout)
                    .lines()
                    .map_while(std::result::Result::ok)
                {
                    if send.send(line).is_err() {
                        break;
                    }
                }
            })
            .map_err(|error| ref_io("start stdout reader", error))?;
        tx.stderr = Some(
            pipe_reader(stderr, 64 * 1024).map_err(|error| ref_io("start stderr reader", error))?,
        );
        Ok(tx)
    }

    fn send(&mut self, input: &str, expected: &str) -> std::result::Result<(), GitError> {
        if self.started.elapsed() >= REF_TIMEOUT {
            return Err(ref_timeout());
        }
        self.input
            .as_mut()
            .expect("stdin remains open")
            .write_all(input.as_bytes())
            .map_err(|error| ref_io("send transaction", error))?;
        loop {
            let remaining = REF_TIMEOUT.saturating_sub(self.started.elapsed());
            match self.responses.recv_timeout(remaining) {
                Ok(line) if line == expected => return Ok(()),
                Ok(line) if line == "start: ok" => {}
                Ok(_) => {
                    return Err(ref_io(
                        "read acknowledgment",
                        io::Error::other("unexpected Git response"),
                    ));
                }
                Err(mpsc::RecvTimeoutError::Timeout) => return Err(ref_timeout()),
                Err(mpsc::RecvTimeoutError::Disconnected) => return Err(self.failure()),
            }
        }
    }

    fn failure(&mut self) -> GitError {
        let status = self.child.try_wait().ok().flatten();
        let stderr = self
            .stderr
            .take()
            .filter(|reader| reader.is_finished())
            .and_then(|reader| reader.join().ok()?.ok())
            .unwrap_or_default();
        GitError::Failed {
            command: "update-ref".to_owned(),
            code: status.and_then(|status| status.code()),
            stderr: String::from_utf8_lossy(&stderr).trim().to_owned(),
        }
    }
}

impl Drop for RefTransaction {
    fn drop(&mut self) {
        // EOF aborts an uncommitted transaction using Git's own lock cleanup.
        // Bound the wait in case a user-defined reference hook has stalled.
        drop(self.input.take());
        let started = Instant::now();
        while started.elapsed() < Duration::from_millis(300) {
            if self.child.try_wait().ok().flatten().is_some() {
                return;
            }
            thread::sleep(Duration::from_millis(5));
        }
        if self.child.kill().is_ok() {
            let _ = self.child.wait();
        }
    }
}

fn ref_io(stage: &'static str, error: io::Error) -> GitError {
    GitError::Io {
        command: "update-ref".to_owned(),
        stage,
        message: error.to_string(),
    }
}

fn ref_timeout() -> GitError {
    GitError::Timeout {
        command: "update-ref".to_owned(),
        millis: REF_TIMEOUT.as_millis() as u64,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    pub(super) struct Fixture {
        pub(super) git: Git,
        pub(super) _temp: TempDir,
        pub(super) path: PathBuf,
    }

    impl Fixture {
        pub(super) fn new() -> Self {
            let git = Git::detect().expect("commit tests require local Git");
            let temp = TempDir::new().unwrap();
            let path = temp.path().join("fixture checkout");
            fs::create_dir(&path).unwrap();
            let fixture = Self {
                git,
                _temp: temp,
                path,
            };
            fixture.git(&["init", "-b", "main", "--template="]);
            for (key, value) in [
                ("user.name", "Fixture"),
                ("user.email", "fixture@example.invalid"),
                ("commit.gpgsign", "false"),
                ("core.autocrlf", "false"),
                ("core.hooksPath", ".git/hooks"),
            ] {
                fixture.git(&["config", "--local", key, value]);
            }
            fixture
        }

        pub(super) fn git(&self, args: &[&str]) -> Vec<u8> {
            let output = background_command(self.git.executable(), &self.path)
                .args(["-c", "core.hooksPath="])
                .args(args)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{args:?}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            output.stdout
        }

        pub(super) fn head(&self) -> String {
            git_line(self.git(&["rev-parse", "HEAD"])).unwrap()
        }

        pub(super) fn write(&self, path: &str, contents: &[u8]) {
            fs::write(self.path.join(path), contents).unwrap();
        }

        pub(super) fn seed(&self) {
            for name in ["a", "b", "c", "before"] {
                self.write(name, format!("original {name}\n").as_bytes());
            }
            self.git(&["add", "-A"]);
            self.git(&["commit", "-m", "fixture"]);
        }

        pub(super) fn snapshot(&self, source: CommitSource, path: &str) -> CommitSnapshot {
            self.git
                .preview_commit(&self.path, &[select(path, source)])
                .unwrap()
        }

        pub(super) fn hook(&self, name: &str, contents: &str) {
            let dir = self.path.join(".git/hooks");
            fs::create_dir_all(&dir).unwrap();
            let path = dir.join(name);
            fs::write(&path, format!("#!/bin/sh\nset -eu\n{contents}\n")).unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
            }
        }
    }

    pub(super) fn select(path: &str, source: CommitSource) -> CommitSelection {
        CommitSelection {
            path: path.as_bytes().to_vec(),
            source,
        }
    }

    pub(super) fn object_paths(path: &Path) -> Vec<PathBuf> {
        let mut paths = Vec::new();
        for entry in fs::read_dir(path).unwrap() {
            let entry = entry.unwrap();
            if entry.file_type().unwrap().is_dir() {
                paths.extend(object_paths(&entry.path()));
            } else {
                paths.push(entry.path());
            }
        }
        paths.sort();
        paths
    }

    #[test]
    fn preview_is_read_only_and_mixed_commit_preserves_excluded_staging() {
        let f = Fixture::new();
        f.seed();
        f.write("a", b"stage A\n");
        f.write("b", b"stage B\n");
        f.write("c", b"stage C\n");
        f.git(&["add", "a", "b", "c"]);
        f.write("a", b"unstaged A\n");
        f.write("b", b"unstaged B\n");
        f.write("c", b"unstaged C\n");
        f.write("new name", b"new\n");
        let index = f.path.join(".git/index");
        let original = fs::read(&index).unwrap();
        let objects = f.path.join(".git/objects");
        let paths = object_paths(&objects);
        let head = f.head();
        let snapshot = f
            .git
            .preview_commit(
                &f.path,
                &[
                    select("a", CommitSource::Staged),
                    select("b", CommitSource::Worktree),
                    select("new name", CommitSource::Worktree),
                ],
            )
            .unwrap();
        assert_eq!(snapshot.changes().len(), 3);
        assert_eq!(snapshot.head_oid(), Some(head.as_str()));
        assert_eq!(original, fs::read(&index).unwrap());
        assert_eq!(paths, object_paths(&objects));
        assert!(!f.path.join(".git/index.lock").exists());
        let result = f
            .git
            .apply_commit(&snapshot, "Review selected changes")
            .unwrap();
        assert_eq!(f.head(), result.commit.oid());
        assert_eq!(f.git(&["show", "HEAD:a"]), b"stage A\n");
        assert_eq!(f.git(&["show", "HEAD:b"]), b"unstaged B\n");
        assert_eq!(f.git(&["show", "HEAD:c"]), b"original c\n");
        assert_eq!(f.git(&["show", "HEAD:new name"]), b"new\n");
        assert_eq!(f.git(&["diff", "--cached", "--name-only"]), b"c\n");
        assert_eq!(f.git(&["show", ":c"]), b"stage C\n");
        assert_eq!(f.git(&["diff", "--name-only"]), b"a\nc\n");
    }

    #[test]
    fn rename_commits_both_paths_and_preserves_unstaged_edit() {
        let f = Fixture::new();
        f.seed();
        f.git(&["mv", "before", "résumé.txt"]);
        f.write("résumé.txt", b"dirty after rename\n");
        let snapshot = f.snapshot(CommitSource::Staged, "résumé.txt");
        assert_eq!(snapshot.changes().len(), 2);
        assert!(
            snapshot
                .changes()
                .iter()
                .any(|change| change.path == b"before" && change.after.is_none())
        );
        let result = f.git.apply_commit(&snapshot, "Rename").unwrap();
        assert_eq!(f.head(), result.commit.oid());
        assert_eq!(f.git(&["show", "HEAD:résumé.txt"]), b"original before\n");
        assert_eq!(f.git(&["ls-tree", "--name-only", "HEAD", "before"]), b"");
        assert_eq!(
            fs::read(f.path.join("résumé.txt")).unwrap(),
            b"dirty after rename\n"
        );
    }

    #[test]
    fn detects_raw_byte_drift_even_when_filtered_blob_is_unchanged() {
        let f = Fixture::new();
        f.seed();
        f.git(&["config", "core.autocrlf", "true"]);
        f.write("a", b"new\r\n");
        let snapshot = f.snapshot(CommitSource::Worktree, "a");
        f.write("a", b"new\n");
        let current = f.snapshot(CommitSource::Worktree, "a");
        assert_eq!(snapshot.changes(), current.changes());
        assert!(matches!(
            f.git.apply_commit(&snapshot, "stale"),
            Err(CommitError::Drift)
        ));
        f.git.apply_commit(&current, "fresh").unwrap();
        assert_eq!(f.git(&["show", "HEAD:a"]), b"new\n");
    }

    #[test]
    fn refuses_changed_head_new_staging_and_foreign_index_lock() {
        let f = Fixture::new();
        f.seed();
        f.write("a", b"selected\n");
        let snapshot = f.snapshot(CommitSource::Worktree, "a");
        let head = f.head();
        f.write("b", b"added by another tool\n");
        f.git(&["add", "b"]);
        assert!(matches!(
            f.git.apply_commit(&snapshot, "stale"),
            Err(CommitError::Drift)
        ));
        assert_eq!(f.head(), head);
        assert_eq!(f.git(&["show", ":b"]), b"added by another tool\n");

        let snapshot = f.snapshot(CommitSource::Worktree, "a");
        let lock = f.path.join(".git/index.lock");
        fs::write(&lock, b"foreign").unwrap();
        assert!(matches!(
            f.git.apply_commit(&snapshot, "busy"),
            Err(CommitError::Busy { .. })
        ));
        assert_eq!(fs::read(&lock).unwrap(), b"foreign");
        fs::remove_file(lock).unwrap();

        f.git(&["branch", "other"]);
        f.git(&["symbolic-ref", "HEAD", "refs/heads/other"]);
        assert_eq!(f.head(), head);
        assert!(matches!(
            f.git.apply_commit(&snapshot, "wrong checkout"),
            Err(CommitError::Drift)
        ));
    }

    #[test]
    fn prepared_transaction_rechecks_same_oid_checkout_identity() {
        let f = Fixture::new();
        f.seed();
        let repo = Repo::open(&f.git, &f.path).unwrap();
        let head = repo.head(&f.git).unwrap();
        let oid = f.head();
        f.git(&["commit", "--allow-empty", "-m", "candidate"]);
        let next = f.head();
        f.git(&["reset", "--soft", &oid]);
        f.git(&["branch", "other"]);
        f.git(&["symbolic-ref", "HEAD", "refs/heads/other"]);

        // Enter publication with an obsolete checkout identity and the same
        // HEAD oid, as if the switch occurred after the preflight read.
        let outcome = repo.publish(&f.git, &head, &next, "fixture", |_| {
            assert!(repo.git_dir.join("HEAD.lock").exists());
            assert!(repo.git_dir.join("refs/heads/other.lock").exists());
            assert!(f.git(&["rev-parse", "HEAD"]).starts_with(oid.as_bytes()));
            if repo.head(&f.git)? != head {
                return Err(CommitError::Drift);
            }
            Ok(())
        });
        assert!(matches!(outcome, Err(CommitError::Drift)));
        assert_eq!(f.head(), oid);
        assert_eq!(git_line(f.git(&["rev-parse", "main"])).unwrap(), oid);
        assert!(!repo.git_dir.join("HEAD.lock").exists());
        let current = repo.head(&f.git).unwrap();
        repo.with_published_ref_guard(&f.git, &current, || {
            assert!(repo.git_dir.join("HEAD.lock").exists());
            assert!(repo.git_dir.join("refs/heads/other.lock").exists());
            Ok(())
        })
        .unwrap();
        assert!(!repo.git_dir.join("HEAD.lock").exists());
        assert!(!repo.git_dir.join("refs/heads/other.lock").exists());
    }

    #[test]
    fn commit_hooks_see_selected_scope_and_edit_message() {
        let f = Fixture::new();
        f.seed();
        f.write("a", b"selected\n");
        f.write("b", b"excluded\n");
        f.git(&["add", "b"]);
        f.hook(
            "pre-commit",
            r#"[ "$(git diff --cached --name-only)" = a ]; printf 'pre hook\n'"#,
        );
        f.hook(
            "prepare-commit-msg",
            r#"printf '\nGenerated footer\n' >> "$1""#,
        );
        f.hook("commit-msg", r#"grep -q 'Generated footer' "$1""#);
        f.hook(
            "post-commit",
            r#"[ "$(git diff --cached --name-only)" = b ]; printf 'post hook\n'"#,
        );
        let snapshot = f.snapshot(CommitSource::Worktree, "a");
        let result = f.git.apply_commit(&snapshot, "My subject").unwrap();
        assert!(
            result.post_hook_errors.is_empty(),
            "{:?}",
            result.post_hook_errors
        );
        assert!(result.hooks.iter().any(|hook| hook.hook == "pre-commit"
            && (hook.stdout.contains("pre hook") || hook.stderr.contains("pre hook"))));
        assert!(result.hooks.iter().any(|hook| hook.hook == "post-commit"));
        assert_eq!(result.message, "My subject\n\nGenerated footer\n");
        assert_eq!(
            f.git(&["log", "-1", "--format=%B"]),
            b"My subject\n\nGenerated footer\n\n"
        );
    }

    #[test]
    fn hook_cannot_add_unconfirmed_content_or_switch_prepared_head() {
        let f = Fixture::new();
        f.seed();
        let head = f.head();
        f.write("a", b"selected\n");
        f.write("b", b"not selected\n");
        f.hook("pre-commit", "git add b");
        let snapshot = f.snapshot(CommitSource::Worktree, "a");
        assert!(matches!(
            f.git.apply_commit(&snapshot, "hook changed staging"),
            Err(CommitError::Unsupported { .. })
        ));
        assert_eq!(f.head(), head);
        assert_eq!(f.git(&["diff", "--cached", "--name-only"]), b"");

        f.hook("pre-commit", ":");
        f.git(&["branch", "other"]);
        f.hook(
            "reference-transaction",
            r#"
            if [ "$1" = prepared ]; then
                if git symbolic-ref HEAD refs/heads/other; then exit 8; fi
                if git add b; then exit 9; fi
                printf 'changed during reference prepare\n' > a
            fi
        "#,
        );
        let result = f.git.apply_commit(&snapshot, "hook changed bytes");
        assert!(matches!(result, Err(CommitError::Drift)), "{result:?}");
        assert_eq!(f.head(), head);
        assert_eq!(f.git(&["diff", "--cached", "--name-only"]), b"");
        assert_eq!(f.git(&["symbolic-ref", "HEAD"]), b"refs/heads/main\n");
        assert!(!f.path.join(".git/index.lock").exists());
        assert!(!f.path.join(".git/HEAD.lock").exists());
    }

    #[test]
    fn preserves_external_staging_written_before_index_lock() {
        let f = Fixture::new();
        f.seed();
        let head = f.head();
        f.write("a", b"selected\n");
        f.write("b", b"staged by another Git process\n");
        let snapshot = f.snapshot(CommitSource::Worktree, "a");
        f.hook("pre-commit", "unset GIT_INDEX_FILE; git add b");
        assert!(matches!(
            f.git.apply_commit(&snapshot, "stale"),
            Err(CommitError::Drift)
        ));
        assert_eq!(f.head(), head);
        assert_eq!(f.git(&["diff", "--cached", "--name-only"]), b"b\n");
        assert_eq!(f.git(&["show", ":b"]), b"staged by another Git process\n");
    }

    #[cfg(windows)]
    #[test]
    fn shared_live_index_blocks_publication_before_head_moves() {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{FILE_SHARE_READ, FILE_SHARE_WRITE};

        let f = Fixture::new();
        f.seed();
        let head = f.head();
        f.write("a", b"selected\n");
        f.write("b", b"excluded staging\n");
        f.git(&["add", "b"]);
        let snapshot = f.snapshot(CommitSource::Worktree, "a");
        let index = f.path.join(".git/index");
        let before = fs::read(&index).unwrap();
        let reader = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .open(&index)
            .unwrap();

        let result = f.git.apply_commit(&snapshot, "blocked");
        assert!(
            matches!(result, Err(CommitError::Busy { .. })),
            "{result:?}"
        );
        assert_eq!(f.head(), head);
        assert_eq!(fs::read(&index).unwrap(), before);
        assert!(!f.path.join(".git/index.lock").exists());

        drop(reader);
        f.git.apply_commit(&snapshot, "retry after close").unwrap();
        assert_eq!(f.git(&["show", "HEAD:a"]), b"selected\n");
        assert_eq!(f.git(&["diff", "--cached", "--name-only"]), b"b\n");
    }

    #[cfg(windows)]
    #[test]
    fn late_index_sharing_reports_published_commit_and_preserves_index() {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{FILE_SHARE_READ, FILE_SHARE_WRITE};

        let f = Fixture::new();
        f.seed();
        let head = f.head();
        f.write("a", b"first selected\n");
        f.write("b", b"second selected\n");
        f.write("c", b"excluded staging\n");
        f.git(&["add", "c"]);
        let snapshot = f
            .git
            .preview_commit(
                &f.path,
                &[
                    select("a", CommitSource::Worktree),
                    select("b", CommitSource::Worktree),
                ],
            )
            .unwrap();
        let index = f.path.join(".git/index");
        let before = fs::read(&index).unwrap();
        f.hook(
            "reference-transaction",
            r#"
            if [ "$1" = committed ]; then
                touch .git/refs-published
                i=0
                while [ ! -f .git/index-held ] && [ $i -lt 600 ]; do
                    i=$((i + 1))
                    sleep 0.1
                done
            fi
            "#,
        );
        let outcome = thread::scope(|scope| {
            let applying = scope.spawn(|| f.git.apply_commit(&snapshot, "late reader"));
            // As long as the commit runs, a busy machine is no failure.
            while !f.path.join(".git/refs-published").exists() {
                assert!(
                    !applying.is_finished(),
                    "the commit ended before its hook ran"
                );
                thread::sleep(Duration::from_millis(10));
            }
            let reader = OpenOptions::new()
                .read(true)
                .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
                .open(&index)
                .unwrap();
            f.write(".git/index-held", b"");
            let outcome = applying.join().unwrap();
            drop(reader);
            outcome
        });

        match outcome {
            Err(CommitError::IndexAfterCommit {
                oid,
                branch_ref,
                parent_oid,
                index_paths,
                ..
            }) => {
                assert_eq!(oid, f.head());
                assert_eq!(branch_ref, "refs/heads/main");
                assert_eq!(parent_oid.as_deref(), Some(head.as_str()));
                assert_eq!(&*index_paths, &[b"a".to_vec(), b"b".to_vec()]);
            }
            other => panic!("expected published commit with pending index: {other:?}"),
        }
        assert_eq!(f.git(&["show", "HEAD:a"]), b"first selected\n");
        assert_eq!(f.git(&["show", "HEAD:b"]), b"second selected\n");
        assert_eq!(fs::read(&index).unwrap(), before);
        assert_eq!(f.git(&["show", ":c"]), b"excluded staging\n");
        assert_eq!(f.git(&["diff", "--cached", "--name-only"]), b"a\nb\nc\n");
        assert!(!f.path.join(".git/index.lock").exists());
        assert!(!f.path.join(".git/HEAD.lock").exists());
    }

    #[test]
    fn preserves_index_written_by_committed_reference_hook() {
        let f = Fixture::new();
        f.seed();
        f.write("a", b"selected\n");
        f.write("b", b"staged externally\n");
        let snapshot = f.snapshot(CommitSource::Worktree, "a");
        f.hook(
            "reference-transaction",
            r#"
            if [ "$1" = committed ]; then
                cp .git/index .git/alternate-index
                GIT_INDEX_FILE="$PWD/.git/alternate-index" git add b
                cp .git/alternate-index .git/index
            fi
            "#,
        );

        let result = f.git.apply_commit(&snapshot, "published");
        assert!(
            matches!(result, Err(CommitError::IndexAfterCommit { .. })),
            "{result:?}"
        );
        assert_eq!(f.git(&["show", "HEAD:a"]), b"selected\n");
        assert_eq!(f.git(&["show", ":a"]), b"original a\n");
        assert_eq!(f.git(&["show", ":b"]), b"staged externally\n");
        assert!(!f.path.join(".git/index.lock").exists());
    }

    #[test]
    fn same_oid_branch_switch_after_publication_prevents_index_install() {
        let f = Fixture::new();
        f.seed();
        f.git(&["branch", "other"]);
        f.write("a", b"selected\n");
        let snapshot = f.snapshot(CommitSource::Worktree, "a");
        let index = f.path.join(".git/index");
        let before = fs::read(&index).unwrap();
        f.hook(
            "reference-transaction",
            r#"
            if [ "$1" = committed ]; then
                git -c core.hooksPath= update-ref refs/heads/other HEAD
                git -c core.hooksPath= symbolic-ref HEAD refs/heads/other
            fi
            "#,
        );

        let result = f.git.apply_commit(&snapshot, "published");
        assert!(
            matches!(
                result,
                Err(CommitError::IndexAfterCommit { ref oid, ref branch_ref, .. })
                    if *oid == f.head() && branch_ref == "refs/heads/main"
            ),
            "{result:?}"
        );
        assert_eq!(f.git(&["symbolic-ref", "HEAD"]), b"refs/heads/other\n");
        assert_eq!(f.git(&["show", "main:a"]), b"selected\n");
        assert_eq!(fs::read(&index).unwrap(), before);
        assert!(!f.path.join(".git/index.lock").exists());
        assert!(!f.path.join(".git/HEAD.lock").exists());
    }

    #[test]
    fn staged_deletion_is_explicit_even_when_path_was_recreated() {
        let f = Fixture::new();
        f.seed();
        f.git(&["rm", "a"]);
        f.write("a", b"recreated and untracked\n");
        let staged = f.snapshot(CommitSource::Staged, "a");
        let worktree = f.snapshot(CommitSource::Worktree, "a");
        assert!(staged.changes()[0].after.is_none());
        assert!(worktree.changes()[0].after.is_some());
        f.git.apply_commit(&staged, "Commit the deletion").unwrap();
        assert_eq!(f.git(&["ls-tree", "--name-only", "HEAD", "a"]), b"");
        assert_eq!(
            fs::read(f.path.join("a")).unwrap(),
            b"recreated and untracked\n"
        );
    }

    #[test]
    fn app_owned_amend_and_undo_preserve_dirty_work() {
        let f = Fixture::new();
        f.seed();
        let original = f.head();
        f.write("a", b"committed\n");
        let snapshot = f.snapshot(CommitSource::Worktree, "a");
        let first = f.git.apply_commit(&snapshot, "first subject").unwrap();
        f.write("a", b"new dirty bytes\n");
        f.write("b", b"new staging\n");
        f.git(&["add", "b"]);
        let index = fs::read(f.path.join(".git/index")).unwrap();
        f.hook(
            "post-rewrite",
            r#"
            [ "$1" = amend ]
            read old new
            test -n "$old"
            test "$new" = "$(git rev-parse HEAD)"
        "#,
        );

        let amend = f
            .git
            .amend_commit_message(&first.commit, "new subject")
            .unwrap();
        assert!(
            amend.post_hook_errors.is_empty(),
            "{:?}",
            amend.post_hook_errors
        );
        assert_eq!(f.git(&["show", "HEAD:a"]), b"committed\n");
        assert_eq!(f.git(&["log", "-1", "--format=%s"]), b"new subject\n");
        assert_eq!(amend.message, "new subject\n");
        assert_eq!(
            f.git(&[
                "show",
                "-s",
                "--format=%an%x00%ae%x00%at%x00%ai",
                first.commit.oid()
            ]),
            f.git(&[
                "show",
                "-s",
                "--format=%an%x00%ae%x00%at%x00%ai",
                amend.commit.oid()
            ]),
        );
        assert!(matches!(
            f.git.undo_commit(&first.commit),
            Err(CommitError::RewriteUnavailable)
        ));

        f.git.undo_commit(&amend.commit).unwrap();
        assert_eq!(f.head(), original);
        assert_eq!(fs::read(f.path.join(".git/index")).unwrap(), index);
        assert_eq!(fs::read(f.path.join("a")).unwrap(), b"new dirty bytes\n");
        assert_eq!(f.git(&["diff", "--cached", "--name-only"]), b"a\nb\n");
    }

    #[test]
    fn rewrite_receipt_stays_revoked_after_a_remote_ref_holds_the_commit() {
        let f = Fixture::new();
        f.seed();
        f.write("a", b"committed\n");
        let first = f
            .git
            .apply_commit(&f.snapshot(CommitSource::Worktree, "a"), "local")
            .unwrap();
        // A remote alone does not publish the commit: its message can still change.
        f.git(&["remote", "add", "fixture", "absent-fixture-remote"]);
        f.git(&["update-ref", "refs/remotes/fixture/main", "HEAD^"]);
        let amended = f
            .git
            .amend_commit_message(&first.commit, "local, renamed")
            .unwrap();
        // Once a remote-tracking ref holds it, it is published, and that stays.
        f.git(&[
            "update-ref",
            "refs/remotes/fixture/main",
            amended.commit.oid(),
        ]);
        assert!(matches!(
            f.git.undo_commit(&amended.commit),
            Err(CommitError::RewriteUnavailable)
        ));
        f.git(&["update-ref", "-d", "refs/remotes/fixture/main"]);
        f.git(&["remote", "remove", "fixture"]);
        assert!(matches!(
            f.git.undo_commit(&amended.commit),
            Err(CommitError::RewriteUnavailable)
        ));
        assert_eq!(f.head(), amended.commit.oid());
    }

    #[test]
    fn rewrite_receipt_cannot_regain_eligibility_after_a_ref_round_trip() {
        let f = Fixture::new();
        f.seed();
        f.write("a", b"committed\n");
        let first = f
            .git
            .apply_commit(&f.snapshot(CommitSource::Worktree, "a"), "local")
            .unwrap();
        f.git(&["reset", "--soft", "HEAD^"]);
        f.git(&["reset", "--soft", first.commit.oid()]);
        assert_eq!(f.head(), first.commit.oid());
        assert!(matches!(
            f.git.undo_commit(&first.commit),
            Err(CommitError::RewriteUnavailable)
        ));
    }

    #[test]
    fn linked_worktree_publishes_its_own_index_and_ref() {
        let f = Fixture::new();
        f.seed();
        let main = f.head();
        let linked = f._temp.path().join("linked");
        f.git(&["worktree", "add", "-b", "linked", linked.to_str().unwrap()]);
        fs::write(linked.join("a"), b"change in linked checkout\n").unwrap();
        let snapshot = f
            .git
            .preview_commit(&linked, &[select("a", CommitSource::Worktree)])
            .unwrap();
        assert_eq!(snapshot.branch_ref(), "refs/heads/linked");
        let result = f
            .git
            .apply_commit(&snapshot, "commit from linked checkout")
            .unwrap();
        assert_eq!(f.head(), main);
        assert_eq!(
            git_line(f.git(&["rev-parse", "linked"])).unwrap(),
            result.commit.oid()
        );
        assert_eq!(f.git(&["show", "linked:a"]), b"change in linked checkout\n");
        assert!(f.git.status(&linked).unwrap().entries.is_empty());
        f.git.undo_commit(&result.commit).unwrap();
        assert_eq!(
            f.git(&["rev-parse", "linked"]),
            f.git(&["rev-parse", "main"])
        );
    }

    #[test]
    fn refuses_permission_drift_and_split_index() {
        let f = Fixture::new();
        f.seed();
        f.write("a", b"selected\n");
        let snapshot = f.snapshot(CommitSource::Worktree, "a");
        let path = f.path.join("a");
        let original_permissions = fs::metadata(&path).unwrap().permissions();
        let mut permissions = original_permissions.clone();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            permissions.set_mode(permissions.mode() ^ 0o100);
        }
        #[cfg(not(unix))]
        permissions.set_readonly(true);
        fs::set_permissions(&path, permissions).unwrap();
        assert!(matches!(
            f.git.apply_commit(&snapshot, "changed permission"),
            Err(CommitError::Drift)
        ));
        fs::set_permissions(&path, original_permissions).unwrap();
        f.git(&["update-index", "--split-index"]);
        assert!(matches!(
            f.git
                .preview_commit(&f.path, &[select("a", CommitSource::Worktree)]),
            Err(CommitError::Unsupported { .. })
        ));
    }

    #[test]
    fn initial_commit_requires_no_existing_index_and_cant_be_undone() {
        let f = Fixture::new();
        f.write("first", b"hello\n");
        let snapshot = f.snapshot(CommitSource::Worktree, "first");
        assert_eq!(snapshot.head_oid(), None);
        let first = f.git.apply_commit(&snapshot, "initial commit").unwrap();
        assert_eq!(f.head(), first.commit.oid());
        assert_eq!(f.git(&["show", "HEAD:first"]), b"hello\n");
        assert!(matches!(
            f.git.undo_commit(&first.commit),
            Err(CommitError::RewriteUnavailable)
        ));
    }
}
