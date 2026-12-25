//! Guarded review queries. Paths retain Git's original bytes and refs are pinned to OIDs.

use super::{Git, GitError, background_command, os_string, run_bounded, run_patch_output};
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

mod local;
mod pull_request;

pub use local::LocalFile;

pub const REVIEW_FILE_LIMIT: usize = 2 * 1024 * 1024;
pub const REVIEW_PATCH_LIMIT: usize = 4 * 1024 * 1024;
pub const REVIEW_HISTORY_LIMIT: usize = 500;
const LIST_LIMIT: usize = 8 * 1024 * 1024;
const REF_LIMIT: usize = 2000;
/// Longest message body sent with a commit row.
const BODY_LIMIT: usize = 8 * 1024;
const ROW_FORMAT: &str = "--format=%H%x00%P%x00%an%x00%ae%x00%at%x00%s%x00%b";
const ROW_FORMAT_WITHOUT_BODY: &str = "--format=%H%x00%P%x00%an%x00%ae%x00%at%x00%s%x00";
pub(super) const ROW_FIELDS: usize = 7;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewRange {
    pub before: Option<String>,
    pub after: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HistoryPage {
    pub tip: Option<String>,
    pub commits: Vec<ReviewCommit>,
    pub next_offset: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReviewCommit {
    pub oid: String,
    pub parents: Vec<String>,
    pub author_name: String,
    pub author_email: String,
    pub authored_at: i64,
    pub subject: String,
    /// The message after the subject, trimmed. A long one ends in "…". Empty
    /// also when the messages of a whole list are too large to read at once.
    pub body: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReviewRef {
    pub name: Vec<u8>,
    /// The target object. For annotated tags this is the tag object.
    pub oid: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReviewRefs {
    pub refs: Vec<ReviewRef>,
    pub has_more: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TreeEntry {
    /// Name relative to the requested directory.
    pub name: Vec<u8>,
    pub oid: String,
    pub mode: u32,
    pub kind: TreeKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TreeKind {
    Directory,
    File,
    Symlink,
    Submodule,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReviewTree {
    pub commit: Option<String>,
    pub entries: Vec<TreeEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReviewChange {
    pub path: Vec<u8>,
    pub old_path: Option<Vec<u8>>,
    pub kind: ReviewChangeKind,
    pub similarity: Option<u8>,
    pub before: Option<ReviewSide>,
    pub after: Option<ReviewSide>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewChangeKind {
    Added,
    Modified,
    Deleted,
    Renamed,
    Copied,
    TypeChanged,
    Unmerged,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReviewSide {
    pub oid: Option<String>,
    pub mode: u32,
}

/// A file's normalized tree transition. Scope this key to the repository.
/// Commit IDs, diff similarity and presentation are independent of this key.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct ReviewIdentity {
    pub path: Vec<u8>,
    pub old_path: Option<Vec<u8>>,
    pub kind: ReviewChangeKind,
    pub before: Option<ReviewIdentitySide>,
    pub after: Option<ReviewIdentitySide>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct ReviewIdentitySide {
    pub oid: String,
    pub mode: u32,
}

impl ReviewChange {
    /// Build an identity from Git's known object IDs. For a patch with worktree
    /// contents, use `PatchMetadata::review_identity` for the normalized result.
    pub fn review_identity(&self) -> Option<ReviewIdentity> {
        self.identity_with_worktree_oid(None)
    }

    fn identity_with_worktree_oid(&self, worktree_oid: Option<&str>) -> Option<ReviewIdentity> {
        if self.kind == ReviewChangeKind::Unmerged
            || (self.before.is_none() && self.after.is_none())
        {
            return None;
        }
        let side = |side: &ReviewSide, fallback: Option<&str>| {
            Some(ReviewIdentitySide {
                oid: side.oid.as_deref().or(fallback)?.to_owned(),
                mode: side.mode,
            })
        };
        Some(ReviewIdentity {
            path: self.path.clone(),
            old_path: self.old_path.clone(),
            kind: self.kind,
            before: match self.before.as_ref() {
                Some(before) => Some(side(before, None)?),
                None => None,
            },
            after: match self.after.as_ref() {
                Some(after) => Some(side(after, worktree_oid)?),
                None => None,
            },
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LocalDiff {
    Staged,
    Unstaged,
    Untracked,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Default)]
pub struct FileMetadata {
    pub size: u64,
    pub too_large: bool,
    /// Unknown when the file exceeds the read limit.
    pub binary: Option<bool>,
    pub lfs: Option<LfsPointer>,
    pub line_endings: Option<LineEndings>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LineEndings {
    None,
    Lf,
    Crlf,
    Mixed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LfsPointer {
    pub sha256: String,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewFile {
    pub metadata: FileMetadata,
    /// Empty when too_large is true.
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Default)]
pub struct PatchMetadata {
    pub change: Option<ReviewChange>,
    /// Comparable with an identity from a staged or committed change. A
    /// worktree OID hashes the guarded bytes and need not exist in Git's store.
    /// Unavailable worktree normalization (including external filters) yields None.
    pub review_identity: Option<ReviewIdentity>,
    pub before: Option<FileMetadata>,
    pub after: Option<FileMetadata>,
    pub binary: bool,
    pub line_endings_only: bool,
    pub too_large: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ReviewPatch {
    pub metadata: PatchMetadata,
    /// Unified patch bytes. Empty when too_large is true.
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "detail", rename_all = "snake_case")]
pub enum ReviewError {
    Git(GitError),
    InvalidRevision,
    InvalidPath,
    InvalidLimit,
    MissingRevision,
    UnrelatedHistories,
    MissingPath,
    NotDirectory,
    NotFile,
    UnsafeWorktreePath,
    WorktreeChanged,
    MultipleChanges,
    UnexpectedOutput(&'static str),
    /// Windows could not open or read a file of the checkout.
    Unreadable(String),
    /// A newer search took this one's place.
    SearchReplaced,
}

impl From<GitError> for ReviewError {
    fn from(error: GitError) -> Self {
        Self::Git(error)
    }
}

impl std::fmt::Display for ReviewError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Git(error) => error.fmt(f),
            Self::InvalidRevision => {
                f.write_str("This is not a branch, tag or commit the app can open.")
            }
            Self::InvalidPath => {
                f.write_str("The app cannot open a file with this name on this computer.")
            }
            Self::InvalidLimit => {
                f.write_str("This place in the history cannot be opened. Refresh and try again.")
            }
            Self::MissingRevision => f.write_str(
                "This commit or branch is not on this computer anymore. Refresh and try again.",
            ),
            Self::UnrelatedHistories => {
                f.write_str("These branches have no commit in common, so they cannot be compared.")
            }
            Self::MissingPath => f.write_str(
                "This file or folder does not exist here anymore. Refresh and try again.",
            ),
            Self::NotDirectory => f.write_str("This is not a folder."),
            Self::NotFile => f.write_str("This is not a file."),
            Self::UnsafeWorktreePath => f.write_str(
                "This path goes through a link to another place, so the app does not open it.",
            ),
            Self::WorktreeChanged => {
                f.write_str("The file changed while it was read. Refresh and try again.")
            }
            Self::MultipleChanges => {
                f.write_str("This file has several changes at once. Refresh and try again.")
            }
            Self::UnexpectedOutput(label) => {
                write!(
                    f,
                    "Git answered in a form the app does not know (git {label})."
                )
            }
            Self::Unreadable(reason) => write!(f, "The app could not read this file: {reason}"),
            Self::SearchReplaced => f.write_str("A newer search replaced this one."),
        }
    }
}

impl std::error::Error for ReviewError {}

type Result<T> = std::result::Result<T, ReviewError>;

impl Git {
    /// Returns a pinned commit. An unborn HEAD returns None.
    pub fn resolve_review_ref(&self, cwd: &Path, revision: &[u8]) -> Result<Option<String>> {
        Review::new(self, cwd)?.resolve(revision)
    }

    /// Pass the returned tip as revision when requesting later history pages.
    pub fn history(
        &self,
        cwd: &Path,
        revision: &[u8],
        offset: usize,
        limit: usize,
    ) -> Result<HistoryPage> {
        if !(1..=REVIEW_HISTORY_LIMIT).contains(&limit) || offset > i32::MAX as usize - limit {
            return Err(ReviewError::InvalidLimit);
        }
        let review = Review::new(self, cwd)?;
        let tip = review.resolve(revision)?;
        let mut commits = Vec::new();
        if let Some(tip) = &tip {
            commits = review.log(&[&format!("--skip={offset}"), tip], limit + 1, false)?;
        }
        let next_offset = (commits.len() > limit).then_some(offset + limit);
        commits.truncate(limit);
        Ok(HistoryPage {
            tip,
            commits,
            next_offset,
        })
    }

    pub fn review_refs(&self, cwd: &Path) -> Result<ReviewRefs> {
        let review = Review::new(self, cwd)?;
        let bytes = review.query(
            &[
                "for-each-ref",
                "--sort=refname",
                "--format=%(refname)%00%(objectname)",
                &format!("--count={}", REF_LIMIT + 1),
                "refs/heads",
                "refs/remotes",
                "refs/tags",
            ],
            LIST_LIMIT,
        )?;
        let mut refs = Vec::new();
        for row in records(&bytes, b'\n', "for-each-ref")? {
            let (name, object) = split_at(row, b'\0', "for-each-ref")?;
            refs.push(ReviewRef {
                name: name.to_vec(),
                oid: oid(object)?,
            });
        }
        let has_more = refs.len() > REF_LIMIT;
        refs.truncate(REF_LIMIT);
        Ok(ReviewRefs { refs, has_more })
    }

    /// Resolves a commit and its first parent. A shallow boundary is treated as a root.
    pub fn commit_range(&self, cwd: &Path, revision: &[u8]) -> Result<ReviewRange> {
        let review = Review::new(self, cwd)?;
        let after = review
            .resolve(revision)?
            .ok_or(ReviewError::MissingRevision)?;
        let bytes = review.query(&["rev-list", "--parents", "-n1", &after, "--"], LIST_LIMIT)?;
        let mut fields = trim_lf(&bytes).split(|byte| *byte == b' ');
        if fields.next().map(oid).transpose()?.as_ref() != Some(&after) {
            return Err(ReviewError::UnexpectedOutput("rev-list"));
        }
        let before = fields.next().map(oid).transpose()?;
        Ok(ReviewRange { before, after })
    }

    /// Pins the merge base and head to reuse when opening individual files.
    pub fn branch_range(&self, cwd: &Path, base: &[u8], head: &[u8]) -> Result<ReviewRange> {
        let review = Review::new(self, cwd)?;
        let base = review.resolve(base)?.ok_or(ReviewError::MissingRevision)?;
        let after = review.resolve(head)?.ok_or(ReviewError::MissingRevision)?;
        let mut command = review.command();
        command.args(["merge-base", &base, &after]);
        let output = run_bounded(&mut command, "merge-base", review.started, 128, None)?;
        if no_match(&output) {
            return Err(ReviewError::UnrelatedHistories);
        }
        let before = oid(trim_lf(&output.checked("merge-base", cwd)?))?;
        Ok(ReviewRange {
            before: Some(before),
            after,
        })
    }

    pub fn range_files(&self, cwd: &Path, range: &ReviewRange) -> Result<Vec<ReviewChange>> {
        let review = Review::new(self, cwd)?;
        let mut command = review.range_diff(range)?;
        command.arg("--");
        let bytes = review.output(&mut command, "diff-tree", LIST_LIMIT)?;
        Ok(parse_raw(&bytes, false)?.0)
    }

    /// Lists direct children only. Pass an empty path for the root, and reuse
    /// the returned commit to keep subsequent directory opens on the same tree.
    pub fn review_tree(&self, cwd: &Path, revision: &[u8], directory: &[u8]) -> Result<ReviewTree> {
        let review = Review::new(self, cwd)?;
        let commit = review.resolve(revision)?;
        let entries = if let Some(commit) = &commit {
            let tree = review.tree_object(commit, directory)?;
            parse_tree(&review.query(&["ls-tree", "--full-tree", "-z", &tree], LIST_LIMIT)?)?
        } else {
            if !directory.is_empty() {
                return Err(ReviewError::MissingPath);
            }
            Vec::new()
        };
        Ok(ReviewTree { commit, entries })
    }

    pub fn read_commit_file(&self, cwd: &Path, revision: &[u8], path: &[u8]) -> Result<ReviewFile> {
        let review = Review::new(self, cwd)?;
        let commit = review
            .resolve(revision)?
            .ok_or(ReviewError::MissingRevision)?;
        let (directory, name) = split_path(path)?;
        let tree = review.tree_object(&commit, directory)?;
        let mut command = review.command();
        command
            .arg("--literal-pathspecs")
            .args(["ls-tree", "--full-tree", "-z", &tree, "--"])
            .arg(git_path(name)?);
        let bytes = review.output(&mut command, "ls-tree", LIST_LIMIT)?;
        let entry = parse_tree(&bytes)?
            .into_iter()
            .find(|entry| entry.name == name)
            .ok_or(ReviewError::MissingPath)?;
        if matches!(entry.kind, TreeKind::Directory | TreeKind::Submodule) {
            return Err(ReviewError::NotFile);
        }
        review.blob(&entry.oid)
    }

    /// Reads a raw blob by its full OID.
    pub fn read_review_blob(&self, cwd: &Path, object: &str) -> Result<ReviewFile> {
        Review::new(self, cwd)?.blob(object)
    }

    pub fn read_worktree_file(&self, cwd: &Path, path: &[u8]) -> Result<ReviewFile> {
        let review = Review::new(self, cwd)?;
        open_worktree_file(&review.worktree_root()?, path)?
            .ok_or(ReviewError::MissingPath)?
            .read()
    }

    /// Supply both paths for a rename as returned by range_files.
    pub fn range_patch(
        &self,
        cwd: &Path,
        range: &ReviewRange,
        path: &[u8],
        old_path: Option<&[u8]>,
    ) -> Result<ReviewPatch> {
        let review = Review::new(self, cwd)?;
        let command = review.range_diff(range)?;
        review.selected_patch(command, "diff-tree", path, old_path, None)
    }

    /// Staged compares HEAD with the index. Unstaged compares the index with
    /// the worktree. Untracked compares a safely opened worktree file with empty.
    /// For a staged rename, provide both paths from Git status.
    pub fn local_patch(
        &self,
        cwd: &Path,
        scope: LocalDiff,
        path: &[u8],
        old_path: Option<&[u8]>,
    ) -> Result<ReviewPatch> {
        validate_path(path)?;
        let review = Review::new(self, cwd)?;
        if scope == LocalDiff::Staged {
            let head = review.resolve(b"HEAD")?;
            let before = match head.as_deref() {
                Some(head) => head,
                None => review.empty_tree()?,
            };
            let mut command = review.command();
            command.args(["diff", "--cached"]);
            diff_options(&mut command);
            command.arg(before);
            return review.selected_patch(command, "diff --cached", path, old_path, None);
        }
        // Worktree renames surface as a deletion plus an untracked addition.
        if old_path.is_some_and(|old| old != path) {
            return Err(ReviewError::InvalidPath);
        }
        let root = review.worktree_root()?;
        let review = Review {
            cwd: &root,
            ..review
        };
        let file = match open_worktree_file(&root, path) {
            Err(ReviewError::NotFile) if scope == LocalDiff::Unstaged => {
                return review.deleted_worktree_patch(path, true);
            }
            result => result?,
        };
        if scope == LocalDiff::Untracked {
            let file = file.ok_or(ReviewError::MissingPath)?;
            let current = file.read()?;
            let change = ReviewChange {
                path: path.to_vec(),
                old_path: None,
                kind: ReviewChangeKind::Added,
                similarity: None,
                before: None,
                after: Some(ReviewSide {
                    oid: None,
                    mode: review.untracked_mode(&file.file)?,
                }),
            };
            let worktree_oid = review.normalized_worktree_oid(path, &current, None)?;
            file.verify()?;
            return review.one_sided_patch(change, current, false, worktree_oid.as_deref());
        }
        let Some(file) = file else {
            // A missing path cannot be pinned. Diff its index blob through stdin
            // so a concurrently created link cannot redirect the read.
            return review.deleted_worktree_patch(path, false);
        };
        let current = file.read()?;
        let mut command = review.command();
        command.args(["diff-files", "--full-index"]);
        diff_options(&mut command);
        // Only this command can run Git's clean conversion. Reuse the runner's
        // config snapshot to suppress the registered clean/process drivers.
        self.disable_status_filters(cwd, review.started, &mut command)?;
        review.selected_patch(command, "diff-files", path, None, Some((current, file)))
    }
}

pub(super) struct Review<'a> {
    git: &'a Git,
    cwd: &'a Path,
    started: Instant,
}

impl<'a> Review<'a> {
    pub(super) fn new(git: &'a Git, cwd: &'a Path) -> Result<Self> {
        let started = Instant::now();
        git.check_old_partial_clone(cwd, started)?;
        Ok(Self { git, cwd, started })
    }

    pub(super) fn command(&self) -> Command {
        let mut command = background_command(&self.git.executable, self.cwd);
        command.args([
            "--no-replace-objects",
            "-c",
            "core.bigFileThreshold=2m",
            "-c",
            "diff.mnemonicPrefix=false",
            "-c",
            "diff.noprefix=false",
        ]);
        command
    }

    fn output(&self, command: &mut Command, label: &str, cap: usize) -> Result<Vec<u8>> {
        Ok(run_bounded(command, label, self.started, cap, None)?.checked(label, self.cwd)?)
    }

    pub(super) fn query(&self, args: &[&str], cap: usize) -> Result<Vec<u8>> {
        let mut command = self.command();
        command.args(args);
        self.output(&mut command, args[0], cap)
    }

    fn untracked_mode(&self, file: &File) -> Result<u32> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if file.metadata().map_err(worktree_io)?.permissions().mode() & 0o100 != 0 {
                let mut config = self.command();
                config.args(["config", "--type=bool", "--get", "core.filemode"]);
                let label = "config (file mode)";
                let output = run_bounded(&mut config, label, self.started, 16, None)?;
                if no_match(&output) || output.checked(label, self.cwd)? == b"true\n" {
                    return Ok(0o100755);
                }
            }
        }
        let _ = file;
        Ok(0o100644)
    }

    fn normalized_worktree_oid(
        &self,
        path: &[u8],
        file: &ReviewFile,
        expected: Option<&str>,
    ) -> Result<Option<String>> {
        if file.metadata.too_large {
            return Ok(None);
        }

        let mut attrs = self.command();
        attrs
            .args([
                "check-attr",
                "-z",
                "filter",
                "text",
                "crlf",
                "eol",
                "ident",
                "working-tree-encoding",
                "--",
            ])
            .arg(git_path(path)?);
        let output = self.output(&mut attrs, "check-attr", LIST_LIMIT)?;
        let fields = records(&output, b'\0', "check-attr")?;
        let [reported_path, b"filter", driver, ..] = *fields.as_slice() else {
            return Err(ReviewError::UnexpectedOutput("check-attr"));
        };
        if reported_path != path {
            return Err(ReviewError::UnexpectedOutput("check-attr"));
        }
        // check-attr also spells boolean or missing attributes as "set",
        // "unset" and "unspecified". A literal driver can have any of those
        // names, so check the corresponding config even for these values.
        if self.has_external_clean_conversion(driver)? {
            return Ok(None);
        }

        if expected.is_none() {
            // hash-object does not load the index. For additions there is no
            // diff-files OID to check, so detect attributes that hash-object
            // would miss when a .gitattributes file exists only in the index.
            attrs.env("GIT_INDEX_FILE", "");
            if self.output(&mut attrs, "check-attr (without index)", LIST_LIMIT)? != output {
                return Ok(None);
            }
        }
        let Some(normalized) = self.hash_worktree_bytes(Some(path), &file.bytes)? else {
            return Ok(None);
        };
        if expected.is_none() || expected == Some(normalized.as_str()) {
            return Ok(Some(normalized));
        }

        // In automatic EOL mode Git may keep CRLF if the index already has
        // CRLF. Accept the raw hash only if the indexed diff proves it matches.
        let raw = self.hash_worktree_bytes(None, &file.bytes)?;
        Ok(raw.filter(|oid| Some(oid.as_str()) == expected))
    }

    fn hash_worktree_bytes(&self, path: Option<&[u8]>, bytes: &[u8]) -> Result<Option<String>> {
        let mut command = self.command();
        if let Some(path) = path {
            self.git
                .disable_status_filters(self.cwd, self.started, &mut command)?;
            let mut virtual_path = OsString::from("--path=");
            virtual_path.push(git_path(path)?);
            command.args(["hash-object", "--stdin"]).arg(virtual_path);
        } else {
            command.args(["hash-object", "--stdin", "--no-filters"]);
        }
        let output = run_bounded(
            &mut command,
            "hash-object",
            self.started,
            128,
            Some(bytes.to_vec()),
        )?;
        // Git can report a failed built-in conversion and still emit a hash
        // of the untranslated bytes, for example for an invalid encoding.
        if !output.status.success() || !output.stderr.is_empty() {
            return Ok(None);
        }
        oid(trim_lf(&output.stdout)).map(Some)
    }

    fn has_external_clean_conversion(&self, driver: &[u8]) -> Result<bool> {
        let mut config = self.command();
        config.args([
            "config",
            "--includes",
            "--null",
            "--get-regexp",
            r"^filter\..*\.(clean|process|required)$",
        ]);
        let label = "config (review filters)";
        let output = run_bounded(&mut config, label, self.started, LIST_LIMIT, None)?;
        if no_match(&output) {
            return Ok(false);
        }
        let bytes = output.checked(label, self.cwd)?;
        let prefix = [b"filter.", driver, b"."].concat();
        let (mut clean, mut process, mut required) = (false, false, false);
        for record in records(&bytes, b'\0', label)? {
            let (key, value) = match record.iter().position(|byte| *byte == b'\n') {
                Some(at) => (&record[..at], Some(&record[at + 1..])),
                None => (record, None),
            };
            match key.strip_prefix(prefix.as_slice()) {
                Some(b"clean") => clean = value.is_none_or(|value| !value.is_empty()),
                Some(b"process") => process = value.is_none_or(|value| !value.is_empty()),
                Some(b"required") => required = true,
                _ => {}
            }
        }
        if clean || process || !required {
            return Ok(clean || process);
        }
        let mut config = self.command();
        config
            .args(["config", "--includes", "--type=bool", "--get"])
            .arg(git_path(&[prefix.as_slice(), b"required"].concat())?);
        let output = self.output(&mut config, label, 16)?;
        Ok(output != b"false\n")
    }

    pub(super) fn resolve(&self, revision: &[u8]) -> Result<Option<String>> {
        // The only revision suffix is the peel added here.
        if revision.is_empty()
            || revision.starts_with(b"-")
            || revision == b"@"
            || revision
                .windows(2)
                .any(|pair| matches!(pair, b".." | b"@{"))
            || revision
                .iter()
                .any(|byte| *byte <= b' ' || b"\\:~^?*[\x7f".contains(byte))
        {
            return Err(ReviewError::InvalidRevision);
        }
        let peeled =
            os_string(&[revision, b"^{commit}"].concat()).ok_or(ReviewError::InvalidRevision)?;
        let mut command = self.command();
        command
            .args(["rev-parse", "--verify", "--quiet", "--end-of-options"])
            .arg(peeled);
        let output = run_bounded(&mut command, "rev-parse", self.started, 128, None)?;
        if no_match(&output) {
            if revision == b"HEAD" {
                let mut command = self.command();
                command.args(["symbolic-ref", "-q", "HEAD"]);
                let reference =
                    run_bounded(&mut command, "symbolic-ref", self.started, 4096, None)?;
                if reference.status.success() {
                    let name = git_path(trim_lf(&reference.stdout))?;
                    let mut command = self.command();
                    command
                        .args(["show-ref", "--verify", "--quiet", "--"])
                        .arg(name);
                    let output = run_bounded(&mut command, "show-ref", self.started, 4096, None)?;
                    if no_match(&output) {
                        return Ok(None);
                    }
                }
            }
            return Err(ReviewError::MissingRevision);
        }
        Ok(Some(oid(trim_lf(&output.checked("rev-parse", self.cwd)?))?))
    }

    fn empty_tree(&self) -> Result<&'static str> {
        match trim_lf(&self.query(&["rev-parse", "--show-object-format"], 128)?) {
            b"sha1" => Ok("4b825dc642cb6eb9a060e54bf8d69288fbee4904"),
            b"sha256" => Ok("6ef19b41225c5369f1c104d45d8d85efa9b057b53b14b4b9b939dd74decc5321"),
            _ => Err(ReviewError::UnexpectedOutput("rev-parse")),
        }
    }

    /// What a page compares with: a commit, or None for the empty tree.
    fn base_tree(&self, before: Option<&str>) -> Result<String> {
        match before {
            Some(before) => oid(before.as_bytes()).map_err(|_| ReviewError::InvalidRevision),
            None => Ok(self.empty_tree()?.to_owned()),
        }
    }

    fn worktree_root(&self) -> Result<PathBuf> {
        let bytes = self.query(&["rev-parse", "--show-toplevel"], 32768)?;
        let path = PathBuf::from(git_path(trim_lf(&bytes))?);
        if !path.is_absolute() {
            return Err(ReviewError::UnexpectedOutput("rev-parse"));
        }
        Ok(path)
    }

    fn tree_object(&self, commit: &str, directory: &[u8]) -> Result<String> {
        let object = if directory.is_empty() {
            format!("{commit}^{{tree}}").into_bytes()
        } else {
            validate_path(directory)?;
            [commit.as_bytes(), b":", directory].concat()
        };
        let mut command = self.command();
        command
            .args(["rev-parse", "--verify", "--quiet", "--end-of-options"])
            .arg(git_path(&object)?);
        let output = run_bounded(&mut command, "rev-parse tree", self.started, 128, None)?;
        if no_match(&output) {
            return Err(ReviewError::MissingPath);
        }
        let tree = oid(trim_lf(&output.checked("rev-parse tree", self.cwd)?))?;
        if trim_lf(&self.query(&["cat-file", "-t", &tree], 128)?) != b"tree" {
            return Err(ReviewError::NotDirectory);
        }
        Ok(tree)
    }

    fn blob(&self, object: &str) -> Result<ReviewFile> {
        oid(object.as_bytes()).map_err(|_| ReviewError::InvalidRevision)?;
        let mut command = self.command();
        command.args(["cat-file", "--batch-check=%(objecttype) %(objectsize)"]);
        let info = run_bounded(
            &mut command,
            "cat-file",
            self.started,
            128,
            Some(format!("{object}\n").into_bytes()),
        )?
        .checked("cat-file", self.cwd)?;
        let (kind, size) = split_at(trim_lf(&info), b' ', "cat-file")?;
        if size == b"missing" {
            return Err(ReviewError::MissingRevision);
        }
        if kind != b"blob" {
            return Err(ReviewError::NotFile);
        }
        let size = number(size, "cat-file")?;
        if size > REVIEW_FILE_LIMIT as u64 {
            return Ok(large_file(size));
        }
        let bytes = self.query(&["cat-file", "blob", object], REVIEW_FILE_LIMIT)?;
        if bytes.len() as u64 != size {
            return Err(ReviewError::UnexpectedOutput("cat-file"));
        }
        Ok(review_file(bytes))
    }

    fn range_diff(&self, range: &ReviewRange) -> Result<Command> {
        let mut command = self.command();
        command.args(["diff-tree", "-r", "--no-commit-id"]);
        diff_options(&mut command);
        oid(range.after.as_bytes()).map_err(|_| ReviewError::InvalidRevision)?;
        if let Some(before) = &range.before {
            oid(before.as_bytes()).map_err(|_| ReviewError::InvalidRevision)?;
            command.arg(before);
        } else {
            command.arg(self.empty_tree()?);
        }
        command.arg(&range.after);
        // Prefer the selected commit's attributes even if HEAD, or the
        // checked-out .gitattributes, moved since this range was opened.
        if self.git.version
            >= (super::GitVersion {
                major: 2,
                minor: 43,
            })
        {
            command.env("GIT_ATTR_SOURCE", &range.after);
        }
        Ok(command)
    }

    fn selected_patch(
        &self,
        mut command: Command,
        label: &str,
        path: &[u8],
        old_path: Option<&[u8]>,
        current: Option<(ReviewFile, WorktreeFile)>,
    ) -> Result<ReviewPatch> {
        command.args(["--patch", "--unified=3"]);
        add_selection(&mut command, path, old_path)?;
        let output = run_patch_output(&mut command, label, self.started, REVIEW_PATCH_LIMIT, None);
        if let Some((_, file)) = &current {
            file.verify()?;
        }
        let output = output?;
        let limited = output.stdout_limited;
        let output = if limited {
            output.stdout
        } else {
            output.checked(label, self.cwd)?
        };
        let (mut changes, bytes) = match parse_raw(&output, true) {
            Ok(parsed) => parsed,
            Err(_) if limited => {
                return Ok(ReviewPatch {
                    metadata: PatchMetadata {
                        after: current.map(|(contents, _)| contents.metadata),
                        too_large: true,
                        ..PatchMetadata::default()
                    },
                    bytes: Vec::new(),
                });
            }
            Err(error) => return Err(error),
        };
        if changes.is_empty() {
            return Ok(ReviewPatch::default());
        }
        if changes.len() != 1 || changes[0].path != path {
            return Err(ReviewError::MultipleChanges);
        }
        let change = changes.pop().unwrap();
        let before = self.read_side(change.before.as_ref())?;
        let (after, worktree_oid) = if change.after.as_ref().is_some_and(|side| side.oid.is_none())
        {
            match current {
                Some((contents, file)) => {
                    let object = match worktree_diff_oid(&change, bytes)? {
                        Some(expected) => {
                            self.normalized_worktree_oid(path, &contents, Some(&expected))?
                        }
                        None => None,
                    };
                    file.verify()?;
                    (Some(contents), object)
                }
                None => (None, None),
            }
        } else {
            let after = match (self.read_side(change.after.as_ref()), current) {
                // Git names the version of a renamed worktree file by its
                // contents, before any object with that name exists.
                (Err(ReviewError::MissingRevision), Some((contents, file))) => {
                    file.verify()?;
                    Some(contents)
                }
                (after, _) => after?,
            };
            (after, None)
        };
        let bytes = if limited { Vec::new() } else { bytes.to_vec() };
        let mut patch = make_patch(change, before, after, bytes, worktree_oid.as_deref());
        patch.metadata.too_large |= limited;
        Ok(patch)
    }

    fn read_side(&self, side: Option<&ReviewSide>) -> Result<Option<ReviewFile>> {
        match side {
            Some(ReviewSide {
                oid: Some(oid),
                mode,
            }) if *mode != 0o160000 => Ok(Some(self.blob(oid)?)),
            _ => Ok(None),
        }
    }

    fn deleted_worktree_patch(
        &self,
        path: &[u8],
        replaced_by_directory: bool,
    ) -> Result<ReviewPatch> {
        let mut command = self.command();
        command.args(["ls-files", "--stage", "--full-name", "-z"]);
        add_selection(&mut command, path, None)?;
        let bytes = self.output(&mut command, "ls-files", LIST_LIMIT)?;
        let mut side = None;
        for row in records(&bytes, b'\0', "ls-files")? {
            let (header, name) = split_at(row, b'\t', "ls-files")?;
            if name == path {
                let fields: Vec<_> = header.split(|byte| *byte == b' ').collect();
                let [mode, object, stage] = *fields.as_slice() else {
                    return Err(ReviewError::UnexpectedOutput("ls-files"));
                };
                if stage != b"0" {
                    return Err(ReviewError::MultipleChanges);
                }
                side = Some(ReviewSide {
                    oid: Some(oid(object)?),
                    mode: parse_mode(mode, "ls-files")?,
                });
            }
        }
        let Some(side) = side else {
            return Ok(ReviewPatch::default());
        };
        if replaced_by_directory && side.mode == 0o160000 {
            return Err(ReviewError::NotFile);
        }
        let change = ReviewChange {
            path: path.to_vec(),
            old_path: None,
            kind: ReviewChangeKind::Deleted,
            similarity: None,
            before: Some(side),
            after: None,
        };
        let Some(file) = self.read_side(change.before.as_ref())? else {
            return Ok(make_patch(change, None, None, Vec::new(), None));
        };
        self.one_sided_patch(change, file, true, None)
    }

    fn one_sided_patch(
        &self,
        change: ReviewChange,
        mut file: ReviewFile,
        deleted: bool,
        worktree_oid: Option<&str>,
    ) -> Result<ReviewPatch> {
        let mut patch = Vec::new();
        let mut limited = false;
        if !file.metadata.too_large {
            let mut command = self.command();
            command.args([
                "diff",
                "--no-index",
                "--patch",
                "--no-ext-diff",
                "--no-textconv",
                "--no-color",
                "--unified=3",
                "--src-prefix=a/",
                "--dst-prefix=b/",
            ]);
            if deleted {
                command.arg("-R");
            }
            command.args(["--", "/dev/null", "-"]);
            let output = run_patch_output(
                &mut command,
                "diff --no-index",
                self.started,
                REVIEW_PATCH_LIMIT,
                Some(std::mem::take(&mut file.bytes)),
            )?;
            limited = output.stdout_limited;
            if !limited {
                let bytes = if output.status.code() == Some(1) && !output.stdout.is_empty() {
                    output.stdout
                } else {
                    output.checked("diff --no-index", self.cwd)?
                };
                patch = relabel_stdin_patch(&bytes, &change, deleted)?;
            }
        }
        let (before, after) = if deleted {
            (Some(file), None)
        } else {
            (None, Some(file))
        };
        let mut patch = make_patch(change, before, after, patch, worktree_oid);
        patch.metadata.too_large |= limited;
        Ok(patch)
    }
}

fn no_match(output: &super::Output) -> bool {
    output.status.code() == Some(1) && output.stdout.is_empty() && output.stderr.is_empty()
}

pub(super) fn diff_options(command: &mut Command) {
    command.args([
        "--raw",
        "-z",
        "--no-abbrev",
        "--find-renames=50%",
        "-l1000",
        "--no-ext-diff",
        "--no-textconv",
        "--no-color",
        "--no-relative",
        "--ignore-submodules=dirty",
        "--submodule=short",
        "--src-prefix=a/",
        "--dst-prefix=b/",
        "--no-diff-merges",
        "-O/dev/null",
    ]);
}

fn add_selection(command: &mut Command, path: &[u8], old_path: Option<&[u8]>) -> Result<()> {
    // Explicit literal top-level pathspecs also work when invoked below the root.
    // Exclude descendants because even literal pathspecs can match directories.
    validate_path(path)?;
    if let Some(old) = old_path {
        validate_path(old)?;
    }
    command.arg("--");
    let paths = [Some(path), old_path.filter(|old| *old != path)];
    for selected in paths.into_iter().flatten() {
        command.arg(git_path(&[b":(top,literal)", selected].concat())?);
        if paths.into_iter().flatten().any(|other| {
            other
                .strip_prefix(selected)
                .is_some_and(|suffix| suffix.starts_with(b"/"))
        }) {
            continue;
        }
        let mut exclude = b":(top,exclude,glob)".to_vec();
        for byte in selected {
            if b"\\*?[".contains(byte) {
                exclude.push(b'\\');
            }
            exclude.push(*byte);
        }
        exclude.extend_from_slice(b"/**");
        command.arg(git_path(&exclude)?);
    }
    Ok(())
}

pub(super) fn parse_raw(mut bytes: &[u8], patch: bool) -> Result<(Vec<ReviewChange>, &[u8])> {
    let mut changes = Vec::new();
    while !bytes.is_empty() {
        let (header, rest) = split_at(bytes, b'\0', "diff")?;
        if header.is_empty() && patch {
            return Ok((changes, rest));
        }
        let header = header
            .strip_prefix(b":")
            .ok_or(ReviewError::UnexpectedOutput("diff"))?;
        let fields: Vec<_> = header.split(|byte| *byte == b' ').collect();
        let [old_mode, new_mode, old_oid, new_oid, status] = *fields.as_slice() else {
            return Err(ReviewError::UnexpectedOutput("diff"));
        };
        let (&code, score) = status
            .split_first()
            .ok_or(ReviewError::UnexpectedOutput("diff"))?;
        let kind = match code {
            b'A' => ReviewChangeKind::Added,
            b'M' => ReviewChangeKind::Modified,
            b'D' => ReviewChangeKind::Deleted,
            b'R' => ReviewChangeKind::Renamed,
            b'C' => ReviewChangeKind::Copied,
            b'T' => ReviewChangeKind::TypeChanged,
            b'U' => ReviewChangeKind::Unmerged,
            _ => return Err(ReviewError::UnexpectedOutput("diff")),
        };
        let (first, rest) = split_at(rest, b'\0', "diff")?;
        let (path, old_path, rest) = if matches!(code, b'R' | b'C') {
            let (second, rest) = split_at(rest, b'\0', "diff")?;
            (second, Some(first.to_vec()), rest)
        } else {
            (first, None, rest)
        };
        changes.push(ReviewChange {
            path: path.to_vec(),
            old_path,
            kind,
            similarity: if score.is_empty() {
                None
            } else {
                Some(number(score, "diff")?)
            },
            before: parse_side(old_mode, old_oid)?,
            after: parse_side(new_mode, new_oid)?,
        });
        bytes = rest;
    }
    Ok((changes, bytes))
}

fn parse_side(mode: &[u8], object: &[u8]) -> Result<Option<ReviewSide>> {
    let mode = parse_mode(mode, "diff")?;
    if mode == 0 {
        return Ok(None);
    }
    let object = oid(object)?;
    Ok(Some(ReviewSide {
        mode,
        oid: (!object.bytes().all(|byte| byte == b'0')).then_some(object),
    }))
}

fn worktree_diff_oid(change: &ReviewChange, patch: &[u8]) -> Result<Option<String>> {
    if change.kind == ReviewChangeKind::Unmerged
        || !matches!(
            change.after.as_ref().map(|side| side.mode),
            Some(0o100644 | 0o100755)
        )
    {
        return Ok(None);
    }
    let mut after = None;
    for line in patch.split(|byte| *byte == b'\n') {
        if line.starts_with(b"@@ ") || line.starts_with(b"Binary files ") {
            break;
        }
        if let Some(index) = line.strip_prefix(b"index ") {
            let (_, objects) = split_at(index, b'.', "diff --full-index")?;
            let object = objects
                .strip_prefix(b".")
                .ok_or(ReviewError::UnexpectedOutput("diff --full-index"))?;
            let object = object.split(|byte| *byte == b' ').next().unwrap();
            if !object.iter().all(|byte| *byte == b'0') {
                after = Some(oid(object)?);
            }
        }
    }
    if after.is_none() && change.kind == ReviewChangeKind::Modified {
        // The index line is omitted when only the mode or checkout line
        // endings changed; both versions use the same normalized blob.
        after = change.before.as_ref().and_then(|side| side.oid.clone());
    }
    Ok(after)
}

fn parse_tree(bytes: &[u8]) -> Result<Vec<TreeEntry>> {
    records(bytes, b'\0', "ls-tree")?
        .into_iter()
        .map(|row| {
            let (header, name) = split_at(row, b'\t', "ls-tree")?;
            let fields: Vec<_> = header.split(|byte| *byte == b' ').collect();
            let [mode, object_type, object] = *fields.as_slice() else {
                return Err(ReviewError::UnexpectedOutput("ls-tree"));
            };
            let mode = parse_mode(mode, "ls-tree")?;
            let kind = match (object_type, mode) {
                (b"tree", 0o040000) => TreeKind::Directory,
                (b"commit", 0o160000) => TreeKind::Submodule,
                (b"blob", 0o120000) => TreeKind::Symlink,
                (b"blob", _) => TreeKind::File,
                _ => return Err(ReviewError::UnexpectedOutput("ls-tree")),
            };
            Ok(TreeEntry {
                name: name.to_vec(),
                oid: oid(object)?,
                mode,
                kind,
            })
        })
        .collect()
}

fn records<'a>(bytes: &'a [u8], separator: u8, label: &'static str) -> Result<Vec<&'a [u8]>> {
    if bytes.is_empty() {
        return Ok(Vec::new());
    }
    let body = bytes
        .strip_suffix(&[separator])
        .ok_or(ReviewError::UnexpectedOutput(label))?;
    Ok(body.split(|byte| *byte == separator).collect())
}

fn split_at<'a>(
    bytes: &'a [u8],
    separator: u8,
    label: &'static str,
) -> Result<(&'a [u8], &'a [u8])> {
    let at = bytes
        .iter()
        .position(|byte| *byte == separator)
        .ok_or(ReviewError::UnexpectedOutput(label))?;
    Ok((&bytes[..at], &bytes[at + 1..]))
}

pub(super) fn trim_lf(bytes: &[u8]) -> &[u8] {
    bytes.strip_suffix(b"\n").unwrap_or(bytes)
}

pub(super) fn parse_parents(bytes: &[u8]) -> Result<Vec<String>> {
    if bytes.is_empty() {
        return Ok(Vec::new());
    }
    bytes.split(|byte| *byte == b' ').map(oid).collect()
}

pub(super) fn oid(bytes: &[u8]) -> Result<String> {
    if !matches!(bytes.len(), 40 | 64) || !bytes.iter().all(u8::is_ascii_hexdigit) {
        return Err(ReviewError::UnexpectedOutput("object ID"));
    }
    Ok(std::str::from_utf8(bytes).unwrap().to_ascii_lowercase())
}

pub(super) fn number<T: std::str::FromStr>(bytes: &[u8], label: &'static str) -> Result<T> {
    std::str::from_utf8(bytes)
        .ok()
        .and_then(|text| text.parse().ok())
        .ok_or(ReviewError::UnexpectedOutput(label))
}

fn parse_mode(bytes: &[u8], label: &'static str) -> Result<u32> {
    std::str::from_utf8(bytes)
        .ok()
        .and_then(|text| u32::from_str_radix(text, 8).ok())
        .ok_or(ReviewError::UnexpectedOutput(label))
}

pub(super) fn display(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn git_path(bytes: &[u8]) -> Result<OsString> {
    os_string(bytes).ok_or(ReviewError::InvalidPath)
}

/// Paths as `hash-object --stdin-paths` reads them, one a line.
pub(super) fn stdin_paths<'a>(paths: impl Iterator<Item = &'a [u8]>) -> Vec<u8> {
    let mut input = Vec::new();
    for path in paths {
        if path.iter().any(|b| matches!(b, b'"' | b'\\' | b'\n')) {
            input.push(b'"');
            for byte in path {
                match byte {
                    b'\n' => input.extend_from_slice(b"\\n"),
                    b'"' | b'\\' => input.extend_from_slice(&[b'\\', *byte]),
                    _ => input.push(*byte),
                }
            }
            input.push(b'"');
        } else {
            input.extend_from_slice(path);
        }
        input.push(b'\n');
    }
    input
}

pub(super) fn validate_path(path: &[u8]) -> Result<()> {
    if path.contains(&0)
        || path.split(|byte| *byte == b'/').any(|component| {
            matches!(component, b"" | b"." | b"..") || component.eq_ignore_ascii_case(b".git")
        })
    {
        return Err(ReviewError::InvalidPath);
    }
    Ok(())
}

fn split_path(path: &[u8]) -> Result<(&[u8], &[u8])> {
    validate_path(path)?;
    Ok(path
        .iter()
        .rposition(|byte| *byte == b'/')
        .map_or((&[], path), |at| (&path[..at], &path[at + 1..])))
}

fn review_file(bytes: Vec<u8>) -> ReviewFile {
    let binary =
        bytes.iter().take(8000).any(|byte| *byte == 0) || std::str::from_utf8(&bytes).is_err();
    let line_endings = if binary {
        None
    } else {
        let mut crlf = false;
        let mut lf = false;
        for (index, byte) in bytes.iter().enumerate() {
            if *byte == b'\n' {
                if index > 0 && bytes[index - 1] == b'\r' {
                    crlf = true;
                } else {
                    lf = true;
                }
            }
        }
        Some(match (crlf, lf) {
            (true, true) => LineEndings::Mixed,
            (true, false) => LineEndings::Crlf,
            (false, true) => LineEndings::Lf,
            (false, false) => LineEndings::None,
        })
    };
    ReviewFile {
        metadata: FileMetadata {
            size: bytes.len() as u64,
            too_large: false,
            binary: Some(binary),
            lfs: lfs_pointer(&bytes),
            line_endings,
        },
        bytes,
    }
}

fn lfs_pointer(bytes: &[u8]) -> Option<LfsPointer> {
    if bytes.len() > 1024 {
        return None;
    }
    let mut lines = std::str::from_utf8(bytes).ok()?.lines();
    if lines.next()? != "version https://git-lfs.github.com/spec/v1" {
        return None;
    }
    let mut object = None;
    let mut size = None;
    for line in lines {
        if let Some(hash) = line.strip_prefix("oid sha256:")
            && hash.len() == 64
            && hash.bytes().all(|byte| byte.is_ascii_hexdigit())
            && object.is_none()
        {
            object = Some(hash.to_owned());
        } else if let Some(length) = line.strip_prefix("size ")
            && size.is_none()
        {
            size = length.parse().ok();
        } else if !line.starts_with("ext-") {
            return None;
        }
    }
    Some(LfsPointer {
        sha256: object?,
        size: size?,
    })
}

fn large_file(size: u64) -> ReviewFile {
    ReviewFile {
        metadata: FileMetadata {
            size,
            too_large: true,
            ..FileMetadata::default()
        },
        bytes: Vec::new(),
    }
}

fn make_patch(
    change: ReviewChange,
    before: Option<ReviewFile>,
    after: Option<ReviewFile>,
    mut bytes: Vec<u8>,
    worktree_oid: Option<&str>,
) -> ReviewPatch {
    let binary = bytes
        .split(|byte| *byte == b'\n')
        .any(|line| line.starts_with(b"Binary files "))
        || [&before, &after]
            .into_iter()
            .flatten()
            .any(|file| file.metadata.binary == Some(true));
    let line_endings_only = !binary
        && change.kind == ReviewChangeKind::Modified
        && change
            .before
            .as_ref()
            .zip(change.after.as_ref())
            .is_some_and(|(old, new)| old.mode == new.mode)
        && before
            .as_ref()
            .zip(after.as_ref())
            .is_some_and(|(old, new)| {
                old.bytes != new.bytes
                    && !old.metadata.too_large
                    && !new.metadata.too_large
                    && normalized_eol(&old.bytes).eq(normalized_eol(&new.bytes))
            });
    let too_large = [&before, &after]
        .into_iter()
        .flatten()
        .any(|file| file.metadata.too_large);
    if too_large {
        bytes.clear();
    }
    ReviewPatch {
        metadata: PatchMetadata {
            review_identity: change.identity_with_worktree_oid(worktree_oid),
            change: Some(change),
            before: before.map(|file| file.metadata),
            after: after.map(|file| file.metadata),
            binary,
            line_endings_only,
            too_large,
        },
        bytes,
    }
}

fn normalized_eol(bytes: &[u8]) -> impl Iterator<Item = u8> {
    bytes
        .iter()
        .copied()
        .enumerate()
        .filter_map(|(index, byte)| {
            (byte != b'\r' || bytes.get(index + 1) != Some(&b'\n')).then_some(byte)
        })
}

fn relabel_stdin_patch(bytes: &[u8], change: &ReviewChange, deleted: bool) -> Result<Vec<u8>> {
    let mut patch = Vec::new();
    let source = patch_path(b"a/", &change.path);
    let target = patch_path(b"b/", &change.path);
    let mode = change
        .before
        .as_ref()
        .or(change.after.as_ref())
        .unwrap()
        .mode;
    let mut lines = bytes.split_inclusive(|byte| *byte == b'\n');
    for line in lines.by_ref() {
        if line.starts_with(b"@@ ") {
            patch.extend_from_slice(line);
            break;
        }
        if line.starts_with(b"diff --git ") {
            patch.extend_from_slice(b"diff --git ");
            patch.extend_from_slice(&source);
            patch.push(b' ');
            patch.extend_from_slice(&target);
            patch.push(b'\n');
        } else if line.starts_with(b"new file mode ") {
            patch.extend_from_slice(format!("new file mode {mode:06o}\n").as_bytes());
        } else if line.starts_with(b"deleted file mode ") {
            patch.extend_from_slice(format!("deleted file mode {mode:06o}\n").as_bytes());
        } else if line == b"--- b/-\n" {
            patch.extend_from_slice(b"--- ");
            patch.extend_from_slice(&source);
            patch.push(b'\n');
        } else if line == b"+++ b/-\n" {
            patch.extend_from_slice(b"+++ ");
            patch.extend_from_slice(&target);
            patch.push(b'\n');
        } else if line.starts_with(b"Binary files ") {
            patch.extend_from_slice(b"Binary files ");
            patch.extend_from_slice(if deleted { &source } else { b"/dev/null" });
            patch.extend_from_slice(b" and ");
            patch.extend_from_slice(if deleted { b"/dev/null" } else { &target });
            patch.extend_from_slice(b" differ\n");
        } else if line == b"--- /dev/null\n"
            || line == b"+++ /dev/null\n"
            || line.starts_with(b"index ")
        {
            patch.extend_from_slice(line);
        } else {
            return Err(ReviewError::UnexpectedOutput("diff --no-index"));
        }
    }
    for line in lines {
        patch.extend_from_slice(line);
    }
    Ok(patch)
}

fn patch_path(prefix: &[u8], path: &[u8]) -> Vec<u8> {
    if !path
        .iter()
        .any(|byte| *byte <= b' ' || b"\\\"\x7f".contains(byte))
    {
        return [prefix, path].concat();
    }
    let mut quoted = vec![b'"'];
    quoted.extend_from_slice(prefix);
    for byte in path {
        match byte {
            b'"' | b'\\' => quoted.extend_from_slice(&[b'\\', *byte]),
            0..=31 | 127 => quoted.extend_from_slice(format!("\\{byte:03o}").as_bytes()),
            _ => quoted.push(*byte),
        }
    }
    quoted.push(b'"');
    quoted
}

struct WorktreeFile {
    file: File,
    original: fs::Metadata,
    path: PathBuf,
    // On Windows, retaining these handles prevents replacement of path
    // components while Git opens the same name. File content remains writable.
    directories: Vec<File>,
}

impl WorktreeFile {
    fn read(&self) -> Result<ReviewFile> {
        if self.original.len() > REVIEW_FILE_LIMIT as u64 {
            self.verify()?;
            return Ok(large_file(self.original.len()));
        }
        let mut bytes = Vec::new();
        (&self.file)
            .take(REVIEW_FILE_LIMIT as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(worktree_io)?;
        self.verify()?;
        if bytes.len() as u64 != self.original.len() {
            return Err(ReviewError::WorktreeChanged);
        }
        Ok(review_file(bytes))
    }

    fn verify(&self) -> Result<()> {
        for directory in &self.directories {
            if is_link(&directory.metadata().map_err(worktree_io)?) {
                return Err(ReviewError::UnsafeWorktreePath);
            }
        }
        let checked = fs::symlink_metadata(&self.path).map_err(worktree_io)?;
        let current = self.file.metadata().map_err(worktree_io)?;
        if is_link(&checked)
            || is_link(&current)
            || !same_file_state(&self.original, &current)
            || !same_file_state(&self.original, &checked)
        {
            return Err(ReviewError::WorktreeChanged);
        }
        Ok(())
    }
}

fn same_file_state(old: &fs::Metadata, new: &fs::Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if (old.dev(), old.ino(), old.ctime(), old.ctime_nsec())
            != (new.dev(), new.ino(), new.ctime(), new.ctime_nsec())
        {
            return false;
        }
    }
    new.is_file() && old.len() == new.len() && old.modified().ok() == new.modified().ok()
}

fn open_worktree_file(root: &Path, path: &[u8]) -> Result<Option<WorktreeFile>> {
    validate_path(path)?;
    let components: Vec<_> = path.split(|byte| *byte == b'/').collect();
    for name in &components {
        validate_worktree_component(name)?;
    }
    let mut directories = Vec::new();
    let mut current = PathBuf::new();
    // Include the worktree's ancestors so a junction above its root cannot
    // silently send the selected read to another directory.
    for component in root.components() {
        current.push(component);
        if matches!(component, std::path::Component::Normal(_))
            && !check_directory(&current, &mut directories)?
        {
            return Err(ReviewError::UnsafeWorktreePath);
        }
    }
    let (leaf, parents) = components.split_last().unwrap();
    for parent in parents {
        current.push(git_path(parent)?);
        if !check_directory(&current, &mut directories)? {
            return Ok(None);
        }
    }
    current.push(git_path(leaf)?);
    let metadata = match fs::symlink_metadata(&current) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(worktree_io(error)),
    };
    if is_link(&metadata) || (!metadata.is_file() && !metadata.is_dir()) {
        return Err(ReviewError::UnsafeWorktreePath);
    }
    if metadata.is_dir() {
        return Err(ReviewError::NotFile);
    }
    let file = open_leaf(&current).map_err(worktree_io)?;
    let opened = file.metadata().map_err(worktree_io)?;
    if is_link(&opened) || !opened.is_file() {
        return Err(ReviewError::UnsafeWorktreePath);
    }
    if !same_file_state(&metadata, &opened) {
        return Err(ReviewError::WorktreeChanged);
    }
    Ok(Some(WorktreeFile {
        file,
        original: opened,
        path: current,
        directories,
    }))
}

fn check_directory(path: &Path, directories: &mut Vec<File>) -> Result<bool> {
    #[cfg(windows)]
    let info = {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS.
        // Holding without FILE_SHARE_DELETE pins the parent name.
        match File::options()
            .access_mode(0)
            .share_mode(3)
            .custom_flags(0x0220_0000)
            .open(path)
        {
            Ok(file) => {
                let metadata = file.metadata().map_err(worktree_io)?;
                directories.push(file);
                Ok(metadata)
            }
            Err(error) => Err(error),
        }
    };
    #[cfg(not(windows))]
    let info = {
        let _ = directories;
        fs::symlink_metadata(path)
    };
    match info {
        Ok(metadata) if is_link(&metadata) => Err(ReviewError::UnsafeWorktreePath),
        Ok(metadata) => Ok(metadata.is_dir()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(worktree_io(error)),
    }
}

fn open_leaf(path: &Path) -> io::Result<File> {
    let mut options = File::options();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // OPEN_REPARSE_POINT prevents opening the target if the leaf changed
        // since the initial metadata check. Sharing read/write permits edits.
        options.share_mode(3).custom_flags(0x0020_0000);
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(0x20000 | 0x800); // O_NOFOLLOW | O_NONBLOCK
    }
    options.open(path)
}

fn is_link(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}

fn validate_worktree_component(name: &[u8]) -> Result<()> {
    #[cfg(windows)]
    {
        // Reject Win32 aliases, alternate streams, path syntax and DOS devices
        // before passing a component to filesystem APIs.
        let component = std::str::from_utf8(name).map_err(|_| ReviewError::InvalidPath)?;
        let stem = component
            .split('.')
            .next()
            .unwrap()
            .trim_end_matches(' ')
            .to_ascii_uppercase();
        let number = stem
            .strip_prefix("COM")
            .or_else(|| stem.strip_prefix("LPT"));
        if component.ends_with(['.', ' '])
            || name
                .iter()
                .any(|byte| *byte < 32 || b"\\:<>\"|?*".contains(byte))
            || stem.strip_prefix("GIT~").is_some_and(|suffix| {
                !suffix.is_empty() && suffix.bytes().all(|byte| byte.is_ascii_digit())
            })
            || matches!(
                stem.as_str(),
                "CON" | "AUX" | "NUL" | "PRN" | "CONIN$" | "CONOUT$"
            )
            || number.is_some_and(|number| {
                matches!(
                    number,
                    "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            })
        {
            return Err(ReviewError::InvalidPath);
        }
    }
    let _ = name;
    Ok(())
}

fn worktree_io(error: io::Error) -> ReviewError {
    ReviewError::Unreadable(error.to_string())
}

/// Commits listed on a work page. A branch with more keeps its base, and the
/// files of unlisted commits go under "Earlier commits".
pub const WORK_COMMIT_LIMIT: usize = 100;
/// How far back the base branch is searched for the start of recent work.
const RECENT_SEARCH_LIMIT: usize = 2000;
pub(super) const BASE_NAMES: [&str; 4] = ["main", "master", "trunk", "develop"];

/// Where a piece of work starts: everything it changed is measured from `before`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WorkBase {
    pub head: Option<String>,
    /// The base branch, when the work is on a branch of its own.
    pub base: Option<String>,
    /// None measures from the empty tree.
    pub before: Option<String>,
    /// Newest first.
    pub commits: Vec<ReviewCommit>,
    /// More commits than are listed lie between `before` and `head`.
    pub truncated: bool,
}

impl Git {
    /// Finds the base branch (origin's default, else main, master, trunk or
    /// develop) and lists the commits the work added to it. The local and the
    /// remote base branch are both looked at, and the work starts where it
    /// left the nearer one: a branch cut from a fresh `origin/main` does not
    /// claim the commits that a stale local `main` lacks. On the base branch
    /// itself, or with no base, the work is the run of first-parent commits
    /// authored at or after `baseline`. At most WORK_COMMIT_LIMIT commits are
    /// listed; `before` still covers the ones left out.
    pub fn work_base(&self, cwd: &Path, baseline: i64) -> Result<WorkBase> {
        let review = Review::new(self, cwd)?;
        let Some(head) = review.resolve(b"HEAD")? else {
            return Ok(WorkBase {
                head: None,
                base: None,
                before: None,
                commits: Vec::new(),
                truncated: false,
            });
        };
        let current = review.symbolic(b"HEAD")?;
        let mut names: Vec<Vec<u8>> = Vec::new();
        if let Some(target) = review.symbolic(b"refs/remotes/origin/HEAD")?
            && let Some(name) = target.strip_prefix(b"refs/remotes/origin/")
        {
            names.push(name.to_vec());
        }
        for name in BASE_NAMES {
            if !names.iter().any(|known| known == name.as_bytes()) {
                names.push(name.as_bytes().to_vec());
            }
        }
        let mut found: Option<(&Vec<u8>, Vec<String>)> = None;
        for name in &names {
            for prefix in [&b"refs/heads/"[..], b"refs/remotes/origin/"] {
                let full = [prefix, name.as_slice()].concat();
                match review.resolve(&full) {
                    Ok(Some(oid)) => {
                        found.get_or_insert((name, Vec::new())).1.push(oid);
                    }
                    Ok(None) | Err(ReviewError::MissingRevision | ReviewError::InvalidRevision) => {
                    }
                    Err(error) => return Err(error),
                }
            }
            if found.is_some() {
                break;
            }
        }
        if let Some((name, tips)) = found {
            let local = [&b"refs/heads/"[..], name].concat();
            if current.as_deref() != Some(local.as_slice()) {
                let mut command = review.command();
                // With several tips Git takes them as one history, so this is
                // the nearest commit that either base branch has.
                command.args(["merge-base", &head]).args(tips);
                let output = run_bounded(&mut command, "merge-base", review.started, 128, None)?;
                if !no_match(&output) {
                    let before = oid(trim_lf(&output.checked("merge-base", cwd)?))?;
                    let exclude = format!("^{before}");
                    let mut commits =
                        review.log(&[&head, &exclude], WORK_COMMIT_LIMIT + 1, false)?;
                    let truncated = commits.len() > WORK_COMMIT_LIMIT;
                    commits.truncate(WORK_COMMIT_LIMIT);
                    return Ok(WorkBase {
                        head: Some(head),
                        base: Some(display(name)),
                        before: Some(before),
                        commits,
                        truncated,
                    });
                }
            }
        }
        let mut commits = review.log(&[&head], RECENT_SEARCH_LIMIT, true)?;
        if let Some(stale) = commits
            .iter()
            .position(|commit| commit.authored_at < baseline)
        {
            commits.truncate(stale);
        }
        let before = match commits.last() {
            Some(oldest) => oldest.parents.first().cloned(),
            None => Some(head.clone()),
        };
        let truncated = commits.len() > WORK_COMMIT_LIMIT;
        commits.truncate(WORK_COMMIT_LIMIT);
        Ok(WorkBase {
            head: Some(head),
            base: None,
            before,
            commits,
            truncated,
        })
    }

    /// The paths each commit changed against its first parent, renames under
    /// their new name. Merges list nothing.
    pub fn commit_paths(
        &self,
        cwd: &Path,
        commits: &[String],
    ) -> Result<Vec<(String, Vec<Vec<u8>>)>> {
        if commits.is_empty() {
            return Ok(Vec::new());
        }
        let review = Review::new(self, cwd)?;
        let mut input = Vec::new();
        for commit in commits {
            oid(commit.as_bytes()).map_err(|_| ReviewError::InvalidRevision)?;
            input.extend_from_slice(commit.as_bytes());
            input.push(b'\n');
        }
        let mut command = review.command();
        command.args(["diff-tree", "--stdin", "-r", "--root"]);
        diff_options(&mut command);
        let output = run_bounded(
            &mut command,
            "diff-tree --stdin",
            review.started,
            LIST_LIMIT,
            Some(input),
        )?
        .checked("diff-tree --stdin", cwd)?;
        let mut result: Vec<(String, Vec<Vec<u8>>)> = Vec::new();
        let mut fields = output.split(|byte| *byte == b'\0').peekable();
        while let Some(field) = fields.next() {
            if field.is_empty() {
                continue;
            }
            if let Some(header) = field.strip_prefix(b":") {
                let status = header
                    .rsplit(|byte| *byte == b' ')
                    .next()
                    .unwrap_or_default();
                let first = fields
                    .next()
                    .ok_or(ReviewError::UnexpectedOutput("diff-tree"))?;
                let path = if matches!(status.first(), Some(b'R' | b'C')) {
                    fields
                        .next()
                        .ok_or(ReviewError::UnexpectedOutput("diff-tree"))?
                } else {
                    first
                };
                let (_, paths) = result
                    .last_mut()
                    .ok_or(ReviewError::UnexpectedOutput("diff-tree"))?;
                paths.push(path.to_vec());
            } else {
                result.push((oid(trim_lf(field))?, Vec::new()));
            }
        }
        Ok(result)
    }

    /// Compares `before` (None for the empty tree) with the worktree file.
    /// The worktree side is read once and pinned, as for unstaged changes.
    pub fn base_patch(
        &self,
        cwd: &Path,
        before: Option<&str>,
        path: &[u8],
        old_path: Option<&[u8]>,
    ) -> Result<ReviewPatch> {
        validate_path(path)?;
        let review = Review::new(self, cwd)?;
        let root = review.worktree_root()?;
        let review = Review {
            cwd: &root,
            ..review
        };
        let tree = review.base_tree(before)?;
        let current = match open_worktree_file(&root, path) {
            Err(ReviewError::NotFile) | Ok(None) => None,
            Err(error) => return Err(error),
            Ok(Some(file)) => Some((file.read()?, file)),
        };
        let mut command = review.command();
        command.args(["diff-index", "--full-index"]);
        diff_options(&mut command);
        self.disable_status_filters(cwd, review.started, &mut command)?;
        command.arg(&tree);
        review.selected_patch(command, "diff-index", path, old_path, current)
    }

    /// Which of these objects the repository holds, without fetching any.
    pub fn objects_exist(&self, cwd: &Path, objects: &[String]) -> Result<Vec<bool>> {
        if objects.is_empty() {
            return Ok(Vec::new());
        }
        let review = Review::new(self, cwd)?;
        let mut input = Vec::new();
        for object in objects {
            oid(object.as_bytes()).map_err(|_| ReviewError::InvalidRevision)?;
            input.extend_from_slice(object.as_bytes());
            input.push(b'\n');
        }
        let mut command = review.command();
        command.args(["cat-file", "--batch-check=%(objectname) %(objecttype)"]);
        let output = run_bounded(
            &mut command,
            "cat-file",
            review.started,
            LIST_LIMIT,
            Some(input),
        )?
        .checked("cat-file", cwd)?;
        let lines: Vec<_> = trim_lf(&output).split(|byte| *byte == b'\n').collect();
        if lines.len() != objects.len() {
            return Err(ReviewError::UnexpectedOutput("cat-file"));
        }
        Ok(lines.iter().map(|line| line.ends_with(b" blob")).collect())
    }
}

impl Review<'_> {
    /// The full name a symbolic ref points at, or None for a detached or missing one.
    fn symbolic(&self, name: &[u8]) -> Result<Option<Vec<u8>>> {
        let mut command = self.command();
        command.args(["symbolic-ref", "-q"]).arg(git_path(name)?);
        let output = run_bounded(&mut command, "symbolic-ref", self.started, 4096, None)?;
        if !output.status.success() {
            return Ok(None);
        }
        Ok(Some(trim_lf(&output.stdout).to_vec()))
    }

    pub(super) fn log(
        &self,
        revisions: &[&str],
        limit: usize,
        first_parent: bool,
    ) -> Result<Vec<ReviewCommit>> {
        let count = format!("--max-count={limit}");
        let read = |format| {
            let mut command = self.log_command(format);
            if first_parent {
                command.arg("--first-parent");
            }
            command.arg(&count).args(revisions).arg("--");
            self.output(&mut command, "log", LIST_LIMIT)
        };
        // Bodies are an extra: huge ones must not keep the history closed.
        let bytes = match read(ROW_FORMAT) {
            Err(ReviewError::Git(GitError::OutputLimit { .. })) => read(ROW_FORMAT_WITHOUT_BODY)?,
            read => read?,
        };
        let fields = records(&bytes, b'\0', "log")?;
        let (rows, remainder) = fields.as_chunks::<ROW_FIELDS>();
        if !remainder.is_empty() {
            return Err(ReviewError::UnexpectedOutput("log"));
        }
        rows.iter().map(commit_row).collect()
    }

    fn log_command(&self, format: &str) -> Command {
        let mut command = self.command();
        command.args([
            "log",
            "--no-show-signature",
            "--no-notes",
            "--no-decorate",
            "--encoding=UTF-8",
            "-z",
            format,
        ]);
        command
    }

    /// `git log` with the fields [`commit_row`] reads.
    pub(super) fn row_command(&self) -> Command {
        self.log_command(ROW_FORMAT)
    }
}

pub(super) fn commit_row(row: &[&[u8]; ROW_FIELDS]) -> Result<ReviewCommit> {
    Ok(ReviewCommit {
        oid: oid(row[0])?,
        parents: parse_parents(row[1])?,
        author_name: display(row[2]),
        author_email: display(row[3]),
        authored_at: number(row[4], "log")?,
        subject: display(row[5]),
        body: capped(display(row[6]).trim(), BODY_LIMIT),
    })
}

/// At most `limit` bytes of `text`. A cut text ends in "…".
pub(super) fn capped(text: &str, limit: usize) -> String {
    if text.len() <= limit {
        return text.to_owned();
    }
    format!("{}…", text[..text.floor_char_boundary(limit)].trim_end())
}

/// Lockfiles and generated code. They fold on the page and are not counted
/// as files to read, but they are never hidden.
pub fn is_generated(path: &[u8]) -> bool {
    let name = path.rsplit(|byte| *byte == b'/').next().unwrap_or(path);
    let name = String::from_utf8_lossy(name).to_ascii_lowercase();
    const LOCKFILES: [&str; 14] = [
        "package-lock.json",
        "npm-shrinkwrap.json",
        "yarn.lock",
        "pnpm-lock.yaml",
        "bun.lock",
        "bun.lockb",
        "cargo.lock",
        "gemfile.lock",
        "poetry.lock",
        "pipfile.lock",
        "uv.lock",
        "composer.lock",
        "go.sum",
        "flake.lock",
    ];
    LOCKFILES.contains(&name.as_str())
        || [".gen.", ".generated.", "_generated.", ".g.", ".pb."]
            .iter()
            .any(|marker| name.contains(marker))
        || name.ends_with(".min.js")
        || name.ends_with(".min.css")
        || name.ends_with(".snap")
        || path
            .split(|byte| *byte == b'/')
            .any(|part| part == b"__generated__" || part == b"generated")
}
