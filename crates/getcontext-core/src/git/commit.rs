//! Explicit, checkout-scoped commit confirmations and in-process ownership receipts.

use super::{
    BranchOid, Git, GitError, GitVersion, RenameKind, StatusEntry, background_command, os_string,
    pipe_reader, run, run_foreground, run_with_stdin,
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
use std::time::{Duration, Instant};

const COMMAND_TIMEOUT: Duration = Duration::from_secs(15);
const REF_TIMEOUT: Duration = Duration::from_secs(8);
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
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CommitChange {
    pub path: Vec<u8>,
    pub before: Option<CommitBlob>,
    pub after: Option<CommitBlob>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct CommitSnapshot {
    repo: Repo,
    head: Head,
    index: Option<Vec<u8>>,
    selection: Vec<CommitSelection>,
    changes: Vec<CommitChange>,
    index_updates: Vec<CommitChange>,
    files: BTreeMap<Vec<u8>, FileStamp>,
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
        reason: &'static str,
    },
    InvalidSelection {
        path: Vec<u8>,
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
            Self::Io { path, message } => write!(f, "{}: {message}", path.display()),
            Self::Unsupported { reason } => f.write_str(reason),
            Self::InvalidSelection { path } => {
                write!(
                    f,
                    "Cannot commit selected path {}",
                    String::from_utf8_lossy(path)
                )
            }
            Self::InvalidMessage => {
                f.write_str("Enter a nonempty UTF-8 commit message up to 64 KiB")
            }
            Self::NothingToCommit => {
                f.write_str("The selected changes do not change the commit tree")
            }
            Self::Drift => f.write_str("The checkout changed. Review the selection again."),
            Self::Busy { lock } => write!(f, "Git is busy with {}", lock.display()),
            Self::RewriteUnavailable => f.write_str("This commit is no longer eligible to rewrite"),
            Self::PublicationUncertain { oid, error } => {
                write!(
                    f,
                    "Check whether commit {oid} was published before retrying: {error}"
                )
            }
            Self::IndexAfterCommit { oid, message, .. } => {
                write!(
                    f,
                    "Commit {oid} was published but the index could not be updated: {message}"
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
    oid_len: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Head {
    reference: String,
    oid: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
enum FileStamp {
    Absent,
    Regular {
        raw_oid: String,
        permissions: u32,
        len: u64,
    },
}

impl Git {
    /// Read-only confirmation for a worktree root. Pass the exact same token to
    /// apply after manual entry or after an external message generator returns.
    pub fn preview_commit(
        &self,
        cwd: &Path,
        selection: &[CommitSelection],
    ) -> Result<CommitSnapshot> {
        let repo = Repo::open(self, cwd)?;
        repo.guard(self)?;
        let head = repo.head(self)?;
        let index = repo.index()?;
        let status = self.status(&repo.root)?;
        let status_head = match status.branch.oid {
            Some(BranchOid::Initial) => None,
            Some(BranchOid::Commit(ref oid)) => Some(oid),
            None => return Err(CommitError::Drift),
        };
        if status_head != head.oid.as_ref() {
            return Err(CommitError::Drift);
        }
        if status
            .entries
            .iter()
            .any(|entry| matches!(entry, StatusEntry::Unmerged { .. }))
        {
            return Err(unsupported("Resolve index conflicts before committing"));
        }
        let index_tree = repo.index_tree(self, None)?;
        let head_tree = repo.tree(self, head.oid.as_deref())?;
        let file_mode = repo.bool_config(self, "core.filemode")?.unwrap_or(true);
        let mut rows = BTreeMap::<_, Vec<_>>::new();
        for row in &status.entries {
            rows.entry(row.path()).or_default().push(row);
        }
        let mut selection = selection.to_vec();
        selection.sort_by(|left, right| left.path.cmp(&right.path));
        let mut files = BTreeMap::new();
        let mut changes = BTreeMap::new();
        for item in &selection {
            let path = item.path.as_slice();
            let invalid = || CommitError::InvalidSelection {
                path: item.path.clone(),
            };
            let entry = match rows.get(path).ok_or_else(invalid)?.as_slice() {
                [entry] => *entry,
                [
                    staged @ StatusEntry::Ordinary { change },
                    untracked @ StatusEntry::Untracked { .. },
                ] if change.index == super::ChangeCode::Deleted => match item.source {
                    CommitSource::Staged => *staged,
                    CommitSource::Worktree => *untracked,
                },
                _ => {
                    return Err(unsupported(
                        "The selection overlaps another change to the same path",
                    ));
                }
            };
            let mut mode = None;
            let mut staged = None;
            let mut rename_source = None;
            match entry {
                StatusEntry::Ordinary { change } | StatusEntry::RenamedOrCopied { change, .. } => {
                    if change.submodule.is_some() {
                        return Err(unsupported(
                            "Selected submodules require Git outside the app",
                        ));
                    }
                    if change.index != super::ChangeCode::Unchanged {
                        staged = Some((change.index_mode != 0).then(|| CommitBlob {
                            mode: change.index_mode,
                            oid: change.index_oid.clone(),
                        }));
                    }
                    mode = Some(change.worktree_mode);
                    if let StatusEntry::RenamedOrCopied { rename, .. } = entry {
                        if rename.kind != RenameKind::Rename
                            || rows.contains_key(rename.source.as_slice())
                        {
                            return Err(unsupported("The rename overlaps another change"));
                        }
                        if cfg!(windows)
                            && String::from_utf8_lossy(path).to_lowercase()
                                == String::from_utf8_lossy(&rename.source).to_lowercase()
                        {
                            return Err(unsupported(
                                "Case-only renames require Git outside the app",
                            ));
                        }
                        rename_source = Some(rename.source.as_slice());
                    }
                }
                StatusEntry::Untracked { .. } => {}
                _ => return Err(invalid()),
            }
            let stamp = repo.file_stamp(self, path)?;
            let after = match item.source {
                CommitSource::Staged => {
                    let after = staged.ok_or_else(invalid)?;
                    if after.as_ref() != index_tree.get(path) {
                        return Err(CommitError::Drift);
                    }
                    after
                }
                CommitSource::Worktree => match stamp {
                    FileStamp::Absent => {
                        if mode != Some(0) {
                            return Err(CommitError::Drift);
                        }
                        None
                    }
                    FileStamp::Regular { permissions, .. } => {
                        let untracked_mode = if file_mode && cfg!(unix) && permissions & 0o100 != 0
                        {
                            0o100755
                        } else {
                            0o100644
                        };
                        let mode = mode.unwrap_or(untracked_mode);
                        Some(CommitBlob {
                            mode,
                            oid: repo.worktree_oid(self, path, false)?,
                        })
                    }
                },
            };
            if files.insert(path.to_vec(), stamp).is_some() {
                return Err(invalid());
            }
            add_change(&mut changes, &head_tree, path, after)?;
            if let Some(source) = rename_source {
                let stamp = repo.file_stamp(self, source)?;
                if stamp != FileStamp::Absent
                    || index_tree.contains_key(source)
                    || !head_tree.contains_key(source)
                    || files.insert(source.to_vec(), stamp).is_some()
                {
                    return Err(unsupported("The original rename path changed"));
                }
                add_change(&mut changes, &head_tree, source, None)?;
            }
        }
        let index_updates: Vec<_> = changes.into_values().collect();
        let changes: Vec<_> = index_updates
            .iter()
            .filter(|c| c.before != c.after)
            .cloned()
            .collect();
        if changes.is_empty() {
            return Err(CommitError::NothingToCommit);
        }
        let snapshot = CommitSnapshot {
            repo,
            head,
            index,
            selection,
            changes,
            index_updates,
            files,
        };
        snapshot.verify(self)?;
        Ok(snapshot)
    }

    /// Apply a confirmation on a deliberate click. Failed attempts can leave
    /// unreachable objects. Ref and index publication use Git's usual ordering.
    pub fn apply_commit(&self, snapshot: &CommitSnapshot, message: &str) -> Result<CommitResult> {
        let message = validate_message(message.as_bytes())?;
        let current = self
            .preview_commit(&snapshot.repo.root, &snapshot.selection)
            .map_err(|error| match error {
                CommitError::NothingToCommit | CommitError::InvalidSelection { .. } => {
                    CommitError::Drift
                }
                other => other,
            })?;
        if &current != snapshot {
            return Err(CommitError::Drift);
        }
        let repo = &snapshot.repo;
        IndexLock::preflight(repo)?;
        let index = repo.git_dir.join("index");
        #[cfg(windows)]
        IndexLock::preflight_replace(&index)?;
        let temp = Scratch::new(&repo.git_dir)?;
        let staged = temp.path.join("commit-index");
        let preserved = temp.path.join("next-index");
        repo.init_index(self, &staged, snapshot.head.oid.as_deref())?;
        if let Some(bytes) = &snapshot.index {
            write_file(&preserved, bytes)?;
        } else {
            repo.init_index(self, &preserved, None)?;
        }

        for item in snapshot
            .selection
            .iter()
            .filter(|item| item.source == CommitSource::Worktree)
        {
            if let Some(change) = snapshot
                .changes
                .iter()
                .find(|change| change.path == item.path)
                && let Some(blob) = &change.after
                && repo.worktree_oid(self, &change.path, true)? != blob.oid
            {
                return Err(CommitError::Drift);
            }
        }
        // The commit index starts at HEAD. The published index starts at the
        // original index, so staging outside the selection is retained.
        repo.update_index(self, &staged, &snapshot.changes, &temp)?;
        repo.update_index(self, &preserved, &snapshot.index_updates, &temp)?;
        let tree = repo.write_tree(self, &staged)?;
        let mut result = repo.make_commit(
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
        )?;

        let mut index_lock = IndexLock::acquire(repo)?;
        index_lock.fill(&preserved)?;
        snapshot.verify(self)?;
        repo.publish(
            self,
            &snapshot.head,
            result.commit.oid(),
            &result.commit.reflog,
            |started| {
                snapshot.verify_with_budget(self, started, REF_TIMEOUT)?;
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
            if repo.index()? != snapshot.index {
                return Err(CommitError::Drift);
            }
            index_lock.install(&index)
        })
        .map_err(|error| CommitError::IndexAfterCommit {
            oid: result.commit.oid().to_owned(),
            branch_ref: snapshot.head.reference.clone(),
            parent_oid: snapshot.head.oid.clone(),
            index_paths: snapshot
                .index_updates
                .iter()
                .map(|change| change.path.clone())
                .collect(),
            message: error.to_string(),
        })?;
        repo.post_hooks(self, &temp, None, &mut result);
        Ok(result)
    }

    /// Change only the message of a current locally created commit. The live
    /// index and worktree are preserved, including later edits and staging.
    pub fn amend_commit_message(&self, owned: &OwnedCommit, message: &str) -> Result<CommitResult> {
        let message = validate_message(message.as_bytes())?;
        let repo = &owned.repo;
        owned.verify(self)?;
        IndexLock::preflight(repo)?;
        let temp = Scratch::new(&repo.git_dir)?;
        let index = temp.path.join("amend-index");
        repo.init_index(self, &index, Some(owned.oid()))?;
        let tree = repo.write_tree(self, &index)?;
        let mut result = repo.make_commit(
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
        )?;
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
        repo.post_hooks(self, &temp, Some(owned.oid()), &mut result);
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

fn add_change(
    changes: &mut BTreeMap<Vec<u8>, CommitChange>,
    head: &BTreeMap<Vec<u8>, CommitBlob>,
    path: &[u8],
    after: Option<CommitBlob>,
) -> Result<()> {
    let before = head.get(path).cloned();
    for blob in before.iter().chain(after.iter()) {
        if !matches!(blob.mode, 0o100644 | 0o100755) {
            return Err(unsupported(
                "Only regular file changes can be committed here",
            ));
        }
    }
    let change = CommitChange {
        path: path.to_vec(),
        before,
        after,
    };
    if changes.insert(change.path.clone(), change).is_some() {
        return Err(CommitError::InvalidSelection {
            path: path.to_vec(),
        });
    }
    Ok(())
}

impl CommitSnapshot {
    fn verify(&self, git: &Git) -> Result<()> {
        self.verify_with_budget(git, Instant::now(), COMMAND_TIMEOUT)
    }

    fn verify_with_budget(&self, git: &Git, started: Instant, timeout: Duration) -> Result<()> {
        let repo = &self.repo;
        repo.guard(git)?;
        if repo.head(git)? != self.head || repo.index()? != self.index {
            return Err(CommitError::Drift);
        }
        for (path, stamp) in &self.files {
            if repo.file_stamp_with_budget(git, path, started, timeout)? != *stamp {
                return Err(CommitError::Drift);
            }
        }
        if repo.head(git)? != self.head || repo.index()? != self.index {
            return Err(CommitError::Drift);
        }
        Ok(())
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
        if !self
            .repo
            .query(git, &["ls-files", "--unmerged"])?
            .is_empty()
        {
            return Err(unsupported("Resolve index conflicts before rewriting HEAD"));
        }
        Ok(())
    }
}

impl Repo {
    fn open(git: &Git, cwd: &Path) -> Result<Self> {
        if git.version()
            < (GitVersion {
                major: 2,
                minor: 47,
            })
        {
            return Err(unsupported("Safe commits require Git 2.47 or newer"));
        }
        let root = canonical(cwd)?;
        let reported = git_text(git, &root, &["rev-parse", "--show-toplevel"])?;
        if canonical(Path::new(&reported))? != root {
            return Err(unsupported("Select the worktree root before committing"));
        }
        let git_dir = canonical(Path::new(&git_text(
            git,
            &root,
            &["rev-parse", "--absolute-git-dir"],
        )?))?;
        let oid_len = match git_text(git, &root, &["rev-parse", "--show-object-format"])?.as_str() {
            "sha1" => 40,
            "sha256" => 64,
            _ => return Err(unsupported("Unsupported Git object format")),
        };
        if git_text(git, &root, &["rev-parse", "--show-ref-format"])? != "files" {
            return Err(unsupported(
                "Safe commits currently require Git's files ref backend",
            ));
        }
        Ok(Self {
            root,
            git_dir,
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
        for name in [
            "MERGE_HEAD",
            "MERGE_MSG",
            "MERGE_AUTOSTASH",
            "CHERRY_PICK_HEAD",
            "REVERT_HEAD",
            "BISECT_START",
            "SQUASH_MSG",
            "rebase-merge",
            "rebase-apply",
            "sequencer",
            "locked",
        ] {
            let path = self.git_dir.join(name);
            if missing_metadata(&path)?.is_some() {
                return Err(unsupported(
                    "Finish the in-progress Git operation or unlock the worktree",
                ));
            }
        }
        require_regular(&self.git_dir.join("HEAD"))?;
        if canonical(Path::new(&git_text(
            git,
            &self.root,
            &["rev-parse", "--absolute-git-dir"],
        )?))?
            != self.git_dir
        {
            return Err(CommitError::Drift);
        }
        let shared_index = run(
            background_command(git.executable(), &self.root)
                .args(["rev-parse", "--shared-index-path"]),
            "rev-parse",
            Instant::now(),
        )?
        .checked("rev-parse", &self.root)?;
        if self.bool_config(git, "core.sparseCheckout")? == Some(true) || !shared_index.is_empty() {
            return Err(unsupported(
                "Sparse and split indexes require Git outside the app",
            ));
        }
        Ok(())
    }

    fn head(&self, git: &Git) -> Result<Head> {
        // In the files backend HEAD must point directly to a single local
        // branch. Holding the prepared transaction then pins both files.
        let reference = self
            .optional(git, &["symbolic-ref", "--quiet", "--no-recurse", "HEAD"])?
            .ok_or_else(|| unsupported("Check out a named branch before committing"))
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

    fn index(&self) -> Result<Option<Vec<u8>>> {
        let path = self.git_dir.join("index");
        let Some(meta) = missing_metadata(&path)? else {
            return Ok(None);
        };
        check_regular(&path, &meta)?;
        Ok(Some(read_limited(&path, MAX_INDEX)?))
    }

    fn tree(&self, git: &Git, treeish: Option<&str>) -> Result<BTreeMap<Vec<u8>, CommitBlob>> {
        let Some(treeish) = treeish else {
            return Ok(BTreeMap::new());
        };
        let bytes = self.query(git, &["ls-tree", "-rz", "--full-tree", treeish])?;
        self.entries(&bytes, false)
    }

    fn index_tree(&self, git: &Git, index: Option<&Path>) -> Result<BTreeMap<Vec<u8>, CommitBlob>> {
        let mut cmd = self.command(git);
        if let Some(index) = index {
            cmd.env("GIT_INDEX_FILE", index);
        }
        let output = run(
            cmd.args(["ls-files", "--stage", "-z"]),
            "ls-files",
            Instant::now(),
        )?;
        self.entries(&output.checked("ls-files", &self.root)?, true)
    }

    fn entries(&self, bytes: &[u8], index: bool) -> Result<BTreeMap<Vec<u8>, CommitBlob>> {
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
            let [mode, second, third] = pieces[..] else {
                return Err(invalid());
            };
            let oid = if index {
                if third != "0" {
                    return Err(unsupported("Resolve index conflicts before committing"));
                }
                second
            } else {
                third
            };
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

    fn file_stamp(&self, git: &Git, raw: &[u8]) -> Result<FileStamp> {
        self.file_stamp_with_budget(git, raw, Instant::now(), COMMAND_TIMEOUT)
    }

    fn file_stamp_with_budget(
        &self,
        git: &Git,
        raw: &[u8],
        started: Instant,
        timeout: Duration,
    ) -> Result<FileStamp> {
        let path = git_path(raw)?;
        let mut absolute = self.root.clone();
        let mut components = Path::new(&path).components().peekable();
        while let Some(Component::Normal(part)) = components.next() {
            absolute.push(part);
            let Some(meta) = missing_metadata(&absolute)? else {
                return Ok(FileStamp::Absent);
            };
            if components.peek().is_some() {
                if !meta.is_dir() || is_redirect(&meta) {
                    return Err(unsupported(
                        "A selected path crosses a junction, symlink or non-directory",
                    ));
                }
                continue;
            }
            check_regular(&absolute, &meta)?;
            let output = run_with_stdin(
                self.command(git)
                    .args(["hash-object", "--no-filters", "--"])
                    .arg(&path),
                "hash-object",
                started,
                timeout,
                Stdio::null(),
            )?
            .checked("hash-object", &self.root)?;
            let after = require_regular(&absolute)?;
            if meta.len() != after.len()
                || permissions(&meta) != permissions(&after)
                || meta.modified().ok() != after.modified().ok()
            {
                return Err(CommitError::Drift);
            }
            return Ok(FileStamp::Regular {
                raw_oid: self.oid(output)?,
                permissions: permissions(&after),
                len: after.len(),
            });
        }
        Err(unsupported("Invalid selected file path"))
    }

    fn worktree_oid(&self, git: &Git, raw: &[u8], write: bool) -> Result<String> {
        let path = git_path(raw)?;
        let attr = run(
            self.command(git)
                .args(["check-attr", "-z", "filter", "--"])
                .arg(&path),
            "check-attr",
            Instant::now(),
        )?
        .checked("check-attr", &self.root)?;
        if attr.as_slice() != [raw, b"\0filter\0unspecified\0"].concat()
            && attr.as_slice() != [raw, b"\0filter\0unset\0"].concat()
        {
            return Err(unsupported(
                "Files with custom Git filters require Git outside the app",
            ));
        }
        // Prevent an attribute-only change from activating a configured
        // driver while Git opens the file. Configuration is trusted and
        // driver overrides have the same limits as the guarded status read.
        let mut cmd = self.command(git);
        git.disable_status_filters(&self.root, Instant::now(), &mut cmd)?;
        self.hash_worktree(cmd, &path, write)
    }

    fn hash_worktree(&self, mut cmd: Command, path: &OsStr, write: bool) -> Result<String> {
        let mut filter_path = OsString::from("--path=");
        filter_path.push(path);
        cmd.arg("hash-object").arg(filter_path);
        if write {
            cmd.arg("-w");
        }
        cmd.arg("--").arg(path);
        let output =
            run(&mut cmd, "hash-object", Instant::now())?.checked("hash-object", &self.root)?;
        self.oid(output)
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

    fn update_index(
        &self,
        git: &Git,
        index: &Path,
        changes: &[CommitChange],
        temp: &Scratch,
    ) -> Result<()> {
        let mut expected = self.index_tree(git, Some(index))?;
        let mut input = Vec::new();
        let zero = "0".repeat(self.oid_len);
        // Delete first so ordinary file/directory transitions can be checked
        // against the intended final set of paths.
        for change in changes.iter().filter(|change| change.after.is_none()) {
            expected.remove(&change.path);
            write!(&mut input, "0 {zero}\t").expect("writing to Vec");
            input.extend_from_slice(&change.path);
            input.push(0);
        }
        for change in changes.iter().filter(|change| change.after.is_some()) {
            let blob = change.after.as_ref().expect("filtered for presence");
            if expected.get(&change.path) == Some(blob) {
                continue;
            }
            expected.insert(change.path.clone(), blob.clone());
            write!(&mut input, "{:o} {}\t", blob.mode, blob.oid).expect("writing to Vec");
            input.extend_from_slice(&change.path);
            input.push(0);
        }
        if input.is_empty() {
            return Ok(());
        }
        let path = temp.path.join("index-input");
        write_file(&path, &input)?;
        run_with_stdin(
            self.command(git).env("GIT_INDEX_FILE", index).args([
                "update-index",
                "-z",
                "--index-info",
            ]),
            "update-index",
            Instant::now(),
            COMMAND_TIMEOUT,
            Stdio::from(open_file(&path)?),
        )?
        .checked("update-index", &self.root)?;
        if self.index_tree(git, Some(index))? != expected {
            return Err(unsupported("The selection overlaps other staged paths"));
        }
        Ok(())
    }

    fn write_tree(&self, git: &Git, index: &Path) -> Result<String> {
        let output = run(
            self.command(git)
                .env("GIT_INDEX_FILE", index)
                .arg("write-tree"),
            "write-tree",
            Instant::now(),
        )?
        .checked("write-tree", &self.root)?;
        self.oid(output)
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

fn unsupported(reason: &'static str) -> CommitError {
    CommitError::Unsupported { reason }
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
                    return Err(unsupported("Safe commits require a local checkout"));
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

fn check_regular(_path: &Path, meta: &fs::Metadata) -> Result<()> {
    if !meta.is_file() || is_redirect(meta) {
        return Err(unsupported(
            "Selected paths and Git metadata must be regular files",
        ));
    }
    Ok(())
}

#[cfg(windows)]
fn is_redirect(meta: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    meta.file_attributes() & 0x400 != 0
}
#[cfg(not(windows))]
fn is_redirect(meta: &fs::Metadata) -> bool {
    meta.is_symlink()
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

impl Repo {
    fn make_commit(&self, git: &Git, candidate: Candidate<'_>) -> Result<CommitResult> {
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
        let mut hooks = vec![
            self.hook(git, "pre-commit", Some(index), None, &[])?,
            self.hook(
                git,
                "prepare-commit-msg",
                Some(index),
                None,
                &[msg_path.as_os_str(), OsStr::new("message")],
            )?,
            self.hook(
                git,
                "commit-msg",
                Some(index),
                None,
                &[msg_path.as_os_str()],
            )?,
        ];
        if self.write_tree(git, index)? != tree {
            return Err(unsupported("A commit hook changed the confirmed staging"));
        }
        self.clean_message(git, &msg_path)?;
        let mut command = self.command(git);
        if let Some(amend) = amend {
            let original = self.query(git, &["cat-file", "commit", amend])?;
            let (name, email, date) = author(&original)?;
            command.envs([
                ("GIT_AUTHOR_NAME", name),
                ("GIT_AUTHOR_EMAIL", email),
                ("GIT_AUTHOR_DATE", date),
            ]);
        }
        if let Some(encoding) = self.optional(git, &["config", "--get", "i18n.commitEncoding"])?
            && !git_line(encoding)?.eq_ignore_ascii_case("utf-8")
        {
            return Err(unsupported("Only UTF-8 commit messages are supported"));
        }
        command.arg("commit-tree").arg(tree);
        if let Some(parent) = parent {
            command.args(["-p", parent]);
        }
        if self.bool_config(git, "commit.gpgSign")? == Some(true) {
            command.arg("-S");
        }
        command.arg("-F").arg(&msg_path);
        let output = run_foreground(&mut command, "commit-tree", Instant::now())?;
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
                        .trim_start_matches("igc-commit-")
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
        index: Option<&Path>,
        stdin: Option<&Path>,
        args: &[&OsStr],
    ) -> Result<HookOutput> {
        let mut command = self.command(git);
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
        let output = run_foreground(&mut command, hook, Instant::now())?;
        if !output.status.success() {
            return Err(output.checked(hook, &self.root).unwrap_err().into());
        }
        Ok(HookOutput {
            hook,
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        })
    }

    fn post_hooks(
        &self,
        git: &Git,
        temp: &Scratch,
        amended: Option<&str>,
        result: &mut CommitResult,
    ) {
        let record = |result: &mut CommitResult, output: Result<HookOutput>| match output {
            Ok(hook) if !hook.stdout.is_empty() || !hook.stderr.is_empty() => {
                result.hooks.push(hook)
            }
            Ok(_) => {}
            Err(error) => result.post_hook_errors.push(error),
        };
        record(result, self.hook(git, "post-commit", None, None, &[]));
        if let Some(amended) = amended {
            let path = temp.path.join("rewrite-input");
            let bytes = format!("{amended} {}\n", result.commit.oid());
            record(
                result,
                write_file(&path, bytes.as_bytes()).and_then(|()| {
                    self.hook(
                        git,
                        "post-rewrite",
                        None,
                        Some(&path),
                        &[OsStr::new("amend")],
                    )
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

struct Scratch {
    path: PathBuf,
}

impl Scratch {
    fn new(git_dir: &Path) -> Result<Self> {
        static SEQUENCE: AtomicU64 = AtomicU64::new(0);
        for _ in 0..16 {
            let n = SEQUENCE.fetch_add(1, Ordering::Relaxed);
            let path = git_dir.join(format!("igc-commit-{}-{n}", std::process::id()));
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
        io::copy(&mut open_file(candidate)?, file)
            .and_then(|_| file.sync_all())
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

    struct Fixture {
        git: Git,
        _temp: TempDir,
        path: PathBuf,
    }

    impl Fixture {
        fn new() -> Self {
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

        fn git(&self, args: &[&str]) -> Vec<u8> {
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

        fn head(&self) -> String {
            git_line(self.git(&["rev-parse", "HEAD"])).unwrap()
        }

        fn write(&self, path: &str, contents: &[u8]) {
            fs::write(self.path.join(path), contents).unwrap();
        }

        fn seed(&self) {
            for name in ["a", "b", "c", "before"] {
                self.write(name, format!("original {name}\n").as_bytes());
            }
            self.git(&["add", "-A"]);
            self.git(&["commit", "-m", "fixture"]);
        }

        fn snapshot(&self, source: CommitSource, path: &str) -> CommitSnapshot {
            self.git
                .preview_commit(&self.path, &[select(path, source)])
                .unwrap()
        }

        fn hook(&self, name: &str, contents: &str) {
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

    fn select(path: &str, source: CommitSource) -> CommitSelection {
        CommitSelection {
            path: path.as_bytes().to_vec(),
            source,
        }
    }

    fn object_paths(path: &Path) -> Vec<PathBuf> {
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
                for i in $(seq 1 40); do
                    [ ! -f .git/index-held ] || exit 0
                    sleep 0.1
                done
            fi
            "#,
        );
        let outcome = thread::scope(|scope| {
            let applying = scope.spawn(|| f.git.apply_commit(&snapshot, "late reader"));
            let started = Instant::now();
            while !f.path.join(".git/refs-published").exists() {
                assert!(started.elapsed() < Duration::from_secs(15));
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
