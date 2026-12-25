//! The versions of many files with local edits, read together. A patch takes
//! several Git processes for each file, which is minutes for thousands.

use super::*;
use std::collections::{HashMap, HashSet};

/// Hashing a larger file would keep the others waiting.
const HASHED_FILE_LIMIT: u64 = 32 * 1024 * 1024;
const CONVERSIONS: [&str; 6] = [
    "filter",
    "text",
    "crlf",
    "eol",
    "ident",
    "working-tree-encoding",
];

/// A file with local edits, as Git status lists it.
#[derive(Debug, Clone, Copy)]
pub struct LocalFile<'a> {
    pub path: &'a [u8],
    pub old_path: Option<&'a [u8]>,
    pub untracked: bool,
}

impl Git {
    /// The identity `base_patch` gives each of these files, or `local_patch`
    /// for an untracked one. None for a file that has none there, that is too
    /// large to hash with others, or whose rename Git pairs in another way.
    pub fn local_identities(
        &self,
        cwd: &Path,
        before: Option<&str>,
        files: &[LocalFile<'_>],
    ) -> Result<Vec<Option<ReviewIdentity>>> {
        if files.is_empty() {
            return Ok(Vec::new());
        }
        let review = Review::new(self, cwd)?;
        let root = review.worktree_root()?;
        let review = Review {
            cwd: &root,
            ..review
        };
        // Alone, a file never pairs up as a rename, so neither does it here.
        let read = |renames: bool| {
            let wanted = files
                .iter()
                .any(|file| !file.untracked && file.old_path.is_some() == renames);
            if wanted {
                review.local_changes(before, renames)
            } else {
                Ok(HashMap::new())
            }
        };
        let (plain, renamed) = (read(false)?, read(true)?);
        let changes: Vec<Option<ReviewChange>> = files
            .iter()
            .map(|file| {
                if file.untracked {
                    return review.untracked_change(file.path);
                }
                let Some(old) = file.old_path else {
                    return plain.get(file.path).cloned();
                };
                renamed
                    .get(file.path)
                    .filter(|change| change.old_path.as_deref().is_none_or(|from| from == old))
                    .cloned()
            })
            .collect();

        let unhashed: Vec<usize> = (0..files.len())
            .filter(|index| {
                changes[*index].as_ref().is_some_and(|change| {
                    change.after.as_ref().is_some_and(|side| {
                        side.oid.is_none() && matches!(side.mode, 0o100644 | 0o100755)
                    })
                })
            })
            .filter(|index| {
                open_worktree_file(&root, files[*index].path)
                    .is_ok_and(|file| file.is_some_and(|file| file.fits(HASHED_FILE_LIMIT)))
            })
            .collect();
        let review = Review {
            started: Instant::now(),
            ..review
        };
        let chosen: Vec<LocalFile> = unhashed.iter().map(|index| files[*index]).collect();
        let mut hashes = vec![None; files.len()];
        for (index, hash) in unhashed.into_iter().zip(review.worktree_oids(&chosen)?) {
            hashes[index] = hash;
        }
        Ok(changes
            .into_iter()
            .zip(hashes)
            .map(|(change, hash)| change?.identity_with_worktree_oid(hash.as_deref()))
            .collect())
    }
}

impl WorktreeFile {
    fn fits(&self, limit: u64) -> bool {
        self.original.len() <= limit
    }
}

/// How a file becomes its blob, and which object ID that gives.
enum Hashing {
    Converted,
    Raw,
    Unknown,
}

impl Review<'_> {
    /// Everything that differs between `before` and the worktree, by path.
    fn local_changes(
        &self,
        before: Option<&str>,
        renames: bool,
    ) -> Result<HashMap<Vec<u8>, ReviewChange>> {
        let mut command = self.command();
        command.arg("diff-index");
        diff_options(&mut command);
        if !renames {
            command.arg("--no-renames");
        }
        self.git
            .disable_status_filters(self.cwd, self.started, &mut command)?;
        command.arg(self.base_tree(before)?).arg("--");
        let bytes = self.output(&mut command, "diff-index", LIST_LIMIT)?;
        Ok(parse_raw(&bytes, false)?
            .0
            .into_iter()
            .map(|change| (change.path.clone(), change))
            .collect())
    }

    fn untracked_change(&self, path: &[u8]) -> Option<ReviewChange> {
        let file = open_worktree_file(self.cwd, path).ok()??;
        Some(ReviewChange {
            path: path.to_vec(),
            old_path: None,
            kind: ReviewChangeKind::Added,
            similarity: None,
            before: None,
            after: Some(ReviewSide {
                oid: None,
                mode: self.untracked_mode(&file.file).ok()?,
            }),
        })
    }

    /// The object ID `git add` would give each file, without storing one.
    fn worktree_oids(&self, files: &[LocalFile<'_>]) -> Result<Vec<Option<String>>> {
        if files.is_empty() {
            return Ok(Vec::new());
        }
        let attributes = self.conversions(files, false)?;
        // hash-object does not load the index, so it would miss attributes
        // from a .gitattributes file that exists only there.
        let without_index = self.conversions(files, true)?;
        let kept = self.kept_line_endings(files)?;
        let mut external = HashMap::new();
        let mut plan = Vec::with_capacity(files.len());
        for (index, file) in files.iter().enumerate() {
            let set = &attributes[index];
            let driver = &set[0];
            if !external.contains_key(driver) {
                external.insert(driver.clone(), self.has_external_clean_conversion(driver)?);
            }
            // Git reports a failed re-encoding for the whole run only, and
            // still prints a hash.
            let encoded = !matches!(set[5].as_slice(), b"unspecified" | b"unset");
            plan.push(
                if external[driver] || encoded || *set != without_index[index] {
                    Hashing::Unknown
                } else if kept.contains(file.path) {
                    Hashing::Raw
                } else {
                    Hashing::Converted
                },
            );
        }
        let mut oids = vec![None; files.len()];
        for converted in [true, false] {
            let group: Vec<usize> = (0..files.len())
                .filter(|index| match plan[*index] {
                    Hashing::Converted => converted,
                    Hashing::Raw => !converted,
                    Hashing::Unknown => false,
                })
                .collect();
            let paths: Vec<&[u8]> = group.iter().map(|index| files[*index].path).collect();
            for (index, oid) in group.into_iter().zip(self.hash_paths(&paths, converted)?) {
                oids[index] = oid;
            }
        }
        Ok(oids)
    }

    /// The attributes that decide a file's conversion, in the order of CONVERSIONS.
    fn conversions(
        &self,
        files: &[LocalFile<'_>],
        without_index: bool,
    ) -> Result<Vec<Vec<Vec<u8>>>> {
        let mut input = Vec::new();
        for file in files {
            input.extend_from_slice(file.path);
            input.push(b'\0');
        }
        let mut command = self.command();
        command
            .args(["check-attr", "--stdin", "-z"])
            .args(CONVERSIONS);
        if without_index {
            command.env("GIT_INDEX_FILE", "");
        }
        let output = run_bounded(
            &mut command,
            "check-attr",
            self.started,
            LIST_LIMIT,
            Some(input),
        )?
        .checked("check-attr", self.cwd)?;
        let fields = records(&output, b'\0', "check-attr")?;
        let rows: Vec<_> = fields.chunks(3 * CONVERSIONS.len()).collect();
        if rows.len() != files.len() {
            return Err(ReviewError::UnexpectedOutput("check-attr"));
        }
        rows.iter()
            .zip(files)
            .map(|(row, file)| {
                let values: Vec<Vec<u8>> = row
                    .chunks(3)
                    .zip(CONVERSIONS)
                    .filter_map(|(field, name)| match field {
                        [path, attribute, value]
                            if *path == file.path && *attribute == name.as_bytes() =>
                        {
                            Some(value.to_vec())
                        }
                        _ => None,
                    })
                    .collect();
                if values.len() == CONVERSIONS.len() {
                    Ok(values)
                } else {
                    Err(ReviewError::UnexpectedOutput("check-attr"))
                }
            })
            .collect()
    }

    /// Tracked files whose CRLF line endings Git would keep: in automatic mode
    /// it converts nothing once the indexed version has them.
    fn kept_line_endings(&self, files: &[LocalFile<'_>]) -> Result<HashSet<Vec<u8>>> {
        let mut kept = HashSet::new();
        let mut tracked = files.iter().filter(|file| !file.untracked).peekable();
        while tracked.peek().is_some() {
            let mut command = self.command();
            command.args([
                "--literal-pathspecs",
                "ls-files",
                "--eol",
                "--full-name",
                "-z",
                "--",
            ]);
            let mut length = 0;
            while let Some(file) = tracked.next_if(|file| {
                length == 0 || length + file.path.len() < crate::git::branches::ARGUMENT_LIMIT
            }) {
                length += file.path.len() + 3;
                command.arg(git_path(file.path)?);
            }
            let bytes = self.output(&mut command, "ls-files", LIST_LIMIT)?;
            for row in records(&bytes, b'\0', "ls-files")? {
                let (info, path) = split_at(row, b'\t', "ls-files")?;
                let info = String::from_utf8_lossy(info);
                let Some((endings, attributes)) = info.split_once("attr/") else {
                    return Err(ReviewError::UnexpectedOutput("ls-files"));
                };
                let automatic = attributes.trim().is_empty() || attributes.starts_with("text=auto");
                if automatic && (endings.starts_with("i/crlf") || endings.starts_with("i/mixed")) {
                    kept.insert(path.to_vec());
                }
            }
        }
        Ok(kept)
    }

    /// Git stops at the first file it cannot read: that one gets None.
    fn hash_paths(&self, paths: &[&[u8]], converted: bool) -> Result<Vec<Option<String>>> {
        let mut oids = Vec::with_capacity(paths.len());
        while oids.len() < paths.len() {
            let rest = &paths[oids.len()..];
            let mut command = self.command();
            command.args(["hash-object", "--stdin-paths"]);
            if converted {
                self.git
                    .disable_status_filters(self.cwd, self.started, &mut command)?;
            } else {
                command.arg("--no-filters");
            }
            let output = run_bounded(
                &mut command,
                "hash-object",
                self.started,
                rest.len() * 65,
                Some(stdin_paths(rest.iter().copied())),
            )?;
            for line in output.stdout.split(|byte| *byte == b'\n') {
                if !line.is_empty() {
                    oids.push(Some(oid(line)?));
                }
            }
            if output.status.success() {
                // A conversion that failed says so and still prints a hash.
                if !output.stderr.is_empty() {
                    return Ok(vec![None; paths.len()]);
                }
                break;
            }
            oids.push(None);
        }
        if oids.len() != paths.len() {
            return Err(ReviewError::UnexpectedOutput("hash-object"));
        }
        Ok(oids)
    }
}
