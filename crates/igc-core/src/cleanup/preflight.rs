//! Protect the cleanup read boundary *before* Git can follow a registration
//! or refresh the mtime of a split index. A preflight is not a write proof.
use super::{FilesystemIssue, directory, git_pointer, volume};
use crate::repositories::read_pointer;
use std::fs;
use std::path::{Path, PathBuf};

const MAX_ENTRIES: usize = 16_384;
pub const REGISTRATION: &str = "A worktree registration is outside fixed local storage or could not be verified. The project was skipped.";
pub const INDEX: &str = "The Git index is shared or could not be checked without touching it.";

// Git may stat the path from every private gitdir file while producing
// worktree list --porcelain, including worktrees absent from the catalog.
pub fn registrations(common: &Path) -> Result<(), &'static str> {
    if !volume::local(common) || directory(common).is_err() {
        return Err(REGISTRATION);
    }
    let folder = common.join("worktrees");
    match directory(&folder) {
        Ok(_) => {}
        Err(FilesystemIssue::Missing) => return Ok(()),
        Err(_) => return Err(REGISTRATION),
    }
    for (i, entry) in fs::read_dir(folder).map_err(|_| REGISTRATION)?.enumerate() {
        let admin = entry.map_err(|_| REGISTRATION)?.path();
        if i >= MAX_ENTRIES || directory(&admin).is_err() {
            return Err(REGISTRATION);
        }
        let marker = read_pointer(&admin.join("gitdir"), "").ok_or(REGISTRATION)?;
        // Reject devices, relative pointers and network paths before even
        // querying metadata at the target. A missing local path stays visible.
        if !volume::local(&marker) || marker.file_name() != Some(".git".as_ref()) {
            return Err(REGISTRATION);
        }
        let parent = marker.parent().ok_or(REGISTRATION)?;
        match directory(parent) {
            Err(FilesystemIssue::Missing) => continue,
            Ok(_) if matches!(git_pointer(parent), Ok(_) | Err(FilesystemIssue::Missing)) => {}
            _ => return Err(REGISTRATION),
        }
    }
    Ok(())
}

/// Resolve just the conventional local layouts before a fresh branch lookup.
/// The normal repository reader independently verifies the checkout with Git.
pub fn checkout(root: &Path) -> Result<PathBuf, &'static str> {
    if !volume::local(root) || directory(root).is_err() {
        return Err(REGISTRATION);
    }
    let marker = root.join(".git");
    let admin = if directory(&marker).is_ok() {
        marker
    } else {
        let path = read_pointer(&marker, "gitdir: ").ok_or(REGISTRATION)?;
        if !volume::local(&path) || directory(&path).is_err() {
            return Err(REGISTRATION);
        }
        path
    };
    let common = match fs::symlink_metadata(admin.join("commondir")) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => admin,
        Ok(_)
            if read_pointer(&admin.join("commondir"), "").as_deref()
                == Some(Path::new("../..")) =>
        {
            admin
                .parent()
                .and_then(Path::parent)
                .ok_or(REGISTRATION)?
                .to_owned()
        }
        _ => return Err(REGISTRATION),
    };
    registrations(&common)?;
    common.canonicalize().map_err(|_| REGISTRATION)
}

/// Even --no-optional-locks cannot prevent Git from refreshing sharedindex.*.
/// Do not use rev-parse --shared-index-path to check, as that reads the index.
pub fn independent_index(admin: &Path) -> Result<(), &'static str> {
    if !volume::local(admin) || directory(admin).is_err() {
        return Err(INDEX);
    }
    for (i, entry) in fs::read_dir(admin).map_err(|_| INDEX)?.enumerate() {
        let entry = entry.map_err(|_| INDEX)?;
        let name = entry.file_name();
        if i >= MAX_ENTRIES
            || name
                .as_encoded_bytes()
                .get(..12)
                .is_some_and(|s| s.eq_ignore_ascii_case(b"sharedindex."))
            || name.eq_ignore_ascii_case("index")
                && !entry.file_type().is_ok_and(|kind| kind.is_file())
        {
            return Err(INDEX);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_unverifiable_pointers_before_target_io_and_keeps_missing_local_ones() {
        let dir = tempfile::tempdir().unwrap();
        let common = dir.path().join(".git");
        let admin = common.join("worktrees/checkout");
        fs::create_dir_all(&admin).unwrap();
        let pointer = admin.join("gitdir");
        fs::write(&pointer, "../ambiguous/.git\n").unwrap();
        assert_eq!(registrations(&common), Err(REGISTRATION));
        #[cfg(windows)]
        {
            fs::write(&pointer, r"\\invalid.invalid\project\checkout\.git").unwrap();
            assert_eq!(registrations(&common), Err(REGISTRATION));
        }
        fs::write(&pointer, dir.path().join("missing/.git").to_str().unwrap()).unwrap();
        registrations(&common).unwrap();
        independent_index(&admin).unwrap();
        fs::write(admin.join("sharedindex.abc"), "test").unwrap();
        assert_eq!(independent_index(&admin), Err(INDEX));
    }
}
