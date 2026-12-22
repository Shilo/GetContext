//! Read-only, breadth-first discovery of filesystem candidates for Git confirmation.

use std::collections::{HashSet, VecDeque};
use std::fmt;
use std::fs::{self, Metadata, OpenOptions};
use std::io::{self, Read};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

/// Bounds per scan, including scans of multiple parent folders.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ScanLimits {
    /// Deepest candidate to inspect. A supplied root has depth zero.
    pub max_depth: usize,
    /// Maximum combined number of supplied roots and directory entries examined.
    pub max_entries: usize,
}

impl Default for ScanLimits {
    fn default() -> Self {
        Self {
            max_depth: 12,
            max_entries: 100_000,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CandidateKind {
    /// A directory at `.git`.
    GitDirectory,
    /// A file at `.git` containing a syntactically valid gitdir pointer.
    GitFile,
    /// A directory with the filesystem markers of a bare repository.
    Bare,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DiscoveryIssue {
    Missing,
    Inaccessible(io::ErrorKind),
    NotDirectory,
    /// An explicitly requested root is or passes through a link or reparse point.
    SkippedLink,
    /// A `.git` marker is malformed, too large, or unsafe to open.
    BrokenGitMarker,
    NonUtf8Path,
}

impl fmt::Display for DiscoveryIssue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Missing => "This folder no longer exists.",
            Self::Inaccessible(io::ErrorKind::PermissionDenied) => {
                "Windows denied access to this folder."
            }
            Self::Inaccessible(_) => {
                "This folder could not be read. Check that its drive or network share is connected."
            }
            Self::NotDirectory => "This is not a folder.",
            Self::SkippedLink => {
                "This is a link to another folder. Add the folder it points to instead."
            }
            Self::BrokenGitMarker => {
                "The .git entry in this folder is damaged or not safe to open."
            }
            Self::NonUtf8Path => "The name of this folder contains characters the app can’t read.",
        })
    }
}

#[derive(Debug, Eq, PartialEq)]
pub enum DiscoveryEvent {
    Candidate {
        /// Canonical UTF-8 path, in ordinary drive or UNC form on Windows where safe.
        path: String,
        kind: CandidateKind,
    },
    Issue {
        path: PathBuf,
        issue: DiscoveryIssue,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScanOutcome {
    Complete,
    Cancelled,
    /// At least one directory could not be searched below the depth limit.
    DepthLimitReached,
    /// The entry budget was exhausted before the scan could finish.
    EntryLimitReached,
}

/// Scan one folder with the default limits. Return `Break(())` from `emit` to stop.
pub fn scan(root: &Path, emit: impl FnMut(DiscoveryEvent) -> ControlFlow<()>) -> ScanOutcome {
    scan_with_limits(&[root], ScanLimits::default(), || false, emit)
}

/// The real folder behind one the user picked, which may be a junction or
/// symbolic link, or lie below one. Folders found by scanning follow no links.
pub fn chosen_folder(folder: &Path) -> Result<String, DiscoveryIssue> {
    let absolute = std::path::absolute(folder).map_err(filesystem_issue)?;
    canonical_folder(&fs::canonicalize(absolute).map_err(filesystem_issue)?)
}

/// Whether the folder is a repository or checkout, judged by its markers.
/// Git is not asked. None means that the folder could not be checked.
pub fn holds_repository(folder: &Path) -> Option<bool> {
    match validate_directory_ancestry(folder).and_then(|()| classify(folder)) {
        Ok(kind) => Some(kind.is_some()),
        Err(DiscoveryIssue::Missing) => {
            let drive = folder.ancestors().filter(|path| path.has_root()).last()?;
            drive.is_dir().then_some(false)
        }
        Err(DiscoveryIssue::NotDirectory) => Some(false),
        Err(_) => None,
    }
}

/// Validate a user-selected root and return its canonical path spelling.
pub fn canonical_folder(root: &Path) -> Result<String, DiscoveryIssue> {
    let path = canonical_root(root)?;
    path.to_str()
        .map(normal_path)
        .ok_or(DiscoveryIssue::NonUtf8Path)
}

/// Scan folders breadth-first, sharing a budget and a canonical path set.
///
/// Filesystem errors are emitted as issues so other branches can still be
/// scanned. Gitfile contents are checked for syntax only. The scan never
/// accesses a gitfile's target. Git confirmation is required for every
/// candidate. Directory order within a level follows filesystem enumeration.
///
/// Both callbacks can stop the scan. `is_cancelled` also runs during scans
/// that emit no events. An in-flight filesystem operation runs to completion.
/// This read-only scan tolerates filesystem churn, but does not snapshot paths
/// or guarantee they still identify the same entries after inspection.
pub fn scan_with_limits(
    roots: &[impl AsRef<Path>],
    limits: ScanLimits,
    mut is_cancelled: impl FnMut() -> bool,
    mut emit: impl FnMut(DiscoveryEvent) -> ControlFlow<()>,
) -> ScanOutcome {
    let mut remaining = limits.max_entries;
    let mut depth_limited = false;
    let mut pending = VecDeque::new();
    let mut seen = HashSet::new();

    for root in roots {
        if is_cancelled() {
            return ScanOutcome::Cancelled;
        }
        if remaining == 0 {
            return ScanOutcome::EntryLimitReached;
        }
        remaining -= 1;
        let root = root.as_ref();
        match canonical_root(root) {
            Ok(path) => {
                if seen.insert(path.clone()) {
                    match inspect(&path, &mut emit) {
                        ControlFlow::Continue(true) if limits.max_depth > 0 => {
                            pending.push_back((path, 0));
                        }
                        ControlFlow::Continue(true) => depth_limited = true,
                        ControlFlow::Continue(_) => {}
                        ControlFlow::Break(()) => return ScanOutcome::Cancelled,
                    }
                }
            }
            Err(issue) if emit_issue(root, issue, &mut emit).is_break() => {
                return ScanOutcome::Cancelled;
            }
            Err(_) => {}
        }
    }

    while let Some((path, depth)) = pending.pop_front() {
        if is_cancelled() {
            return ScanOutcome::Cancelled;
        }
        // Recheck queued directories in case a checkout was moved or replaced.
        let mut entries = match validate_directory_ancestry(&path)
            .and_then(|()| fs::read_dir(&path).map_err(filesystem_issue))
        {
            Ok(entries) => entries,
            Err(issue) => {
                if emit_issue(&path, issue, &mut emit).is_break() {
                    return ScanOutcome::Cancelled;
                }
                continue;
            }
        };
        loop {
            if is_cancelled() {
                return ScanOutcome::Cancelled;
            }
            let Some(entry) = entries.next() else {
                break;
            };
            if remaining == 0 {
                return ScanOutcome::EntryLimitReached;
            }
            remaining -= 1;
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) => {
                    if emit_issue(&path, filesystem_issue(error), &mut emit).is_break() {
                        return ScanOutcome::Cancelled;
                    }
                    continue;
                }
            };
            if is_skipped_name(&entry.file_name()) {
                continue;
            }
            let child = entry.path();
            match entry.metadata() {
                Ok(metadata) if metadata.is_dir() && !is_link(&metadata) => {}
                Ok(_) => continue,
                Err(error) => {
                    if emit_issue(&child, filesystem_issue(error), &mut emit).is_break() {
                        return ScanOutcome::Cancelled;
                    }
                    continue;
                }
            }
            // A path under a canonical parent, built from an actual directory
            // entry name without following links, already has canonical spelling.
            if seen.insert(child.clone()) {
                match inspect(&child, &mut emit) {
                    ControlFlow::Continue(true) if depth + 1 < limits.max_depth => {
                        pending.push_back((child, depth + 1));
                    }
                    ControlFlow::Continue(true) => depth_limited = true,
                    ControlFlow::Continue(_) => {}
                    ControlFlow::Break(()) => return ScanOutcome::Cancelled,
                }
            }
        }
    }
    if depth_limited {
        ScanOutcome::DepthLimitReached
    } else {
        ScanOutcome::Complete
    }
}

/// True means the directory can be searched for deeper candidates.
fn inspect(
    path: &Path,
    emit: &mut impl FnMut(DiscoveryEvent) -> ControlFlow<()>,
) -> ControlFlow<(), bool> {
    match classify(path) {
        Ok(None) => ControlFlow::Continue(true),
        Ok(Some(kind)) => {
            let display_path = path.to_str().map(normal_path);
            match display_path {
                Some(path) => emit(DiscoveryEvent::Candidate { path, kind })?,
                None => emit_issue(path, DiscoveryIssue::NonUtf8Path, emit)?,
            }
            ControlFlow::Continue(false)
        }
        Err(issue) => {
            emit_issue(path, issue, emit)?;
            ControlFlow::Continue(false)
        }
    }
}

fn classify(path: &Path) -> Result<Option<CandidateKind>, DiscoveryIssue> {
    let marker = path.join(".git");
    match metadata_if_present(&marker)? {
        Some(metadata) if is_link(&metadata) => Err(DiscoveryIssue::BrokenGitMarker),
        Some(metadata) if metadata.is_dir() => Ok(Some(CandidateKind::GitDirectory)),
        Some(metadata) if metadata.is_file() => {
            check_gitfile(&marker)?;
            Ok(Some(CandidateKind::GitFile))
        }
        Some(_) => Err(DiscoveryIssue::BrokenGitMarker),
        None => {
            if has_marker(path, "HEAD", Metadata::is_file)?
                && has_marker(path, "objects", Metadata::is_dir)?
                && has_marker(path, "refs", Metadata::is_dir)?
            {
                Ok(Some(CandidateKind::Bare))
            } else {
                Ok(None)
            }
        }
    }
}

fn has_marker(
    path: &Path,
    name: &str,
    matches_type: impl FnOnce(&Metadata) -> bool,
) -> Result<bool, DiscoveryIssue> {
    Ok(metadata_if_present(&path.join(name))?
        .is_some_and(|metadata| !is_link(&metadata) && matches_type(&metadata)))
}

fn check_gitfile(path: &Path) -> Result<(), DiscoveryIssue> {
    const MAX_GITFILE_BYTES: u64 = 128 * 1024;
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let file = options.open(path).map_err(filesystem_issue)?;
    let metadata = file.metadata().map_err(filesystem_issue)?;
    if is_link(&metadata) || !metadata.is_file() || metadata.len() > MAX_GITFILE_BYTES {
        return Err(DiscoveryIssue::BrokenGitMarker);
    }
    let mut bytes = Vec::new();
    file.take(MAX_GITFILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(filesystem_issue)?;
    if bytes.len() as u64 > MAX_GITFILE_BYTES {
        return Err(DiscoveryIssue::BrokenGitMarker);
    }
    let target = std::str::from_utf8(&bytes)
        .ok()
        .and_then(|text| text.strip_prefix("gitdir: "))
        .map(|target| target.trim_end_matches(['\r', '\n']));
    match target {
        Some(target) if !target.is_empty() && !target.contains(['\0', '\r', '\n']) => Ok(()),
        _ => Err(DiscoveryIssue::BrokenGitMarker),
    }
}

fn canonical_root(root: &Path) -> Result<PathBuf, DiscoveryIssue> {
    let absolute = std::path::absolute(root).map_err(filesystem_issue)?;
    validate_directory_ancestry(&absolute)?;
    fs::canonicalize(absolute).map_err(filesystem_issue)
}

fn validate_directory_ancestry(absolute: &Path) -> Result<(), DiscoveryIssue> {
    // Check from the filesystem root down so symlink_metadata never needs to
    // traverse an already-observed symlink or reparse point.
    let ancestors: Vec<_> = absolute
        .ancestors()
        .filter(|path| path.has_root())
        .collect();
    for path in ancestors.into_iter().rev() {
        directory_metadata(path)?;
    }
    Ok(())
}

fn directory_metadata(path: &Path) -> Result<(), DiscoveryIssue> {
    let metadata = fs::symlink_metadata(path).map_err(filesystem_issue)?;
    if is_link(&metadata) {
        Err(DiscoveryIssue::SkippedLink)
    } else if metadata.is_dir() {
        Ok(())
    } else {
        Err(DiscoveryIssue::NotDirectory)
    }
}

fn metadata_if_present(path: &Path) -> Result<Option<Metadata>, DiscoveryIssue> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => Ok(Some(metadata)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(filesystem_issue(error)),
    }
}

fn filesystem_issue(error: io::Error) -> DiscoveryIssue {
    match error.kind() {
        io::ErrorKind::NotFound => DiscoveryIssue::Missing,
        io::ErrorKind::NotADirectory => DiscoveryIssue::NotDirectory,
        kind => DiscoveryIssue::Inaccessible(kind),
    }
}

fn emit_issue(
    path: &Path,
    issue: DiscoveryIssue,
    emit: &mut impl FnMut(DiscoveryEvent) -> ControlFlow<()>,
) -> ControlFlow<()> {
    emit(DiscoveryEvent::Issue {
        path: path.to_path_buf(),
        issue,
    })
}

#[cfg(windows)]
fn is_link(metadata: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
    metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

#[cfg(not(windows))]
fn is_link(metadata: &Metadata) -> bool {
    metadata.is_symlink()
}

#[cfg(windows)]
fn normal_path(path: &str) -> String {
    let Some(rest) = path.strip_prefix(r"\\?\") else {
        return path.to_owned();
    };
    // Keep verbatim spelling when normal Win32 parsing would change a name.
    if rest.split('\\').any(|component| {
        let stem = component.split('.').next().unwrap_or("").trim_end();
        let reserved_port = stem.get(..3).is_some_and(|prefix| {
            prefix.eq_ignore_ascii_case("COM") || prefix.eq_ignore_ascii_case("LPT")
        }) && matches!(
            stem.get(3..),
            Some("0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³")
        );
        component.ends_with(['.', ' '])
            || reserved_port
            || ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"]
                .iter()
                .any(|reserved| stem.eq_ignore_ascii_case(reserved))
    }) {
        return path.to_owned();
    }
    if let Some(unc) = rest.strip_prefix(r"UNC\") {
        format!(r"\\{unc}")
    } else if matches!(
        rest.as_bytes(),
        [b'A'..=b'Z' | b'a'..=b'z', b':', b'\\', ..]
    ) {
        rest.to_owned()
    } else {
        path.to_owned()
    }
}

#[cfg(not(windows))]
fn normal_path(path: &str) -> String {
    path.to_owned()
}

fn is_skipped_name(name: &std::ffi::OsStr) -> bool {
    #[cfg(windows)]
    if name
        .to_string_lossy()
        .to_ascii_lowercase()
        .starts_with(crate::git::clone::STAGING_PREFIX)
    {
        return true;
    }
    let matches = |skipped: &str| {
        if cfg!(windows) {
            name.eq_ignore_ascii_case(skipped)
        } else {
            name == skipped
        }
    };
    [
        ".git",
        "node_modules",
        "target",
        ".venv",
        "venv",
        "__pycache__",
        ".tox",
        ".mypy_cache",
        ".pytest_cache",
        "build",
        "dist",
        "out",
        "bin",
        "obj",
        ".next",
        ".nuxt",
        ".svelte-kit",
        ".turbo",
        ".cache",
        ".gradle",
        ".idea",
        ".vs",
        ".vscode",
        "Library",
        "Temp",
        "Logs",
        "DerivedData",
        "Pods",
        ".godot",
        ".import",
        "vendor",
        "packages",
        ".pnpm-store",
        ".yarn",
        "coverage",
        ".terraform",
        "site-packages",
        ".angular",
        "$RECYCLE.BIN",
        "System Volume Information",
    ]
    .into_iter()
    .any(matches)
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn a_picked_junction_leads_to_the_real_folder_and_links_below_stay_skipped() {
        let temp = tempfile::tempdir().unwrap();
        let real = temp.path().join("drive").join("projects");
        fs::create_dir_all(real.join("repo/.git")).unwrap();
        let link = temp.path().join("projects");
        let junction = |link: &Path, target: &Path| {
            assert!(
                std::process::Command::new("cmd")
                    .args(["/D", "/C", "mklink", "/J"])
                    .args([link, target])
                    .stdout(std::process::Stdio::null())
                    .status()
                    .unwrap()
                    .success()
            );
        };
        junction(&link, &real);
        junction(&real.join("again"), &real.join("repo"));

        let root = chosen_folder(&link).unwrap();
        assert_eq!(root, canonical_folder(&real).unwrap());
        assert_eq!(
            chosen_folder(&link.join("repo")).unwrap(),
            canonical_folder(&real.join("repo")).unwrap()
        );
        let mut found = Vec::new();
        let outcome = scan(Path::new(&root), |event| {
            found.push(event);
            ControlFlow::Continue(())
        });
        assert_eq!(outcome, ScanOutcome::Complete);
        assert_eq!(found.len(), 1, "{found:?}");
        // The app's own checks still refuse a link.
        assert_eq!(canonical_folder(&link), Err(DiscoveryIssue::SkippedLink));

        assert_eq!(holds_repository(&real.join("repo")), Some(true));
        assert_eq!(holds_repository(&real), Some(false));
        assert_eq!(holds_repository(&real.join("gone")), Some(false));
        assert_eq!(
            chosen_folder(&real.join("gone")),
            Err(DiscoveryIssue::Missing)
        );
        fs::remove_dir(real.join("again")).unwrap();
        fs::remove_dir(link).unwrap();
    }

    #[test]
    fn renders_windows_drive_and_unc_paths_without_changing_their_meaning() {
        assert_eq!(normal_path(r"\\?\C:\repos\café"), r"C:\repos\café");
        assert_eq!(
            normal_path(r"\\?\UNC\host\share\café"),
            r"\\host\share\café"
        );
        for path in [
            r"\\?\Volume{00000000-0000-0000-0000-000000000000}\repos",
            r"\\?\C:\repos\trailing.",
            r"\\?\C:\repos\NUL.txt",
        ] {
            assert_eq!(normal_path(path), path);
        }
    }
}
