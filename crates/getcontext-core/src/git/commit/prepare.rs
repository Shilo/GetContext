//! What a commit would contain, worked out in a private index and object
//! directory. Git stages the selected files there exactly as `git add` would,
//! so line endings, clean filters, links and modes follow the repository's own
//! rules, and the live index and object database are only read.

use super::*;
use crate::git::review::{ReviewChange, ReviewChangeKind, diff_options, parse_raw};
use crate::git::{Capture, ChangeCode, LocalDiff, Status, run_bounded, run_process, run_unlimited};
use std::collections::BTreeSet;
use std::env;

/// Files per staging run, so its progress report stays within the kept output.
const STAGE_BATCH: usize = 500;
/// Blobs above this size are compared by identity only.
const DIFF_BLOB_LIMIT: u64 = 8 * 1024 * 1024;
const DIFF_TIMEOUT: Duration = Duration::from_secs(120);
/// The most patch text a preview reads from Git, shows in total, and shows
/// for one file.
const DIFF_READ_LIMIT: usize = 64 * 1024 * 1024;
const SHOWN_TOTAL: usize = 6 * 1024 * 1024;
const SHOWN_FILE: usize = 1024 * 1024;
const GITLINK: u32 = 0o160000;

/// A selected file that can't be committed here, and why, for the user.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileProblem {
    pub path: Vec<u8>,
    pub reason: String,
}

/// The author Git is missing. Each field holds what is configured now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Identity {
    pub name: String,
    pub email: String,
}

#[derive(Debug)]
pub struct CommitPreview {
    pub snapshot: CommitSnapshot,
    /// Every change in the commit, in path order. A rename is one file.
    pub files: Vec<CommitPatch>,
    /// Selected files with nothing to commit, such as line endings that Git
    /// would not store.
    pub unchanged: Vec<Vec<u8>>,
    /// The message a squash merge or `cherry-pick --no-commit` left behind.
    pub message: Option<String>,
    /// Set when Git has no name or email for the author.
    pub missing_identity: Option<Identity>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitPatch {
    pub path: Vec<u8>,
    pub old_path: Option<Vec<u8>>,
    pub kind: ReviewChangeKind,
    /// Which version of the file the commit takes.
    pub source: LocalDiff,
    pub before_size: Option<u64>,
    pub after_size: Option<u64>,
    pub content: PatchContent,
}

/// The patch, or why there is none to read. Either way the commit holds
/// exactly the blobs that were compared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PatchContent {
    Text(String),
    Binary,
    TooLarge,
    NotUtf8,
}

/// What the selection asks for, from Git's status rows.
#[derive(Default)]
struct Plan {
    /// Every path whose entry the commit sets, rename sources included.
    targets: BTreeSet<Vec<u8>>,
    /// The paths among them that come from the worktree.
    worktree: BTreeSet<Vec<u8>>,
    unchanged: Vec<Vec<u8>>,
    problems: Vec<FileProblem>,
}

impl Plan {
    fn refuse(&mut self, path: &[u8], reason: impl Into<String>) {
        self.targets.remove(path);
        self.worktree.remove(path);
        self.problems.push(FileProblem {
            path: path.to_vec(),
            reason: reason.into(),
        });
    }
}

impl Git {
    /// Read-only confirmation for a worktree root. Pass the exact same token to
    /// apply after manual entry or after an external message generator returns.
    pub fn preview_commit(
        &self,
        cwd: &Path,
        selection: &[CommitSelection],
    ) -> Result<CommitSnapshot> {
        self.prepare_commit(cwd, selection, &AtomicBool::new(false))
            .map(|preview| preview.snapshot)
    }

    /// The confirmation with everything the user reviews before the click.
    /// Clean filters the user configured (Git LFS, for example) run on the
    /// selected files, as they would for `git add`.
    pub fn prepare_commit(
        &self,
        cwd: &Path,
        selection: &[CommitSelection],
        stop: &AtomicBool,
    ) -> Result<CommitPreview> {
        let repo = Repo::open(self, cwd)?;
        repo.guard(self)?;
        let head = repo.head(self)?;
        let temp = Scratch::new(&env::temp_dir())?;
        let index = temp.path.join("index");
        let objects = temp.path.join("objects");
        fs::create_dir(&objects).map_err(|error| io_error(&objects, error))?;
        repo.copy_index(self, repo.index()?.as_ref(), &index)?;
        let entries = repo.entries(self, Some(&index))?;
        let status = self.status(&repo.root)?;
        let status_head = match &status.branch.oid {
            Some(BranchOid::Initial) => None,
            Some(BranchOid::Commit(oid)) => Some(oid),
            None => return Err(CommitError::Drift),
        };
        if status_head != head.oid.as_ref() {
            return Err(CommitError::Drift);
        }

        let mut selection = selection.to_vec();
        selection.sort_by(|left, right| left.path.cmp(&right.path));
        let mut plan = plan(&status, &selection)?;
        let paths: Vec<_> = plan.worktree.iter().cloned().collect();
        let (files, problems) = repo.stamps(self, &paths, DIFF_TIMEOUT)?;
        for problem in problems {
            plan.refuse(&problem.path, problem.reason);
        }
        // Deletions first, so a folder can take the place of a file.
        let mut paths: Vec<_> = plan.worktree.iter().cloned().collect();
        paths.sort_by_key(|path| files.get(path) != Some(&FileStamp::Absent));
        for problem in repo.stage(self, &index, Some(&objects), &paths, stop)? {
            plan.refuse(&problem.path, problem.reason);
        }
        let raw = repo.changes_from_head(self, &index, Some(&objects), &head)?;
        for change in &raw {
            if !plan.targets.contains(&change.path) {
                continue;
            }
            let modes = [&change.before, &change.after].map(|side| side.as_ref().map(|b| b.mode));
            if modes.contains(&Some(GITLINK)) {
                plan.refuse(&change.path, SUBMODULE);
            } else if modes
                .into_iter()
                .flatten()
                .any(|mode| !matches!(mode, 0o100644 | 0o100755 | 0o120000))
            {
                plan.refuse(&change.path, "It is not a file or a link Git can store.");
            }
        }
        if !plan.problems.is_empty() {
            plan.problems.sort_by(|a, b| a.path.cmp(&b.path));
            plan.problems.dedup_by(|a, b| a.path == b.path);
            return Err(CommitError::Files {
                problems: plan.problems,
            });
        }

        // Everything else goes back to HEAD, so the private index is the commit.
        let staged = repo.index_tree(self, Some(&index))?;
        let updates: BTreeMap<_, _> = plan
            .targets
            .iter()
            .map(|path| (path.clone(), staged.get(path).cloned()))
            .collect();
        let changes = repo.narrow(self, &index, Some(&objects), raw, &updates)?;
        if changes.is_empty() {
            return Err(CommitError::NothingToCommit);
        }
        let changed = |path: &[u8]| changes.iter().any(|change| change.path == path);
        plan.unchanged.extend(
            selection
                .iter()
                .filter(|item| plan.targets.contains(&item.path) && !changed(&item.path))
                .map(|item| item.path.clone()),
        );
        plan.unchanged.sort();
        let snapshot = CommitSnapshot {
            leftovers: repo.leftovers()?,
            missing_identity: repo.missing_identity(self)?,
            repo,
            head,
            entries,
            selection,
            changes,
            updates,
            files,
            stored: false,
        };
        let files = snapshot.patches(self, &index, Some(&objects))?;
        snapshot.verify(self)?;
        Ok(snapshot.into_preview(files, plan.unchanged))
    }

    /// The preview of a snapshot that a hook rewrote. Its blobs are already in
    /// the repository's object database.
    pub fn preview_formatted(&self, snapshot: CommitSnapshot) -> Result<CommitPreview> {
        let repo = &snapshot.repo;
        let temp = Scratch::new(&env::temp_dir())?;
        let index = temp.path.join("index");
        repo.commit_index(self, &index, &snapshot)?;
        let files = snapshot.patches(self, &index, None)?;
        snapshot.verify(self)?;
        Ok(snapshot.into_preview(files, Vec::new()))
    }

    /// Saves the author for this repository only, in its local Git config.
    pub fn set_commit_identity(&self, cwd: &Path, name: &str, email: &str) -> Result<()> {
        let repo = Repo::open(self, cwd)?;
        let (name, email) = (name.trim(), email.trim());
        let usable = |text: &str| {
            !text.is_empty()
                && text.len() <= 200
                && !text.starts_with('-')
                && !text
                    .chars()
                    .any(|c| c.is_control() || matches!(c, '<' | '>'))
        };
        if !usable(name) {
            return Err(unsupported("Enter the name to show on your commits."));
        }
        if !usable(email) || !email.contains('@') || email.contains(char::is_whitespace) {
            return Err(unsupported(
                "Enter an email address, such as you@example.com.",
            ));
        }
        for (key, value) in [("user.name", name), ("user.email", email)] {
            repo.query(self, &["config", "--local", key, value])?;
        }
        if repo.missing_identity(self)?.is_some() {
            return Err(unsupported(
                "Git still has no usable name and email. Check author.* and committer.* in your Git config.",
            ));
        }
        Ok(())
    }
}

const SUBMODULE: &str =
    "It is a submodule. Commit it from a terminal with git add, or leave it out.";

fn plan(status: &Status, selection: &[CommitSelection]) -> Result<Plan> {
    let mut rows = BTreeMap::<&[u8], Vec<&StatusEntry>>::new();
    let mut conflicts = Vec::new();
    for row in &status.entries {
        rows.entry(row.path()).or_default().push(row);
        if matches!(row, StatusEntry::Unmerged { .. }) {
            conflicts.push(row.path());
        }
    }
    if !conflicts.is_empty() {
        return Err(CommitError::Unsupported {
            reason: format!(
                "Resolve the conflicts in {} before committing",
                name_list(conflicts)
            ),
        });
    }
    let mut plan = Plan::default();
    for item in selection {
        let path = item.path.as_slice();
        if path.ends_with(b"/") {
            plan.refuse(
                path,
                "It is a separate Git repository or worktree inside this one. Leave it out, or add it to .gitignore.",
            );
            continue;
        }
        if git_path(path).is_err() {
            plan.refuse(path, "Windows or Git does not allow this file name.");
            continue;
        }
        let Some(found) = rows.get(path) else {
            // Undone since it was selected: there is nothing left to commit.
            plan.unchanged.push(path.to_vec());
            continue;
        };
        // A staged deletion and a new file can share a path.
        let entry = found
            .iter()
            .find(|row| {
                let untracked = matches!(row, StatusEntry::Untracked { .. });
                found.len() == 1 || untracked == (item.source == CommitSource::Worktree)
            })
            .ok_or(CommitError::Drift)?;
        match entry {
            StatusEntry::Ordinary { change } | StatusEntry::RenamedOrCopied { change, .. } => {
                if change.submodule.is_some() {
                    plan.refuse(path, SUBMODULE);
                    continue;
                }
                if item.source == CommitSource::Staged && change.index == ChangeCode::Unchanged {
                    return Err(CommitError::Drift);
                }
                if let StatusEntry::RenamedOrCopied { rename, .. } = entry
                    && rename.kind == RenameKind::Rename
                {
                    // The old name goes with the new one. If a new file has
                    // taken the old name, it goes only when it is selected.
                    plan.targets.insert(rename.source.clone());
                    if change.worktree == ChangeCode::Renamed {
                        plan.worktree.insert(rename.source.clone());
                    }
                }
            }
            StatusEntry::Untracked { .. } if item.source == CommitSource::Worktree => {}
            _ => return Err(CommitError::Drift),
        }
        if item.source == CommitSource::Worktree {
            plan.worktree.insert(path.to_vec());
        }
        plan.targets.insert(path.to_vec());
    }
    refuse_partial_replacements(&mut plan, &rows);
    Ok(plan)
}

/// A file can take a folder's place, or a folder a file's, only if the
/// deletions that make room for it are part of the same commit.
fn refuse_partial_replacements(plan: &mut Plan, rows: &BTreeMap<&[u8], Vec<&StatusEntry>>) {
    let mut kept = BTreeSet::new();
    for row in rows.values().flatten() {
        match row {
            StatusEntry::Ordinary { change }
                if [change.index, change.worktree].contains(&ChangeCode::Deleted) =>
            {
                kept.insert(change.path.as_slice());
            }
            StatusEntry::RenamedOrCopied { rename, .. } if rename.kind == RenameKind::Rename => {
                kept.insert(rename.source.as_slice());
            }
            _ => {}
        }
    }
    kept.retain(|path| !plan.targets.contains(*path));
    if kept.is_empty() {
        return;
    }
    for path in plan.targets.clone() {
        let inside = [path.as_slice(), b"/"].concat();
        let ancestor = path
            .iter()
            .enumerate()
            .filter(|(_, byte)| **byte == b'/')
            .find_map(|(at, _)| kept.get(&path[..at]));
        let blocking = ancestor.or_else(|| {
            kept.range(inside.as_slice()..)
                .next()
                .filter(|next| next.starts_with(&inside))
        });
        if let Some(other) = blocking {
            let other = String::from_utf8_lossy(other).into_owned();
            plan.refuse(
                &path,
                format!("It takes the place of {other}, whose deletion is not selected. Include both, or leave this out."),
            );
        }
    }
}

impl CommitSnapshot {
    fn into_preview(self, files: Vec<CommitPatch>, unchanged: Vec<Vec<u8>>) -> CommitPreview {
        let message = self.leftovers.first().and_then(|(_, bytes)| {
            let text = String::from_utf8_lossy(bytes);
            let kept: Vec<_> = text.lines().filter(|line| !line.starts_with('#')).collect();
            let text = kept.join("\n").trim().to_owned();
            (!text.is_empty()).then_some(text)
        });
        CommitPreview {
            message,
            missing_identity: self.missing_identity.clone(),
            snapshot: self,
            files,
            unchanged,
        }
    }

    /// One diff of HEAD against the private index. The raw half of its output
    /// must name exactly the blobs this snapshot commits, so the patches are
    /// proven to be the commit's.
    fn patches(&self, git: &Git, index: &Path, objects: Option<&Path>) -> Result<Vec<CommitPatch>> {
        let repo = &self.repo;
        let mut command = repo.index_command(git, index, objects);
        command.args([
            "-c",
            &format!("core.bigFileThreshold={DIFF_BLOB_LIMIT}"),
            "-c",
            "diff.mnemonicPrefix=false",
            "-c",
            "diff.noprefix=false",
            "diff-index",
            "--cached",
            "--patch",
            "--unified=3",
            "--ita-invisible-in-index",
        ]);
        diff_options(&mut command);
        command.arg(repo.treeish(&self.head));
        let output = run_process(
            &mut command,
            "diff-index",
            Instant::now(),
            DIFF_TIMEOUT,
            DIFF_READ_LIMIT,
            None,
            Capture::Partial,
        )?;
        let cut = output.stdout_limited;
        let bytes = if cut {
            output.stdout
        } else {
            output.checked("diff-index", &repo.root)?
        };
        let unexpected = || unsupported("Git returned an unexpected diff");
        let (rows, patches) = parse_raw(&bytes, true).map_err(|_| unexpected())?;
        if transitions(&rows)? != self.changes {
            return Err(CommitError::Drift);
        }
        let sizes = self.sizes(git, objects)?;
        let size = |side: &Option<crate::git::review::ReviewSide>| {
            sizes.get(side.as_ref()?.oid.as_deref()?).copied()
        };
        let mut sections = split_patches(patches);
        if cut {
            sections.pop();
        }
        let mut sections = sections.into_iter();
        let mut shown = 0;
        let mut files = Vec::with_capacity(rows.len());
        for row in rows {
            // Git writes a change of type as a deletion and an addition.
            let parts = if row.kind == ReviewChangeKind::TypeChanged {
                2
            } else {
                1
            };
            let patch = sections.by_ref().take(parts).collect::<Vec<_>>();
            if patch.len() < parts && !cut {
                return Err(unexpected());
            }
            let (before_size, after_size) = (size(&row.before), size(&row.after));
            let length = patch.iter().map(|part| part.len()).sum::<usize>();
            let content = if patch.len() < parts
                || before_size.max(after_size) > Some(DIFF_BLOB_LIMIT)
                || length > SHOWN_FILE
                || shown + length > SHOWN_TOTAL
            {
                PatchContent::TooLarge
            } else if patch.iter().any(|part| is_binary(part)) {
                PatchContent::Binary
            } else {
                match String::from_utf8(patch.concat()) {
                    Ok(text) => {
                        shown += length;
                        PatchContent::Text(text)
                    }
                    Err(_) => PatchContent::NotUtf8,
                }
            };
            let staged = self
                .selection
                .iter()
                .any(|item| item.path == row.path && item.source == CommitSource::Staged);
            files.push(CommitPatch {
                source: if staged {
                    LocalDiff::Staged
                } else if row.before.is_none() {
                    LocalDiff::Untracked
                } else {
                    LocalDiff::Unstaged
                },
                path: row.path,
                old_path: row.old_path,
                kind: row.kind,
                before_size,
                after_size,
                content,
            });
        }
        if !cut && sections.next().is_some() {
            return Err(unexpected());
        }
        Ok(files)
    }

    fn sizes(&self, git: &Git, objects: Option<&Path>) -> Result<BTreeMap<String, u64>> {
        let mut input = Vec::new();
        for change in &self.changes {
            for blob in change.before.iter().chain(&change.after) {
                input.extend_from_slice(blob.oid.as_bytes());
                input.push(b'\n');
            }
        }
        let mut command = self.repo.command(git);
        self.repo.use_objects(&mut command, objects);
        command.args(["cat-file", "--batch-check=%(objectname) %(objectsize)"]);
        let limit = input.len() * 2 + 1024;
        let output = run_bounded(&mut command, "cat-file", Instant::now(), limit, Some(input))?
            .checked("cat-file", &self.repo.root)?;
        Ok(String::from_utf8_lossy(&output)
            .lines()
            .filter_map(|line| {
                let (oid, size) = line.split_once(' ')?;
                Some((oid.to_owned(), size.parse().ok()?))
            })
            .collect())
    }
}

/// Splits a patch at its file headers. Content lines always start with a
/// space, a sign or a backslash, so they never look like one.
fn split_patches(patches: &[u8]) -> Vec<&[u8]> {
    const HEADER: &[u8] = b"diff --git ";
    let mut starts = Vec::new();
    let mut at = 0;
    for line in patches.split_inclusive(|byte| *byte == b'\n') {
        if line.starts_with(HEADER) {
            starts.push(at);
        }
        at += line.len();
    }
    starts
        .iter()
        .enumerate()
        .map(|(nth, start)| &patches[*start..starts.get(nth + 1).copied().unwrap_or(patches.len())])
        .collect()
}

fn is_binary(patch: &[u8]) -> bool {
    patch
        .split(|byte| *byte == b'\n')
        .take_while(|line| !line.starts_with(b"@@ "))
        .any(|line| line.starts_with(b"Binary files "))
}

/// The tree changes of a diff with renames, in path order.
fn transitions(rows: &[ReviewChange]) -> Result<Vec<CommitChange>> {
    let mut changes = BTreeMap::new();
    for row in rows {
        let side = |side: &Option<crate::git::review::ReviewSide>| {
            side.as_ref().and_then(|side| {
                Some(CommitBlob {
                    oid: side.oid.clone()?,
                    mode: side.mode,
                })
            })
        };
        let (mut before, after) = (side(&row.before), side(&row.after));
        if row.kind == ReviewChangeKind::Renamed {
            let source = row.old_path.clone().ok_or(CommitError::Drift)?;
            changes.insert(source.clone(), (before.take(), None));
        }
        changes.insert(row.path.clone(), (before, after));
    }
    Ok(changes
        .into_iter()
        .map(|(path, (before, after))| CommitChange {
            path,
            before,
            after,
        })
        .collect())
}

impl Repo {
    pub(super) fn copy_index(&self, git: &Git, live: Option<&LiveIndex>, to: &Path) -> Result<()> {
        match live {
            Some(live) => File::create(to)
                .and_then(|mut file| {
                    file.write_all(&live.bytes)?;
                    file.set_modified(live.written)
                })
                .map_err(|error| io_error(to, error)),
            None => self.init_index(git, to, None),
        }
    }

    /// The object to compare the first commit with is the empty tree.
    fn treeish<'a>(&self, head: &'a Head) -> &'a str {
        head.oid.as_deref().unwrap_or(if self.oid_len == 40 {
            "4b825dc642cb6eb9a060e54bf8d69288fbee4904"
        } else {
            "6ef19b41225c5369f1c104d45d8d85efa9b057b53b14b4b9b939dd74decc5321"
        })
    }

    pub(super) fn index_command(&self, git: &Git, index: &Path, objects: Option<&Path>) -> Command {
        let mut command = self.command(git);
        command.env("GIT_INDEX_FILE", index);
        self.use_objects(&mut command, objects);
        command
    }

    /// Sends new objects to `objects` and reads the rest from the repository.
    fn use_objects(&self, command: &mut Command, objects: Option<&Path>) {
        let Some(objects) = objects else { return };
        // Quoted, because the list separator is legal in a folder name.
        let shared = self.objects.to_string_lossy().replace('\\', "/");
        command
            .env("GIT_OBJECT_DIRECTORY", objects)
            .env(
                "GIT_ALTERNATE_OBJECT_DIRECTORIES",
                format!("\"{}\"", shared.replace('"', "\\\"")),
            )
            // These objects are deleted in a moment.
            .args(["-c", "core.fsync=none", "-c", "core.looseCompression=0"]);
    }

    /// Stages worktree files into a private index, as `git add` would. A file
    /// Git can't stage becomes a problem and the others go on.
    pub(super) fn stage(
        &self,
        git: &Git,
        index: &Path,
        objects: Option<&Path>,
        paths: &[Vec<u8>],
        stop: &AtomicBool,
    ) -> Result<Vec<FileProblem>> {
        self.store_ahead(git, index, objects, paths, stop);
        let mut problems = Vec::new();
        let mut rest = paths;
        while !rest.is_empty() {
            let batch = &rest[..rest.len().min(STAGE_BATCH)];
            let failure = self.stage_batch(git, index, objects, batch, stop)?;
            let Some((done, stderr)) = failure else {
                rest = &rest[batch.len()..];
                continue;
            };
            let Some(path) = batch.get(done) else {
                return Err(GitError::Failed {
                    command: "update-index".into(),
                    code: None,
                    stderr,
                }
                .into());
            };
            // Git keeps nothing of a failed run, so redo the part that worked.
            if done > 0
                && let Some((_, stderr)) =
                    self.stage_batch(git, index, objects, &batch[..done], stop)?
            {
                return Err(GitError::Failed {
                    command: "update-index".into(),
                    code: None,
                    stderr,
                }
                .into());
            }
            problems.push(FileProblem {
                path: path.clone(),
                reason: staging_reason(&stderr),
            });
            rest = &rest[done + 1..];
        }
        Ok(problems)
    }

    /// Creating object files is most of the work for a large selection, about
    /// 6 ms each on Windows. Several Git processes do it at once, each with an
    /// index of its own; the run that counts then finds the objects there. What
    /// fails here fails there too, and is reported there.
    fn store_ahead(
        &self,
        git: &Git,
        index: &Path,
        objects: Option<&Path>,
        paths: &[Vec<u8>],
        stop: &AtomicBool,
    ) {
        const WORTH_SPLITTING: usize = 100;
        const PROCESSES: usize = 6;
        if paths.len() < WORTH_SPLITTING {
            return;
        }
        thread::scope(|scope| {
            for (nth, chunk) in paths.chunks(paths.len().div_ceil(PROCESSES)).enumerate() {
                scope.spawn(move || {
                    let own = index.with_extension(format!("ahead-{nth}"));
                    if fs::copy(index, &own).is_ok() {
                        let _ = self.stage_batch(git, &own, objects, chunk, stop);
                    }
                });
            }
        });
    }

    /// None when every path was staged. Otherwise how many were before the one
    /// that failed, and what Git said about it.
    fn stage_batch(
        &self,
        git: &Git,
        index: &Path,
        objects: Option<&Path>,
        paths: &[Vec<u8>],
        stop: &AtomicBool,
    ) -> Result<Option<(usize, String)>> {
        let mut input = Vec::new();
        for path in paths {
            input.extend_from_slice(path);
            input.push(0);
        }
        let mut command = self.index_command(git, index, objects);
        command.args([
            "update-index",
            "--add",
            "--remove",
            "--ignore-skip-worktree-entries",
            "--verbose",
            "-z",
            "--stdin",
        ]);
        let output = run_unlimited(
            &mut command,
            "update-index",
            Some(input),
            stop,
            Afterwards::EndTree,
        )
        .map_err(|error| stopped(error, "the commit"))?;
        let done = output
            .stdout
            .split(|byte| *byte == b'\n')
            .filter(|line| line.starts_with(b"add '"))
            .count();
        let failed = !output.status.success() || done < paths.len();
        Ok(failed.then(|| {
            (
                done,
                String::from_utf8_lossy(&output.stderr).trim().to_owned(),
            )
        }))
    }

    /// The changes from HEAD to a private index, in path order.
    pub(super) fn changes_from_head(
        &self,
        git: &Git,
        index: &Path,
        objects: Option<&Path>,
        head: &Head,
    ) -> Result<Vec<CommitChange>> {
        let mut command = self.index_command(git, index, objects);
        command.args([
            "diff-index",
            "--cached",
            "--raw",
            "-z",
            "--no-abbrev",
            "--no-renames",
            "--no-relative",
            "--ignore-submodules=none",
            "--ita-invisible-in-index",
            "-O/dev/null",
            self.treeish(head),
        ]);
        let output =
            run(&mut command, "diff-index", Instant::now())?.checked("diff-index", &self.root)?;
        let (rows, _) = parse_raw(&output, false)
            .map_err(|_| unsupported("Git returned an unexpected diff"))?;
        transitions(&rows)
    }

    /// Restores HEAD's version of every path outside `updates`. Returns the
    /// changes that remain, which are the commit's.
    pub(super) fn narrow(
        &self,
        git: &Git,
        index: &Path,
        objects: Option<&Path>,
        changes: Vec<CommitChange>,
        updates: &BTreeMap<Vec<u8>, Option<CommitBlob>>,
    ) -> Result<Vec<CommitChange>> {
        let (chosen, others): (Vec<_>, Vec<_>) = changes
            .into_iter()
            .partition(|change| updates.contains_key(&change.path));
        self.write_entries(
            git,
            index,
            objects,
            others
                .iter()
                .map(|change| (change.path.as_slice(), change.before.as_ref())),
        )?;
        Ok(chosen)
    }

    /// Builds the index of the commit itself: HEAD plus the confirmed blobs,
    /// with the live index's file times, so hooks see an up-to-date index.
    /// All blobs must be in the repository's object database.
    pub(super) fn commit_index(
        &self,
        git: &Git,
        index: &Path,
        snapshot: &CommitSnapshot,
    ) -> Result<()> {
        if missing_metadata(index)?.is_none() {
            self.copy_index(git, self.index()?.as_ref(), index)?;
            let updates = snapshot
                .updates
                .iter()
                .map(|(path, blob)| (path.as_slice(), blob.as_ref()));
            self.write_entries(git, index, None, updates)?;
        }
        let raw = self.changes_from_head(git, index, None, &snapshot.head)?;
        self.narrow(git, index, None, raw, &snapshot.updates)?;
        // Exits with 1 when a file differs from its entry, which is expected
        // for unstaged edits outside the commit.
        let mut command = self.index_command(git, index, None);
        command.args(["update-index", "-q", "--refresh"]);
        run_process(
            &mut command,
            "update-index",
            Instant::now(),
            DIFF_TIMEOUT,
            STAGE_BATCH * 1024,
            None,
            Capture::Partial,
        )?;
        if self.changes_from_head(git, index, None, &snapshot.head)? != snapshot.changes {
            return Err(CommitError::Drift);
        }
        Ok(())
    }

    /// Reads the files a commit takes from disk. A file that can't be read
    /// becomes a problem and the others go on.
    pub(super) fn stamps(
        &self,
        git: &Git,
        paths: &[Vec<u8>],
        timeout: Duration,
    ) -> Result<(Stamps, Vec<FileProblem>)> {
        let mut stamps = BTreeMap::new();
        let mut problems = Vec::new();
        let mut folders = BTreeMap::new();
        let mut regular = Vec::new();
        for path in paths {
            match self.locate(path, &mut folders)? {
                Located::Absent => {
                    stamps.insert(path.clone(), FileStamp::Absent);
                }
                Located::Link(target) => {
                    stamps.insert(path.clone(), FileStamp::Link { target });
                }
                Located::File(absolute, meta) => regular.push((path, absolute, meta)),
                Located::Problem(reason) => problems.push(FileProblem {
                    path: path.clone(),
                    reason: reason.to_owned(),
                }),
            }
        }
        let mut rest = regular.as_slice();
        let started = Instant::now();
        while !rest.is_empty() {
            let (oids, stderr) = self.hash_raw(git, rest, started, timeout)?;
            for ((path, absolute, meta), raw_oid) in rest.iter().zip(&oids) {
                let after = missing_metadata(absolute)?.ok_or(CommitError::Drift)?;
                if meta.len() != after.len()
                    || permissions(meta) != permissions(&after)
                    || meta.modified().ok() != after.modified().ok()
                {
                    return Err(CommitError::Drift);
                }
                stamps.insert(
                    path.to_vec(),
                    FileStamp::Regular {
                        raw_oid: raw_oid.clone(),
                        permissions: permissions(&after),
                        len: after.len(),
                    },
                );
            }
            rest = &rest[oids.len()..];
            if let Some((path, ..)) = rest.first() {
                problems.push(FileProblem {
                    path: path.to_vec(),
                    reason: staging_reason(&stderr),
                });
                rest = &rest[1..];
            }
        }
        Ok((stamps, problems))
    }

    /// Unfiltered object IDs, up to the first file Git could not read.
    fn hash_raw(
        &self,
        git: &Git,
        files: &[(&Vec<u8>, PathBuf, fs::Metadata)],
        started: Instant,
        timeout: Duration,
    ) -> Result<(Vec<String>, String)> {
        let mut input = Vec::new();
        for (path, ..) in files {
            if path.iter().any(|b| matches!(b, b'"' | b'\\' | b'\n')) {
                input.push(b'"');
                for byte in path.iter() {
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
        let mut command = self.command(git);
        command.args(["hash-object", "--no-filters", "--stdin-paths"]);
        let output = run_process(
            &mut command,
            "hash-object",
            started,
            timeout,
            (self.oid_len + 1) * files.len() + 1,
            Some(input),
            Capture::Complete,
        )?;
        let oids = String::from_utf8_lossy(&output.stdout)
            .lines()
            .map(str::to_owned)
            .collect::<Vec<_>>();
        for oid in &oids {
            self.check_oid(oid)?;
        }
        if output.status.success() != (oids.len() == files.len()) {
            return Err(unsupported("Git returned an incomplete response"));
        }
        Ok((
            oids,
            String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        ))
    }

    fn locate(&self, raw: &[u8], folders: &mut BTreeMap<PathBuf, Folder>) -> Result<Located> {
        let path = git_path(raw)?;
        let mut absolute = self.root.clone();
        let mut components = Path::new(&path).components().peekable();
        while let Some(Component::Normal(part)) = components.next() {
            absolute.push(part);
            if components.peek().is_some() {
                let folder = match folders.get(&absolute) {
                    Some(folder) => *folder,
                    None => {
                        let folder = match missing_metadata(&absolute)? {
                            Some(meta) if meta.is_symlink() => Folder::Link,
                            Some(meta) if meta.is_dir() => Folder::Real,
                            _ => Folder::Missing,
                        };
                        folders.insert(absolute.clone(), folder);
                        folder
                    }
                };
                match folder {
                    Folder::Real => continue,
                    Folder::Missing => return Ok(Located::Absent),
                    Folder::Link => {
                        return Ok(Located::Problem(
                            "It is inside a linked folder (a junction or symbolic link). Leave it out.",
                        ));
                    }
                }
            }
            return Ok(match missing_metadata(&absolute)? {
                None => Located::Absent,
                Some(meta) if meta.is_symlink() => Located::Link(
                    fs::read_link(&absolute).map_err(|error| io_error(&absolute, error))?,
                ),
                // A folder where the file was means the file is gone.
                Some(meta) if meta.is_dir() => Located::Absent,
                Some(meta) if meta.is_file() => Located::File(absolute, meta),
                Some(_) => Located::Problem("It is not a file or a link Git can store."),
            });
        }
        Err(unsupported("Invalid selected file path"))
    }

    /// Message files that native Git reads into the next commit's editor and
    /// deletes after it.
    fn leftovers(&self) -> Result<Vec<(&'static str, Vec<u8>)>> {
        let mut found = Vec::new();
        for name in ["SQUASH_MSG", "MERGE_MSG"] {
            let path = self.git_dir.join(name);
            if missing_metadata(&path)?
                .is_some_and(|meta| meta.is_file() && meta.len() <= MAX_MESSAGE)
            {
                found.push((name, read_limited(&path, MAX_MESSAGE)?));
            }
        }
        Ok(found)
    }

    /// Best effort after the commit: a file someone rewrote meanwhile stays.
    pub(super) fn remove_leftovers(&self, leftovers: &[(&'static str, Vec<u8>)]) {
        for (name, seen) in leftovers {
            let path = self.git_dir.join(name);
            if read_limited(&path, MAX_MESSAGE).is_ok_and(|now| now == *seen) {
                let _ = fs::remove_file(path);
            }
        }
    }

    pub(super) fn missing_identity(&self, git: &Git) -> Result<Option<Identity>> {
        for role in ["GIT_AUTHOR_IDENT", "GIT_COMMITTER_IDENT"] {
            if !run(self.command(git).args(["var", role]), "var", Instant::now())?
                .status
                .success()
            {
                let configured = |key| -> Result<String> {
                    Ok(self
                        .optional(git, &["config", "--get", key])?
                        .map(git_line)
                        .transpose()?
                        .unwrap_or_default())
                };
                return Ok(Some(Identity {
                    name: configured("user.name")?,
                    email: configured("user.email")?,
                }));
            }
        }
        Ok(None)
    }
}

#[derive(Clone, Copy)]
enum Folder {
    Real,
    Link,
    Missing,
}

enum Located {
    Absent,
    Link(PathBuf),
    File(PathBuf, fs::Metadata),
    Problem(&'static str),
}

/// Why Git could not stage one file, with a way out.
fn staging_reason(stderr: &str) -> String {
    let said = stderr
        .lines()
        .map(|line| {
            line.trim_start_matches("error: ")
                .trim_start_matches("fatal: ")
        })
        .filter(|line| {
            !line.starts_with("warning: ") && !line.starts_with("Unable to process path")
        })
        .collect::<Vec<_>>();
    let first = said.first().copied().unwrap_or_default();
    if stderr.contains("would be replaced by") {
        "Committing it would change its line endings, and core.safecrlf forbids that. Convert the file’s line endings, turn core.safecrlf off, or leave it out.".into()
    } else if stderr.contains("filter '") {
        format!(
            "Its Git filter failed. Install the tool it needs (such as Git LFS), or leave it out. Git said: {}",
            shown_lines(first, 1)
        )
    } else if stderr.contains("Permission denied") {
        "Another program has it open, or Windows denies access to it. Close it there and try again, or leave it out.".into()
    } else if stderr.contains("Ignoring path") {
        "Git does not allow this file name.".into()
    } else if first.is_empty() {
        "Git could not read it.".into()
    } else {
        format!("Git could not read it: {}", shown_lines(first, 1))
    }
}
