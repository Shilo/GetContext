//! What a command would destroy without a word, looked for before it starts:
//! files that Git ignores, edits that Git was told not to see, and files that
//! cannot be replaced, which make Git stop halfway.

use super::branches::{counted, lossy, names, nul_list};
use super::worktree_files::{deletable, native};
use super::write::{CheckoutState, WriteError, git_line, read_error, shown_path};
use super::{Git, background_command, run_bounded};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::time::Instant;

/// Enough for the index of a repository with more than a million files.
const INDEX_LIMIT: usize = 256 * 1024 * 1024;

/// Paths that differ between two trees.
#[derive(Default)]
pub(super) struct Changed {
    pub(super) all: BTreeSet<String>,
    pub(super) added: BTreeSet<String>,
}

impl Git {
    pub(super) fn changed(
        &self,
        state: &CheckoutState,
        from: &str,
        to: &str,
    ) -> Result<Changed, WriteError> {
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

    /// Ignored files at places where Git is about to create a file. Git would
    /// replace them silently, also a whole folder of them.
    pub(super) fn ignored_in_way(
        &self,
        state: &CheckoutState,
        added: &BTreeSet<String>,
    ) -> Result<BTreeSet<String>, WriteError> {
        let mut present = BTreeSet::new();
        let mut lost = BTreeSet::new();
        for path in added {
            for at in path
                .match_indices('/')
                .map(|(at, _)| at)
                .chain([path.len()])
            {
                match fs::symlink_metadata(native(&state.root, &path[..at])) {
                    Ok(metadata) if metadata.is_dir() && at < path.len() => {}
                    Ok(metadata) => {
                        present.insert(path[..at].to_owned());
                        if metadata.is_dir() {
                            lost.extend(self.untracked_below(state, path)?);
                        }
                        break;
                    }
                    Err(_) => break,
                }
            }
        }
        if !present.is_empty() {
            let output = self.user_read(
                state,
                ["check-ignore", "-z", "--stdin"],
                Some(nul_list(present.iter())),
            )?;
            lost.extend(names(&output.stdout));
        }
        Ok(lost)
    }

    /// Everything in a folder that is not in the index, ignored or not.
    fn untracked_below(
        &self,
        state: &CheckoutState,
        folder: &str,
    ) -> Result<BTreeSet<String>, WriteError> {
        let output = self.write_query(
            &state.root,
            [
                "--literal-pathspecs",
                "ls-files",
                "--others",
                "-z",
                "--",
                folder,
            ],
            Instant::now(),
        )?;
        Ok(names(&output.unwrap_or_default()))
    }

    /// Refuses when another program has one of these files open: Git would
    /// stop after it changed the ones before it.
    pub(super) fn replaceable<'a>(
        &self,
        state: &CheckoutState,
        paths: impl IntoIterator<Item = &'a String>,
    ) -> Result<(), WriteError> {
        for path in paths {
            let full = native(&state.root, path);
            if fs::symlink_metadata(&full).is_ok_and(|metadata| metadata.is_file())
                && let Err(error) = deletable(&full)
                && cfg!(windows)
            {
                let path = path.clone();
                match error.raw_os_error() {
                    // ERROR_SHARING_VIOLATION, ERROR_LOCK_VIOLATION
                    Some(32 | 33) => return Err(WriteError::FileOpen { path }),
                    // ERROR_ACCESS_DENIED
                    Some(5) => return Err(WriteError::FileDenied { path }),
                    _ => {}
                }
            }
        }
        Ok(())
    }

    /// Refuses when Git for Windows could not create one of these files, for
    /// the same reason.
    pub(super) fn paths_fit(
        &self,
        state: &CheckoutState,
        added: &BTreeSet<String>,
    ) -> Result<(), WriteError> {
        if !cfg!(windows) {
            return Ok(());
        }
        // Windows allows 259 characters, and 247 for a folder.
        let root = shown_path(&state.root).encode_utf16().count() + 1;
        let length = |path: &str| root + path.encode_utf16().count();
        let long = added.iter().any(|path| {
            length(path) >= 260
                || path
                    .rsplit_once('/')
                    .is_some_and(|(folder, _)| length(folder) >= 248)
        });
        if !long {
            return Ok(());
        }
        let allowed = self.write_query(
            &state.root,
            ["config", "--type=bool", "--get", "core.longpaths"],
            Instant::now(),
        )?;
        match allowed {
            Some(value) if git_line(&value) == b"true" => Ok(()),
            _ => Err(WriteError::PathTooLong),
        }
    }

    /// Files with local edits that Git does not report, because somebody set
    /// `git update-index --assume-unchanged` on them. Anything that resets the
    /// folder overwrites them. Git itself protects `--skip-worktree`.
    pub(super) fn hidden_edits(
        &self,
        state: &CheckoutState,
    ) -> Result<BTreeSet<String>, WriteError> {
        const LABEL: &str = "ls-files";
        let mut command = background_command(&self.executable, &state.root);
        command.args([LABEL, "--stage", "-v", "-z"]);
        let index = run_bounded(&mut command, LABEL, Instant::now(), INDEX_LIMIT, None)
            .and_then(|output| output.checked(LABEL, &state.root))
            .map_err(read_error)?;
        let mut edited = BTreeSet::new();
        let mut paths = Vec::new();
        let mut recorded = Vec::new();
        for record in index.split(|byte| *byte == 0) {
            // A lower-case letter marks the flag: `h 100644 <oid> 0<tab>path`.
            if !record.first().is_some_and(u8::is_ascii_lowercase) {
                continue;
            }
            let record = lossy(record);
            let Some((entry, path)) = record.split_once('\t') else {
                continue;
            };
            if !fs::symlink_metadata(native(&state.root, path))
                .is_ok_and(|metadata| metadata.is_file())
            {
                continue;
            }
            if path.contains(['\n', '"']) {
                // Git reads one plain path per line below.
                edited.insert(path.to_owned());
                continue;
            }
            recorded.push(entry.split(' ').nth(2).unwrap_or_default().to_owned());
            paths.push(path.to_owned());
        }
        if paths.is_empty() {
            return Ok(edited);
        }
        let output = self
            .user_read(
                state,
                ["hash-object", "--stdin-paths"],
                Some((paths.join("\n") + "\n").into_bytes()),
            )?
            .checked("read the files it was told to treat as unchanged")?;
        let actual = lossy(&output.stdout);
        let mut actual = actual.lines();
        for (path, recorded) in paths.into_iter().zip(recorded) {
            if actual.next() != Some(recorded.as_str()) {
                edited.insert(path);
            }
        }
        Ok(edited)
    }

    /// Whether this place of a branch, as `%(worktreepath)` gives it, is a bare
    /// repository. Its HEAD names a branch, but no folder has it checked out,
    /// and Git does not count it either.
    pub(super) fn bare_place(&self, path: &str) -> bool {
        let path = Path::new(path);
        match fs::symlink_metadata(path.join(".git")) {
            Ok(metadata) if metadata.is_dir() => self
                .write_query(path, ["rev-parse", "--is-bare-repository"], Instant::now())
                .is_ok_and(|answer| answer.is_some_and(|answer| git_line(&answer) == b"true")),
            Ok(_) => false,
            Err(_) => path.join("HEAD").is_file() && path.join("objects").is_dir(),
        }
    }
}

/// `action` completes "so ... would lose".
pub(super) fn hidden_message(files: &BTreeSet<String>, action: &str) -> String {
    let files: Vec<String> = files.iter().cloned().collect();
    format!(
        "{} changed here, but Git was told to treat it as unchanged (assume-unchanged), so {action} would lose your version. Nothing changed. Copy it somewhere else, then run git update-index --no-assume-unchanged on it in a terminal.",
        counted(&files)
    )
}
