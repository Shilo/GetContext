//! Shows, resolves, finishes and aborts an operation that stopped halfway,
//! whoever started it: this app, an agent or a terminal.
//!
//! Git calls the two sides "ours" and "theirs", and swaps them in a rebase,
//! where the branch being rebased is "theirs". Here `this` is always what the
//! folder is built on right now and `other` is what is being applied, and both
//! carry the name of their branch or commit.

use super::markers::{SEARCH_LIMIT, binary, candidates, first_left};
use super::{HEADS, IntegrateError, Result, edited, local, merged_tree, refused, short};
use super::{reread, shown_ref, stopped_message};
use crate::git::branches::{counted, lossy, names, nul_list};
use crate::git::review::BASE_NAMES;
use crate::git::room::{Changed, hidden_message};
use crate::git::worktree_files::{
    Stamp, cannot, check_path, deletable, links_in, native, recycle, remove_file,
};
use crate::git::write::{
    CheckoutState, CheckoutWrite, Operation, WriteError, WriteOutput, canonicalize, exists,
    git_line, git_lines, read_error, shown_path,
};
use crate::git::{ChangeCode, Git, StatusEntry};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::hash::Hasher;
use std::io;
use std::path::Path;
use std::thread;
use std::time::Instant;

const SUBMODULE: &str = "160000";
const MARKER_SIZE: usize = 7;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OperationState {
    pub operation: Operation,
    /// What is being merged, applied or rebased.
    pub source_name: Option<String>,
    /// Where it goes to.
    pub target_name: Option<String>,
    /// The names for the two sides of every conflict.
    pub this_side: String,
    pub other_side: String,
    pub step: Option<u32>,
    pub steps: Option<u32>,
    pub files: Vec<ConflictFile>,
    pub can_continue: bool,
    /// The current commit has nothing left to apply, and only skipping it
    /// leads on.
    pub can_skip: bool,
    /// False for conflicts that belong to no operation, as after a stash.
    pub can_abort: bool,
    /// The prepared commit message.
    pub message: Option<String>,
    /// A sentence for the user about a state that needs one.
    pub note: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ConflictKind {
    BothModified,
    BothAdded,
    DeletedHere,
    DeletedThere,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictFile {
    pub path: String,
    pub kind: ConflictKind,
    /// Conflict markers are still in the file.
    pub markers: bool,
    /// The file is staged as it is in the folder.
    pub resolved: bool,
    pub binary: bool,
    /// The content that was looked at. None when the file is not there. Pass it
    /// to [`Git::resolve_conflict`].
    pub identity: Option<String>,
    /// What happened, where `kind` is `Other`.
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConflictSide {
    This,
    Other,
    /// The file as it is in the folder now.
    File,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressState {
    Done,
    /// The next commit has conflicts.
    Conflicts,
    /// Something else needs the user: a hook, signing or an empty commit.
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub state: ProgressState,
    pub head: Option<String>,
    pub message: Option<String>,
    /// The state now, as [`Git::operation_state`] gives it.
    pub operation: Option<OperationState>,
}

type Version = Option<(String, String)>;

/// The versions of one file in the index, as mode and object ID.
#[derive(Debug, Clone, Default)]
struct Stages {
    base: Version,
    ours: Version,
    theirs: Version,
    /// False when the path was resolved, which the index remembers.
    unmerged: bool,
}

impl Stages {
    fn all(&self) -> [&Version; 3] {
        [&self.base, &self.ours, &self.theirs]
    }

    fn submodule(&self) -> bool {
        self.all()
            .into_iter()
            .flatten()
            .any(|(mode, _)| mode == SUBMODULE)
    }

    fn kind(&self) -> ConflictKind {
        if self.submodule() {
            return ConflictKind::Other;
        }
        match (&self.base, &self.ours, &self.theirs) {
            (Some(_), Some(_), Some(_)) => ConflictKind::BothModified,
            (None, Some(_), Some(_)) => ConflictKind::BothAdded,
            (Some(_), None, Some(_)) => ConflictKind::DeletedHere,
            (Some(_), Some(_), None) => ConflictKind::DeletedThere,
            _ => ConflictKind::Other,
        }
    }
}

type Conflicts = BTreeMap<String, Stages>;

struct Names {
    source: Option<String>,
    target: Option<String>,
    this: String,
    other: String,
    step: Option<u32>,
    steps: Option<u32>,
    message: Option<String>,
}

/// A file in the folder.
enum Content {
    Absent,
    /// A folder, link or submodule.
    Special,
    /// Too large to look into.
    Large(Stamp),
    Bytes(Vec<u8>),
}

impl Content {
    fn read(root: &Path, path: &str) -> Result<Self> {
        let full = native(root, path);
        let failed = |error: &io::Error| cannot(&format!("read {path}"), error);
        let Some(stamp) = Stamp::at(&full).map_err(|error| failed(&error))? else {
            return Ok(Self::Absent);
        };
        let metadata = fs::symlink_metadata(&full).map_err(|error| failed(&error))?;
        if !metadata.is_file() {
            return Ok(Self::Special);
        }
        if metadata.len() > SEARCH_LIMIT {
            return Ok(Self::Large(stamp));
        }
        fs::read(&full)
            .map(Self::Bytes)
            .map_err(|error| failed(&error))
    }

    /// Tells two versions of a file apart. Not for storage.
    fn identity(&self) -> Option<String> {
        let mut hasher = std::hash::DefaultHasher::new();
        match self {
            Self::Absent => return None,
            Self::Special => return Some("special".into()),
            Self::Large(stamp) => hasher.write(format!("{stamp:?}").as_bytes()),
            Self::Bytes(bytes) => hasher.write(bytes),
        }
        Some(format!("{:016x}", hasher.finish()))
    }
}

impl Git {
    /// The unfinished operation in this checkout with its conflicts, or None.
    /// The app shows this without a click, so it runs none of the filters that
    /// the repository configures.
    pub fn operation_state(&self, cwd: &Path) -> Result<Option<OperationState>> {
        let state = self.checkout_state(cwd)?;
        self.operation_of(&state, false)
    }

    fn operation_of(&self, state: &CheckoutState, clicked: bool) -> Result<Option<OperationState>> {
        let operation = Operation::detect(&state.git_dir)?;
        let mut conflicts = self.conflicts(state)?;
        if operation.is_none() {
            conflicts.retain(|_, stages| stages.unmerged);
            if conflicts.is_empty() {
                return Ok(None);
            }
        }
        let (entries, names) = thread::scope(|scope| {
            let entries = scope.spawn(|| -> Result<_> {
                match clicked {
                    true => self.changes(state),
                    false => Ok(self.status(&state.root).map_err(read_error)?.entries),
                }
            });
            let names = self.names(state, operation);
            (entries.join().expect("Git reader panicked"), names)
        });
        let (entries, names) = (entries?, names?);
        let files = self.conflict_files(state, &conflicts, &entries, &names)?;
        let settled = files.iter().all(|file| file.resolved && !file.markers);
        let step_open = match operation {
            Some(Operation::Patch) => true,
            Some(Operation::CherryPick) => exists(&state.git_dir.join("CHERRY_PICK_HEAD"))?,
            Some(Operation::Revert) => exists(&state.git_dir.join("REVERT_HEAD"))?,
            _ => false,
        };
        let empty = conflicts.values().all(|stages| !stages.unmerged) && !tracked(&entries);
        // `git am` stops like this on a patch that does not apply. One that is
        // here already it leaves out itself.
        let unfit = operation == Some(Operation::Patch) && empty && conflicts.is_empty();
        let can_skip = step_open && empty && !unfit;
        let note = match operation {
            None => Some(
                "These conflicts come from changes that were put back or squashed. Resolve each file, then commit as usual.".into(),
            ),
            Some(Operation::Bisect) => Some(format!(
                "Git is searching for the commit that introduced a problem. End the search to go back to {}.",
                names.source.as_deref().unwrap_or("where it started")
            )),
            Some(Operation::Other) => Some(
                "The app does not know this operation. Finish it with Git in a terminal.".into(),
            ),
            Some(_) if unfit => Some(
                "This patch does not fit here, so Git changed nothing. Abort, or apply it with Git in a terminal.".into(),
            ),
            Some(_) if can_skip => Some(
                "Nothing is left of this commit, because its changes are here already. Skip it to go on.".into(),
            ),
            Some(Operation::Rebase) if empty && !conflicts.is_empty() => Some(
                "Nothing is left of this commit, because its changes are here already. Continuing leaves it out.".into(),
            ),
            _ => None,
        };
        let known = operation
            .is_some_and(|operation| !matches!(operation, Operation::Bisect | Operation::Other));
        Ok(Some(OperationState {
            operation: operation.unwrap_or(Operation::Other),
            source_name: names.source,
            target_name: names.target,
            this_side: names.this,
            other_side: names.other,
            step: names.step,
            steps: names.steps,
            files,
            can_continue: known && settled && !can_skip && !unfit,
            can_skip,
            can_abort: known || operation == Some(Operation::Bisect),
            message: names.message,
            note,
        }))
    }

    /// Settles one conflicted file: with one of the sides, or as it is now.
    /// `identity` is the content the user saw. What a side replaces goes to the
    /// Recycle Bin if anybody worked on it; the copy is made in `staging`.
    pub fn resolve_conflict(
        &self,
        expected: &CheckoutState,
        path: &str,
        side: ConflictSide,
        identity: Option<&str>,
        staging: &Path,
    ) -> Result<Option<OperationState>> {
        check_path(path)?;
        let operation = Operation::detect(&expected.git_dir)?;
        let write = self.begin_write(expected, operation)?;
        let root = &expected.root;
        links_in(root, path)?;
        let Some(stages) = self
            .conflicts(expected)?
            .remove(path)
            .filter(|stages| stages.unmerged || operation.is_some())
        else {
            return refused(format!(
                "{path} has no conflict anymore. Another tool may have resolved it."
            ));
        };
        let content = Content::read(root, path)?;
        if identity.is_some() && content.identity().as_deref() != identity {
            return refused(changed_since(path));
        }
        let before = index_lines(&write, path)?;
        match side {
            ConflictSide::File => {
                self.take_file(&write, path, &stages, &content, &before)?;
            }
            ConflictSide::This | ConflictSide::Other => {
                let version = if side == ConflictSide::This {
                    &stages.ours
                } else {
                    &stages.theirs
                };
                self.take_side(&write, path, &stages, version, content, &before, staging)?;
            }
        }
        self.operation_of(expected, true)
    }

    /// Commits what was resolved and goes on, with hooks and signing.
    pub fn continue_operation(&self, expected: &CheckoutState) -> Result<Progress> {
        let (mut write, operation, now) = self.open_operation(expected)?;
        let open: Vec<String> = now
            .files
            .iter()
            .filter(|file| !file.resolved)
            .map(|file| file.path.clone())
            .collect();
        if !open.is_empty() {
            return refused(format!(
                "{} not resolved yet. Choose a version or mark the file as resolved first.",
                match open.len() {
                    1 => format!("{} is", open[0]),
                    _ => format!("{} are", counted(&open)),
                }
            ));
        }
        if let Some(file) = now.files.iter().find(|file| file.markers) {
            return refused(format!(
                "{} still has conflict markers. Resolve them first.",
                file.path
            ));
        }
        if !now.can_continue {
            return refused(now.note.unwrap_or_default());
        }
        if matches!(operation, Operation::Rebase | Operation::Patch) {
            let entries = self.changes(expected)?;
            let loose: Vec<String> = entries
                .iter()
                .filter(|entry| edited(entry))
                .map(|entry| lossy(entry.path()))
                .collect();
            if !loose.is_empty() {
                return refused(format!(
                    "{} changed but not part of this step, and Git cannot go on with that. Stage the changes that belong to it in a terminal, or put them back.",
                    match loose.len() {
                        1 => format!("{} is", loose[0]),
                        _ => format!("{} are", counted(&loose)),
                    }
                ));
            }
        }
        let output = write.run([
            "-c",
            "submodule.recurse=false",
            command(operation)?,
            "--continue",
        ])?;
        self.progress(&mut write, operation, output, "go on")
    }

    /// Leaves out the current commit of a series, if nothing is left of it.
    pub fn skip_operation(&self, expected: &CheckoutState) -> Result<Progress> {
        let (mut write, operation, now) = self.open_operation(expected)?;
        if !now.can_skip {
            return refused(
                "This commit still has changes, so skipping it would lose them. Continue or abort instead.",
            );
        }
        let output = write.run([command(operation)?, "--skip"])?;
        self.progress(&mut write, operation, output, "skip this commit")
    }

    /// Goes back to where the operation started. Conflict resolutions belong to
    /// it and go away. Refuses while anything else would be lost.
    pub fn abort_operation(&self, expected: &CheckoutState) -> Result<Progress> {
        let operation = Operation::detect(&expected.git_dir)?.ok_or_else(over)?;
        let mut write = self.begin_write(expected, Some(operation))?;
        if operation == Operation::Bisect {
            if let Some(start) = self.start(expected, operation)? {
                let head = expected.head.oid().unwrap_or_default();
                self.room_for(expected, &self.changed(expected, head, &start)?)?;
            }
            let output = write.run(["bisect", "reset"])?;
            return self.progress(&mut write, operation, output, "end the search");
        }
        let name = command(operation)?;
        let conflicts = self.conflicts(expected)?;
        if matches!(operation, Operation::Rebase | Operation::Patch) {
            let hidden = self.hidden_edits(expected)?;
            if !hidden.is_empty() {
                return refused(hidden_message(&hidden, "aborting"));
            }
        }
        let entries = self.changes(expected)?;
        let start = self.start(expected, operation)?;
        let back = put_back(
            &write,
            start.as_deref().unwrap_or("HEAD"),
            &conflicts,
            &entries,
        )?;
        let lost = self.unrelated(expected, operation, &conflicts, &entries, &back)?;
        if !lost.is_empty() {
            let lost: Vec<String> = lost.into_iter().collect();
            return refused(format!(
                "{} changed since the {} stopped, and aborting would lose that, so nothing changed. Move these files somewhere else first, or finish the {}:\n\n{}",
                counted(&lost),
                operation.name(),
                operation.name(),
                lost.iter()
                    .take(10)
                    .map(String::as_str)
                    .chain((lost.len() > 10).then_some("…"))
                    .collect::<Vec<_>>()
                    .join("\n")
            ));
        }
        let mut changed = match start {
            Some(start) => {
                self.changed(expected, expected.head.oid().unwrap_or_default(), &start)?
            }
            None => Changed::default(),
        };
        for entry in &entries {
            if let StatusEntry::Ordinary { change } = entry
                && change.index == ChangeCode::Deleted
            {
                changed.added.insert(lossy(&change.path));
            }
        }
        changed.all.extend(local(&entries).1);
        changed.all.extend(conflicts.into_keys());
        self.room_for(expected, &changed)?;
        if !back.is_empty() {
            // Git refuses to replace a file that is not the staged one.
            let args = ["update-index", "-z", "--add", "--remove", "--stdin"];
            write
                .run_with_input(args, Some(nul_list(back.iter())))?
                .checked("abort")?;
        }
        reread(&write)?;
        let output = write.run(["-c", "submodule.recurse=false", name, "--abort"])?;
        self.progress(&mut write, operation, output, "abort")
    }

    fn open_operation(
        &self,
        expected: &CheckoutState,
    ) -> Result<(CheckoutWrite<'_>, Operation, OperationState)> {
        let operation = Operation::detect(&expected.git_dir)?.ok_or_else(over)?;
        let write = self.begin_write(expected, Some(operation))?;
        command(operation)?;
        let now = self.operation_of(expected, true)?.ok_or_else(over)?;
        Ok((write, operation, now))
    }

    /// Where a command that finishes, skips or aborts has left the checkout.
    fn progress(
        &self,
        write: &mut CheckoutWrite,
        operation: Operation,
        output: WriteOutput,
        step: &'static str,
    ) -> Result<Progress> {
        let before = write.state().head.clone();
        let state = write.refresh()?.clone();
        let now = self.operation_of(&state, true)?;
        let head = state.head.oid().map(str::to_owned);
        let text = output.output.to_ascii_lowercase();
        // Older versions of Git, then newer ones, which also leave conflicts.
        let put_back = text.contains("your changes are safe in the stash")
            || text.contains("your local changes are stashed, however applying them");
        if write.operation() != Some(operation) {
            if !output.success() && !put_back && now.is_none() && state.head == before {
                output.checked(step)?;
            }
            return Ok(Progress {
                state: match now {
                    Some(_) => ProgressState::Conflicts,
                    None => ProgressState::Done,
                },
                head,
                message: put_back.then(|| {
                    "Your uncommitted changes from before do not fit anymore. They are in the list of changes set aside.".to_owned()
                }),
                operation: now,
            });
        }
        let conflicts = now
            .iter()
            .flat_map(|now| &now.files)
            .any(|file| !file.resolved);
        if conflicts && step != "abort" {
            return Ok(Progress {
                state: ProgressState::Conflicts,
                head,
                message: None,
                operation: now,
            });
        }
        if step == "abort" {
            return match output.checked(step) {
                Ok(_) => Err(WriteError::CheckoutChanged.into()),
                Err(error) => refused(format!(
                    "Git could not put every file back, so the {} is still open. Another program may have a file open. Close it there and abort again.\n\n{error}",
                    operation.name()
                )),
            };
        }
        Ok(Progress {
            state: ProgressState::Stopped,
            head,
            message: Some(match &now {
                Some(OperationState {
                    note: Some(note), ..
                }) => note.clone(),
                _ => stopped_message(&output),
            }),
            operation: now,
        })
    }

    /// Conflicted paths, and those the index remembers as resolved.
    fn conflicts(&self, state: &CheckoutState) -> Result<Conflicts> {
        let list = |option| {
            self.write_query(
                &state.root,
                ["ls-files", "--full-name", "-z", option],
                Instant::now(),
            )
            .map(Option::unwrap_or_default)
        };
        let (open, resolved) = thread::scope(|scope| {
            let resolved = scope.spawn(|| list("--resolve-undo"));
            (
                list("--unmerged"),
                resolved.join().expect("Git reader panicked"),
            )
        });
        let mut conflicts = Conflicts::new();
        for (output, unmerged) in [(open?, true), (resolved?, false)] {
            for record in output.split(|byte| *byte == 0).map(lossy) {
                let Some((entry, path)) = record.split_once('\t') else {
                    continue;
                };
                let mut fields = entry.split(' ').map(str::to_owned);
                let (Some(mode), Some(oid), Some(stage)) =
                    (fields.next(), fields.next(), fields.next())
                else {
                    continue;
                };
                let stages = conflicts.entry(path.to_owned()).or_insert(Stages {
                    unmerged,
                    ..Stages::default()
                });
                if stages.unmerged != unmerged {
                    continue;
                }
                let version = Some((mode, oid));
                match stage.as_str() {
                    "1" => stages.base = version,
                    "2" => stages.ours = version,
                    _ => stages.theirs = version,
                }
            }
        }
        Ok(conflicts)
    }

    fn conflict_files(
        &self,
        state: &CheckoutState,
        conflicts: &Conflicts,
        entries: &[StatusEntry],
        names: &Names,
    ) -> Result<Vec<ConflictFile>> {
        let edited: BTreeSet<String> = entries
            .iter()
            .filter(|entry| edited(entry))
            .map(|entry| lossy(entry.path()))
            .collect();
        let paths: Vec<&String> = conflicts.keys().collect();
        let attributes = self.attributes(state, &paths)?;
        conflicts
            .iter()
            .map(|(path, stages)| {
                let content = Content::read(&state.root, path)?;
                let (unmergeable, size) = attributes
                    .get(path)
                    .copied()
                    .unwrap_or((false, MARKER_SIZE));
                let (markers, zero) = match &content {
                    Content::Bytes(bytes) => (
                        self.marker(state, bytes, stages, size)?.is_some(),
                        binary(bytes),
                    ),
                    Content::Large(_) => (false, true),
                    _ => {
                        let version = stages.ours.as_ref().or(stages.theirs.as_ref());
                        let blob = match version {
                            Some((mode, oid)) if mode != SUBMODULE => self.blob(state, oid)?,
                            _ => Some(Vec::new()),
                        };
                        (false, blob.is_none_or(|blob| binary(&blob)))
                    }
                };
                Ok(ConflictFile {
                    kind: stages.kind(),
                    markers,
                    resolved: !stages.unmerged && !edited.contains(path),
                    binary: zero || unmergeable,
                    identity: content.identity(),
                    detail: detail(stages, names),
                    path: path.clone(),
                })
            })
            .collect()
    }

    /// Per path: whether Git was told not to merge it, and its marker size.
    fn attributes(
        &self,
        state: &CheckoutState,
        paths: &[&String],
    ) -> Result<BTreeMap<String, (bool, usize)>> {
        let mut found = BTreeMap::new();
        if paths.is_empty() {
            return Ok(found);
        }
        let output = self
            .user_read(
                state,
                [
                    "check-attr",
                    "-z",
                    "--stdin",
                    "merge",
                    "conflict-marker-size",
                ],
                Some(nul_list(paths.iter())),
            )?
            .checked("read the attributes of these files")?;
        let fields: Vec<String> = output.stdout.split(|byte| *byte == 0).map(lossy).collect();
        for [path, name, value] in fields.as_chunks::<3>().0 {
            let entry = found.entry(path.clone()).or_insert((false, MARKER_SIZE));
            if name == "merge" {
                entry.0 = matches!(value.as_str(), "unset" | "binary");
            } else if let Some(size) = value.parse().ok().filter(|size| *size > 0) {
                entry.1 = size;
            }
        }
        Ok(found)
    }

    /// The line of the first conflict marker left in the file.
    fn marker(
        &self,
        state: &CheckoutState,
        content: &[u8],
        stages: &Stages,
        size: usize,
    ) -> Result<Option<usize>> {
        if binary(content) || candidates(content, size).is_empty() {
            return Ok(None);
        }
        let mut sides = Vec::new();
        for (_, oid) in stages.all().into_iter().flatten() {
            sides.extend(self.blob(state, oid)?);
        }
        Ok(first_left(content, &sides, size))
    }

    /// None when it is too large to look into.
    fn blob(&self, state: &CheckoutState, oid: &str) -> Result<Option<Vec<u8>>> {
        let query = |args: &[&str]| self.write_query(&state.root, args, Instant::now());
        let size = query(&["cat-file", "-s", oid])?.unwrap_or_default();
        // Reads are limited to less than a file in the folder.
        match lossy(git_line(&size)).parse::<u64>() {
            Ok(size) if size <= SEARCH_LIMIT / 4 => Ok(query(&["cat-file", "blob", oid])?),
            _ => Ok(None),
        }
    }

    fn names(&self, state: &CheckoutState, operation: Option<Operation>) -> Result<Names> {
        let read = |name: &str| {
            let text = fs::read(state.git_dir.join(name)).ok()?;
            Some(lossy(&text).trim().to_owned()).filter(|text| !text.is_empty())
        };
        let number = |name: &str| read(name).and_then(|text| text.parse().ok());
        let head = short(state).unwrap_or_else(|| {
            state
                .head
                .oid()
                .map_or("this folder".into(), |oid| oid[..10].to_owned())
        });
        let mut names = Names {
            source: None,
            target: Some(head.clone()),
            this: head,
            other: "the other version".into(),
            step: None,
            steps: None,
            message: read("MERGE_MSG").map(|text| without_comments(&text)),
        };
        match operation {
            Some(Operation::Merge) => {
                let heads = read("MERGE_HEAD").unwrap_or_default();
                let mentioned = names.message.as_deref().and_then(quoted);
                let sources = heads
                    .lines()
                    .map(|oid| self.name_of(state, oid, mentioned.as_deref()))
                    .collect::<Result<Vec<_>>>()?;
                let source = sources.join(", ");
                names.other.clone_from(&source);
                names.source = Some(source);
            }
            Some(operation @ (Operation::Rebase | Operation::Patch)) => {
                let merge = exists(&state.git_dir.join("rebase-merge"))?;
                let folder = if merge {
                    "rebase-merge"
                } else {
                    "rebase-apply"
                };
                let file = |name: &str| read(&format!("{folder}/{name}"));
                let count = |name: &str| number(&format!("{folder}/{name}"));
                (names.step, names.steps) = if merge {
                    (count("msgnum"), count("end"))
                } else {
                    (count("next"), count("last"))
                };
                names.message = file(if merge { "message" } else { "final-commit" })
                    .map(|text| without_comments(&text));
                if operation == Operation::Patch {
                    names.other = "the patch".into();
                    return Ok(names);
                }
                let source = match file("head-name") {
                    Some(name) if name.starts_with(HEADS) => Some(shown_ref(&name)),
                    _ => file("orig-head").map(|oid| oid.chars().take(10).collect()),
                };
                names.target = match file("onto") {
                    Some(oid) => Some(self.name_of(state, &oid, None)?),
                    None => None,
                };
                names.this = names.target.clone().unwrap_or(names.this);
                names.other = source.clone().unwrap_or(names.other);
                names.source = source;
            }
            Some(operation @ (Operation::CherryPick | Operation::Revert)) => {
                let marker = if operation == Operation::CherryPick {
                    "CHERRY_PICK_HEAD"
                } else {
                    "REVERT_HEAD"
                };
                if let Some(oid) = read(marker) {
                    let commit = self.titled(state, &oid)?;
                    names.other = if operation == Operation::Revert {
                        format!("before {commit}")
                    } else {
                        commit.clone()
                    };
                    names.source = Some(commit);
                }
            }
            Some(Operation::Bisect) => {
                names.source = read("BISECT_START").map(|name| match name.len() {
                    40 | 64 if name.bytes().all(|byte| byte.is_ascii_hexdigit()) => {
                        name[..10].to_owned()
                    }
                    _ => shown_ref(&name),
                });
            }
            Some(Operation::Other) | None => {}
        }
        Ok(names)
    }

    /// A branch at this commit: `hint` if it is one, else the base branch, else
    /// any. Without one, the commit's short ID.
    fn name_of(&self, state: &CheckoutState, oid: &str, hint: Option<&str>) -> Result<String> {
        let at = format!("--points-at={oid}");
        let args = [
            "for-each-ref",
            "--format=%(refname)",
            &at,
            "refs/heads",
            "refs/remotes",
        ];
        let output = self
            .write_query(&state.root, args, Instant::now())
            .ok()
            .flatten()
            .unwrap_or_default();
        let known: Vec<String> = git_lines(&output)
            .map(lossy)
            .filter(|name| !name.is_empty() && !name.ends_with("/HEAD"))
            .map(|name| shown_ref(&name))
            .collect();
        if let Some(hint) = hint {
            // The branch may have moved on since the merge started.
            let exists = self.tip(state, &format!("{HEADS}{hint}"))?.is_some();
            if exists || known.iter().any(|name| name == hint) {
                return Ok(hint.to_owned());
            }
        }
        let base = known.iter().find(|name| {
            BASE_NAMES.contains(&name.as_str())
                || name
                    .strip_prefix("origin/")
                    .is_some_and(|name| BASE_NAMES.contains(&name))
        });
        Ok(base
            .or(known.first())
            .cloned()
            .unwrap_or_else(|| oid.chars().take(10).collect()))
    }

    fn titled(&self, state: &CheckoutState, oid: &str) -> Result<String> {
        let subject = self.write_query(
            &state.root,
            [
                "log",
                "-1",
                "--no-show-signature",
                "--encoding=UTF-8",
                "--format=%s",
                "--end-of-options",
                oid,
                "--",
            ],
            Instant::now(),
        )?;
        let subject = lossy(git_line(&subject.unwrap_or_default()));
        let short: String = oid.chars().take(10).collect();
        Ok(format!("{short} ({subject})"))
    }

    /// Stages the file as it is. An agent may be writing it at this moment, so
    /// the content is compared again after Git has read it.
    fn take_file(
        &self,
        write: &CheckoutWrite,
        path: &str,
        stages: &Stages,
        content: &Content,
        before: &[String],
    ) -> Result<()> {
        let state = write.state();
        match content {
            Content::Absent => {
                if matches!(
                    stages.kind(),
                    ConflictKind::BothModified | ConflictKind::BothAdded
                ) {
                    return refused(format!(
                        "{path} is not in the folder anymore. Choose one of the two versions instead."
                    ));
                }
                return set_index(write, path, &[]);
            }
            Content::Special if !stages.submodule() => {
                return refused(format!(
                    "{path} is a folder or a link now. Resolve it with Git in a terminal."
                ));
            }
            Content::Bytes(bytes) => {
                let size = self
                    .attributes(state, &[&path.to_owned()])?
                    .get(path)
                    .map_or(MARKER_SIZE, |(_, size)| *size);
                if let Some(line) = self.marker(state, bytes, stages, size)? {
                    return refused(format!(
                        "{path} still has a conflict marker in line {line}. Remove the markers first, or choose one of the two versions."
                    ));
                }
            }
            _ => {}
        }
        write
            .run([
                "--literal-pathspecs",
                "-c",
                "advice.addEmbeddedRepo=false",
                "add",
                "--sparse",
                "--",
                path,
            ])?
            .checked("mark the file as resolved")?;
        if Content::read(&state.root, path)?.identity() != content.identity() {
            set_index(write, path, before)?;
            return refused(changed_since(path));
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn take_side(
        &self,
        write: &CheckoutWrite,
        path: &str,
        stages: &Stages,
        version: &Version,
        content: Content,
        before: &[String],
        staging: &Path,
    ) -> Result<()> {
        let root = &write.state().root;
        if stages.submodule() {
            // Its folder is a repository of its own and stays as it is.
            let entry = version.iter().map(|(mode, oid)| format!("{mode} {oid} 0"));
            return set_index(write, path, &entry.collect::<Vec<_>>());
        }
        let full = native(root, path);
        if matches!(content, Content::Special) {
            return refused(format!(
                "{path} is a folder or a link now. Resolve it with Git in a terminal."
            ));
        }
        for (at, _) in path.match_indices('/') {
            if fs::symlink_metadata(native(root, &path[..at])).is_ok_and(|parent| !parent.is_dir())
            {
                return refused(format!(
                    "{} is in the place of {path}. Resolve it with Git in a terminal.",
                    &path[..at]
                ));
            }
        }
        let stamp = Stamp::at(&full).map_err(|error| cannot(&format!("read {path}"), &error))?;
        if stamp.is_some() {
            deletable(&full).map_err(|error| cannot(&format!("replace {path}"), &error))?;
            if self.worked_on(write.state(), path, stages, &content)? {
                keep_copy(root, path, staging)?;
            }
            if Content::read(root, path)?.identity() != content.identity() {
                return refused(changed_since(path));
            }
        }
        let Some((mode, oid)) = version else {
            set_index(write, path, &[])?;
            if let Some(stamp) = stamp
                && let Err(error) = remove_file(root, path, &stamp)
            {
                set_index(write, path, before)?;
                return Err(cannot(&format!("remove {path}"), &error));
            }
            return Ok(());
        };
        set_index(write, path, &[format!("{mode} {oid} 0")])?;
        if Content::read(root, path)?.identity() != content.identity() {
            set_index(write, path, before)?;
            return refused(changed_since(path));
        }
        let output = write.run_now(
            None,
            ["checkout-index", "--force", "--index", "-z", "--stdin"],
            Some(nul_list([path].iter())),
        )?;
        if let Err(error) = output.checked("write the chosen version") {
            set_index(write, path, before)?;
            return Err(error.into());
        }
        Ok(())
    }

    /// Whether the file is more than what Git wrote there itself.
    fn worked_on(
        &self,
        state: &CheckoutState,
        path: &str,
        stages: &Stages,
        content: &Content,
    ) -> Result<bool> {
        let Content::Bytes(bytes) = content else {
            return Ok(true);
        };
        let output = self
            .user_read(
                state,
                ["hash-object", "--stdin", &format!("--path={path}")],
                Some(bytes.clone()),
            )?
            .checked("read this file")?;
        let own = lossy(git_line(&output.stdout));
        if stages
            .all()
            .into_iter()
            .flatten()
            .any(|(_, oid)| *oid == own)
        {
            return Ok(false);
        }
        let written = self.write_query(
            &state.root,
            [
                "rev-parse",
                "--verify",
                "-q",
                "--end-of-options",
                &format!("AUTO_MERGE:{path}"),
            ],
            Instant::now(),
        );
        Ok(written
            .ok()
            .flatten()
            .is_none_or(|oid| lossy(git_line(&oid)) != own))
    }

    /// Changes that Git would drop on an abort though they are no part of the
    /// operation: it cannot tell them apart itself.
    fn unrelated(
        &self,
        state: &CheckoutState,
        operation: Operation,
        conflicts: &Conflicts,
        entries: &[StatusEntry],
        back: &BTreeSet<String>,
    ) -> Result<BTreeSet<String>> {
        let query = |args: &[&str]| self.write_query(&state.root, args, Instant::now());
        // Git keeps the tree it made on its own. Another strategy does not.
        let mut automatic = query(&["rev-parse", "--verify", "-q", "AUTO_MERGE^{tree}"])?
            .map(|oid| lossy(git_line(&oid)));
        if automatic.is_none() && operation == Operation::Merge {
            let output = self.user_read(
                state,
                [
                    "merge-tree",
                    "--write-tree",
                    "--name-only",
                    "--no-messages",
                    "-z",
                    "HEAD",
                    "MERGE_HEAD",
                ],
                None,
            )?;
            automatic = merged_tree(&output).ok().map(|(tree, _)| tree);
        }
        let differs = match &automatic {
            Some(tree) => Some(crate::git::branches::names(
                &query(&[
                    "diff-index",
                    "--cached",
                    "--name-only",
                    "--no-renames",
                    "-z",
                    tree,
                    "--",
                ])?
                .unwrap_or_default(),
            )),
            None => None,
        };
        // Rebase and am put back the whole folder, the others only what they
        // changed.
        let whole = matches!(operation, Operation::Rebase | Operation::Patch);
        let staged = local(entries).1;
        Ok(entries
            .iter()
            .filter(|entry| {
                matches!(
                    entry,
                    StatusEntry::Ordinary { .. } | StatusEntry::RenamedOrCopied { .. }
                )
            })
            .filter(|entry| {
                let path = lossy(entry.path());
                if conflicts.contains_key(&path) {
                    return false;
                }
                let staged = staged.contains(&path);
                let own = differs
                    .as_ref()
                    .is_none_or(|differs| differs.contains(&path));
                (staged && own) || (edited(entry) && (whole || staged) && !back.contains(&path))
            })
            .map(|entry| lossy(entry.path()))
            .collect())
    }

    /// The commit an abort goes back to, where it is not the current one.
    fn start(&self, state: &CheckoutState, operation: Operation) -> Result<Option<String>> {
        let files: &[&str] = match operation {
            Operation::Rebase => &["rebase-merge/orig-head", "rebase-apply/orig-head"],
            Operation::CherryPick | Operation::Revert => &["sequencer/head"],
            Operation::Bisect => &["BISECT_START"],
            _ => &[],
        };
        for name in files {
            if let Ok(oid) = fs::read(state.git_dir.join(name)) {
                let oid = lossy(&oid);
                let oid = oid.trim();
                // A bisect remembers the name of the branch it left.
                return match self.tip(state, &format!("{HEADS}{oid}"))? {
                    Some(tip) => Ok(Some(tip)),
                    None => self.tip(state, oid),
                };
            }
        }
        Ok(None)
    }
}

/// Files that are as the abort will leave them, or gone. An abort that stopped
/// halfway leaves such files, and there is nothing in them to lose.
fn put_back(
    write: &CheckoutWrite,
    start: &str,
    conflicts: &Conflicts,
    entries: &[StatusEntry],
) -> Result<BTreeSet<String>> {
    const STEP: &str = "compare the files with where the operation started";
    let deleted = |path: &str| {
        entries.iter().any(|entry| {
            matches!(entry, StatusEntry::Ordinary { change }
                if change.index == ChangeCode::Deleted && change.path == path.as_bytes())
        })
    };
    let mut files: BTreeSet<String> = entries
        .iter()
        .map(|entry| (entry, lossy(entry.path())))
        .filter(|(entry, path)| {
            !conflicts.contains_key(path)
                && (edited(entry)
                    || matches!(entry, StatusEntry::Untracked { .. }) && deleted(path))
        })
        .map(|(_, path)| path)
        .collect();
    if files.is_empty() {
        return Ok(files);
    }
    let folder =
        tempfile::tempdir().map_err(|error| cannot("prepare a temporary folder", &error))?;
    let index = folder.path().join("index");
    let list = nul_list(files.iter());
    let run = |args: &[&str], input| -> Result<Vec<u8>> {
        let output = write.run_now(Some(&index), args, input)?;
        Ok(output.checked(STEP)?.stdout)
    };
    run(&["read-tree", start], None)?;
    run(
        &[
            "update-index",
            "-z",
            "--info-only",
            "--add",
            "--remove",
            "--stdin",
        ],
        Some(list),
    )?;
    let differ = names(&run(
        &[
            "diff-index",
            "--cached",
            "--name-only",
            "--no-renames",
            "-z",
            start,
            "--",
        ],
        None,
    )?);
    let root = &write.state().root;
    files
        .retain(|path| !differ.contains(path) || fs::symlink_metadata(native(root, path)).is_err());
    Ok(files)
}

/// The folder and operation that will move `branch` when it ends, though the
/// branch is not checked out anywhere meanwhile.
pub(super) fn holder(state: &CheckoutState, branch: &str) -> Result<Option<(String, Operation)>> {
    let read = |path: &Path| fs::read(path).ok().map(|text| lossy(&text));
    let mut folders = vec![state.common_dir.clone()];
    if let Ok(entries) = fs::read_dir(state.common_dir.join("worktrees")) {
        folders.extend(entries.flatten().map(|entry| entry.path()));
    }
    for folder in folders {
        let Some(operation) = Operation::detect(&folder)? else {
            continue;
        };
        let holds = ["rebase-merge/head-name", "rebase-apply/head-name", "BISECT_START"]
            .iter()
            .filter_map(|name| read(&folder.join(name)))
            .any(|name| name.trim() == branch || format!("{HEADS}{}", name.trim()) == branch)
            // `git rebase --update-refs` lists each branch on a line.
            || read(&folder.join("rebase-merge/update-refs"))
                .is_some_and(|list| list.lines().any(|line| line.trim() == branch));
        if holds {
            let root = match read(&folder.join("gitdir")) {
                Some(link) => Path::new(link.trim()).parent().map(Path::to_owned),
                None => folder.parent().map(Path::to_owned),
            };
            let root = root.unwrap_or(folder);
            let root = canonicalize(&root).unwrap_or(root);
            return Ok(Some((shown_path(&root), operation)));
        }
    }
    Ok(None)
}

pub(super) fn unmerged(write: &CheckoutWrite) -> Result<bool> {
    Ok(write
        .query(["ls-files", "--unmerged", "-z"])?
        .is_some_and(|list| !list.is_empty()))
}

fn command(operation: Operation) -> Result<&'static str> {
    Ok(match operation {
        Operation::Merge => "merge",
        Operation::Rebase => "rebase",
        Operation::Patch => "am",
        Operation::CherryPick => "cherry-pick",
        Operation::Revert => "revert",
        Operation::Bisect => {
            return refused(
                "A bisect ends when you stop the search. There is nothing to continue.",
            );
        }
        Operation::Other => {
            return refused(
                "The app does not know this operation. Finish it with Git in a terminal.",
            );
        }
    })
}

fn over() -> IntegrateError {
    IntegrateError::Refused(
        "No operation is waiting here anymore. Another tool may have finished it.".into(),
    )
}

fn changed_since(path: &str) -> String {
    format!(
        "{path} changed since you looked, so it was not marked as resolved. An agent may still be working on it. Look at it again and try once more."
    )
}

/// Whether any tracked file differs from HEAD, staged or not.
fn tracked(entries: &[StatusEntry]) -> bool {
    entries.iter().any(|entry| {
        !matches!(
            entry,
            StatusEntry::Untracked { .. } | StatusEntry::Ignored { .. }
        )
    })
}

fn detail(stages: &Stages, names: &Names) -> Option<String> {
    if stages.kind() != ConflictKind::Other {
        return None;
    }
    let Names { this, other, .. } = names;
    Some(if stages.submodule() {
        "A submodule that points to different commits. Choosing one does not change the submodule's folder.".into()
    } else if stages.ours.is_some() {
        format!("Only {this} has a file of this name, for example after a rename.")
    } else if stages.theirs.is_some() {
        format!("Only {other} has a file of this name, for example after a rename.")
    } else {
        "Both sides deleted or renamed this file.".into()
    })
}

/// A message without Git's comment lines.
fn without_comments(text: &str) -> String {
    let lines: Vec<&str> = text
        .lines()
        .take_while(|line| !line.contains("------------------------ >8 ------------------------"))
        .filter(|line| !line.starts_with('#'))
        .collect();
    lines.join("\n").trim().to_owned()
}

/// The first name in single quotes, as in "Merge branch 'x' into y".
fn quoted(message: &str) -> Option<String> {
    let first = message.lines().next()?;
    let (name, _) = first
        .strip_prefix("Merge ")?
        .split_once('\'')?
        .1
        .split_once('\'')?;
    Some(name.to_owned())
}

/// The index entries of one path as `mode oid stage`.
fn index_lines(write: &CheckoutWrite, path: &str) -> Result<Vec<String>> {
    let output = write
        .query([
            "--literal-pathspecs",
            "ls-files",
            "--stage",
            "-z",
            "--",
            path,
        ])?
        .unwrap_or_default();
    Ok(output
        .split(|byte| *byte == 0)
        .map(lossy)
        .filter_map(|record| {
            let (entry, name) = record.split_once('\t')?;
            (name == path).then(|| entry.to_owned())
        })
        .collect())
}

/// Replaces everything the index has for one path. The index remembers the
/// versions of a conflict that this ends.
fn set_index(write: &CheckoutWrite, path: &str, entries: &[String]) -> Result<()> {
    let zeros = "0".repeat(write.state().head.oid().map_or(40, str::len));
    let mut input = format!("0 {zeros}\t{path}\0");
    for entry in entries {
        input.push_str(&format!("{entry}\t{path}\0"));
    }
    write
        .run_with_input(
            ["update-index", "-z", "--index-info"],
            Some(input.into_bytes()),
        )?
        .checked("record the resolved file")?;
    Ok(())
}

/// Puts a copy of the file into the Recycle Bin.
fn keep_copy(root: &Path, path: &str, staging: &Path) -> Result<()> {
    let failed = |error: io::Error| cannot("prepare the copy for the Recycle Bin", &error);
    let name = root
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "repository".into());
    let folder = tempfile::Builder::new()
        .prefix(&format!("Replaced in {name} "))
        .tempdir_in(canonicalize(staging)?)
        .map_err(failed)?;
    let copy = native(folder.path(), path);
    if let Some(parent) = copy.parent() {
        fs::create_dir_all(parent).map_err(failed)?;
    }
    fs::copy(native(root, path), &copy).map_err(failed)?;
    // From here on the bin owns the folder.
    let folder = folder.keep();
    if recycle(&folder).is_some_and(|bin| native(&bin, path).is_file()) {
        return Ok(());
    }
    if folder.exists() {
        fs::remove_dir_all(&folder).map_err(failed)?;
    }
    refused(format!(
        "Somebody already worked on {path}, and that version could not be moved to the Recycle Bin, so nothing changed. Copy the file somewhere else first."
    ))
}
