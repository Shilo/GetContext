use serde::Serialize;
use std::ffi::OsString;
use std::path::PathBuf;

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Registration {
    pub path: PathBuf,
    pub head: Option<String>,
    /// Full ref name in Git's native bytes. Absent for detached HEAD.
    pub branch: Option<Vec<u8>>,
    pub main: bool,
    pub bare: bool,
    pub locked: bool,
    pub prunable: bool,
}

#[derive(Debug, Eq, PartialEq)]
pub struct RegistrationParseError {
    pub record: usize,
}

impl std::fmt::Display for RegistrationParseError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "Git listed the worktrees in a form the app does not know (entry {}).",
            self.record
        )
    }
}

impl std::error::Error for RegistrationParseError {}

/// Parse one guarded `git worktree list --porcelain -z` response. The first
/// record is the main checkout. Accepting a truncated list could mislabel a
/// registered directory as unmatched, so malformed responses fail as a unit.
pub fn parse_registrations(mut bytes: &[u8]) -> Result<Vec<Registration>, RegistrationParseError> {
    let mut registrations = Vec::new();
    while !bytes.is_empty() {
        let error = || RegistrationParseError {
            record: registrations.len() + 1,
        };
        let path = record(&mut bytes)
            .and_then(|line| line.strip_prefix(b"worktree "))
            .and_then(native_path)
            .filter(|path| path.is_absolute())
            .ok_or_else(error)?;
        let mut result = Registration {
            path,
            head: None,
            branch: None,
            main: registrations.is_empty(),
            bare: false,
            locked: false,
            prunable: false,
        };
        let mut detached = false;
        loop {
            match record(&mut bytes).ok_or_else(error)? {
                b"" => break,
                b"bare" if !result.bare => result.bare = true,
                b"detached" if !detached => detached = true,
                b"locked" | [b'l', b'o', b'c', b'k', b'e', b'd', b' ', ..] if !result.locked => {
                    result.locked = true;
                }
                b"prunable" | [b'p', b'r', b'u', b'n', b'a', b'b', b'l', b'e', b' ', ..]
                    if !result.prunable =>
                {
                    result.prunable = true
                }
                line if line.starts_with(b"HEAD ") && result.head.is_none() => {
                    let oid = &line[5..];
                    if !valid_oid(oid) {
                        return Err(error());
                    }
                    result.head = Some(String::from_utf8_lossy(oid).into_owned());
                }
                line if line.starts_with(b"branch refs/heads/")
                    && result.branch.is_none()
                    && line.len() > b"branch refs/heads/".len() =>
                {
                    result.branch = Some(line[7..].to_vec());
                }
                _ => return Err(error()),
            }
        }
        if (result.bare
            && (!result.main || result.head.is_some() || result.branch.is_some() || detached))
            || (!result.bare && (result.head.is_none() || result.branch.is_some() == detached))
        {
            return Err(error());
        }
        registrations.push(result);
    }
    if registrations.is_empty() {
        return Err(RegistrationParseError { record: 1 });
    }
    Ok(registrations)
}

pub(super) fn valid_oid(oid: &[u8]) -> bool {
    matches!(oid.len(), 40 | 64)
        && oid
            .iter()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

fn record<'a>(bytes: &mut &'a [u8]) -> Option<&'a [u8]> {
    let end = bytes.iter().position(|byte| *byte == 0)?;
    let (line, rest) = bytes.split_at(end);
    *bytes = &rest[1..];
    Some(line)
}

fn native_path(bytes: &[u8]) -> Option<PathBuf> {
    #[cfg(unix)]
    let value = {
        use std::os::unix::ffi::OsStringExt;
        OsString::from_vec(bytes.to_vec())
    };
    #[cfg(not(unix))]
    let value = OsString::from(std::str::from_utf8(bytes).ok()?);
    Some(value.into())
}
