//! Discard, ignore and set aside uncommitted work, each on a click.
//!
//! Nothing here loses a file without a way back:
//! - A discard first copies the current content of every file into one folder,
//!   sends that folder to the Windows Recycle Bin, and checks that it arrived
//!   there. Only then do files change. Recycling the originals in place would
//!   leave a half-done discard behind when one of them fails, and a drive
//!   without a Recycle Bin would delete the only copy. A copy can fail safely.
//! - A stash entry is dropped only after it was restored completely, and
//!   always found by its commit: other worktrees and agents share the stack.

use super::branches::{
    ARGUMENT_LIMIT, counted, lossy, names, nul_list, overlap, reserved, user_status,
};
use super::room::hidden_message;
use super::write::{
    CheckoutState, CheckoutWrite, WriteError, WriteOutput, canonicalize, git_line, object_id,
    read_error, shown_path, try_lock_repo_write,
};
use super::{ChangeCode, Git, GitVersion, RenameKind, StatusEntry};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::fs::{self, Metadata};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const DISCARD_LIMIT: usize = 20_000;
/// How long to wait for a program that is only reading a file.
const READER_PATIENCE: Duration = Duration::from_millis(1500);
/// Where staged versions go that differ from the file in the folder.
const STAGED_FOLDER: &str = "Staged versions";
const STASH_MARK: &str = "GetContext: ";
const MERGE_TREE_BASE: GitVersion = GitVersion {
    major: 2,
    minor: 40,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileError {
    Write(WriteError),
    /// A finished sentence.
    Refused(String),
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Write(error) => error.fmt(f),
            Self::Refused(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for FileError {}

impl From<WriteError> for FileError {
    fn from(error: WriteError) -> Self {
        Self::Write(error)
    }
}

type Result<T> = std::result::Result<T, FileError>;

fn refused<T>(message: impl Into<String>) -> Result<T> {
    Err(FileError::Refused(message.into()))
}

/// A change to discard, as the status shows it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscardFile {
    pub path: String,
    pub previous_path: Option<String>,
}

#[derive(Debug)]
pub struct Discarded {
    /// Changes discarded, as many as were asked for.
    pub discarded: usize,
    /// Files whose content is in the Recycle Bin now.
    pub recycled: usize,
    pub undo: DiscardUndo,
}

/// What a discard replaced. It can be put back while nothing touched the files.
#[derive(Debug, Clone)]
pub struct DiscardUndo {
    root: PathBuf,
    git_dir: PathBuf,
    common_dir: PathBuf,
    branch: Option<Vec<u8>>,
    /// The folder in the Recycle Bin, if any file had content.
    recycled: Option<PathBuf>,
    /// Its name there, for messages.
    label: String,
    files: Vec<ReplacedFile>,
    before: Index,
    after: Index,
    intent_to_add: Vec<String>,
}

impl DiscardUndo {
    /// Where the Recycle Bin keeps the discarded files.
    pub fn recycled_folder(&self) -> Option<&Path> {
        self.recycled.as_deref()
    }
}

#[derive(Debug, Clone)]
struct ReplacedFile {
    path: String,
    /// Its content is in the recycled folder.
    saved: bool,
    after: Option<Stamp>,
}

/// Index entries as `mode oid`, by path.
type Index = BTreeMap<String, String>;

/// Tells whether a file changed. Every write moves the time of the last one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Stamp {
    size: u64,
    modified: Option<std::time::SystemTime>,
    created: Option<std::time::SystemTime>,
    readonly: bool,
}

impl Stamp {
    fn of(metadata: &Metadata) -> Self {
        Self {
            size: metadata.len(),
            modified: metadata.modified().ok(),
            created: metadata.created().ok(),
            readonly: metadata.permissions().readonly(),
        }
    }

    pub(super) fn at(path: &Path) -> io::Result<Option<Self>> {
        match fs::symlink_metadata(path) {
            Ok(metadata) => Ok(Some(Self::of(&metadata))),
            Err(error) if absent(&error) => Ok(None),
            Err(error) => Err(error),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IgnoreScope {
    File,
    Folder,
    Extension,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stash {
    pub oid: String,
    pub message: String,
    /// The branch it was made on.
    pub branch: Option<String>,
    /// Seconds since the Unix epoch.
    pub created_at: i64,
    pub files: usize,
    /// Made by this app.
    pub app: bool,
}

/// What one discard will do, checked against the current status.
struct Plan {
    /// Tracked paths that go back to HEAD, in the index and the folder.
    restore: BTreeSet<String>,
    /// New files that Git does not track.
    remove: BTreeSet<String>,
    /// Of `restore`, those whose staged version differs from HEAD and from the
    /// file in the folder.
    staged: BTreeSet<String>,
    intent_to_add: Vec<String>,
    /// What is on disk at every path above.
    present: BTreeMap<String, Option<Stamp>>,
    /// The status entries this plan was made from.
    entries: Vec<StatusEntry>,
}

impl Git {
    /// Puts files back to HEAD and removes new ones. Their current content
    /// goes to the Recycle Bin first, inside a folder that is put together in
    /// `staging`; restoring it from the bin brings it back there.
    pub fn discard_files(
        &self,
        expected: &CheckoutState,
        files: &[DiscardFile],
        staging: &Path,
    ) -> Result<Discarded> {
        if files.is_empty() || files.len() > DISCARD_LIMIT {
            return refused("Choose the files to discard.");
        }
        let write = self.begin_write(expected, None)?;
        let root = &expected.root;
        let plan = self.plan_discard(root, files)?;
        let targets: BTreeSet<String> = plan.present.keys().cloned().collect();
        let before = index_entries(&write, &targets)?;

        let copies: Vec<&String> = plan
            .present
            .iter()
            .filter(|(_, stamp)| stamp.is_some())
            .map(|(path, _)| path)
            .collect();
        let name = root
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "repository".into());
        let staged_folder = staged_folder(&copies);
        let mut label = String::new();
        let mut recycled = None;
        if !copies.is_empty() || !plan.staged.is_empty() {
            let folder = tempfile::Builder::new()
                .prefix(&format!("Discarded from {name} "))
                .tempdir_in(canonicalize(staging)?)
                .map_err(|error| cannot("prepare the copy for the Recycle Bin", &error))?;
            for path in &copies {
                let to = native(folder.path(), path);
                let copied = to
                    .parent()
                    .map_or(Ok(()), fs::create_dir_all)
                    .and_then(|()| fs::copy(native(root, path), &to));
                match copied {
                    Ok(_)
                        if Stamp::at(&native(root, path)).ok().as_ref()
                            == plan.present.get(*path) => {}
                    Ok(_) => return Err(changed(path)),
                    Err(error) => return Err(cannot(&format!("copy {path}"), &error)),
                }
            }
            if !plan.staged.is_empty() {
                let staged = folder.path().join(&staged_folder);
                let mut prefix = std::ffi::OsString::from("--prefix=");
                prefix.push(shown_path(&staged).replace('\\', "/"));
                prefix.push("/");
                write
                    .run_with_input(
                        [
                            "checkout-index".into(),
                            "-z".into(),
                            "--stdin".into(),
                            prefix,
                        ],
                        Some(nul_list(plan.staged.iter())),
                    )?
                    .checked("copy the staged versions")?;
            }
            label = folder
                .path()
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            // From here on the bin owns the folder. If it is still in place
            // after a failure, it is our copy and goes away.
            let folder = folder.keep();
            recycled = recycle(&folder).filter(|bin| {
                let staged = bin.join(&staged_folder);
                copies.iter().all(|path| native(bin, path).is_file())
                    && plan
                        .staged
                        .iter()
                        .all(|path| native(&staged, path).is_file())
            });
            if recycled.is_none() {
                if let Err(error) = fs::remove_dir_all(&folder)
                    && !absent(&error)
                {
                    return Err(cannot("remove its own temporary copy", &error));
                }
                return refused(
                    "The files could not be moved to the Recycle Bin, so nothing was discarded. It may be turned off or full for this drive, or the files are too large for it.",
                );
            }
        }

        // Copying took time. Agents work here too.
        write.recheck()?;
        let again = self.plan_discard(root, files)?;
        if again.present != plan.present || again.entries != plan.entries {
            return refused(
                "Some of these files changed just now, so nothing was discarded. Look at them again and try once more.",
            );
        }

        let mut failed = Vec::new();
        for path in &plan.remove {
            if let Some(Some(stamp)) = plan.present.get(path)
                && remove_file(root, path, stamp).is_err()
            {
                failed.push(path.clone());
            }
        }
        // Git replaces whatever is there, so this is the last look.
        let late: Vec<String> = plan
            .restore
            .iter()
            .filter(|path| {
                fs::symlink_metadata(native(root, path)).is_ok_and(|metadata| {
                    !metadata.is_dir() && Some(Stamp::of(&metadata)) != plan.present[*path]
                })
            })
            .cloned()
            .collect();
        let mut problem = None;
        if !plan.restore.is_empty() && late.is_empty() {
            let args: &[&str] = if expected.head.oid().is_some() {
                &[
                    "--literal-pathspecs",
                    "-c",
                    "submodule.recurse=false",
                    "restore",
                    "--source=HEAD",
                    "--staged",
                    "--worktree",
                    "--pathspec-from-file=-",
                    "--pathspec-file-nul",
                ]
            } else {
                &[
                    "--literal-pathspecs",
                    "rm",
                    "--cached",
                    "--force",
                    "--quiet",
                    "--pathspec-from-file=-",
                    "--pathspec-file-nul",
                ]
            };
            let result = write
                .run_now(None, args, Some(nul_list(plan.restore.iter())))
                .and_then(|output| output.checked("put the files back"));
            match result {
                Err(error) => problem = Some(error),
                Ok(_) if expected.head.oid().is_none() => {
                    for path in &plan.restore {
                        if let Some(Some(stamp)) = plan.present.get(path)
                            && remove_file(root, path, stamp).is_err()
                        {
                            failed.push(path.clone());
                        }
                    }
                }
                Ok(_) => {}
            }
        }
        if problem.is_some() || !failed.is_empty() || !late.is_empty() {
            let what = if !late.is_empty() {
                format!("{} changed just now and stayed", counted(&late))
            } else if failed.is_empty() {
                "Git could not put all files back".to_owned()
            } else {
                format!("{} could not be removed", counted(&failed))
            };
            let kept = if recycled.is_some() {
                format!(" Your versions are in the Recycle Bin, in the folder \"{label}\".")
            } else {
                String::new()
            };
            let detail = problem.map_or(String::new(), |error| format!("\n\n{error}"));
            return refused(format!(
                "Only a part was discarded: {what}. Another program may have a file open.{kept}{detail}"
            ));
        }

        let replaced = || -> Result<(Vec<ReplacedFile>, Index)> {
            let files = targets
                .iter()
                .map(|path| {
                    Ok(ReplacedFile {
                        path: path.clone(),
                        saved: plan.present[path].is_some(),
                        after: Stamp::at(&native(root, path))?,
                    })
                })
                .collect::<io::Result<_>>()
                .map_err(|error| cannot("read the files again", &error))?;
            Ok((files, index_entries(&write, &targets)?))
        };
        let Ok((replaced, after)) = replaced() else {
            return refused(format!(
                "The files were discarded, but the app cannot offer to undo it here. Your versions are in the Recycle Bin, in the folder \"{label}\"."
            ));
        };
        Ok(Discarded {
            discarded: files.len(),
            recycled: copies.len(),
            undo: DiscardUndo {
                root: root.clone(),
                git_dir: expected.git_dir.clone(),
                common_dir: expected.common_dir.clone(),
                branch: expected.head.branch().map(<[u8]>::to_vec),
                recycled,
                label,
                files: replaced,
                before,
                after,
                intent_to_add: plan.intent_to_add,
            },
        })
    }

    fn plan_discard(&self, root: &Path, files: &[DiscardFile]) -> Result<Plan> {
        let status = self.status(root).map_err(read_error)?;
        let mut by_path: HashMap<String, Vec<StatusEntry>> = HashMap::new();
        for entry in status.entries {
            by_path.entry(lossy(entry.path())).or_default().push(entry);
        }
        let mut plan = Plan {
            restore: BTreeSet::new(),
            remove: BTreeSet::new(),
            staged: BTreeSet::new(),
            intent_to_add: Vec::new(),
            present: BTreeMap::new(),
            entries: Vec::new(),
        };
        for file in files {
            if file.path.ends_with('/') {
                return refused(format!(
                    "{} is a folder with its own repository, so it was not discarded.",
                    file.path
                ));
            }
            check_path(&file.path)?;
            let entries = by_path
                .remove(&file.path)
                .ok_or_else(|| changed(&file.path))?;
            let mut source = None;
            let mut tracked = false;
            for entry in &entries {
                let change = match entry {
                    StatusEntry::Ordinary { change } => change,
                    StatusEntry::RenamedOrCopied { change, rename } => {
                        source = Some((lossy(&rename.source), rename.kind));
                        change
                    }
                    StatusEntry::Unmerged { .. } => {
                        return refused(format!(
                            "{} has a merge conflict. Resolve it or abort the merge instead.",
                            file.path
                        ));
                    }
                    StatusEntry::Untracked { .. } | StatusEntry::Ignored { .. } => continue,
                };
                if change.submodule.is_some()
                    || [change.head_mode, change.index_mode, change.worktree_mode]
                        .contains(&0o160_000)
                {
                    return refused(format!(
                        "{} is a submodule. Discard its changes with Git in a terminal.",
                        file.path
                    ));
                }
                tracked = true;
                let intent = change.index == ChangeCode::Unchanged
                    && matches!(change.worktree, ChangeCode::Added | ChangeCode::Renamed);
                if intent {
                    plan.intent_to_add.push(file.path.clone());
                }
                let staged = matches!(
                    change.index,
                    ChangeCode::Modified
                        | ChangeCode::Added
                        | ChangeCode::TypeChanged
                        | ChangeCode::Renamed
                        | ChangeCode::Copied
                );
                if staged
                    && change.worktree != ChangeCode::Unchanged
                    && change.index_oid != change.head_oid
                {
                    plan.staged.insert(file.path.clone());
                }
            }
            if source.as_ref().map(|(path, _)| path) != file.previous_path.as_ref() {
                return Err(changed(&file.path));
            }
            if let Some((source, RenameKind::Rename)) = source {
                check_path(&source)?;
                plan.restore.insert(source);
            }
            if tracked {
                plan.restore.insert(file.path.clone());
            } else {
                plan.remove.insert(file.path.clone());
            }
            plan.entries.extend(entries);
        }
        let chosen: BTreeSet<&str> = files.iter().map(|file| file.path.as_str()).collect();
        for path in plan.restore.iter().chain(&plan.remove) {
            let stamp = look(root, path, &chosen)?;
            if stamp.is_some() && !chosen.contains(path.as_str()) {
                // The old name of a rename, taken by a new file.
                return refused(format!(
                    "There is a new file at {path}, which would be overwritten. Discard or move that file first."
                ));
            }
            plan.present.insert(path.clone(), stamp);
        }
        Ok(plan)
    }

    /// Puts discarded files back, if neither they nor their staged state were
    /// touched since. The copies in the Recycle Bin stay there.
    pub fn undo_discard(&self, undo: &DiscardUndo) -> Result<usize> {
        let state = self.checkout_state(&undo.root)?;
        if (&state.git_dir, &state.common_dir) != (&undo.git_dir, &undo.common_dir) {
            return Err(WriteError::CheckoutChanged.into());
        }
        let place = if undo.recycled.is_some() {
            format!(
                " The discarded versions are in the Recycle Bin, in the folder \"{}\".",
                undo.label
            )
        } else {
            String::new()
        };
        if state.head.branch() != undo.branch.as_deref() {
            return refused(format!(
                "This folder is on another branch now, so nothing was restored.{place}"
            ));
        }
        let write = self.begin_write(&state, None)?;
        let root = &state.root;
        let targets: BTreeSet<String> = undo.files.iter().map(|file| file.path.clone()).collect();
        for file in &undo.files {
            check_path(&file.path)?;
            links_in(root, &file.path)?;
            let now = Stamp::at(&native(root, &file.path))
                .map_err(|error| cannot(&format!("read {}", file.path), &error))?;
            if now != file.after {
                return refused(format!(
                    "{} changed since it was discarded, so nothing was restored.{place}",
                    file.path
                ));
            }
        }
        if index_entries(&write, &targets)? != undo.after {
            return refused(format!(
                "These files were staged or committed since they were discarded, so nothing was restored.{place}"
            ));
        }
        let saved = |file: &&ReplacedFile| file.saved;
        if let Some(folder) = &undo.recycled
            && !undo
                .files
                .iter()
                .filter(saved)
                .all(|file| native(folder, &file.path).is_file())
        {
            return refused(
                "The discarded files are not in the Recycle Bin anymore, so they cannot be restored here. If you restored them yourself, they are in your user folder.",
            );
        }
        let incomplete = |path: &str, error: &io::Error| {
            FileError::Refused(format!(
                "Only a part was restored: the app could not write {path} ({}).{place}",
                reason(error)
            ))
        };
        for file in undo.files.iter().filter(|file| !file.saved) {
            if let Some(stamp) = &file.after {
                remove_file(root, &file.path, stamp)
                    .map_err(|error| incomplete(&file.path, &error))?;
            }
        }
        if let Some(folder) = &undo.recycled {
            for file in undo.files.iter().filter(saved) {
                let to = native(root, &file.path);
                to.parent()
                    .map_or(Ok(()), fs::create_dir_all)
                    .and_then(|()| match Stamp::at(&to)? {
                        Some(now) if Some(&now) != file.after.as_ref() => {
                            Err(io::Error::other("it changed just now"))
                        }
                        _ => writable(&to),
                    })
                    .and_then(|()| fs::copy(native(folder, &file.path), &to))
                    .map_err(|error| incomplete(&file.path, &error))?;
            }
        }
        let zeros = "0".repeat(
            undo.before
                .values()
                .chain(undo.after.values())
                .find_map(|entry| entry.split_once(' '))
                .map_or(40, |(_, oid)| oid.len()),
        );
        let intent: BTreeSet<&String> = undo.intent_to_add.iter().collect();
        let mut input = Vec::new();
        for path in undo
            .after
            .keys()
            .filter(|path| !undo.before.contains_key(*path))
        {
            input.extend_from_slice(format!("0 {zeros}\t{path}\0").as_bytes());
        }
        for (path, entry) in &undo.before {
            if !intent.contains(path) {
                input.extend_from_slice(format!("{entry}\t{path}\0").as_bytes());
            }
        }
        if !input.is_empty() {
            write
                .run_with_input(["update-index", "-z", "--index-info"], Some(input))?
                .checked("restore what was staged")?;
        }
        if !intent.is_empty() {
            write
                .run_with_input(
                    [
                        "--literal-pathspecs",
                        "add",
                        "--intent-to-add",
                        "--pathspec-from-file=-",
                        "--pathspec-file-nul",
                    ],
                    Some(nul_list(intent.iter())),
                )?
                .checked("restore what was staged")?;
        }
        Ok(undo.files.len())
    }

    /// Adds a rule for an untracked file to the root `.gitignore`.
    pub fn ignore_path(&self, cwd: &Path, path: &str, scope: IgnoreScope) -> Result<()> {
        check_path(path)?;
        let state = self.checkout_state(cwd)?;
        let _guard = try_lock_repo_write(&state.common_dir)?;
        let query = |args: &[&str]| self.write_query(&state.root, args, Instant::now());
        let tracked = query(&["--literal-pathspecs", "ls-files", "-z", "--", path])?;
        if tracked.is_some_and(|list| !list.is_empty()) {
            return refused(format!(
                "Git already tracks {path}, so ignoring it would have no effect. Remove it from the repository first."
            ));
        }
        let rule = ignore_rule(path, scope)?;
        let file = state.root.join(".gitignore");
        match fs::symlink_metadata(&file) {
            Ok(metadata) if !metadata.is_file() => {
                return refused(
                    "The .gitignore of this repository is a link or a folder, so the app does not change it.",
                );
            }
            Ok(_) => {}
            Err(error) if absent(&error) => {}
            Err(error) => return Err(cannot("read .gitignore", &error)),
        }
        let result = (|| {
            // Appending through one handle keeps what another tool adds.
            let mut handle = fs::OpenOptions::new()
                .read(true)
                .append(true)
                .create(true)
                .open(&file)?;
            let mut text = Vec::new();
            handle.read_to_end(&mut text)?;
            if text.starts_with(b"\xff\xfe") || text.starts_with(b"\xfe\xff") {
                return Ok(false);
            }
            let mut lines = text.split(|byte| *byte == b'\n');
            if lines.any(|line| line.strip_suffix(b"\r").unwrap_or(line) == rule.as_bytes()) {
                return Ok(true);
            }
            let ending = if text.windows(2).any(|pair| pair == b"\r\n") {
                "\r\n"
            } else {
                "\n"
            };
            let start = if text.is_empty() || text.ends_with(b"\n") {
                ""
            } else {
                ending
            };
            handle.seek(SeekFrom::End(0))?;
            handle.write_all(format!("{start}{rule}{ending}").as_bytes())?;
            Ok(true)
        })();
        match result {
            Ok(true) => Ok(()),
            Ok(false) => refused(
                "The .gitignore is saved as UTF-16, which Git cannot read. Save it as UTF-8, then try again.",
            ),
            Err(error) => Err(cannot("change .gitignore", &error)),
        }
    }

    /// Every entry of the repository's stash, newest first. All worktrees
    /// share it.
    pub fn stash_list(&self, cwd: &Path) -> Result<Vec<Stash>> {
        let query = |args: &[&str]| self.write_query(cwd, args, Instant::now());
        if query(&["rev-parse", "--verify", "-q", "refs/stash"])?.is_none() {
            return Ok(Vec::new());
        }
        const FORMAT: &str = "--format=%x01%H%x00%ct%x00%P%x00%gs";
        let output = query(&[
            "log",
            "--walk-reflogs",
            "--no-show-signature",
            "--diff-merges=first-parent",
            "--name-only",
            FORMAT,
            "refs/stash",
            "--",
        ])?
        .unwrap_or_default();
        let mut stashes = Vec::new();
        let mut untracked: Vec<(usize, String)> = Vec::new();
        for (header, files) in records(&output) {
            let mut fields = header.splitn(4, '\0');
            let mut field = || fields.next().unwrap_or_default().to_owned();
            let (oid, date, parents, subject) = (field(), field(), field(), field());
            let (branch, message, app) = stash_message(&subject);
            if let Some(parent) = parents.split(' ').nth(2) {
                untracked.push((stashes.len(), parent.to_owned()));
            }
            stashes.push(Stash {
                oid,
                message,
                branch,
                created_at: date.parse().unwrap_or_default(),
                files,
                app,
            });
        }
        // Untracked files are in a third parent, a commit of its own.
        for chunk in untracked.chunks(300) {
            let mut args = vec![
                "-c",
                "log.showRoot=true",
                "log",
                "--no-walk=unsorted",
                "--no-show-signature",
                "--name-only",
                "--format=%x01%H",
            ];
            args.extend(chunk.iter().map(|(_, oid)| oid.as_str()));
            args.push("--");
            let output = query(&args)?.unwrap_or_default();
            // Git lists a commit once, however often it was named.
            let counts: HashMap<String, usize> = records(&output).into_iter().collect();
            for (index, oid) in chunk {
                stashes[*index].files += counts.get(oid).copied().unwrap_or(0);
            }
        }
        Ok(stashes)
    }

    /// Sets every local change aside, untracked files included, and returns
    /// the new entry. Ignored files stay.
    ///
    /// `git stash push` saves the files first and then removes whatever is new
    /// or changed at that moment, also what an agent wrote in between. So the
    /// entry is put together here the way Git does it, and Git clears the
    /// folder with a merge that stops when a file is not the saved one.
    pub fn stash_changes(&self, expected: &CheckoutState, message: Option<&str>) -> Result<String> {
        const STEP: &str = "set the changes aside";
        let write = self.begin_write(expected, None)?;
        let head = expected.head.oid().ok_or(WriteError::UnbornBranch)?;
        let status = user_status(&write)?;
        let mut tracked = BTreeSet::new();
        let mut untracked = BTreeSet::new();
        let mut any = false;
        for entry in &status.entries {
            let path = lossy(entry.path());
            match entry {
                StatusEntry::Unmerged { .. } => {
                    return refused(format!(
                        "{path} has a merge conflict. Resolve it before you set changes aside."
                    ));
                }
                StatusEntry::Untracked { .. } if path.ends_with('/') => {}
                StatusEntry::Ordinary { change } | StatusEntry::RenamedOrCopied { change, .. }
                    if change.submodule.is_some() =>
                {
                    // Its folder stays as it is, so the entry could not be
                    // restored next to it.
                    if change.index != ChangeCode::Unchanged {
                        return refused(format!(
                            "{path} is a submodule with a staged change, which cannot be set aside. Nothing changed. Commit or unstage it first."
                        ));
                    }
                }
                StatusEntry::Ordinary { change } | StatusEntry::RenamedOrCopied { change, .. } => {
                    any = true;
                    if let StatusEntry::RenamedOrCopied { rename, .. } = entry
                        && rename.kind == RenameKind::Rename
                    {
                        tracked.insert(lossy(&rename.source));
                    }
                    // `git stash` fails on files that are only announced with
                    // `git add -N`. As untracked files they can be saved.
                    if change.index == ChangeCode::Unchanged
                        && matches!(change.worktree, ChangeCode::Added | ChangeCode::Renamed)
                    {
                        untracked.insert(path);
                    } else {
                        tracked.insert(path);
                    }
                }
                _ => {
                    any = true;
                    untracked.insert(path);
                }
            }
        }
        if !any {
            return refused("There are no changes to set aside.");
        }
        self.fits_aside(&write, &status.entries)?;
        let text = message
            .unwrap_or_default()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let text: String = text.chars().take(200).collect();
        let branch = expected.head.branch().map_or("(no branch)".into(), |name| {
            lossy(name.strip_prefix(b"refs/heads/").unwrap_or(name))
        });
        let text = format!(
            "On {branch}: {STASH_MARK}{}",
            if text.is_empty() { "Set aside" } else { &text }
        );

        let temporary =
            tempfile::tempdir().map_err(|error| cannot("prepare a temporary folder", &error))?;
        let everything = temporary.path().join("everything");
        let created = temporary.path().join("untracked");
        let object = |output: WriteOutput| -> Result<String> {
            Ok(object_id(git_line(&output.checked(STEP)?.stdout))?)
        };
        let add = |index: &Path, paths: &BTreeSet<String>| -> Result<String> {
            let args = ["update-index", "-z", "--add", "--remove", "--stdin"];
            write
                .run_now(Some(index), args, Some(nul_list(paths.iter())))?
                .checked(STEP)?;
            object(write.run_now(Some(index), ["write-tree"], None)?)
        };
        // Like `git stash`, also work where Git does not know the user's name.
        let known = write
            .run_now(None, ["var", "GIT_COMMITTER_IDENT"], None)?
            .success();
        let commit = |tree: &str, parents: &[&str], message: &str| -> Result<String> {
            let mut args = match known {
                true => vec![],
                false => vec!["-c", "user.name=git", "-c", "user.email=git@stash"],
            };
            args.extend(["commit-tree", tree, "-m", message]);
            args.extend(parents.iter().flat_map(|parent| ["-p", *parent]));
            object(write.run_now(None, args, None)?)
        };
        let staged = object(write.run(["write-tree"])?)?;
        write
            .run_now(Some(&everything), ["read-tree", &staged], None)?
            .checked(STEP)?;
        let edited = add(&everything, &tracked)?;
        // Added to the whole first: a file that changes before it is saved is
        // then not the one that the merge below expects.
        let whole = add(&everything, &untracked)?;
        let index = commit(&staged, &[head], &format!("index on {branch}"))?;
        let mut parents = vec![head, &index];
        let new;
        if !untracked.is_empty() {
            let tree = add(&created, &untracked)?;
            new = commit(&tree, &[], &format!("untracked files on {branch}"))?;
            parents.push(&new);
        }
        let oid = commit(&edited, &parents, &text)?;

        write.recheck()?;
        self.replaceable(expected, tracked.union(&untracked))?;
        let clear = |look: Option<&str>| {
            let args = ["-c", "submodule.recurse=false", "read-tree"]
                .into_iter()
                .chain(look)
                .chain(["-m", "-u", "--no-sparse-checkout", &whole, head]);
            write.run_now(Some(&everything), args, None)
        };
        if let Err(error) = clear(Some("--dry-run"))?.checked("clear the folder") {
            return refused(format!(
                "Some files changed just now, so nothing was set aside. Look at them again and try once more.\n\n{error}"
            ));
        }
        write
            .run(["stash", "store", "--message", &text, &oid])?
            .checked(STEP)?;
        // From here on everything is saved.
        let cleared = clear(None).and_then(|output| {
            output.checked("clear the folder")?;
            // Entries without the size of the old file. Git takes a file of
            // another size for a changed one, and line endings alone change it.
            let entries = write.run_now(Some(&everything), ["ls-files", "--stage", "-z"], None)?;
            let entries = entries.checked("clear the staged changes")?.stdout;
            let entries = entries.split_inclusive(|byte| *byte == 0).filter(|entry| {
                let path = entry
                    .splitn(2, |byte| *byte == b'\t')
                    .nth(1)
                    .unwrap_or_default();
                tracked.contains(&lossy(path.strip_suffix(b"\0").unwrap_or(path)))
            });
            write
                .run_with_input(
                    ["update-index", "-z", "--index-info"],
                    Some(entries.collect::<Vec<_>>().concat()),
                )?
                .checked("clear the staged changes")?;
            write
                .run(["reset", "--mixed"])?
                .checked("clear the staged changes")
        });
        let left = user_status(&write).map(|status| {
            let left = status.entries.iter().map(|entry| lossy(entry.path()));
            left.filter(|path| tracked.contains(path) || untracked.contains(path))
                .collect::<Vec<_>>()
        });
        let detail = match (cleared, left) {
            (Ok(_), Ok(left)) if left.is_empty() => return Ok(oid),
            (Ok(_), Ok(left)) => counted(&left),
            (Err(error), _) | (_, Err(error)) => error.to_string(),
        };
        refused(format!(
            "All changes were saved, but the folder could not be cleared completely. Another program may have a file open or wrote one just now. The saved copy is in the list of changes set aside.\n\n{detail}"
        ))
    }

    /// Refuses what setting aside would destroy or could not restore. It brings
    /// back every file that is gone from the folder, whatever is there now.
    fn fits_aside(&self, write: &CheckoutWrite, entries: &[StatusEntry]) -> Result<()> {
        let root = &write.state().root;
        let hidden = self.hidden_edits(write.state())?;
        if !hidden.is_empty() {
            return refused(hidden_message(&hidden, "setting changes aside"));
        }
        let mut gone = BTreeSet::new();
        // Everything else by its lower-case name: Windows finds it by any.
        let mut here = BTreeSet::new();
        let mut folders = BTreeSet::new();
        for entry in entries {
            let path = lossy(entry.path());
            let is_gone = match entry {
                StatusEntry::Ordinary { change } | StatusEntry::RenamedOrCopied { change, .. } => {
                    [change.index, change.worktree]
                        .iter()
                        .any(|code| matches!(code, ChangeCode::Deleted | ChangeCode::TypeChanged))
                }
                _ => false,
            };
            if let StatusEntry::RenamedOrCopied { rename, .. } = entry
                && rename.kind == RenameKind::Rename
            {
                gone.insert(lossy(&rename.source));
            }
            if let StatusEntry::Untracked { .. } = entry
                && let Some((folder, _)) = path.trim_end_matches('/').rsplit_once('/')
                && folders.insert(folder.to_owned())
            {
                // Git would take the files from the place the link leads to.
                links_in(root, folder)?;
            }
            if is_gone {
                gone.insert(path);
            } else {
                here.insert(path.to_lowercase());
            }
        }
        for path in &gone {
            for (at, _) in path.match_indices('/').chain([(path.len(), "")]) {
                let piece = &path[..at];
                let full = native(root, piece);
                let Ok(metadata) = fs::symlink_metadata(&full) else {
                    break;
                };
                let leaf = at == path.len();
                let blocked = if metadata.is_dir() {
                    leaf && fs::read_dir(&full).is_ok_and(|mut entries| entries.next().is_some())
                } else {
                    !leaf || here.contains(&path.to_lowercase())
                };
                if blocked {
                    return refused(format!(
                        "{piece} took the place of {path}, and Git cannot set that aside without losing something. Nothing changed. Commit the change, or move {piece} somewhere else first."
                    ));
                }
                if !metadata.is_dir() {
                    break;
                }
            }
        }
        Ok(())
    }

    /// Restores an entry, staged state included, and then drops it. Returns
    /// whether the entry was kept, which happens when only its staged state
    /// could not be restored. If any file is in the way, nothing changes.
    pub fn apply_stash(&self, expected: &CheckoutState, oid: &str) -> Result<bool> {
        let write = self.begin_write(expected, None)?;
        let head = expected.head.oid().ok_or(WriteError::UnbornBranch)?;
        let (_, subject) = find_stash(&write, oid)?;
        let part = |number| -> Result<Option<String>> { parent(&write, oid, number) };
        let (Some(base), Some(index)) = (part(1)?, part(2)?) else {
            return refused("This entry was not made by git stash, so the app cannot restore it.");
        };
        let changes = |from: &str, to: &str| -> Result<BTreeSet<String>> {
            Ok(names(
                &write
                    .query([
                        "diff-tree",
                        "-r",
                        "-z",
                        "--name-only",
                        "--no-renames",
                        from,
                        to,
                    ])?
                    .unwrap_or_default(),
            ))
        };
        let staged = changes(&base, &index)?;
        let mut touched = changes(&base, oid)?;
        touched.extend(staged.iter().cloned());
        let untracked = match part(3)? {
            Some(tree) => names(
                &write
                    .query(["ls-tree", "-r", "-z", "--name-only", &tree])?
                    .unwrap_or_default(),
            ),
            None => BTreeSet::new(),
        };

        // Local changes first, then files that Git does not see as changes.
        let mut dirty = BTreeSet::new();
        for entry in user_status(&write)?.entries {
            if let StatusEntry::Unmerged { conflict } = &entry {
                return refused(format!(
                    "{} has a merge conflict. Resolve it first.",
                    lossy(&conflict.path)
                ));
            }
            if let StatusEntry::RenamedOrCopied { rename, .. } = &entry {
                dirty.insert(lossy(&rename.source));
            }
            dirty.insert(lossy(entry.path()));
        }
        let all: BTreeSet<String> = touched.union(&untracked).cloned().collect();
        let mut in_way: BTreeSet<String> = overlap(&dirty, &all).into_iter().collect();
        let known = names(
            &write
                .query(["ls-tree", "-r", "-z", "--name-only", head])?
                .unwrap_or_default(),
        );
        for path in &all {
            check_path(path)?;
            links_in(&expected.root, path)?;
            let mut end = 0;
            for part in path.split('/') {
                end += part.len();
                let piece = &path[..end];
                end += 1;
                let Ok(metadata) = fs::symlink_metadata(native(&expected.root, piece)) else {
                    break;
                };
                let leaf = piece.len() == path.len();
                // What HEAD has as well is for the merge below, unless the
                // entry holds it as an untracked file, which Git never merges.
                let expected_here = if leaf {
                    known.contains(path) && !untracked.contains(path)
                } else {
                    metadata.is_dir() || (known.contains(piece) && !untracked.contains(path))
                };
                if !expected_here {
                    in_way.insert(piece.to_owned());
                }
            }
        }
        if !in_way.is_empty() {
            return Err(in_the_way(&in_way));
        }
        let moved = overlap(&changes(&base, head)?, &all);
        if !moved.is_empty() {
            if self.version() < MERGE_TREE_BASE {
                return Err(in_the_way(&moved.into_iter().collect()));
            }
            for side in [Some(oid), (!staged.is_empty()).then_some(index.as_str())]
                .into_iter()
                .flatten()
            {
                let merged = write.run([
                    "merge-tree",
                    "--write-tree",
                    "--name-only",
                    "--no-messages",
                    "-z",
                    &format!("--merge-base={base}"),
                    head,
                    side,
                ])?;
                if merged.code == Some(1) {
                    let mut conflicts = names(&merged.stdout);
                    // The first field is the merged tree.
                    if let Some(tree) = merged.stdout.split(|byte| *byte == 0).next() {
                        conflicts.remove(&lossy(tree));
                    }
                    return Err(in_the_way(&conflicts));
                }
                merged.checked("check whether the changes fit")?;
            }
        }

        self.paths_fit(expected, &all)?;
        self.replaceable(expected, &all)?;

        let apply = |with_index: bool| {
            let mut args = vec!["-c", "submodule.recurse=false", "stash", "apply", "--quiet"];
            args.extend(with_index.then_some("--index"));
            args.push(oid);
            write.run(args)
        };
        // To put the staged part back, Git first empties the index, and leaves
        // it empty when it then stops. Other staged work stops it every time.
        let mut kept = !staged.is_empty()
            && !write
                .run(["diff-index", "--cached", "--quiet", head])?
                .success();
        let mut output = apply(!staged.is_empty() && !kept)?;
        if !output.success() && output.output.contains("without --index") {
            // Only the staged state does not fit. Git stopped before it
            // touched a file.
            kept = true;
            output = apply(false)?;
        }
        match output.checked("restore the changes") {
            Ok(_) => {}
            // Git looked first and left every file alone, and says so.
            Err(error @ WriteError::LocalChanges) => return Err(error.into()),
            Err(error) => {
                return refused(format!(
                    "The changes were not restored completely. They are still in the list of changes set aside.\n\n{error}"
                ));
            }
        }
        if !kept {
            drop_entry(&write, oid, &subject)?;
        }
        Ok(kept)
    }

    /// Removes one entry. [`Self::restore_stash`] brings it back.
    pub fn drop_stash(&self, cwd: &Path, oid: &str) -> Result<()> {
        let state = self.checkout_state(cwd)?;
        let write = self.begin_write(&state, None)?;
        let (_, subject) = find_stash(&write, oid)?;
        drop_entry(&write, oid, &subject)
    }

    /// Puts a dropped entry back on top of the stash.
    pub fn restore_stash(&self, cwd: &Path, oid: &str, message: &str) -> Result<()> {
        let state = self.checkout_state(cwd)?;
        let write = self.begin_write(&state, None)?;
        if stack(&write)?.iter().any(|(known, _)| known == oid) {
            return Ok(());
        }
        let gone = "This entry is not in the repository anymore, so it cannot be restored.";
        if object_id(oid.as_bytes()).is_err()
            || write
                .query(["cat-file", "-t", oid])
                .ok()
                .flatten()
                .is_none_or(|kind| git_line(&kind) != b"commit")
            || parent(&write, oid, 2)?.is_none()
        {
            return refused(gone);
        }
        // The commit's own subject still says which branch and app it is from.
        let subject = write
            .query([
                "log",
                "-1",
                "--no-show-signature",
                "--format=%s",
                "--end-of-options",
                oid,
                "--",
            ])?
            .map(|subject| lossy(git_line(&subject)))
            .unwrap_or_default();
        let message = if stash_message(&subject).1 == message || message.trim().is_empty() {
            subject
        } else {
            message.split_whitespace().collect::<Vec<_>>().join(" ")
        };
        write
            .run(["stash", "store", "--message", &message, oid])?
            .checked("restore the entry")?;
        Ok(())
    }
}

/// The full path of a file inside a checkout. Refuses a path that leaves it,
/// also through a link.
pub fn checkout_file(root: &Path, path: &str) -> Result<PathBuf> {
    check_path(path)?;
    links_in(root, path)?;
    let full = native(root, path);
    match fs::symlink_metadata(&full) {
        Ok(metadata) if metadata.is_file() => Ok(full),
        Ok(_) => refused(format!("{path} is not a regular file.")),
        Err(error) if absent(&error) => refused(format!("{path} is not in this folder anymore.")),
        Err(error) => Err(cannot(&format!("open {path}"), &error)),
    }
}

/// A repository path that stays inside the checkout on any system.
pub(super) fn check_path(path: &str) -> Result<()> {
    let bad = path.is_empty()
        || path.contains(['\0', '\u{fffd}'])
        || path.split('/').any(|part| {
            let lower = part.trim_end_matches(['.', ' ']).to_ascii_lowercase();
            matches!(part, "" | "." | "..") || matches!(lower.as_str(), ".git" | "git~1")
        })
        || cfg!(windows)
            && path.split('/').any(|part| {
                part.ends_with(['.', ' '])
                    || part.contains(|ch: char| {
                        ch < ' ' || matches!(ch, '\\' | ':' | '<' | '>' | '"' | '|' | '?' | '*')
                    })
                    || reserved(&part.split('.').next().unwrap_or_default().to_uppercase())
            });
    if bad {
        return refused(format!(
            "The app cannot work with the name \"{}\". Use Git in a terminal for this file.",
            path.escape_debug()
        ));
    }
    Ok(())
}

/// Refuses a path that passes through a junction or symbolic link.
pub(super) fn links_in(root: &Path, path: &str) -> Result<()> {
    for (at, _) in path.match_indices('/').chain([(path.len(), "")]) {
        match fs::symlink_metadata(native(root, &path[..at])) {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                return refused(format!(
                    "{} is a link to another place, so the app does not touch {path}.",
                    &path[..at]
                ));
            }
            Ok(_) => {}
            Err(error) if absent(&error) => return Ok(()),
            Err(error) => return Err(cannot(&format!("read {path}"), &error)),
        }
    }
    Ok(())
}

/// What is at a path that will be replaced. A folder there, or a file where a
/// parent folder must be, is fine only if everything in it is discarded too:
/// Git would delete it without a word.
fn look(root: &Path, path: &str, chosen: &BTreeSet<&str>) -> Result<Option<Stamp>> {
    links_in(root, path)?;
    let blocked = |by: &str| {
        refused(format!(
            "{by} is in the place of {path} and would be lost. Discard or move it first."
        ))
    };
    for (at, _) in path.match_indices('/') {
        let parent = &path[..at];
        if fs::symlink_metadata(native(root, parent)).is_ok_and(|metadata| !metadata.is_dir()) {
            return if chosen.contains(parent) {
                Ok(None)
            } else {
                blocked(parent)
            };
        }
    }
    let full = native(root, path);
    let metadata = match fs::symlink_metadata(&full) {
        Ok(metadata) => metadata,
        Err(error) if absent(&error) => return Ok(None),
        Err(error) => return Err(cannot(&format!("read {path}"), &error)),
    };
    if metadata.is_dir() {
        let mut folders = vec![path.to_owned()];
        while let Some(folder) = folders.pop() {
            let entries = fs::read_dir(native(root, &folder))
                .and_then(Iterator::collect::<io::Result<Vec<_>>>)
                .map_err(|error| cannot(&format!("read {folder}"), &error))?;
            for entry in entries {
                let name = format!("{folder}/{}", entry.file_name().to_string_lossy());
                if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                    folders.push(name);
                } else if !chosen.contains(name.as_str()) {
                    return blocked(&name);
                }
            }
        }
        return Ok(None);
    }
    deletable(&full).map_err(|error| match error.raw_os_error() {
        // ERROR_SHARING_VIOLATION, ERROR_LOCK_VIOLATION
        Some(32 | 33) if cfg!(windows) => FileError::Refused(format!(
            "Another program has {path} open, so nothing was discarded. Close it there and try again."
        )),
        _ => cannot(&format!("open {path}"), &error),
    })?;
    Ok(Some(Stamp::of(&metadata)))
}

/// Tries again while another program has the file open, for as long as a
/// status, a virus scan or an indexer takes to read it. Git for Windows opens
/// files in a way that keeps others from replacing them until it is done.
fn patient<T>(mut attempt: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let started = Instant::now();
    loop {
        match attempt() {
            // ERROR_SHARING_VIOLATION, ERROR_LOCK_VIOLATION
            Err(error)
                if cfg!(windows)
                    && matches!(error.raw_os_error(), Some(32 | 33))
                    && started.elapsed() < READER_PATIENCE =>
            {
                std::thread::sleep(Duration::from_millis(25));
            }
            result => return result,
        }
    }
}

/// Finds out now whether a file can be read and replaced later. The handle
/// closes at once and keeps nobody else out.
pub(super) fn deletable(path: &Path) -> io::Result<()> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Foundation::GENERIC_READ;
        use windows_sys::Win32::Storage::FileSystem::{DELETE, FILE_FLAG_OPEN_REPARSE_POINT};
        options
            .access_mode(GENERIC_READ | DELETE)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    patient(|| options.open(path))?;
    // Windows shares the file of a running program like that, but nothing can
    // delete it. Only opening it for writing tells.
    match patient(|| fs::OpenOptions::new().write(true).open(path)) {
        // ERROR_SHARING_VIOLATION, ERROR_LOCK_VIOLATION
        Err(error) if cfg!(windows) && matches!(error.raw_os_error(), Some(32 | 33)) => Err(error),
        _ => Ok(()),
    }
}

/// Removes a file that is still the one that was looked at, then the folders
/// that it leaves empty, as Git does.
pub(super) fn remove_file(root: &Path, path: &str, stamp: &Stamp) -> io::Result<()> {
    let full = native(root, path);
    let unchanged = |readonly| match Stamp::at(&full)? {
        Some(now)
            if now
                == (Stamp {
                    readonly,
                    ..stamp.clone()
                }) =>
        {
            Ok(())
        }
        _ => Err(io::Error::other("the file changed")),
    };
    unchanged(stamp.readonly)?;
    writable(&full)?;
    // A program that has the file open may be writing it. Look every time.
    patient(|| {
        unchanged(stamp.readonly && !cfg!(windows))?;
        fs::remove_file(&full)
    })?;
    for (at, _) in path.rmatch_indices('/') {
        // Fails on a folder with anything in it, which ends the climb.
        if fs::remove_dir(native(root, &path[..at])).is_err() {
            break;
        }
    }
    Ok(())
}

fn writable(path: &Path) -> io::Result<()> {
    let mut permissions = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata.permissions(),
        Err(error) if absent(&error) => return Ok(()),
        Err(error) => return Err(error),
    };
    if cfg!(windows) && permissions.readonly() {
        #[allow(clippy::permissions_set_readonly_false)]
        permissions.set_readonly(false);
        fs::set_permissions(path, permissions)?;
    }
    Ok(())
}

pub(super) fn native(root: &Path, path: &str) -> PathBuf {
    // A verbatim Windows path takes only backslashes.
    if cfg!(windows) {
        root.join(path.replace('/', "\\"))
    } else {
        root.join(path)
    }
}

/// Also true below a file that was expected to be a folder.
pub(super) fn absent(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
    )
}

/// A folder for the staged versions that no discarded file is in.
fn staged_folder(copies: &[&String]) -> String {
    let taken = |name: &str| {
        copies.iter().any(|path| {
            path.split('/')
                .next()
                .is_some_and(|first| first.to_lowercase() == name.to_lowercase())
        })
    };
    let mut name = STAGED_FOLDER.to_owned();
    let mut number = 2;
    while taken(&name) {
        name = format!("{STAGED_FOLDER} {number}");
        number += 1;
    }
    name
}

pub(super) fn cannot(what: &str, error: &io::Error) -> FileError {
    FileError::Refused(format!(
        "The app could not {what} ({}), so nothing changed.",
        reason(error)
    ))
}

fn reason(error: &io::Error) -> String {
    match error.kind() {
        io::ErrorKind::NotFound => "it was not found".into(),
        io::ErrorKind::PermissionDenied => "access was denied".into(),
        io::ErrorKind::StorageFull => "the disk is full".into(),
        _ if cfg!(windows) && matches!(error.raw_os_error(), Some(32 | 33)) => {
            "another program has it open".into()
        }
        _ => {
            let text = error.to_string();
            text.split(" (os error")
                .next()
                .unwrap_or(&text)
                .trim_end_matches('.')
                .to_owned()
        }
    }
}

fn changed(path: &str) -> FileError {
    FileError::Refused(format!(
        "{path} changed since you looked, so nothing was discarded. Refresh and try again."
    ))
}

fn in_the_way(files: &BTreeSet<String>) -> FileError {
    let mut list: Vec<&str> = files.iter().map(String::as_str).take(10).collect();
    if files.len() > list.len() {
        list.push("…");
    }
    FileError::Refused(format!(
        "The changes set aside do not fit here right now, so nothing changed. Commit, discard or move these files first:\n\n{}",
        list.join("\n")
    ))
}

fn index_entries(write: &CheckoutWrite, paths: &BTreeSet<String>) -> Result<Index> {
    let mut args = vec!["--literal-pathspecs", "ls-files", "--stage", "-z", "--"];
    // Without paths Git lists the whole index.
    if paths.iter().map(|path| path.len() + 3).sum::<usize>() < ARGUMENT_LIMIT {
        args.extend(paths.iter().map(String::as_str));
    }
    let output = write.query(args)?.unwrap_or_default();
    Ok(output
        .split(|byte| *byte == 0)
        .map(lossy)
        .filter_map(|record| {
            let (entry, path) = record.split_once('\t')?;
            let entry = entry.strip_suffix(" 0")?;
            paths
                .contains(path)
                .then(|| (path.to_owned(), entry.to_owned()))
        })
        .collect())
}

fn ignore_rule(path: &str, scope: IgnoreScope) -> Result<String> {
    let escape = |text: &str| {
        let mut escaped = String::new();
        for ch in text.chars() {
            if matches!(ch, '\\' | '*' | '?' | '[') {
                escaped.push('\\');
            }
            escaped.push(ch);
        }
        // Git drops spaces at the end of a line unless they are escaped.
        let kept = escaped.trim_end_matches(' ').len();
        let spaces = escaped.len() - kept;
        escaped.truncate(kept);
        escaped + &"\\ ".repeat(spaces)
    };
    match scope {
        // The slash in front anchors it, and makes `#` and `!` ordinary.
        IgnoreScope::File => Ok(format!("/{}", escape(path))),
        IgnoreScope::Folder => match path.rsplit_once('/') {
            Some((folder, _)) => Ok(format!("/{}/", escape(folder))),
            None => refused(format!("{path} is not in a folder of its own.")),
        },
        IgnoreScope::Extension => {
            let name = path.rsplit('/').next().unwrap_or(path);
            match name.rsplit_once('.') {
                Some((stem, extension)) if !stem.is_empty() && !extension.is_empty() => {
                    Ok(format!("*.{}", escape(extension)))
                }
                _ => refused(format!("{name} has no file extension.")),
            }
        }
    }
}

/// Splits output whose records start with the byte 1 into their first line and
/// the number of lines after it that are not empty.
fn records(output: &[u8]) -> Vec<(String, usize)> {
    output
        .split(|byte| *byte == 1)
        .skip(1)
        .map(|record| {
            let mut lines = record.split(|byte| *byte == b'\n');
            let header = lossy(lines.next().unwrap_or_default());
            (header, lines.filter(|line| !line.is_empty()).count())
        })
        .collect()
}

/// Reads "On main: text" or "WIP on main: text" into branch, text and whether
/// this app wrote it.
fn stash_message(subject: &str) -> (Option<String>, String, bool) {
    let rest = subject
        .strip_prefix("On ")
        .or_else(|| subject.strip_prefix("WIP on "));
    let (branch, text) = match rest.and_then(|rest| rest.split_once(": ")) {
        Some(("(no branch)", text)) => (None, text),
        Some((branch, text)) => (Some(branch.to_owned()), text),
        None => (None, subject),
    };
    match text.strip_prefix(STASH_MARK) {
        Some(text) => (branch, text.to_owned(), true),
        None => (branch, text.to_owned(), false),
    }
}

/// The stash entries as commit and message, newest first.
fn stack(write: &CheckoutWrite) -> Result<Vec<(String, String)>> {
    if write
        .query(["rev-parse", "--verify", "-q", "refs/stash"])?
        .is_none()
    {
        return Ok(Vec::new());
    }
    let output = write
        .query([
            "log",
            "--walk-reflogs",
            "--no-show-signature",
            "--no-patch",
            "--format=%H%x00%gs",
            "refs/stash",
            "--",
        ])?
        .unwrap_or_default();
    Ok(lossy(&output)
        .lines()
        .filter_map(|line| line.split_once('\0'))
        .map(|(oid, subject)| (oid.to_owned(), subject.to_owned()))
        .collect())
}

fn find_stash(write: &CheckoutWrite, oid: &str) -> Result<(usize, String)> {
    stack(write)?
        .into_iter()
        .enumerate()
        .find(|(_, (known, _))| known == oid)
        .map(|(index, (_, subject))| (index, subject))
        .ok_or_else(|| {
            FileError::Refused(
                "This entry is not in the list anymore. Another tool may have restored or removed it."
                    .into(),
            )
        })
}

fn parent(write: &CheckoutWrite, oid: &str, number: u8) -> Result<Option<String>> {
    Ok(write
        .query([
            "rev-parse",
            "--verify",
            "-q",
            "--end-of-options",
            &format!("{oid}^{number}"),
        ])?
        .map(|bytes| object_id(git_line(&bytes)))
        .transpose()?)
}

/// Drops the entry with this commit. Git takes only a position, and another
/// worktree can push between the look and the drop, so what Git reports is
/// compared, and a wrong entry is put back.
fn drop_entry(write: &CheckoutWrite, oid: &str, subject: &str) -> Result<()> {
    for _ in 0..5 {
        let Ok((position, _)) = find_stash(write, oid) else {
            // Somebody else dropped it.
            return Ok(());
        };
        if drop_at(write, position, oid)? {
            return Ok(());
        }
    }
    refused(format!(
        "Other tools keep changing the list of changes set aside, so \"{}\" is still in it. Try again in a moment.",
        stash_message(subject).1
    ))
}

fn drop_at(write: &CheckoutWrite, position: usize, oid: &str) -> Result<bool> {
    let entries = stack(write)?;
    let output = write
        .run(["stash", "drop", &format!("stash@{{{position}}}")])?
        .checked("remove the entry")?;
    let text = lossy(&output.stdout);
    let dropped = text
        .rsplit_once('(')
        .and_then(|(_, rest)| rest.split_once(')'))
        .map_or("", |(oid, _)| oid);
    if dropped == oid {
        return Ok(true);
    }
    let subject = entries
        .iter()
        .find(|(known, _)| known == dropped)
        .map(|(_, subject)| subject.clone());
    let subject = match subject {
        Some(subject) => subject,
        None => write
            .query([
                "log",
                "-1",
                "--no-show-signature",
                "--format=%s",
                dropped,
                "--",
            ])?
            .map(|subject| lossy(git_line(&subject)))
            .unwrap_or_default(),
    };
    write
        .run(["stash", "store", "--message", &subject, dropped])?
        .checked("put back an entry of another tool")?;
    Ok(false)
}

/// Sends a folder to the Recycle Bin without any window and returns where the
/// bin keeps it. None when it did not arrive there: Windows deletes for good
/// where there is no bin, and does not say so.
#[cfg(windows)]
pub(super) fn recycle(folder: &Path) -> Option<PathBuf> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::{
        FO_DELETE, FOF_ALLOWUNDO, FOF_NO_UI, SHFILEOPSTRUCTW, SHFileOperationW,
    };

    let shown = shown_path(folder);
    // A list of names, each ended by a zero, ended by another one.
    let from: Vec<u16> = Path::new(&shown)
        .as_os_str()
        .encode_wide()
        .chain([0, 0])
        .collect();
    let mut operation = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: from.as_ptr(),
        fFlags: (FOF_ALLOWUNDO | FOF_NO_UI) as u16,
        ..Default::default()
    };
    // SAFETY: `from` is double-zero-terminated and outlives the call, and the
    // remaining pointers are null, which the function allows.
    let code = unsafe { SHFileOperationW(&mut operation) };
    if code != 0 || operation.fAnyOperationsAborted != 0 {
        return None;
    }
    recycled_item(&shown)
}

#[cfg(not(windows))]
pub(super) fn recycle(_: &Path) -> Option<PathBuf> {
    None
}

/// Finds an item in the bin of its drive by the place it came from. The bin
/// keeps each one as `$R<id>` beside a small `$I<id>` file that names it.
#[cfg(windows)]
fn recycled_item(original: &str) -> Option<PathBuf> {
    use std::time::{Duration, SystemTime};

    let bin = PathBuf::from(format!("{}\\$Recycle.Bin", original.get(..2)?));
    let recent = SystemTime::now() - Duration::from_secs(10 * 60);
    // One folder per account. The others cannot be read.
    for account in fs::read_dir(bin).ok()?.flatten() {
        let Ok(entries) = fs::read_dir(account.path()) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(id) = name.to_str().and_then(|name| name.strip_prefix("$I")) else {
                continue;
            };
            if entry
                .metadata()
                .and_then(|metadata| metadata.modified())
                .is_ok_and(|modified| modified < recent)
            {
                continue;
            }
            let item = account.path().join(format!("$R{id}"));
            if fs::read(entry.path())
                .is_ok_and(|info| recycled_from(&info).as_deref() == Some(original))
                && item.exists()
            {
                return Some(item);
            }
        }
    }
    None
}

/// The original path in a `$I` file: after a version, a size and a time, as
/// UTF-16. Version 2 (Windows 10) puts its length in front.
#[cfg(windows)]
fn recycled_from(info: &[u8]) -> Option<String> {
    let start = match info.first()? {
        1 => 24,
        2 => 28,
        _ => return None,
    };
    let units: Vec<u16> = info
        .get(start..)?
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .take_while(|unit| *unit != 0)
        .collect();
    String::from_utf16(&units).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    #[cfg(windows)]
    #[test]
    fn a_file_that_is_written_during_the_wait_stays() {
        use std::os::windows::fs::OpenOptionsExt;
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.txt");
        fs::write(&path, "looked at\n").unwrap();
        let stamp = Stamp::at(&path).unwrap().unwrap();
        // Open for writing, and nobody may delete it meanwhile.
        let mut writer = fs::OpenOptions::new()
            .append(true)
            .share_mode(3)
            .open(&path)
            .unwrap();
        std::thread::scope(|scope| {
            let removed = scope.spawn(|| remove_file(folder.path(), "a.txt", &stamp));
            std::thread::sleep(Duration::from_millis(300));
            writer.write_all(b"written meanwhile\n").unwrap();
            drop(writer);
            assert!(removed.join().unwrap().is_err());
        });
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "looked at\nwritten meanwhile\n"
        );
    }

    #[test]
    fn rejects_paths_that_leave_the_checkout_or_reach_into_git() {
        for path in ["a.txt", "dir/.env", "a b/[x]#!.md", ".gitignore", "ü/x"] {
            assert_eq!(check_path(path), Ok(()), "{path}");
        }
        for path in [
            "",
            "/a",
            "a//b",
            "../a",
            "a/../b",
            "./a",
            ".git/config",
            "a/.GIT/x",
            ".git./x",
            "git~1/x",
            "a\0b",
        ] {
            assert!(check_path(path).is_err(), "{path}");
        }
        #[cfg(windows)]
        for path in [
            "a.txt:stream",
            "C:/a",
            "a\\b",
            "NUL",
            "dir/con.txt",
            "com1",
            "a.",
            "a ",
            "a\nb",
            "a*",
        ] {
            assert!(check_path(path).is_err(), "{path}");
        }
    }

    #[test]
    fn writes_rules_that_mean_only_the_file() {
        let rule = |path, scope| ignore_rule(path, scope).unwrap();
        for (path, expected) in [
            ("a.txt", "/a.txt"),
            ("#a!.txt", "/#a!.txt"),
            ("!x", "/!x"),
            ("d/[a]*?\\.md", "/d/\\[a]\\*\\?\\\\.md"),
            ("end  ", "/end\\ \\ "),
        ] {
            assert_eq!(rule(path, IgnoreScope::File), expected);
        }
        assert_eq!(rule("a [1]/b/c.log", IgnoreScope::Folder), "/a \\[1]/b/");
        assert_eq!(rule("a/b.tar.gz", IgnoreScope::Extension), "*.gz");
        assert!(ignore_rule("a.txt", IgnoreScope::Folder).is_err());
        for path in [".env", "Makefile", "d.x/file", "end."] {
            assert!(ignore_rule(path, IgnoreScope::Extension).is_err(), "{path}");
        }
    }

    #[test]
    fn reads_who_made_a_stash_and_where() {
        for (subject, branch, text, app) in [
            ("On main: GetContext: fix", Some("main"), "fix", true),
            ("On a/b: mine: too", Some("a/b"), "mine: too", false),
            (
                "WIP on main: 1a2b3c4 one",
                Some("main"),
                "1a2b3c4 one",
                false,
            ),
            ("On (no branch): GetContext: x", None, "x", true),
            ("custom", None, "custom", false),
        ] {
            assert_eq!(
                stash_message(subject),
                (branch.map(str::to_owned), text.to_owned(), app)
            );
        }
    }

    /// Another worktree pushes between finding an entry and dropping it, so
    /// the position names the wrong one.
    #[test]
    fn puts_back_an_entry_that_was_dropped_by_mistake() {
        let sandbox = tempfile::tempdir().unwrap();
        let git = Git::detect().unwrap();
        let root = sandbox.path();
        let run = |args: &[&str]| {
            let output = Command::new(git.executable())
                .current_dir(root)
                .args(args)
                .output()
                .unwrap();
            assert!(output.status.success(), "{args:?}");
            String::from_utf8(output.stdout).unwrap().trim().to_owned()
        };
        run(&["init", "--template="]);
        run(&["config", "user.name", "Fixture"]);
        run(&["config", "user.email", "fixture@example.invalid"]);
        run(&["commit", "--allow-empty", "-m", "base"]);
        for name in ["ours", "theirs"] {
            fs::write(root.join(name), name).unwrap();
            run(&["stash", "push", "-u", "-m", name]);
        }
        let ours = run(&["rev-parse", "stash@{1}"]);
        let theirs = run(&["rev-parse", "stash@{0}"]);
        let state = git.checkout_state(root).unwrap();
        let write = git.begin_write(&state, None).unwrap();

        assert!(!drop_at(&write, 0, &ours).unwrap());
        assert_eq!(run(&["rev-parse", "stash@{0}"]), theirs);
        assert!(run(&["stash", "list", "-1"]).ends_with(": theirs"));
        drop_entry(&write, &ours, "ours").unwrap();
        assert_eq!(run(&["stash", "list", "--format=%H"]), theirs);
    }

    #[cfg(windows)]
    #[test]
    fn reads_the_original_path_of_a_recycled_item() {
        let path = r"C:\Users\ü\Discarded from app x";
        let mut info = vec![2, 0, 0, 0, 0, 0, 0, 0];
        info.extend([0; 16]);
        info.extend((path.encode_utf16().count() as u32 + 1).to_le_bytes());
        info.extend(path.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
        assert_eq!(recycled_from(&info).as_deref(), Some(path));
        assert_eq!(recycled_from(&info[..20]), None);
        assert_eq!(recycled_item(r"C:\never recycled 5f1c"), None);
    }
}
