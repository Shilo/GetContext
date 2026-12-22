//! Parser for `git status --porcelain=v2 -z`.

use serde::Serialize;
use std::fmt;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Status {
    pub branch: Branch,
    pub stash_count: Option<u64>,
    pub entries: Vec<StatusEntry>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Branch {
    pub oid: Option<BranchOid>,
    pub head: Option<BranchHead>,
    pub upstream: Option<Vec<u8>>,
    /// Counts are absent when Git did not compute them (for example, a gone upstream).
    pub ahead_behind: Option<[u64; 2]>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BranchOid {
    Initial,
    Commit(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BranchHead {
    Detached,
    Named(Vec<u8>),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum StatusEntry {
    Ordinary { change: FileChange },
    RenamedOrCopied { change: FileChange, rename: Rename },
    Unmerged { conflict: Conflict },
    Untracked { path: Vec<u8> },
    Ignored { path: Vec<u8> },
}

impl StatusEntry {
    pub fn path(&self) -> &[u8] {
        match self {
            Self::Ordinary { change } | Self::RenamedOrCopied { change, .. } => &change.path,
            Self::Unmerged { conflict } => &conflict.path,
            Self::Untracked { path } | Self::Ignored { path } => path,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileChange {
    /// Paths and ref names are raw Git bytes. Paths are relative to the worktree root.
    pub path: Vec<u8>,
    pub index: ChangeCode,
    pub worktree: ChangeCode,
    pub submodule: Option<Submodule>,
    pub head_mode: u32,
    pub index_mode: u32,
    pub worktree_mode: u32,
    pub head_oid: String,
    pub index_oid: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Rename {
    pub kind: RenameKind,
    pub similarity: u8,
    pub source: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RenameKind {
    Rename,
    Copy,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Conflict {
    pub path: Vec<u8>,
    pub index: ChangeCode,
    pub worktree: ChangeCode,
    pub submodule: Option<Submodule>,
    pub base: IndexStage,
    pub ours: IndexStage,
    pub theirs: IndexStage,
    pub worktree_mode: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IndexStage {
    pub mode: u32,
    pub oid: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeCode {
    Unchanged,
    Modified,
    TypeChanged,
    Added,
    Deleted,
    Renamed,
    Copied,
    Unmerged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Submodule {
    pub commit_changed: bool,
    pub tracked_changes: bool,
    pub untracked_changes: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StatusParseError {
    pub offset: usize,
    pub reason: &'static str,
}

impl fmt::Display for StatusParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Git described this folder in a form the app does not know ({}, at byte {}).",
            self.reason, self.offset
        )
    }
}

impl std::error::Error for StatusParseError {}

/// Parses NUL-terminated porcelain v2, including the extra source-path record
/// for a rename or copy. Ignores unknown headers as Git's format requires.
pub fn parse_status(mut bytes: &[u8]) -> Result<Status, StatusParseError> {
    let mut status = Status::default();
    let mut offset = 0;
    while !bytes.is_empty() {
        let start = offset;
        let record = take_record(&mut bytes, &mut offset)?;
        let error = |reason| StatusParseError {
            offset: start,
            reason,
        };
        let (tag, body) = match record {
            [tag, b' ', body @ ..] => (*tag, body),
            _ => return Err(error("expected a record type followed by a space")),
        };
        let entry = match tag {
            b'#' => {
                parse_header(&mut status, body).map_err(error)?;
                continue;
            }
            b'1' => {
                let (prefix, path) = fields::<7>(body).map_err(error)?;
                StatusEntry::Ordinary {
                    change: file_change(prefix, path).map_err(error)?,
                }
            }
            b'2' => {
                let ([xy, sub, mh, mi, mw, hh, hi, score], path) =
                    fields::<8>(body).map_err(error)?;
                let change = file_change([xy, sub, mh, mi, mw, hh, hi], path).map_err(error)?;
                let (kind, similarity) = rename_score(score).map_err(error)?;
                let source_offset = offset;
                let source = take_record(&mut bytes, &mut offset)?;
                let source = valid_path(source).map_err(|reason| StatusParseError {
                    offset: source_offset,
                    reason,
                })?;
                StatusEntry::RenamedOrCopied {
                    change,
                    rename: Rename {
                        kind,
                        similarity,
                        source,
                    },
                }
            }
            b'u' => {
                let ([xy, sub, m1, m2, m3, mw, h1, h2, h3], path) =
                    fields::<9>(body).map_err(error)?;
                let conflict = (|| {
                    let (index, worktree) = change_codes(xy)?;
                    Ok(Conflict {
                        path: valid_path(path)?,
                        index,
                        worktree,
                        submodule: submodule(sub)?,
                        base: stage(m1, h1)?,
                        ours: stage(m2, h2)?,
                        theirs: stage(m3, h3)?,
                        worktree_mode: mode(mw)?,
                    })
                })()
                .map_err(error)?;
                StatusEntry::Unmerged { conflict }
            }
            b'?' => StatusEntry::Untracked {
                path: valid_path(body).map_err(error)?,
            },
            b'!' => StatusEntry::Ignored {
                path: valid_path(body).map_err(error)?,
            },
            _ => return Err(error("unknown status record type")),
        };
        status.entries.push(entry);
    }
    Ok(status)
}

fn take_record<'a>(bytes: &mut &'a [u8], offset: &mut usize) -> Result<&'a [u8], StatusParseError> {
    let Some(end) = bytes.iter().position(|byte| *byte == 0) else {
        return Err(StatusParseError {
            offset: *offset,
            reason: "missing NUL-terminated record",
        });
    };
    let record = &bytes[..end];
    *bytes = &bytes[end + 1..];
    *offset += end + 1;
    Ok(record)
}

fn fields<const N: usize>(bytes: &[u8]) -> Result<([&[u8]; N], &[u8]), &'static str> {
    // The last field is the whole path, including any leading spaces.
    let mut parts = bytes.splitn(N + 1, |byte| *byte == b' ');
    let mut prefix = [&[][..]; N];
    for field in &mut prefix {
        *field = parts
            .next()
            .filter(|value| !value.is_empty())
            .ok_or("missing status metadata")?;
    }
    let path = parts.next().ok_or("missing path")?;
    Ok((prefix, path))
}

fn parse_header(status: &mut Status, body: &[u8]) -> Result<(), &'static str> {
    let mut parts = body.splitn(2, |byte| *byte == b' ');
    let header = parts.next().unwrap_or_default();
    let value = parts.next().unwrap_or_default();
    match header {
        b"branch.oid" => {
            status.branch.oid = Some(match value {
                b"(initial)" => BranchOid::Initial,
                _ => BranchOid::Commit(oid(value)?),
            })
        }
        b"branch.head" => {
            status.branch.head = Some(match value {
                b"(detached)" => BranchHead::Detached,
                b"" => return Err("missing branch head"),
                _ => BranchHead::Named(value.to_vec()),
            })
        }
        b"branch.upstream" => {
            if value.is_empty() {
                return Err("missing upstream name");
            }
            status.branch.upstream = Some(value.to_vec());
        }
        b"branch.ab" => {
            let mut counts = value.splitn(2, |byte| *byte == b' ');
            let ahead = counts.next().unwrap_or_default();
            let behind = counts.next().ok_or("missing ahead/behind count")?;
            let ahead = ahead.strip_prefix(b"+").ok_or("missing ahead marker")?;
            let behind = behind.strip_prefix(b"-").ok_or("missing behind marker")?;
            status.branch.ahead_behind = match (ahead, behind) {
                (b"?", b"?") => None,
                _ => Some([decimal(ahead)?, decimal(behind)?]),
            };
        }
        b"stash" => status.stash_count = Some(decimal(value)?),
        _ => {}
    }
    Ok(())
}

fn file_change(
    [xy, sub, mh, mi, mw, hh, hi]: [&[u8]; 7],
    path: &[u8],
) -> Result<FileChange, &'static str> {
    let (index, worktree) = change_codes(xy)?;
    Ok(FileChange {
        path: valid_path(path)?,
        index,
        worktree,
        submodule: submodule(sub)?,
        head_mode: mode(mh)?,
        index_mode: mode(mi)?,
        worktree_mode: mode(mw)?,
        head_oid: oid(hh)?,
        index_oid: oid(hi)?,
    })
}

fn change_codes(bytes: &[u8]) -> Result<(ChangeCode, ChangeCode), &'static str> {
    let [index, worktree] = bytes else {
        return Err("invalid XY status");
    };
    let code = |byte| match byte {
        b'.' => Ok(ChangeCode::Unchanged),
        b'M' => Ok(ChangeCode::Modified),
        b'T' => Ok(ChangeCode::TypeChanged),
        b'A' => Ok(ChangeCode::Added),
        b'D' => Ok(ChangeCode::Deleted),
        b'R' => Ok(ChangeCode::Renamed),
        b'C' => Ok(ChangeCode::Copied),
        b'U' => Ok(ChangeCode::Unmerged),
        _ => Err("invalid change code"),
    };
    Ok((code(*index)?, code(*worktree)?))
}

fn submodule(bytes: &[u8]) -> Result<Option<Submodule>, &'static str> {
    match bytes {
        b"N..." => Ok(None),
        [
            b'S',
            commit @ (b'C' | b'.'),
            tracked @ (b'M' | b'.'),
            untracked @ (b'U' | b'.'),
        ] => Ok(Some(Submodule {
            commit_changed: *commit == b'C',
            tracked_changes: *tracked == b'M',
            untracked_changes: *untracked == b'U',
        })),
        _ => Err("invalid submodule state"),
    }
}

fn mode(bytes: &[u8]) -> Result<u32, &'static str> {
    if bytes.len() != 6 || !bytes.iter().all(|byte| matches!(byte, b'0'..=b'7')) {
        return Err("invalid file mode");
    }
    Ok(bytes
        .iter()
        .fold(0, |mode, byte| mode * 8 + u32::from(byte - b'0')))
}

fn oid(bytes: &[u8]) -> Result<String, &'static str> {
    if !matches!(bytes.len(), 40 | 64) || !bytes.iter().all(u8::is_ascii_hexdigit) {
        return Err("invalid object ID");
    }
    Ok(bytes.iter().map(|byte| char::from(*byte)).collect())
}

fn stage(mode_bytes: &[u8], oid_bytes: &[u8]) -> Result<IndexStage, &'static str> {
    Ok(IndexStage {
        mode: mode(mode_bytes)?,
        oid: oid(oid_bytes)?,
    })
}

fn rename_score(bytes: &[u8]) -> Result<(RenameKind, u8), &'static str> {
    let (kind, number) = match bytes {
        [b'R', number @ ..] => (RenameKind::Rename, number),
        [b'C', number @ ..] => (RenameKind::Copy, number),
        _ => return Err("invalid rename or copy type"),
    };
    let score = decimal(number)?;
    if score > 100 {
        return Err("invalid similarity score");
    }
    Ok((kind, score as u8))
}

fn decimal(bytes: &[u8]) -> Result<u64, &'static str> {
    if bytes.is_empty() || !bytes.iter().all(u8::is_ascii_digit) {
        return Err("invalid decimal field");
    }
    std::str::from_utf8(bytes)
        .ok()
        .and_then(|value| value.parse().ok())
        .ok_or("decimal field overflow")
}

fn valid_path(bytes: &[u8]) -> Result<Vec<u8>, &'static str> {
    if bytes.is_empty() {
        return Err("empty path");
    }
    Ok(bytes.to_vec())
}
