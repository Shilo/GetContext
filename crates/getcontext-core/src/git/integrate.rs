//! Merge one branch into another, each on a click, and take it back.
//!
//! [`Git::merge_preview`] and the merge itself look through the same
//! [`Git::examine`], so what the user saw is what is checked again on the
//! click. Git's own `merge` then does the work, with hooks and signing.
//!
//! - `git merge` replaces ignored files without a word and stops halfway when
//!   a program has a file open. Both are looked for first.
//! - A squash with conflicts would leave a state that Git cannot abort, so it
//!   is refused: the branch is brought up to date first, then squashed.
//! - An undo uses `git reset --keep`, which refuses to touch a file with local
//!   changes. `--merge` would drop staged ones. Only a squash that was not
//!   committed yet uses `--merge`, after a check that the index still holds
//!   exactly its result, because there the staged result is what has to go.

mod into;
mod markers;
mod operation;

pub use super::worktree_files::FileError as IntegrateError;
pub use into::IntoPreview;
pub use operation::{
    ConflictFile, ConflictKind, ConflictSide, OperationState, Progress, ProgressState,
};

use super::branches::{counted, lossy, names, nul_list, overlap};
use super::review::BASE_NAMES;
use super::worktree_files::{deletable, native};
use super::write::{
    CheckoutState, CheckoutWrite, Operation, WriteError, WriteOutput, exists, git_line, git_lines,
    object_id, shown_path,
};
use super::{ChangeCode, Git, StatusEntry, parse_status};
use into::move_ref;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::thread;
use std::time::Instant;

const COMMIT_LIMIT: usize = 50;
const HEADS: &str = "refs/heads/";
const REMOTES: &str = "refs/remotes/";

type Result<T> = std::result::Result<T, IntegrateError>;

fn refused<T>(message: impl Into<String>) -> Result<T> {
    Err(IntegrateError::Refused(message.into()))
}

/// What to merge into the checkout.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MergeSource {
    /// The base branch: the local or the remote one, whichever is further on.
    Base,
    /// The remote branch that this one follows.
    Upstream,
    /// A local branch, or a remote one as `origin/name`.
    Branch { name: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MergeMode {
    Merge,
    /// One set of staged changes for the user to commit.
    Squash,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeCommit {
    pub oid: String,
    pub subject: String,
    pub author_name: String,
    /// Seconds since the Unix epoch.
    pub authored_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MergePreview {
    pub source_name: String,
    pub source_oid: String,
    /// The commits the merge brings, newest first.
    pub commits: Vec<MergeCommit>,
    pub more: bool,
    pub commit_count: u64,
    /// Files that Git cannot merge by itself.
    pub conflicts: Vec<String>,
    /// The branch only moves forward, without a merge commit.
    pub fast_forward: bool,
    pub up_to_date: bool,
    /// Local files that are in the way of the merge.
    pub dirty: Vec<String>,
    /// Why nothing can be merged now.
    pub blocked: Option<String>,
    /// Why only a squash works here.
    pub merge_blocked: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MergeState {
    Done,
    Conflicts,
    /// The merge is ready, but a hook or signing did not let it be committed.
    Stopped,
    /// A squash is staged and waits for its commit.
    Staged,
}

#[derive(Debug, Clone)]
pub struct Merged {
    pub state: MergeState,
    pub head: String,
    /// The prepared message of a squash, or what stopped the merge.
    pub message: Option<String>,
    pub undo: Option<MergeUndo>,
}

/// What a merge replaced.
#[derive(Debug, Clone)]
pub struct MergeUndo {
    root: PathBuf,
    git_dir: PathBuf,
    pub common_dir: PathBuf,
    /// The full ref that moved. None on a detached HEAD.
    branch: Option<Vec<u8>>,
    before: String,
    after: String,
    /// Remote branches that had the result already, as after a fast-forward.
    known: BTreeSet<String>,
    kind: UndoKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum UndoKind {
    Merge,
    Squash {
        index: String,
    },
    /// The branch was in no folder.
    Branch,
}

/// A commit to merge and how to name it.
struct Source {
    name: String,
    oid: String,
}

/// Where a merge goes to.
struct Onto<'a> {
    /// The checkout that Git runs in.
    state: &'a CheckoutState,
    oid: &'a str,
    /// The branch, for its merge options.
    branch: Option<String>,
    /// The merge changes the folder of `state`, not just a ref.
    folder: bool,
}

impl<'a> Onto<'a> {
    fn checkout(state: &'a CheckoutState) -> Result<Self> {
        Ok(Self {
            state,
            oid: state.head.oid().ok_or(WriteError::UnbornBranch)?,
            branch: short(state),
            folder: true,
        })
    }
}

struct Examined {
    preview: MergePreview,
    changed: Changed,
    staged: BTreeSet<String>,
    entries: Vec<StatusEntry>,
}

/// Paths that differ between two trees.
#[derive(Default)]
struct Changed {
    all: BTreeSet<String>,
    added: BTreeSet<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FastForward {
    Allowed,
    Never,
    Only,
}

/// The parts of Git's merge settings that decide what happens.
#[derive(Debug, PartialEq, Eq)]
struct Settings {
    fast_forward: FastForward,
    verify: bool,
    /// `-X` options, for the prediction.
    options: Vec<String>,
    /// A strategy whose result cannot be predicted.
    strategy: Option<String>,
}

impl Git {
    /// What merging `source` into this checkout would do. Changes nothing.
    pub fn merge_preview(
        &self,
        state: &CheckoutState,
        source: &MergeSource,
    ) -> Result<MergePreview> {
        let onto = Onto::checkout(state)?;
        let source = self.merge_source(state, source)?;
        Ok(self.examine(&onto, &source)?.preview)
    }

    /// Merges the commit the user reviewed. Conflicts are a result here, not an
    /// error: [`Git::operation_state`] describes them.
    pub fn merge(
        &self,
        expected: &CheckoutState,
        source_oid: &str,
        source_name: &str,
        mode: MergeMode,
    ) -> Result<Merged> {
        let mut write = self.begin_write(expected, None)?;
        let source = Source {
            name: source_name.to_owned(),
            oid: self.known_commit(expected, source_oid)?,
        };
        self.perform(&mut write, &source, mode)
    }

    /// Takes a merge back while nothing else depends on it. Returns the commit
    /// the branch is at afterwards.
    pub fn undo_merge(&self, undo: &MergeUndo) -> Result<String> {
        let state = self.checkout_state(&undo.root)?;
        if (&state.git_dir, &state.common_dir) != (&undo.git_dir, &undo.common_dir) {
            return Err(WriteError::CheckoutChanged.into());
        }
        let name = undo.branch.as_deref().map_or("This folder".into(), |name| {
            lossy(name.strip_prefix(HEADS.as_bytes()).unwrap_or(name))
        });
        if undo.kind == UndoKind::Branch {
            let place = self.target(&state, &name)?;
            if let Some(there) = place.state {
                return refused(format!(
                    "{name} is open in {} now, so the merge can only be undone there.",
                    shown_path(&there.root)
                ));
            }
            self.not_pushed(&state, undo, &name)?;
            let write = self.begin_write(&state, None)?;
            if place.oid != undo.after {
                return refused(newer(&name));
            }
            move_ref(&write, &name, &undo.before, &undo.after, "undo merge")?;
            return Ok(undo.before.clone());
        }
        if state.head.branch() != undo.branch.as_deref() {
            return refused(format!(
                "{} is on another branch now. Switch it back to {name} to undo the merge.",
                shown_path(&undo.root)
            ));
        }
        if state.head.oid() != Some(&undo.after) {
            return refused(newer(&name));
        }
        let mut write = self.begin_write(&state, None)?;
        self.not_pushed(&state, undo, &name)?;
        let entries = self.changes(&state)?;
        let (all, staged) = local(&entries);
        let (changed, reset) = match &undo.kind {
            UndoKind::Squash { index } => {
                if &index_tree(&write)? != index {
                    return refused(
                        "The staged changes are not the merge result anymore, so nothing was undone. Discard the files you do not want instead.",
                    );
                }
                let edited = entries.iter().filter(|entry| edited(entry));
                let edited: BTreeSet<String> = edited.map(|entry| lossy(entry.path())).collect();
                let changed = self.changed(&state, index, &undo.before)?;
                refuse_overlap(&edited, &changed)?;
                (changed, "--merge")
            }
            _ => {
                if !staged.is_empty() {
                    return refused(format!(
                        "{} staged, and undoing the merge would mix that up, so nothing changed. Commit or unstage your changes first.",
                        is_are(&staged)
                    ));
                }
                let changed = self.changed(&state, &undo.after, &undo.before)?;
                refuse_overlap(&all, &changed)?;
                (changed, "--keep")
            }
        };
        self.room_for(&state, &changed)?;
        reread(&write)?;
        let output = write.run([
            "-c",
            "submodule.recurse=false",
            "reset",
            "--quiet",
            reset,
            &undo.before,
        ])?;
        let failure = output.checked("undo the merge").err();
        match (failure, write.refresh()?.head.oid()) {
            (None, Some(head)) if head == undo.before => Ok(undo.before.clone()),
            (Some(error), _) => Err(error.into()),
            _ => Err(WriteError::CheckoutChanged.into()),
        }
    }

    /// The one place that finds out what a merge would do.
    fn examine(&self, onto: &Onto, source: &Source) -> Result<Examined> {
        let state = onto.state;
        let started = Instant::now();
        let query = |args: &[&str]| self.write_query(&state.root, args, started);
        let range = format!("{}..{}", onto.oid, source.oid);
        type Plan = (Option<String>, BTreeSet<String>, Changed);
        let (settings, entries, commits, count, plan) = thread::scope(|scope| {
            let entries = scope.spawn(|| match onto.folder {
                true => self.changes(state),
                false => Ok(Vec::new()),
            });
            let commits = scope.spawn(|| {
                query(&[
                    "log",
                    "-z",
                    "--no-show-signature",
                    "--encoding=UTF-8",
                    "--format=%H%x00%s%x00%an%x00%at",
                    &format!("--max-count={}", COMMIT_LIMIT + 1),
                    &range,
                    "--",
                ])
            });
            let count = scope.spawn(|| query(&["rev-list", "--count", &range, "--"]));
            let settings = self.merge_settings(state, onto.branch.as_deref(), source);
            let plan = (|| -> Result<Plan> {
                let Ok((settings, _)) = &settings else {
                    return Ok(Default::default());
                };
                let base = query(&["merge-base", onto.oid, &source.oid])?
                    .map(|oid| object_id(git_line(&oid)))
                    .transpose()?;
                let Some(base) = base else {
                    return Ok(Default::default());
                };
                if base == source.oid {
                    return Ok((Some(base), BTreeSet::new(), Changed::default()));
                }
                if base == onto.oid {
                    let changed = self.changed(state, onto.oid, &source.oid)?;
                    return Ok((Some(base), BTreeSet::new(), changed));
                }
                let mut args = vec![
                    "merge-tree".to_owned(),
                    "--write-tree".into(),
                    "--name-only".into(),
                    "--no-messages".into(),
                    "-z".into(),
                ];
                args.extend(settings.options.iter().map(|option| format!("-X{option}")));
                args.extend([onto.oid.to_owned(), source.oid.clone()]);
                let merged = self.user_read(state, args, None)?;
                if merged.code != Some(1) {
                    merged.clone().checked("work out the merge")?;
                }
                let (tree, conflicts) = merged_tree(&merged)?;
                let mut changed = self.changed(state, onto.oid, &tree)?;
                changed.all.extend(conflicts.iter().cloned());
                Ok((Some(base), conflicts, changed))
            })();
            (
                settings,
                entries.join().expect("Git reader panicked"),
                commits.join().expect("Git reader panicked"),
                count.join().expect("Git reader panicked"),
                plan,
            )
        });
        let (settings, unsigned) = settings?;
        let (entries, (base, conflicts, changed)) = (entries?, plan?);
        let mut commits = merge_commits(&commits?.unwrap_or_default());
        let more = commits.len() > COMMIT_LIMIT;
        commits.truncate(COMMIT_LIMIT);

        let up_to_date = base.as_deref() == Some(&source.oid);
        let straight = base.as_deref() == Some(onto.oid) && !up_to_date;
        let (mine, staged) = local(&entries);
        let mut dirty: BTreeSet<String> = overlap(&mine, &changed.all).into_iter().collect();
        if !straight && !up_to_date {
            // Git merges only onto an index that equals HEAD.
            dirty.extend(staged.iter().cloned());
        }
        if onto.folder {
            dirty.extend(self.ignored_in_way(state, &changed)?);
        }

        let operation = match onto.folder {
            true => Operation::detect(&state.git_dir)?,
            false => None,
        };
        let conflict = entries
            .iter()
            .find(|entry| matches!(entry, StatusEntry::Unmerged { .. }));
        let blocked = if let Some(operation) = operation {
            Some(WriteError::OperationInProgress { operation }.to_string())
        } else if let Some(entry) = conflict {
            Some(format!(
                "{} still has a conflict. Resolve it first.",
                lossy(entry.path())
            ))
        } else if base.is_none() {
            let shallow = query(&["rev-parse", "--is-shallow-repository"])?
                .is_some_and(|answer| git_line(&answer) == b"true");
            Some(if shallow {
                format!(
                    "This clone does not have the full history, so Git cannot see where {} started. Run git fetch --unshallow in a terminal, then try again.",
                    source.name
                )
            } else {
                format!(
                    "{} has no commit in common with this branch: they started as separate repositories. The app does not merge those.",
                    source.name
                )
            })
        } else if up_to_date {
            None
        } else if unsigned {
            Some(format!(
                "The newest commit of {} is not signed, and Git's setting merge.verifySignatures allows only signed ones.",
                source.name
            ))
        } else {
            settings.strategy.map(|strategy| {
                format!(
                    "Git's settings for this branch use the merge strategy \"{strategy}\", which the app cannot check in advance. Merge in a terminal."
                )
            })
        };
        let merge_blocked = (settings.fast_forward == FastForward::Only
            && !straight
            && !up_to_date
            && base.is_some())
        .then(|| {
            "Git's setting merge.ff=only allows no merge commits, and both branches have new commits. Squash the changes, or rebase the branch.".to_owned()
        });
        Ok(Examined {
            preview: MergePreview {
                source_name: source.name.clone(),
                source_oid: source.oid.clone(),
                commits,
                more,
                commit_count: count?
                    .and_then(|count| lossy(git_line(&count)).parse().ok())
                    .unwrap_or_default(),
                conflicts: conflicts.into_iter().collect(),
                fast_forward: straight && settings.fast_forward != FastForward::Never,
                up_to_date,
                dirty: dirty.into_iter().collect(),
                blocked,
                merge_blocked,
            },
            changed,
            staged,
            entries,
        })
    }

    /// Runs the merge in an open write, after looking at everything again.
    fn perform(
        &self,
        write: &mut CheckoutWrite,
        source: &Source,
        mode: MergeMode,
    ) -> Result<Merged> {
        let state = write.state().clone();
        let onto = Onto::checkout(&state)?;
        let before = onto.oid.to_owned();
        let Examined {
            preview,
            changed,
            staged,
            entries,
        } = self.examine(&onto, source)?;
        if let Some(reason) = preview.blocked {
            return refused(reason);
        }
        let name = &source.name;
        if preview.up_to_date {
            return refused(format!("This branch already has everything from {name}."));
        }
        let mut dirty: BTreeSet<String> = preview.dirty.into_iter().collect();
        match mode {
            MergeMode::Merge => {
                if let Some(reason) = preview.merge_blocked {
                    return refused(reason);
                }
            }
            MergeMode::Squash => {
                if !preview.conflicts.is_empty() {
                    return refused(format!(
                        "{} changed on both sides, and a squash with conflicts cannot be aborted, so nothing changed. Merge the other way round first and resolve the conflicts there, then squash.",
                        counted(&preview.conflicts)
                    ));
                }
                // The staged result has to stay apart from other changes.
                dirty.extend(staged);
            }
        }
        if !dirty.is_empty() {
            let dirty: Vec<String> = dirty.into_iter().collect();
            return refused(format!(
                "Local files are in the way of this merge, so nothing changed: {}. Commit them, set them aside or move them first.",
                counted(&dirty)
            ));
        }
        self.closed(&state, &changed)?;

        let mut args = vec!["-c", "submodule.recurse=false", "merge", "--no-autostash"];
        let title;
        match mode {
            MergeMode::Merge => {
                title = self.merge_title(&state, source)?;
                args.extend(["--commit", "--no-squash", "-m", &title]);
            }
            // The setting merge.ff is about merge commits. A squash makes none,
            // but Git would refuse it with either value.
            MergeMode::Squash => args.extend(["--ff", "--squash"]),
        }
        args.push(&source.oid);
        let output = write.run(args)?;
        let head = write
            .refresh()?
            .head
            .oid()
            .ok_or(WriteError::CheckoutChanged)?
            .to_owned();
        let undo = |kind, known| MergeUndo {
            root: state.root.clone(),
            git_dir: state.git_dir.clone(),
            common_dir: state.common_dir.clone(),
            branch: state.head.branch().map(<[u8]>::to_vec),
            before: before.clone(),
            after: head.clone(),
            known,
            kind,
        };
        if write.operation() == Some(Operation::Merge) {
            let conflicts = !preview.conflicts.is_empty() || operation::unmerged(write)?;
            return Ok(Merged {
                state: if conflicts {
                    MergeState::Conflicts
                } else {
                    MergeState::Stopped
                },
                head,
                message: (!conflicts).then(|| stopped_message(&output)),
                undo: None,
            });
        }
        if mode == MergeMode::Merge && head != before {
            let parents = write
                .query(["rev-parse", &format!("{head}^@")])?
                .unwrap_or_default();
            if head != source.oid && !git_lines(&parents).any(|oid| oid == source.oid.as_bytes()) {
                return Err(WriteError::CheckoutChanged.into());
            }
            let known = self.remote_branches_with(&state, &head)?;
            return Ok(Merged {
                state: MergeState::Done,
                undo: Some(undo(UndoKind::Merge, known)),
                head,
                message: None,
            });
        }
        if mode == MergeMode::Squash && output.success() && head == before {
            let message = self.squash_message(&state, source, &before)?;
            // Otherwise it would turn up in a later, unrelated commit.
            let prepared = state.git_dir.join("SQUASH_MSG");
            if exists(&prepared)? {
                fs::remove_file(&prepared).map_err(|_| WriteError::Io {
                    step: "remove the message Git prepared for the squash",
                })?;
            }
            let index = index_tree(write)?;
            return Ok(Merged {
                state: MergeState::Staged,
                undo: Some(undo(UndoKind::Squash { index }, BTreeSet::new())),
                head,
                message: Some(message),
            });
        }
        let Err(error) = output.checked("merge") else {
            return Err(WriteError::CheckoutChanged.into());
        };
        let now = self.changes(&state)?;
        let (now, was) = (local(&now).0, local(&entries).0);
        let new: Vec<String> = now.difference(&was).cloned().collect();
        if !new.is_empty() && !overlap(&new.iter().cloned().collect(), &changed.all).is_empty() {
            return refused(format!(
                "Git stopped in the middle of the merge and left {} changed. Another program may have a file open. Discard those files to get back to where you were.\n\n{error}",
                counted(&new)
            ));
        }
        Err(error.into())
    }

    fn merge_source(&self, state: &CheckoutState, source: &MergeSource) -> Result<Source> {
        let started = Instant::now();
        let query = |args: &[&str]| self.write_query(&state.root, args, started);
        let current = short(state);
        match source {
            MergeSource::Base => self.base_source(state),
            MergeSource::Upstream => {
                let branch = state.head.branch().ok_or(WriteError::DetachedHead)?;
                let listed = query(&["for-each-ref", "--format=%(upstream)", &lossy(branch)])?
                    .unwrap_or_default();
                let upstream = lossy(git_line(&listed));
                if upstream.is_empty() {
                    return Err(WriteError::NoUpstream.into());
                }
                let oid = self
                    .tip(state, &upstream)?
                    .ok_or(WriteError::UpstreamGone)?;
                Ok(Source {
                    name: shown_ref(&upstream),
                    oid,
                })
            }
            MergeSource::Branch { name } => {
                if current.as_ref() == Some(name) {
                    return refused(format!("{name} is the branch you are on."));
                }
                for prefix in [HEADS, REMOTES] {
                    if let Some(oid) = self.tip(state, &format!("{prefix}{name}"))? {
                        return Ok(Source {
                            name: name.clone(),
                            oid,
                        });
                    }
                }
                refused(format!(
                    "There is no branch named {name} anymore. Refresh the list and try again."
                ))
            }
        }
    }

    /// The base branch by the same names as [`Git::work_base`]. Of the local
    /// and the remote one this takes the one that has the other's commits, or
    /// the one this branch is nearer to when both went on.
    fn base_source(&self, state: &CheckoutState) -> Result<Source> {
        let started = Instant::now();
        let query = |args: &[&str]| self.write_query(&state.root, args, started);
        let current = short(state);
        let default = query(&["symbolic-ref", "-q", "refs/remotes/origin/HEAD"])?
            .map(|name| lossy(git_line(&name)))
            .and_then(|name| name.strip_prefix("refs/remotes/origin/").map(str::to_owned));
        let candidates = default
            .into_iter()
            .chain(BASE_NAMES.iter().map(|name| (*name).to_owned()));
        for name in candidates {
            let own = self.tip(state, &format!("{HEADS}{name}"))?;
            let remote = self.tip(state, &format!("{REMOTES}origin/{name}"))?;
            if own.is_none() && remote.is_none() {
                continue;
            }
            let on_base = current.as_ref() == Some(&name);
            let there = |oid| Source {
                name: format!("origin/{name}"),
                oid,
            };
            return match (own.filter(|_| !on_base), remote) {
                (None, None) => refused(format!(
                    "This folder is on {name}, the base branch itself, so there is nothing to update from."
                )),
                (None, Some(oid)) => Ok(there(oid)),
                (Some(oid), None) => Ok(Source { name, oid }),
                (Some(own), Some(remote)) => {
                    let ancestor = |old: &str, new: &str| {
                        query(&["merge-base", "--is-ancestor", old, new])
                            .map(|answer| answer.is_some())
                    };
                    let near = |tip: &str| {
                        let head = state.head.oid().unwrap_or_default();
                        query(&["merge-base", head, tip])
                            .map(|oid| oid.map(|oid| lossy(git_line(&oid))))
                    };
                    let local = if ancestor(&own, &remote)? {
                        false
                    } else if ancestor(&remote, &own)? {
                        true
                    } else {
                        match (near(&own)?, near(&remote)?) {
                            (Some(own), Some(remote)) => own != remote && ancestor(&remote, &own)?,
                            (own, _) => own.is_some(),
                        }
                    };
                    Ok(if local {
                        Source { name, oid: own }
                    } else {
                        there(remote)
                    })
                }
            };
        }
        refused("This repository has no main, master, trunk or develop branch to update from.")
    }

    fn tip(&self, state: &CheckoutState, name: &str) -> Result<Option<String>> {
        Ok(self
            .write_query(
                &state.root,
                [
                    "rev-parse",
                    "--verify",
                    "-q",
                    "--end-of-options",
                    &format!("{name}^{{commit}}"),
                ],
                Instant::now(),
            )?
            .map(|oid| object_id(git_line(&oid)))
            .transpose()?)
    }

    fn known_commit(&self, state: &CheckoutState, oid: &str) -> Result<String> {
        let gone = "This commit is not in the repository anymore. Refresh and try again.";
        if object_id(oid.as_bytes()).is_err() {
            return refused(gone);
        }
        match self.tip(state, oid) {
            Ok(Some(found)) if found == oid => Ok(found),
            _ => refused(gone),
        }
    }

    /// The settings, and whether they forbid this unsigned commit.
    fn merge_settings(
        &self,
        state: &CheckoutState,
        branch: Option<&str>,
        source: &Source,
    ) -> Result<(Settings, bool)> {
        let query = |args: &[&str]| self.write_query(&state.root, args, Instant::now());
        let output = query(&[
            "config",
            "--includes",
            "-z",
            "--get-regexp",
            r"^(merge\.(ff|verifysignatures)|branch\..*\.mergeoptions)$",
        ])?
        .unwrap_or_default();
        let settings = read_settings(&lossy(&output), branch);
        // Git checks the signature itself later. This only finds out early
        // that there is none.
        let unsigned = settings.verify
            && query(&["cat-file", "commit", &source.oid])?.is_some_and(|commit| {
                !lossy(&commit)
                    .lines()
                    .take_while(|line| !line.is_empty())
                    .any(|line| line.starts_with("gpgsig"))
            });
        Ok((settings, unsigned))
    }

    /// The status as Git itself sees it, without touching the index.
    fn changes(&self, state: &CheckoutState) -> Result<Vec<StatusEntry>> {
        const STEP: &str = "read the changes in this folder";
        let output = self
            .user_read(
                state,
                [
                    "status",
                    "--porcelain=v2",
                    "-z",
                    "--untracked-files=all",
                    "--ignore-submodules=dirty",
                ],
                None,
            )?
            .checked(STEP)?;
        match parse_status(&output.stdout) {
            Ok(status) => Ok(status.entries),
            Err(_) => Err(WriteError::GitFailed {
                step: STEP,
                output: String::new(),
            }
            .into()),
        }
    }

    fn changed(&self, state: &CheckoutState, from: &str, to: &str) -> Result<Changed> {
        let output = self
            .write_query(
                &state.root,
                [
                    "diff-tree",
                    "-r",
                    "-z",
                    "--name-status",
                    "--no-renames",
                    from,
                    to,
                ],
                Instant::now(),
            )?
            .unwrap_or_default();
        let mut changed = Changed::default();
        let fields: Vec<&[u8]> = output.split(|byte| *byte == 0).collect();
        for pair in fields.as_chunks::<2>().0 {
            let path = lossy(pair[1]);
            if pair[0] == b"A" {
                changed.added.insert(path.clone());
            }
            changed.all.insert(path);
        }
        Ok(changed)
    }

    /// Ignored files at places where Git is about to create one. Git would
    /// replace them silently.
    fn ignored_in_way(&self, state: &CheckoutState, changed: &Changed) -> Result<BTreeSet<String>> {
        let mut present = BTreeSet::new();
        for path in &changed.added {
            for at in path
                .match_indices('/')
                .map(|(at, _)| at)
                .chain([path.len()])
            {
                match fs::symlink_metadata(native(&state.root, &path[..at])) {
                    Ok(metadata) if metadata.is_dir() && at < path.len() => {}
                    Ok(_) => {
                        present.insert(path[..at].to_owned());
                        break;
                    }
                    Err(_) => break,
                }
            }
        }
        if present.is_empty() {
            return Ok(present);
        }
        let output = self.user_read(
            state,
            ["check-ignore", "-z", "--stdin"],
            Some(nul_list(present.iter())),
        )?;
        Ok(names(&output.stdout))
    }

    /// Refuses when ignored files are in the way or a program has a file open.
    fn room_for(&self, state: &CheckoutState, changed: &Changed) -> Result<()> {
        let ignored = self.ignored_in_way(state, changed)?;
        if !ignored.is_empty() {
            let ignored: Vec<String> = ignored.into_iter().collect();
            return refused(format!(
                "{} is ignored by Git and would be overwritten, so nothing changed. Move or rename it first.",
                counted(&ignored)
            ));
        }
        self.closed(state, changed)
    }

    /// Git leaves the old content of a file it cannot replace, so an open file
    /// is found before anything starts.
    fn closed(&self, state: &CheckoutState, changed: &Changed) -> Result<()> {
        for path in changed.all.difference(&changed.added) {
            let full = native(&state.root, path);
            if fs::symlink_metadata(&full).is_ok_and(|metadata| metadata.is_file())
                && let Err(error) = deletable(&full)
                // ERROR_SHARING_VIOLATION, ERROR_LOCK_VIOLATION
                && cfg!(windows)
                && matches!(error.raw_os_error(), Some(32 | 33))
            {
                return refused(format!(
                    "Another program has {path} open, so nothing changed. Close it there and try again."
                ));
            }
        }
        Ok(())
    }

    /// Git's own first line for a merge commit, for a commit given by its ID.
    fn merge_title(&self, state: &CheckoutState, source: &Source) -> Result<String> {
        let Source { name, oid } = source;
        let found = |prefix: &str| -> Result<bool> {
            Ok(self.tip(state, &format!("{prefix}{name}"))?.is_some())
        };
        let origin = if found(HEADS)? {
            format!("branch '{name}'")
        } else if found(REMOTES)? {
            format!("remote-tracking branch '{name}'")
        } else {
            format!("'{}'", &oid[..10])
        };
        let output = self
            .user_read(
                state,
                ["fmt-merge-msg", "--no-log"],
                Some(format!("{oid}\t\t{origin} of .\n").into_bytes()),
            )?
            .checked("prepare the merge message")?;
        Ok(lossy(&output.stdout).trim().to_owned())
    }

    /// A single commit keeps its message. Several become a list.
    fn squash_message(&self, state: &CheckoutState, source: &Source, onto: &str) -> Result<String> {
        let range = format!("{onto}..{}", source.oid);
        let output = self
            .write_query(
                &state.root,
                [
                    "log",
                    "-z",
                    "--reverse",
                    "--no-merges",
                    "--no-show-signature",
                    "--encoding=UTF-8",
                    "--format=%B",
                    &range,
                    "--",
                ],
                Instant::now(),
            )?
            .unwrap_or_default();
        let messages: Vec<String> = output
            .split(|byte| *byte == 0)
            .map(|message| lossy(message).trim().to_owned())
            .filter(|message| !message.is_empty())
            .collect();
        if let [only] = messages.as_slice() {
            return Ok(only.clone());
        }
        let subjects = messages
            .iter()
            .filter_map(|message| message.lines().next())
            .map(|subject| format!("- {subject}\n"));
        Ok(
            format!("Merge {}\n\n{}", source.name, subjects.collect::<String>())
                .trim()
                .to_owned(),
        )
    }

    fn remote_branches_with(&self, state: &CheckoutState, oid: &str) -> Result<BTreeSet<String>> {
        let output = self
            .write_query(
                &state.root,
                [
                    "for-each-ref",
                    "--format=%(refname)",
                    "--contains",
                    oid,
                    "refs/remotes",
                ],
                Instant::now(),
            )?
            .unwrap_or_default();
        Ok(git_lines(&output)
            .filter(|line| !line.is_empty())
            .map(lossy)
            .collect())
    }

    fn not_pushed(&self, state: &CheckoutState, undo: &MergeUndo, name: &str) -> Result<()> {
        if let UndoKind::Squash { .. } = undo.kind {
            return Ok(());
        }
        let now = self.remote_branches_with(state, &undo.after)?;
        match now.difference(&undo.known).next() {
            Some(remote) => refused(format!(
                "The merge is already on {}, so {name} was not changed. Undo it with a new commit instead.",
                shown_ref(remote)
            )),
            None => Ok(()),
        }
    }
}

/// The current branch without `refs/heads/`.
fn short(state: &CheckoutState) -> Option<String> {
    let name = state.head.branch()?;
    Some(lossy(name.strip_prefix(HEADS.as_bytes()).unwrap_or(name)))
}

fn shown_ref(name: &str) -> String {
    name.strip_prefix(HEADS)
        .or_else(|| name.strip_prefix(REMOTES))
        .unwrap_or(name)
        .to_owned()
}

fn newer(name: &str) -> String {
    format!("{name} has new commits since the merge, so the merge cannot be undone here anymore.")
}

/// `git reset` takes a file that was only saved again for a changed one, until
/// the index has its new time.
fn reread(write: &CheckoutWrite) -> Result<()> {
    // It ends with 1 when some files did change, which is fine here.
    write.run(["update-index", "-q", "--unmerged", "--refresh"])?;
    Ok(())
}

fn index_tree(write: &CheckoutWrite) -> Result<String> {
    let output = write.run(["write-tree"])?.checked("read what is staged")?;
    Ok(object_id(git_line(&output.stdout))?)
}

fn merged_tree(output: &WriteOutput) -> Result<(String, BTreeSet<String>)> {
    let mut fields = output.stdout.split(|byte| *byte == 0);
    let tree = object_id(fields.next().unwrap_or_default())?;
    let conflicts = fields.filter(|name| !name.is_empty()).map(lossy).collect();
    Ok((tree, conflicts))
}

fn merge_commits(output: &[u8]) -> Vec<MergeCommit> {
    let fields: Vec<&[u8]> = output.split(|byte| *byte == 0).collect();
    fields
        .as_chunks::<4>()
        .0
        .iter()
        .map(|[oid, subject, author, date]| MergeCommit {
            oid: lossy(oid),
            subject: lossy(subject),
            author_name: lossy(author),
            authored_at: lossy(date).parse().unwrap_or_default(),
        })
        .collect()
}

/// Whether the file differs from its staged version.
fn edited(entry: &StatusEntry) -> bool {
    match entry {
        StatusEntry::Ordinary { change } | StatusEntry::RenamedOrCopied { change, .. } => {
            change.worktree != ChangeCode::Unchanged
        }
        _ => false,
    }
}

/// Every path with a local change, and those that differ in the index.
fn local(entries: &[StatusEntry]) -> (BTreeSet<String>, BTreeSet<String>) {
    let (mut all, mut staged) = (BTreeSet::new(), BTreeSet::new());
    for entry in entries {
        let path = lossy(entry.path());
        if let StatusEntry::RenamedOrCopied { rename, .. } = entry {
            all.insert(lossy(&rename.source));
        }
        if let StatusEntry::Ordinary { change } | StatusEntry::RenamedOrCopied { change, .. } =
            entry
            // A file announced with `git add -N` is in the index as well.
            && (change.index != ChangeCode::Unchanged
                || matches!(change.worktree, ChangeCode::Added | ChangeCode::Renamed))
        {
            staged.insert(path.clone());
        }
        all.insert(path);
    }
    (all, staged)
}

fn is_are(files: &BTreeSet<String>) -> String {
    let files: Vec<String> = files.iter().cloned().collect();
    let verb = if files.len() == 1 { "is" } else { "are" };
    format!("{} {verb}", counted(&files))
}

fn refuse_overlap(files: &BTreeSet<String>, changed: &Changed) -> Result<()> {
    let files = overlap(files, &changed.all);
    if files.is_empty() {
        return Ok(());
    }
    refused(format!(
        "{} changed since the merge, and undoing it would lose that, so nothing changed. Commit your changes or set them aside first.",
        counted(&files)
    ))
}

/// What a hook or signing said, without Git's advice for the terminal.
fn stopped_message(output: &WriteOutput) -> String {
    let text: Vec<&str> = output
        .output
        .lines()
        .filter(|line| !line.starts_with("Not committing merge; use 'git commit'"))
        .collect();
    let text = text.join("\n");
    if text.trim().is_empty() {
        "A hook stopped the commit and gave no reason.".into()
    } else {
        text.trim().to_owned()
    }
}

/// Reads `git config -z --get-regexp` output: `key\nvalue\0`, later ones win.
fn read_settings(output: &str, branch: Option<&str>) -> Settings {
    let mut settings = Settings {
        fast_forward: FastForward::Allowed,
        verify: false,
        options: Vec::new(),
        strategy: None,
    };
    let yes = |value: Option<&str>| {
        value.is_none_or(|value| {
            ["true", "yes", "on", "1"].contains(&value.to_ascii_lowercase().as_str())
        })
    };
    let own = branch.map(|name| format!("branch.{name}.mergeoptions"));
    let mut options = "";
    for record in output.split('\0').filter(|record| !record.is_empty()) {
        let (key, value) = match record.split_once('\n') {
            Some((key, value)) => (key, Some(value)),
            None => (record, None),
        };
        match key {
            "merge.ff" => {
                settings.fast_forward = match value {
                    Some("only") => FastForward::Only,
                    value if yes(value) => FastForward::Allowed,
                    _ => FastForward::Never,
                }
            }
            "merge.verifysignatures" => settings.verify = yes(value),
            _ if Some(key) == own.as_deref() => options = value.unwrap_or_default(),
            _ => {}
        }
    }
    let mut words = options
        .split_whitespace()
        .map(|word| word.trim_matches(['\'', '"']));
    while let Some(word) = words.next() {
        let mut strategy = None;
        match word {
            "--ff" => settings.fast_forward = FastForward::Allowed,
            "--no-ff" => settings.fast_forward = FastForward::Never,
            "--ff-only" => settings.fast_forward = FastForward::Only,
            "--verify-signatures" => settings.verify = true,
            "--no-verify-signatures" => settings.verify = false,
            "-X" | "--strategy-option" => settings.options.extend(words.next().map(str::to_owned)),
            "-s" | "--strategy" => strategy = words.next(),
            _ => {
                if let Some(option) = word
                    .strip_prefix("--strategy-option=")
                    .or_else(|| word.strip_prefix("-X"))
                {
                    settings.options.push(option.to_owned());
                } else {
                    strategy = word
                        .strip_prefix("--strategy=")
                        .or_else(|| word.strip_prefix("-s").filter(|name| !name.is_empty()));
                }
            }
        }
        if let Some(name) = strategy.filter(|name| !matches!(*name, "ort" | "recursive")) {
            settings.strategy = Some(name.to_owned());
        }
    }
    settings
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_merge_settings_the_way_git_applies_them() {
        let read = |text: &str| read_settings(text, Some("feat/x"));
        let plain = read("");
        assert_eq!(plain.fast_forward, FastForward::Allowed);
        assert!(!plain.verify && plain.options.is_empty() && plain.strategy.is_none());
        assert_eq!(read("merge.ff\nonly\0").fast_forward, FastForward::Only);
        assert_eq!(
            read("merge.ff\nonly\0merge.ff\nfalse\0").fast_forward,
            FastForward::Never
        );
        assert!(read("merge.verifysignatures\0").verify);
        let own = read(
            "merge.ff\nfalse\0branch.feat/x.mergeoptions\n--ff-only -X theirs -Xrenormalize --strategy=ours\0branch.other.mergeoptions\n--no-ff\0",
        );
        assert_eq!(own.fast_forward, FastForward::Only);
        assert_eq!(own.options, ["theirs", "renormalize"]);
        assert_eq!(own.strategy.as_deref(), Some("ours"));
        assert_eq!(read("branch.feat/x.mergeoptions\n-s ort\0").strategy, None);
    }
}
