//! Accepts a branch into another one, usually the base branch in the main
//! folder. Two checkouts take part: the one with the work is only read, the
//! other one changes, so both are checked and every problem names its folder.

use super::operation;
use super::{
    HEADS, IntegrateError, MergeMode, MergePreview, MergeState, MergeUndo, Merged, Onto, Result,
    Source, UndoKind, refused, short,
};
use crate::git::Git;
use crate::git::branches::{counted, folder, lossy};
use crate::git::write::{
    CheckoutState, CheckoutWrite, Operation, WriteError, canonicalize, check_locks, git_lines,
    object_id, shown_path,
};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IntoPreview {
    #[serde(flatten)]
    pub merge: MergePreview,
    /// The commit the target branch is at. Pass it to [`Git::merge_into`].
    pub target_oid: String,
    /// The app's identity of the folder, which the core leaves out.
    pub target_checkout_id: Option<String>,
    pub target_path: Option<String>,
    /// Uncommitted changes in this checkout, which the merge leaves out.
    pub uncommitted: usize,
}

pub(super) struct Target {
    pub(super) oid: String,
    pub(super) state: Option<CheckoutState>,
}

impl Git {
    /// What merging this checkout's branch into `target` would do there.
    pub fn merge_into_preview(&self, state: &CheckoutState, target: &str) -> Result<IntoPreview> {
        let source = source_of(state)?;
        in_folder(&state.root, self.at_rest(state))?;
        let place = self.target(state, target)?;
        let status = self.changes(state)?;
        let (mut merge, path) = match &place.state {
            Some(there) => {
                let mut preview = self.examine(&Onto::checkout(there)?, &source)?.preview;
                let path = shown_path(&there.root);
                preview.blocked = preview.blocked.map(|reason| format!("{path}: {reason}"));
                (preview, Some(path))
            }
            None => {
                let onto = Onto {
                    state,
                    oid: &place.oid,
                    branch: Some(target.to_owned()),
                    folder: false,
                };
                (self.examine(&onto, &source)?.preview, None)
            }
        };
        if merge.blocked.is_none() && !merge.up_to_date {
            merge.blocked = into_problem(&merge, &source.name, target, path.is_some());
        }
        Ok(IntoPreview {
            merge,
            target_oid: place.oid,
            target_checkout_id: None,
            target_path: path,
            uncommitted: status.len(),
        })
    }

    /// Merges this checkout's branch into `target`, in the folder that has it
    /// checked out. The folder is part of the result. Anything that would leave
    /// that folder halfway is refused or taken back.
    pub fn merge_into(
        &self,
        expected: &CheckoutState,
        target: &str,
        target_oid: Option<&str>,
        mode: MergeMode,
    ) -> Result<(Merged, Option<PathBuf>)> {
        let source = source_of(expected)?;
        let place = self.target(expected, target)?;
        if target_oid.is_some_and(|oid| oid != place.oid) {
            return refused(format!(
                "{target} got new commits since you looked, so nothing was merged. Look at the merge again and try once more."
            ));
        }
        let Some(there) = place.state else {
            return Ok((
                self.move_branch(expected, target, &place.oid, &source, mode)?,
                None,
            ));
        };
        let root = there.root.clone();
        let done = (|| {
            let mut write = self.begin_write(&there, None)?;
            in_folder(&expected.root, self.at_rest(expected))?;
            let preview = self.examine(&Onto::checkout(&there)?, &source)?.preview;
            if preview.blocked.is_none()
                && !preview.up_to_date
                && let Some(problem) = into_problem(&preview, &source.name, target, true)
            {
                return refused(problem);
            }
            let merged = self.perform(&mut write, &source, mode)?;
            if matches!(merged.state, MergeState::Conflicts | MergeState::Stopped) {
                write.run(["merge", "--abort"])?.checked(
                    "take the unfinished merge back. Open that folder to finish or abort it",
                )?;
                let reason = merged.message.unwrap_or_default();
                return refused(
                    format!("The merge could not be committed, so it was taken back.\n\n{reason}")
                        .trim_end(),
                );
            }
            Ok(merged)
        })();
        Ok((in_folder(&root, done)?, Some(root)))
    }

    /// Moves a branch that is in no folder forward to `source`.
    fn move_branch(
        &self,
        state: &CheckoutState,
        target: &str,
        oid: &str,
        source: &Source,
        mode: MergeMode,
    ) -> Result<Merged> {
        let write = self.begin_write(state, None)?;
        let onto = Onto {
            state,
            oid,
            branch: Some(target.to_owned()),
            folder: false,
        };
        let preview = self.examine(&onto, source)?.preview;
        if let Some(reason) = preview.blocked {
            return refused(reason);
        }
        if preview.up_to_date {
            return refused(format!(
                "{target} already has everything from {}.",
                source.name
            ));
        }
        if mode == MergeMode::Squash {
            return refused(format!(
                "A squash needs a folder that has {target} checked out, and none does. Switch a folder to {target} first."
            ));
        }
        if let Some(problem) = into_problem(&preview, &source.name, target, false) {
            return refused(problem);
        }
        let known = self.remote_branches_with(state, &source.oid)?;
        let note = format!("merge {}: Fast-forward", source.name);
        move_ref(&write, target, &source.oid, oid, &note)?;
        Ok(Merged {
            state: MergeState::Done,
            head: source.oid.clone(),
            message: None,
            undo: Some(MergeUndo {
                root: state.root.clone(),
                git_dir: state.git_dir.clone(),
                common_dir: state.common_dir.clone(),
                branch: Some(format!("{HEADS}{target}").into_bytes()),
                before: oid.to_owned(),
                after: source.oid.clone(),
                known,
                kind: UndoKind::Branch,
            }),
        })
    }

    /// Checks that a checkout that is only read from is still as expected.
    fn at_rest(&self, expected: &CheckoutState) -> Result<()> {
        if self.checkout_state(&expected.root)? != *expected {
            return Err(WriteError::CheckoutChanged.into());
        }
        if let Some(operation) = Operation::detect(&expected.git_dir)? {
            return Err(WriteError::OperationInProgress { operation }.into());
        }
        Ok(check_locks(expected, &[])?)
    }

    /// Finds the branch to merge into and the folder that has it.
    pub(super) fn target(&self, state: &CheckoutState, name: &str) -> Result<Target> {
        let full = format!("{HEADS}{name}");
        if state.head.branch() == Some(full.as_bytes()) {
            return refused(format!(
                "This folder is on {name} itself. Choose another branch to merge into."
            ));
        }
        let output = self
            .write_query(
                &state.root,
                [
                    "for-each-ref",
                    "--format=%(refname)%00%(objectname)%00%(worktreepath)",
                    &full,
                ],
                Instant::now(),
            )?
            .unwrap_or_default();
        let line = git_lines(&output).map(lossy).find_map(|line| {
            let mut fields = line.split('\0').map(str::to_owned);
            (fields.next()? == full).then(|| (fields.next(), fields.next()))
        });
        let Some((Some(oid), Some(path))) = line else {
            return refused(format!(
                "There is no local branch named {name}. Check it out once, then try again."
            ));
        };
        let oid = object_id(oid.as_bytes())?;
        if path.is_empty() || self.bare_place(&path) {
            if let Some((holder, operation)) = operation::holder(state, &full)? {
                return refused(format!(
                    "A {} of {name} is not finished in {holder}. Finish or abort it there first.",
                    operation.name()
                ));
            }
            return Ok(Target { oid, state: None });
        }
        if !Path::new(&path).exists() {
            return refused(format!(
                "{name} is still registered to a worktree folder that is gone: {}. Clean up that worktree first.",
                folder(&path)
            ));
        }
        let there = self.checkout_state(&canonicalize(Path::new(&path))?)?;
        if there.common_dir != state.common_dir
            || there.head.branch() != Some(full.as_bytes())
            || there.head.oid() != Some(&oid)
        {
            return Err(WriteError::CheckoutChanged.into());
        }
        Ok(Target {
            oid,
            state: Some(there),
        })
    }
}

/// Why a merge into another branch has to wait, beyond what any merge needs.
fn into_problem(
    preview: &MergePreview,
    source: &str,
    target: &str,
    has_folder: bool,
) -> Option<String> {
    if !preview.conflicts.is_empty() {
        return Some(format!(
            "{} changed on both {source} and {target}. Update this branch from {target} first and resolve the conflicts here, then merge.",
            counted(&preview.conflicts)
        ));
    }
    (!has_folder && !preview.fast_forward).then(|| {
        format!(
            "This needs a merge commit on {target}, and no folder has {target} checked out. Switch a folder to {target}, or update this branch from {target} first."
        )
    })
}

fn source_of(state: &CheckoutState) -> Result<Source> {
    let oid = state.head.oid().ok_or(WriteError::UnbornBranch)?;
    Ok(Source {
        name: short(state).unwrap_or_else(|| oid[..10].to_owned()),
        oid: oid.to_owned(),
    })
}

/// Names the folder in a problem that is about another one than the user's.
fn in_folder<T>(root: &Path, result: Result<T>) -> Result<T> {
    result.map_err(|error| IntegrateError::Refused(format!("{}: {error}", shown_path(root))))
}

pub(super) fn move_ref(
    write: &CheckoutWrite,
    name: &str,
    new: &str,
    old: &str,
    note: &str,
) -> Result<()> {
    write
        .run([
            "update-ref",
            "--create-reflog",
            "-m",
            note,
            &format!("{HEADS}{name}"),
            new,
            old,
        ])?
        .checked("move the branch")?;
    Ok(())
}
