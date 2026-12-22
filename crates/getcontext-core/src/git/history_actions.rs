//! Search the history, read one commit and revert it.
//!
//! A search reads commits newest first and ends after a page, at the end of
//! the history, or when its time is up. Its offsets count commits from the
//! tip, whether they match or not, so a search that was cut goes on where it
//! stopped.

use super::branches::{counted, lossy, names, overlap, user_status};
use super::integrate::{halfway_message, stopped_halfway};
use super::review::{
    ROW_FIELDS, Review, ReviewChangeKind, ReviewCommit, ReviewError, capped, commit_row, number,
    oid, parse_parents, trim_lf, validate_path,
};
use super::write::{CheckoutState, CheckoutWrite, HeadState, Operation, WriteError, git_line};
use super::{
    Git, GitError, Output, StatusEntry, isolation, os_string, pipe_reader, run_with_timeout,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fmt;
use std::io::{Read, Write};
use std::ops::ControlFlow;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

type ReviewResult<T> = Result<T, ReviewError>;

const DETAIL_BODY_LIMIT: usize = 256 * 1024;
/// More commits than this under one short ID are left to the walk.
const DIRECT_LIMIT: usize = 8;
/// One commit larger than this ends the search.
const FIELD_LIMIT: usize = 64 * 1024 * 1024;
/// When Git gives no answer at all.
const SEARCH_TIMEOUT: Duration = Duration::from_secs(30);
const PUBLISHED_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct HistoryQuery {
    /// Taken literally, in any letter case. It may be in the subject, the
    /// message or the author's name, or start the commit's ID.
    pub text: Option<String>,
    /// Commits that changed this file, also under its earlier names.
    pub path: Option<Vec<u8>>,
}

/// Where a search starts: at the beginning, or where the last page ended.
#[derive(Debug, Clone, Default)]
pub struct SearchFrom {
    /// The commit the first page started from. None is HEAD.
    pub tip: Option<String>,
    pub offset: usize,
    /// [`HistorySearch::next_path`] of the last page. Without it, the search
    /// first finds the file's name at `offset` again.
    pub path: Option<Vec<u8>>,
}

#[derive(Debug, Clone, Copy)]
pub struct SearchLimits {
    pub page: usize,
    /// How long one page may take. At least one more commit is always read.
    pub time: Duration,
}

impl Default for SearchLimits {
    fn default() -> Self {
        Self {
            page: 100,
            time: Duration::from_millis(1500),
        }
    }
}

/// A history page with the matches only. The fields have the names of
/// [`super::HistoryPage`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HistorySearch {
    pub tip: Option<String>,
    pub commits: Vec<FoundCommit>,
    /// Where to go on. None when the whole history was searched.
    pub next_offset: Option<usize>,
    /// The time was up. Commits from `next_offset` on were not looked at yet.
    pub cut: bool,
    /// Commits looked at so far, from the tip.
    pub searched: usize,
    /// The file's name at `next_offset`.
    #[serde(skip)]
    pub next_path: Option<Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FoundCommit {
    #[serde(flatten)]
    pub commit: ReviewCommit,
    /// The file's name in this commit, when the search is for one file.
    pub path: Option<Vec<u8>>,
    /// Its name before, when this commit renamed it.
    pub old_path: Option<Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitDetails {
    /// The whole message after the subject.
    pub body: String,
    pub committer_name: String,
    /// Seconds since the Unix epoch.
    pub committed_at: i64,
    pub parents: Vec<String>,
    /// Branches, remote branches and tags at this commit, as Git shows them.
    pub refs: Vec<String>,
    /// A remote-tracking branch has it. Also true when that took too long to
    /// find out, because undoing a published commit is the worse mistake.
    pub published: bool,
    pub is_head: bool,
    /// Null when the commit is not on the remote or its website is unknown.
    pub web_url: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum RevertState {
    Done,
    Conflicts,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Reverted {
    pub state: RevertState,
    pub head: String,
}

/// Why a commit was not reverted. `Display` is the finished sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RevertError {
    Write(WriteError),
    /// These uncommitted files would be overwritten. Setting them aside clears
    /// the way.
    Blocked {
        files: Vec<String>,
    },
    /// Later commits changed the same lines of these files.
    Conflicts {
        files: Vec<String>,
    },
    Refused(String),
}

impl fmt::Display for RevertError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Write(error) => error.fmt(f),
            Self::Blocked { files } => write!(
                f,
                "{} has uncommitted changes in the way of the revert, so nothing changed. Commit your changes or set them aside first.",
                counted(files)
            ),
            Self::Conflicts { files } => write!(
                f,
                "Later commits changed the same lines in {}, so this commit cannot be reverted without conflicts. Nothing changed.",
                counted(files)
            ),
            Self::Refused(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for RevertError {}

impl From<WriteError> for RevertError {
    fn from(error: WriteError) -> Self {
        Self::Write(error)
    }
}

fn refused<T>(message: impl Into<String>) -> Result<T, RevertError> {
    Err(RevertError::Refused(message.into()))
}

/// The files a commit in the walk changed, with the letter Git gives them.
type Touched = Vec<(u8, Vec<u8>)>;
type Fields = Vec<Vec<u8>>;

enum End {
    History,
    /// The caller has what it wants.
    Enough,
    Time,
}

/// The time of one search, over all the Git commands it takes.
struct Clock<'a> {
    begun: Instant,
    /// Set at the first commit that counts.
    counted: Option<Instant>,
    time: Duration,
    cancel: &'a AtomicBool,
}

impl Clock<'_> {
    fn up(&self) -> bool {
        self.counted
            .is_some_and(|since| since.elapsed() >= self.time)
    }

    fn check(&self) -> ReviewResult<()> {
        if self.cancel.load(Ordering::Acquire) {
            return Err(ReviewError::SearchReplaced);
        }
        if self.counted.is_none() && self.begun.elapsed() >= SEARCH_TIMEOUT {
            return Err(timed_out().into());
        }
        Ok(())
    }
}

fn timed_out() -> GitError {
    GitError::Timeout {
        command: "log".into(),
        millis: SEARCH_TIMEOUT.as_millis() as u64,
    }
}

impl Git {
    /// Finds commits by text, by file, or by both. `cancel` ends the search
    /// early with [`ReviewError::SearchReplaced`].
    pub fn search_history(
        &self,
        cwd: &Path,
        query: &HistoryQuery,
        from: &SearchFrom,
        limits: SearchLimits,
        cancel: &AtomicBool,
    ) -> ReviewResult<HistorySearch> {
        let review = Review::new(self, cwd)?;
        let mut result = HistorySearch {
            tip: review.resolve(from.tip.as_deref().unwrap_or("HEAD").as_bytes())?,
            commits: Vec::new(),
            next_offset: None,
            cut: false,
            searched: from.offset,
            next_path: None,
        };
        let Some(tip) = result.tip.clone() else {
            return Ok(result);
        };
        if let Some(path) = &query.path {
            validate_path(path)?;
        }
        let needle = query
            .text
            .as_deref()
            .map(|text| text.trim().to_lowercase())
            .filter(|text| !text.is_empty());
        let hex = needle.as_deref().filter(|text| {
            (4..=64).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_hexdigit())
        });
        // A pasted commit ID is found at once, however old the commit is.
        let direct = match hex {
            Some(hex) if query.path.is_none() => direct(&review, hex, &tip)?,
            _ => Vec::new(),
        };
        if from.offset == 0 && !direct.is_empty() {
            let mut revisions = vec!["--no-walk"];
            revisions.extend(direct.iter().map(String::as_str));
            result.commits = review
                .log(&revisions, DIRECT_LIMIT, false)?
                .into_iter()
                .map(|commit| FoundCommit {
                    commit,
                    path: None,
                    old_path: None,
                })
                .collect();
        }
        let matches = |fields: &Fields| {
            let Some(needle) = &needle else { return true };
            let id = lossy(&fields[0]);
            if direct.contains(&id) {
                return false;
            }
            let text = |field: usize| lossy(&fields[field]).to_lowercase();
            (hex.is_some() && id.starts_with(needle.as_str()))
                || text(2).contains(needle.as_str())
                || format!("{}\n{}", text(5), text(6)).contains(needle.as_str())
        };

        let mut name = from.path.clone().or_else(|| query.path.clone());
        let known = query.path.is_none() || from.path.is_some();
        let mut position = if known { from.offset } else { 0 };
        let mut clock = Clock {
            begun: Instant::now(),
            counted: None,
            time: limits.time,
            cancel,
        };
        let end = loop {
            let mut renamed = None;
            let mut command = review.row_command();
            let input = select(&mut command, &tip, position, name.as_deref())?;
            let end = walk(
                &mut command,
                input,
                name.is_some(),
                &mut clock,
                |clock, fields, touched| {
                    let mut found = None;
                    if name.is_none() || !touched.is_empty() {
                        if position >= from.offset && matches(&fields) {
                            if result.commits.len() >= limits.page {
                                return Ok(ControlFlow::Break(()));
                            }
                            let row: [&[u8]; ROW_FIELDS] =
                                std::array::from_fn(|at| &fields[at][..]);
                            found = Some(FoundCommit {
                                commit: commit_row(&row)?,
                                path: name.clone(),
                                old_path: None,
                            });
                        }
                        if let Some(name) = &name
                            && touched
                                .iter()
                                .any(|(kind, path)| *kind == b'A' && path == name)
                        {
                            renamed = self.name_before(cwd, &fields[0], name)?;
                        }
                    }
                    if let Some(mut found) = found {
                        found.old_path.clone_from(&renamed);
                        result.commits.push(found);
                    }
                    if position >= from.offset {
                        clock.counted.get_or_insert_with(Instant::now);
                    }
                    position += 1;
                    Ok(match renamed {
                        Some(_) => ControlFlow::Break(()),
                        None => ControlFlow::Continue(()),
                    })
                },
            )?;
            let Some(old) = renamed else { break end };
            name = Some(old);
            if clock.up() {
                break End::Time;
            }
        };
        result.searched = position.max(from.offset);
        if !matches!(end, End::History) {
            result.next_offset = Some(position);
            result.next_path = name;
            result.cut = matches!(end, End::Time);
        }
        Ok(result)
    }

    /// The name a file had before the commit that added it under `name`.
    fn name_before(&self, cwd: &Path, commit: &[u8], name: &[u8]) -> ReviewResult<Option<Vec<u8>>> {
        let range = self.commit_range(cwd, commit)?;
        if range.before.is_none() {
            return Ok(None);
        }
        Ok(self
            .range_files(cwd, &range)?
            .into_iter()
            .find(|change| change.kind == ReviewChangeKind::Renamed && change.path == name)
            .and_then(|change| change.old_path))
    }

    /// What the list of commits leaves out. `gh_hosts` are the GitHub hosts
    /// besides github.com, for the link.
    pub fn commit_details(
        &self,
        cwd: &Path,
        commit: &str,
        gh_hosts: &[String],
    ) -> ReviewResult<CommitDetails> {
        let review = Review::new(self, cwd)?;
        oid(commit.as_bytes()).map_err(|_| ReviewError::InvalidRevision)?;
        let commit = review
            .resolve(commit.as_bytes())?
            .ok_or(ReviewError::MissingRevision)?;
        let shown = review.query(
            &[
                "log",
                "-1",
                "--no-show-signature",
                "--no-notes",
                "--no-decorate",
                "--encoding=UTF-8",
                "-z",
                "--format=%cn%x00%ct%x00%P%x00%b",
                &commit,
                "--",
            ],
            super::DEFAULT_READ_LIMIT,
        )?;
        let mut fields = shown.splitn(4, |byte| *byte == 0);
        let mut field = || fields.next().ok_or(ReviewError::UnexpectedOutput("log"));
        let (committer, date, parents, body) = (field()?, field()?, field()?, field()?);
        let refs = review.query(
            &[
                "for-each-ref",
                &format!("--points-at={commit}"),
                "--format=%(symref)%00%(refname)",
                "refs/heads",
                "refs/remotes",
                "refs/tags",
            ],
            1024 * 1024,
        )?;
        let published = self.on_remote(cwd, &commit, None)?.unwrap_or(true);
        let web_url = match self.web_remote(cwd, gh_hosts) {
            Ok(Some(web))
                if published && self.on_remote(cwd, &commit, Some(&web.remote))? == Some(true) =>
            {
                Some(web.site.commit(&commit))
            }
            _ => None,
        };
        Ok(CommitDetails {
            body: capped(
                lossy(body.strip_suffix(b"\0").unwrap_or(body)).trim(),
                DETAIL_BODY_LIMIT,
            ),
            committer_name: lossy(committer),
            committed_at: number(date, "log")?,
            parents: parse_parents(parents)?,
            refs: refs
                .split(|byte| *byte == b'\n')
                // origin/HEAD only repeats another branch.
                .filter_map(|line| line.strip_prefix(b"\0"))
                .map(|name| {
                    let name = lossy(name);
                    ["refs/heads/", "refs/remotes/", "refs/tags/"]
                        .iter()
                        .find_map(|prefix| name.strip_prefix(prefix))
                        .unwrap_or(&name)
                        .to_owned()
                })
                .collect(),
            published,
            is_head: review.resolve(b"HEAD")?.as_ref() == Some(&commit),
            web_url,
        })
    }

    /// Whether a remote-tracking branch, of `remote` or of any, has the commit.
    /// One walk for all of them. None when it takes too long.
    pub(super) fn on_remote(
        &self,
        cwd: &Path,
        commit: &str,
        remote: Option<&str>,
    ) -> ReviewResult<Option<bool>> {
        let mut command = Review::new(self, cwd)?.command();
        command.args(["rev-list", "--max-count=1", commit, "--not"]);
        command.arg(match remote {
            Some(remote) => format!("--remotes={remote}"),
            None => "--remotes".into(),
        });
        command.arg("--");
        match run_with_timeout(&mut command, "rev-list", Instant::now(), PUBLISHED_TIMEOUT) {
            Err(GitError::Timeout { .. }) => Ok(None),
            output => Ok(Some(output?.checked("rev-list", cwd)?.is_empty())),
        }
    }

    /// Commits of HEAD that no remote-tracking branch has, up to `limit`.
    pub fn unpushed(&self, cwd: &Path, limit: usize) -> ReviewResult<usize> {
        let count = Review::new(self, cwd)?.query(
            &[
                "rev-list",
                "--count",
                &format!("--max-count={limit}"),
                "HEAD",
                "--not",
                "--remotes",
                "--",
            ],
            128,
        )?;
        number(trim_lf(&count), "rev-list")
    }

    /// Makes a commit that takes back `commit`, with Git's own message, hooks
    /// and signing. Conflicts are found beforehand, without touching a file.
    /// With `allow_conflicts` the revert then starts and waits for the user to
    /// resolve them.
    pub fn revert_commit(
        &self,
        expected: &CheckoutState,
        commit: &str,
        allow_conflicts: bool,
    ) -> Result<Reverted, RevertError> {
        let mut write = self.begin_write(expected, None)?;
        let head = match &expected.head {
            HeadState::Branch { oid, .. } => oid.clone(),
            HeadState::Unborn { .. } => return Err(WriteError::UnbornBranch.into()),
            HeadState::Detached { .. } => return Err(WriteError::DetachedHead.into()),
        };
        let parent = reverted_parent(&write, commit)?;
        let on_branch = write.run(["merge-base", "--is-ancestor", commit, &head])?;
        if on_branch.code == Some(1) {
            return refused(
                "This commit is not on the current branch, so there is nothing to revert here.",
            );
        }
        on_branch.checked("find this commit on the branch")?;

        let merged = write.run([
            "merge-tree",
            "--write-tree",
            "--name-only",
            "--no-messages",
            "-z",
            &format!("--merge-base={commit}"),
            &head,
            &parent,
        ])?;
        let tree = merged
            .stdout
            .split(|byte| *byte == 0)
            .next()
            .map(lossy)
            .unwrap_or_default();
        let mut conflicts = BTreeSet::new();
        if merged.code == Some(1) {
            conflicts = names(&merged.stdout);
            conflicts.remove(&tree);
        } else {
            merged.checked("check whether the revert fits")?;
        }
        if !conflicts.is_empty() && !allow_conflicts {
            return Err(RevertError::Conflicts {
                files: conflicts.into_iter().collect(),
            });
        }
        let changed = write.query([
            "diff-tree",
            "-r",
            "-z",
            "--name-only",
            "--no-renames",
            &head,
            &tree,
        ])?;
        let mut changed = names(&changed.unwrap_or_default());
        if changed.is_empty() && conflicts.is_empty() {
            return refused(
                "The branch no longer has the changes of this commit. Nothing to revert.",
            );
        }
        changed.extend(conflicts);
        clear_way(self, &write, &changed)?;
        let before = self.changes(expected);
        if !write.run(["var", "GIT_COMMITTER_IDENT"])?.success() {
            return refused(
                "Git needs your name and email before it can commit. Set them, then try again.",
            );
        }

        // `git revert` skips the pre-commit and commit-msg hooks, so it only
        // prepares the files and the message, and an ordinary commit follows.
        let mut output = write.run([
            "-c",
            "submodule.recurse=false",
            "revert",
            "--no-commit",
            commit,
        ])?;
        write.refresh()?;
        let prepared = output.success();
        if prepared && write.state() == expected {
            output = match write.run(["commit", "--no-edit", "--cleanup=whitespace"]) {
                Ok(output) => output,
                Err(error) => return take_back(&mut write, &head, error),
            };
            write.refresh()?;
        }
        let now = write.state().head.oid().unwrap_or_default().to_owned();
        if now != head {
            // A failing post-commit hook does not take the commit back.
            return Ok(Reverted {
                state: RevertState::Done,
                head: now,
            });
        }
        let unmerged = write
            .query(["ls-files", "--unmerged", "-z"])?
            .is_some_and(|files| !files.is_empty());
        if write.operation() == Some(Operation::Revert) && unmerged {
            return Ok(Reverted {
                state: RevertState::Conflicts,
                head,
            });
        }
        let silent = prepared && output.output.is_empty();
        let failure = output
            .checked("revert this commit")
            .err()
            .unwrap_or(WriteError::CheckoutChanged);
        let failure = match failure {
            // Git always gives a reason of its own. A hook may not.
            WriteError::GitFailed { .. } if silent => WriteError::GitFailed {
                step: "commit the revert, because a hook stopped it without saying why",
                output: String::new(),
            },
            failure => failure,
        };
        if write.operation().is_none()
            && let (Ok(before), Ok(now)) = (before, self.changes(expected))
            && let Some(files) = stopped_halfway(&before, &now, &changed)
        {
            return refused(halfway_message(
                "the revert",
                &files,
                "Discard those files to get back to where you were.",
                &failure,
            ));
        }
        take_back(&mut write, &head, failure)
    }
}

/// The parent to go back to, or the empty tree for a first commit.
fn reverted_parent(write: &CheckoutWrite, commit: &str) -> Result<String, RevertError> {
    let gone = "This commit is not in the repository anymore. Refresh and try again.";
    if oid(commit.as_bytes()).is_err() {
        return refused(gone);
    }
    let Ok(Some(object)) = write.query(["cat-file", "commit", commit]) else {
        return refused(gone);
    };
    // The object itself also names parents that a shallow clone left out.
    let parents: Vec<String> = object
        .split(|byte| *byte == b'\n')
        .take_while(|line| !line.is_empty())
        .filter_map(|line| line.strip_prefix(b"parent "))
        .map(lossy)
        .collect();
    match parents.as_slice() {
        [] => {
            let empty = write
                .run_with_input(["hash-object", "-t", "tree", "--stdin"], Some(Vec::new()))?
                .checked("prepare the revert")?;
            Ok(lossy(git_line(&empty.stdout)))
        }
        [parent] => {
            if write
                .query(["cat-file", "-t", parent])
                .ok()
                .flatten()
                .is_none()
            {
                return refused(
                    "The commit before this one is not on this computer, because the clone is shallow. Fetch the full history first.",
                );
            }
            Ok(parent.clone())
        }
        _ => refused(
            "This is a merge commit, and the app cannot tell which side to keep. Revert the merged commits one by one, or revert the merge in a terminal.",
        ),
    }
}

/// Git reverts only over a clean staging area, and not over changes in the
/// same files. It overwrites ignored files without asking.
fn clear_way(
    git: &Git,
    write: &CheckoutWrite,
    changed: &BTreeSet<String>,
) -> Result<(), RevertError> {
    let mut staged = BTreeSet::new();
    let mut dirty = BTreeSet::new();
    for entry in user_status(write)?.entries {
        let path = lossy(entry.path());
        match &entry {
            StatusEntry::Ordinary { change } | StatusEntry::RenamedOrCopied { change, .. }
                if change.index != super::ChangeCode::Unchanged =>
            {
                staged.insert(path.clone());
            }
            StatusEntry::Unmerged { .. } => {
                staged.insert(path.clone());
            }
            _ => {}
        }
        if let StatusEntry::RenamedOrCopied { rename, .. } = &entry {
            dirty.insert(lossy(&rename.source));
        }
        dirty.insert(path);
    }
    if !staged.is_empty() {
        return Err(RevertError::Blocked {
            files: staged.into_iter().collect(),
        });
    }
    let files = overlap(&dirty, changed);
    if !files.is_empty() {
        return Err(RevertError::Blocked { files });
    }
    let tracked = names(
        &write
            .query(["ls-files", "-z", "--cached"])?
            .unwrap_or_default(),
    );
    let added = changed.difference(&tracked).cloned().collect();
    git.paths_fit(write.state(), &added)?;
    let ignored: Vec<String> = git
        .ignored_in_way(write.state(), &added)?
        .into_iter()
        .collect();
    if !ignored.is_empty() {
        return refused(format!(
            "The revert would bring back {}, but you have your own version there that Git ignores. Nothing changed. Move or rename your copy first, then try again.",
            counted(&ignored)
        ));
    }
    Ok(git.replaceable(write.state(), changed)?)
}

/// A hook or the signature stopped the commit after Git had changed the files.
/// They were clean before, so aborting brings them back as they were.
fn take_back(
    write: &mut CheckoutWrite,
    head: &str,
    failure: WriteError,
) -> Result<Reverted, RevertError> {
    let started = write.operation() == Some(Operation::Revert);
    if started {
        let aborted = write
            .run(["revert", "--abort"])
            .is_ok_and(|output| output.success());
        write.refresh()?;
        if !aborted || write.operation().is_some() || write.state().head.oid() != Some(head) {
            return refused(format!(
                "The revert stopped halfway and could not be taken back. Finish or abort it before you go on.\n\n{failure}"
            ));
        }
    }
    Err(failure.into())
}

/// Commits of `tip` whose ID starts with `hex`. Empty when there are many.
fn direct(review: &Review, hex: &str, tip: &str) -> ReviewResult<Vec<String>> {
    let listed = review.query(
        &["rev-parse", &format!("--disambiguate={hex}")],
        1024 * 1024,
    )?;
    if listed.is_empty() {
        return Ok(Vec::new());
    }
    let mut command = review.command();
    command.args(["cat-file", "--batch-check=%(objecttype) %(objectname)"]);
    let kinds = super::run_bounded(
        &mut command,
        "cat-file",
        Instant::now(),
        4 << 20,
        Some(listed),
    )?;
    let commits: Vec<String> = kinds
        .stdout
        .split(|byte| *byte == b'\n')
        .filter_map(|line| line.strip_prefix(b"commit "))
        .map(lossy)
        .collect();
    if commits.len() > DIRECT_LIMIT {
        return Ok(Vec::new());
    }
    let mut found = Vec::new();
    for commit in commits {
        let mut command = review.command();
        command.args(["merge-base", "--is-ancestor", &commit, tip]);
        let output = super::run(&mut command, "merge-base", Instant::now())?;
        if output.status.success() {
            found.push(commit);
        }
    }
    Ok(found)
}

/// Completes a `git log`. With a file, every commit is still listed, so that
/// positions stay the same, and only the ones that changed it carry a change.
/// Returns what Git has to read from its input.
fn select(
    command: &mut Command,
    tip: &str,
    skip: usize,
    path: Option<&[u8]>,
) -> ReviewResult<Option<Vec<u8>>> {
    command.arg(format!("--skip={skip}"));
    let Some(path) = path else {
        command.args([tip, "--"]);
        return Ok(None);
    };
    command.env("GIT_LITERAL_PATHSPECS", "1").args([
        "--full-history",
        "--sparse",
        "--no-follow",
        "--raw",
        "--no-abbrev",
        "--no-renames",
        "--no-relative",
        "--no-diff-merges",
        "--root",
    ]);
    if let Some(path) = os_string(path) {
        command.args([tip, "--"]).arg::<OsString>(path);
        return Ok(None);
    }
    // Windows has no arguments that are not Unicode. Git reads lines instead.
    if path.contains(&b'\n') || path.ends_with(b"\r") {
        return Err(ReviewError::InvalidPath);
    }
    command.arg("--stdin");
    Ok(Some([tip.as_bytes(), b"\n--\n", path, b"\n"].concat()))
}

/// Reads commits while Git writes them, and stops Git when `each` or the clock
/// says so.
fn walk<'a>(
    command: &mut Command,
    input: Option<Vec<u8>>,
    with_changes: bool,
    clock: &mut Clock<'a>,
    mut each: impl FnMut(&mut Clock<'a>, Fields, Touched) -> ReviewResult<ControlFlow<()>>,
) -> ReviewResult<End> {
    let io_error = |stage, error: std::io::Error| GitError::Io {
        command: "log".into(),
        stage,
        message: error.to_string(),
    };
    let stdin = if input.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    };
    // Otherwise Git hands over every commit separately.
    command.env("GIT_FLUSH", "0");
    let mut process =
        isolation::spawn(command, stdin, false).map_err(|(stage, error)| io_error(stage, error))?;
    if let Some(input) = input {
        let mut pipe = process.child.stdin.take().expect("stdin was piped");
        // Git's exit code tells if it did not take this.
        let _ = pipe.write_all(&input);
    }
    let stderr = pipe_reader(
        process.child.stderr.take().expect("stderr was piped"),
        65536,
    )
    .map_err(|error| io_error("start stderr reader", error))?;
    let mut pipe = process.child.stdout.take().expect("stdout was piped");
    let (sender, chunks) = mpsc::sync_channel::<Vec<u8>>(16);
    thread::Builder::new()
        .spawn(move || {
            let mut buffer = vec![0; 64 * 1024];
            while let Ok(count @ 1..) = pipe.read(&mut buffer) {
                if sender.send(buffer[..count].to_vec()).is_err() {
                    break;
                }
            }
        })
        .map_err(|error| io_error("start stdout reader", error))?;

    let mut parser = Parser::new(with_changes);
    let mut pending: Vec<u8> = Vec::new();
    let result = (|| {
        loop {
            clock.check()?;
            let chunk = match chunks.recv_timeout(Duration::from_millis(20)) {
                Ok(chunk) => chunk,
                Err(RecvTimeoutError::Timeout) if clock.up() => return Ok(End::Time),
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => break,
            };
            let mut rest = &chunk[..];
            while let Some(at) = rest.iter().position(|byte| *byte == 0) {
                pending.extend_from_slice(&rest[..at]);
                rest = &rest[at + 1..];
                if let Some((fields, touched)) = parser.take(std::mem::take(&mut pending))? {
                    if each(clock, fields, touched)?.is_break() {
                        return Ok(End::Enough);
                    }
                    if clock.up() {
                        return Ok(End::Time);
                    }
                    clock.check()?;
                }
            }
            pending.extend_from_slice(rest);
            if pending.len() > FIELD_LIMIT {
                return Err(ReviewError::Git(GitError::OutputLimit {
                    command: "log".into(),
                    bytes: FIELD_LIMIT,
                }));
            }
        }
        let status = process
            .child
            .wait()
            .map_err(|error| io_error("wait", error))?;
        let stderr = stderr
            .join()
            .expect("pipe reader panicked")
            .map_err(|error| io_error("read stderr", error))?;
        Output {
            status,
            stdout: Vec::new(),
            stderr,
            stdout_limited: false,
        }
        .checked("log", command.get_current_dir().unwrap_or(Path::new("")))?;
        if let Some((fields, touched)) = parser.last()?
            && each(clock, fields, touched)?.is_break()
        {
            return Ok(End::Enough);
        }
        Ok(End::History)
    })();
    // Ends Git if it is still writing.
    let stopped = process.finish();
    let end = result?;
    stopped.map_err(|error| io_error("stop", error))?;
    Ok(end)
}

/// Puts the NUL-terminated fields of `git log -z` together. With changes, a
/// commit is complete only when the next one starts.
struct Parser {
    with_changes: bool,
    fields: Fields,
    touched: Touched,
    /// The letter of a change whose path comes next.
    kind: Option<u8>,
}

impl Parser {
    fn new(with_changes: bool) -> Self {
        Self {
            with_changes,
            fields: Vec::new(),
            touched: Vec::new(),
            kind: None,
        }
    }

    fn take(&mut self, field: Vec<u8>) -> ReviewResult<Option<(Fields, Touched)>> {
        if let Some(kind) = self.kind.take() {
            self.touched.push((kind, field));
            return Ok(None);
        }
        if self.fields.len() < ROW_FIELDS {
            self.fields.push(field);
            let complete = self.fields.len() == ROW_FIELDS && !self.with_changes;
            return Ok(complete.then(|| self.commit()));
        }
        let change = field.strip_prefix(b"\n").unwrap_or(&field);
        if change.starts_with(b":") {
            self.kind = Some(
                change
                    .rsplit(|byte| *byte == b' ')
                    .next()
                    .and_then(|kind| kind.first().copied())
                    .ok_or(ReviewError::UnexpectedOutput("log"))?,
            );
            return Ok(None);
        }
        let commit = self.commit();
        self.fields.push(field);
        Ok(Some(commit))
    }

    fn last(&mut self) -> ReviewResult<Option<(Fields, Touched)>> {
        match self.fields.len() {
            0 => Ok(None),
            ROW_FIELDS if self.kind.is_none() => Ok(Some(self.commit())),
            _ => Err(ReviewError::UnexpectedOutput("log")),
        }
    }

    fn commit(&mut self) -> (Fields, Touched) {
        (
            std::mem::take(&mut self.fields),
            std::mem::take(&mut self.touched),
        )
    }
}
