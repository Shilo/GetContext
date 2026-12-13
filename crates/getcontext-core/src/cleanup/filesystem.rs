use super::{
    Artifact, BuildKind, CheckoutEvidence, FilesystemIssue, GitPath, Reason, ScanOutcome, Size,
    Tool,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, Metadata};
use std::io;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

const MAX_WALK_DEPTH: usize = 128;

pub(super) struct Budget<'a> {
    pub remaining: usize,
    pub started: Instant,
    pub duration: Duration,
    pub is_cancelled: &'a dyn Fn() -> bool,
}

impl Budget<'_> {
    pub fn check(&self) -> Result<(), ScanOutcome> {
        if (self.is_cancelled)() {
            Err(ScanOutcome::Cancelled)
        } else if self.started.elapsed() >= self.duration {
            Err(ScanOutcome::TimeLimit)
        } else {
            Ok(())
        }
    }

    pub fn consume(&mut self) -> Result<(), ScanOutcome> {
        self.check()?;
        self.remaining = self
            .remaining
            .checked_sub(1)
            .ok_or(ScanOutcome::EntryLimit)?;
        Ok(())
    }
}

pub(super) struct WalkReport {
    pub size: Size,
    pub latest: Option<SystemTime>,
    pub outcome: Result<(), ScanOutcome>,
    pub artifacts: Vec<Candidate>,
    pub tracked_inputs: BTreeSet<PathBuf>,
    pub all_files_accounted_for: bool,
}

pub(super) struct Candidate {
    kind: BuildKind,
    size: Size,
    verified_files: usize,
}

impl Candidate {
    pub fn finish(
        self,
        evidence: Option<&CheckoutEvidence>,
        tracked_inputs: &BTreeSet<PathBuf>,
        shared: &BTreeSet<Reason>,
    ) -> Artifact {
        let directory = self.kind.directory();
        let mut reasons = shared.clone();
        if let Some(evidence) = evidence {
            let mut manifests = evidence
                .manifests
                .iter()
                .filter(|manifest| manifest.kind == self.kind);
            if !manifests.next().is_some_and(|manifest| {
                self.verified_files != 0 && self.verified_files == manifest.generated_files.len()
            }) || manifests.next().is_some()
            {
                reasons.insert(Reason::BuildManifestUnverified);
            }
            if !self.kind.required_inputs().iter().all(|name| {
                let path = Path::new(name);
                tracked_inputs.contains(path) && !evidence.changed_paths.contains(path)
            }) {
                reasons.insert(Reason::BuildInputsUnverified);
            }
            if self.verified_files as u64 != self.size.files
                || evidence
                    .paths
                    .iter()
                    .any(|(path, kind)| *kind != GitPath::Ignored && within_build(path, directory))
                || evidence
                    .changed_paths
                    .iter()
                    .any(|path| within_build(path, directory))
            {
                reasons.insert(Reason::ArtifactPathsUnverified);
            }
        } else {
            reasons.insert(Reason::BuildManifestUnverified);
        }
        Artifact {
            kind: self.kind,
            directory: directory.to_owned(),
            eligible: reasons.is_empty(),
            reasons,
            size: self.size,
        }
    }
}

fn within_build(path: &Path, directory: &Path) -> bool {
    path.components().next().is_some_and(|part| {
        #[cfg(windows)]
        return part.as_os_str().eq_ignore_ascii_case(directory.as_os_str());
        #[cfg(not(windows))]
        return part.as_os_str() == directory.as_os_str();
    })
}

pub(super) fn walk(
    root: &Path,
    evidence: Option<&CheckoutEvidence>,
    registered: bool,
    max_depth: usize,
    budget: &mut Budget<'_>,
) -> WalkReport {
    let mut walker = Walker {
        root,
        evidence,
        registered,
        max_depth: max_depth.min(MAX_WALK_DEPTH),
        budget,
        size: Size::default(),
        latest: None,
        artifacts: BTreeMap::new(),
        tracked_inputs: BTreeSet::new(),
        tracked_seen: 0,
        all_files_accounted_for: true,
    };
    let outcome = walker
        .visit(root, 0, None)
        .and_then(|()| walker.budget.check());
    if outcome.is_err() {
        walker.size.issues.insert(FilesystemIssue::Interrupted);
        for candidate in walker.artifacts.values_mut() {
            candidate.size.issues.insert(FilesystemIssue::Interrupted);
        }
    }
    walker.size.complete = walker.size.issues.is_empty();
    for candidate in walker.artifacts.values_mut() {
        candidate.size.complete = candidate.size.issues.is_empty();
    }
    if let Some(evidence) = evidence
        && evidence.changed_paths.is_empty()
        && walker.tracked_seen
            != evidence
                .paths
                .values()
                .filter(|kind| **kind == GitPath::Tracked)
                .count()
    {
        walker.all_files_accounted_for = false;
    }
    WalkReport {
        size: walker.size,
        latest: walker.latest,
        artifacts: walker.artifacts.into_values().collect(),
        tracked_inputs: walker.tracked_inputs,
        all_files_accounted_for: walker.all_files_accounted_for,
        outcome,
    }
}

struct Walker<'a, 'b> {
    root: &'a Path,
    evidence: Option<&'a CheckoutEvidence>,
    registered: bool,
    max_depth: usize,
    budget: &'a mut Budget<'b>,
    size: Size,
    latest: Option<SystemTime>,
    artifacts: BTreeMap<BuildKind, Candidate>,
    tracked_inputs: BTreeSet<PathBuf>,
    tracked_seen: usize,
    all_files_accounted_for: bool,
}

impl Walker<'_, '_> {
    fn issue(&mut self, issue: FilesystemIssue, artifact: Option<BuildKind>) {
        self.size.issues.insert(issue);
        if let Some(kind) = artifact {
            self.artifacts
                .get_mut(&kind)
                .unwrap()
                .size
                .issues
                .insert(issue);
        }
    }

    fn visit(
        &mut self,
        path: &Path,
        depth: usize,
        artifact: Option<BuildKind>,
    ) -> Result<(), ScanOutcome> {
        self.budget.check()?;
        let before = match checked_directory(path) {
            Ok(metadata) => metadata,
            Err(issue) => {
                self.issue(issue, artifact);
                return Ok(());
            }
        };
        self.observe_timestamp(&before, artifact);
        if depth >= self.max_depth {
            self.issue(FilesystemIssue::DepthLimit, artifact);
            return Ok(());
        }
        let detect_nested = depth != 0;
        let detect_bare = detect_nested || !self.registered;
        if detect_bare && self.has_git_marker(path, artifact, detect_nested) {
            return Ok(());
        }
        let git_pointer = (depth == 0 && self.registered)
            .then(|| self.git_pointer(path))
            .flatten();
        match fs::read_dir(path) {
            Ok(entries) => {
                for entry in entries {
                    self.budget.consume()?;
                    match entry {
                        Ok(entry) => self.visit_entry(&entry, depth, artifact)?,
                        Err(error) => self.issue(io_issue(error), artifact),
                    }
                }
            }
            Err(error) => self.issue(io_issue(error), artifact),
        }
        match checked_directory(path) {
            Ok(after) if same_metadata(&before, &after) => {}
            _ => self.issue(FilesystemIssue::ChangedDuringScan, artifact),
        }
        if let Some(before) = git_pointer {
            match self.git_pointer(path) {
                Some(after) if before.len() == after.len() && same_metadata(&before, &after) => {}
                _ => self.issue(FilesystemIssue::ChangedDuringScan, artifact),
            }
        }
        Ok(())
    }

    fn visit_entry(
        &mut self,
        entry: &fs::DirEntry,
        depth: usize,
        artifact: Option<BuildKind>,
    ) -> Result<(), ScanOutcome> {
        let path = entry.path();
        let metadata = match entry.metadata() {
            Ok(metadata) => metadata,
            Err(error) => {
                self.issue(io_issue(error), artifact);
                return Ok(());
            }
        };
        if reparse(&metadata) {
            self.issue(FilesystemIssue::ReparsePoint, artifact);
            return Ok(());
        }
        if entry.file_name().eq_ignore_ascii_case(".git") {
            // Exclude the linked checkout's administrative pointer from sizing.
            if depth != 0 || !self.registered || !metadata.is_file() {
                self.issue(FilesystemIssue::NestedRepository, artifact);
            }
            return Ok(());
        }
        if metadata.is_dir() {
            let artifact = if depth == 0 && self.registered {
                self.start_artifact(&entry.file_name())
            } else {
                artifact
            };
            self.visit(&path, depth + 1, artifact)?;
        } else if metadata.is_file() {
            self.observe_timestamp(&metadata, artifact);
            self.record_file(&path, &metadata, artifact);
        } else {
            self.issue(FilesystemIssue::UnexpectedType, artifact);
        }
        Ok(())
    }

    fn start_artifact(&mut self, name: &std::ffi::OsStr) -> Option<BuildKind> {
        let kind = BuildKind::ALL
            .into_iter()
            .find(|kind| kind.directory().as_os_str() == name)?;
        self.artifacts.insert(
            kind,
            Candidate {
                kind,
                size: Size::default(),
                verified_files: 0,
            },
        );
        Some(kind)
    }

    fn has_git_marker(
        &mut self,
        path: &Path,
        artifact: Option<BuildKind>,
        detect_nested: bool,
    ) -> bool {
        let marker = detect_nested && self.marker_exists(&path.join(".git"), artifact);
        let bare = !marker
            && self.marker_exists(&path.join("HEAD"), artifact)
            && self.marker_exists(&path.join("objects"), artifact);
        if marker || bare {
            self.issue(FilesystemIssue::NestedRepository, artifact);
        }
        marker || bare
    }

    fn git_pointer(&mut self, path: &Path) -> Option<Metadata> {
        match git_pointer(path) {
            Ok(metadata) => Some(metadata),
            Err(issue) => {
                self.issue(issue, None);
                None
            }
        }
    }

    fn marker_exists(&mut self, path: &Path, artifact: Option<BuildKind>) -> bool {
        match fs::symlink_metadata(path) {
            Ok(metadata) => {
                if reparse(&metadata) {
                    self.issue(FilesystemIssue::ReparsePoint, artifact);
                }
                true
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => false,
            Err(error) => {
                self.issue(io_issue(error), artifact);
                true
            }
        }
    }

    fn observe_timestamp(&mut self, metadata: &Metadata, artifact: Option<BuildKind>) {
        match metadata.modified() {
            Ok(time) => self.latest = self.latest.max(Some(time)),
            Err(_) => self.issue(FilesystemIssue::TimestampUnavailable, artifact),
        }
    }

    fn record_file(&mut self, path: &Path, metadata: &Metadata, artifact: Option<BuildKind>) {
        add_file(&mut self.size, metadata);
        if let Some(kind) = artifact {
            add_file(&mut self.artifacts.get_mut(&kind).unwrap().size, metadata);
        }
        let Some(evidence) = self.evidence else {
            return;
        };
        let relative = path
            .strip_prefix(self.root)
            .expect("entry is under scan root");
        let classification = evidence.paths.get(relative);
        self.all_files_accounted_for &= classification.is_some();
        if classification == Some(&GitPath::Tracked) {
            self.tracked_seen += 1;
        }
        if let Some(kind) = artifact {
            let candidate = self.artifacts.get_mut(&kind).unwrap();
            if classification == Some(&GitPath::Ignored)
                && evidence.manifests.iter().any(|manifest| {
                    manifest.kind == kind
                        && manifest.generated_files.get(relative).is_some_and(|stamp| {
                            stamp.logical_bytes == metadata.len()
                                && metadata.modified().ok() == Some(stamp.modified)
                        })
                })
            {
                candidate.verified_files += 1;
            }
        } else if classification == Some(&GitPath::Tracked)
            && BuildKind::ALL.iter().any(|kind| {
                kind.required_inputs()
                    .iter()
                    .any(|input| relative == Path::new(input))
            })
        {
            self.tracked_inputs.insert(relative.to_owned());
        }
    }
}

fn add_file(size: &mut Size, metadata: &Metadata) {
    size.files += 1;
    size.logical_bytes = size.logical_bytes.saturating_add(metadata.len());
}

pub(super) fn tool_checkouts(
    root: &Path,
    tool: Tool,
    budget: &mut Budget<'_>,
    mut emit: impl FnMut(
        Result<PathBuf, (PathBuf, FilesystemIssue)>,
        &mut Budget<'_>,
    ) -> Result<(), ScanOutcome>,
) -> Result<(), ScanOutcome> {
    type ToolEntry = Result<PathBuf, (PathBuf, FilesystemIssue)>;
    fn visit(
        root: &Path,
        depth: usize,
        budget: &mut Budget<'_>,
        emit: &mut impl FnMut(ToolEntry, &mut Budget<'_>) -> Result<(), ScanOutcome>,
    ) -> Result<(), ScanOutcome> {
        budget.check()?;
        let entries =
            match checked_directory(root).and_then(|_| fs::read_dir(root).map_err(io_issue)) {
                Ok(entries) => entries,
                Err(issue) => {
                    return emit(Err((root.to_owned(), issue)), budget);
                }
            };
        for entry in entries {
            budget.consume()?;
            let (path, metadata) = match entry {
                Ok(entry) => (entry.path(), entry.metadata()),
                Err(error) => (root.to_owned(), Err(error)),
            };
            let issue = match metadata {
                Ok(metadata) if reparse(&metadata) => FilesystemIssue::ReparsePoint,
                Ok(metadata) if metadata.is_dir() => {
                    if depth == 1 {
                        let result = directory(&path).map_err(|issue| (path, issue));
                        emit(result, budget)?;
                    } else {
                        visit(&path, depth - 1, budget, emit)?;
                    }
                    continue;
                }
                Ok(_) => continue,
                Err(error) => io_issue(error),
            };
            emit(Err((path, issue)), budget)?;
        }
        Ok(())
    }
    visit(root, tool.depth(), budget, &mut emit)
}

pub(super) fn directory(path: &Path) -> Result<PathBuf, FilesystemIssue> {
    checked_directory(path)?;
    let canonical = fs::canonicalize(path).map_err(io_issue)?;
    checked_directory(&canonical)?;
    Ok(canonical)
}

pub(super) fn git_pointer(path: &Path) -> Result<Metadata, FilesystemIssue> {
    let metadata = fs::symlink_metadata(path.join(".git")).map_err(io_issue)?;
    if reparse(&metadata) {
        return Err(FilesystemIssue::ReparsePoint);
    }
    if !metadata.is_file() {
        return Err(FilesystemIssue::UnexpectedType);
    }
    Ok(metadata)
}

fn checked_directory(path: &Path) -> Result<Metadata, FilesystemIssue> {
    if !path.is_absolute()
        || path.components().any(|component| match component {
            Component::ParentDir => true,
            #[cfg(windows)]
            Component::Prefix(prefix) => matches!(
                prefix.kind(),
                std::path::Prefix::DeviceNS(_) | std::path::Prefix::Verbatim(_)
            ),
            _ => false,
        })
    {
        return Err(FilesystemIssue::UnsafePath);
    }
    let mut current = PathBuf::new();
    let mut last = None;
    for component in path.components() {
        current.push(component);
        if matches!(component, Component::Prefix(_)) {
            continue;
        }
        let metadata = fs::symlink_metadata(&current).map_err(io_issue)?;
        if reparse(&metadata) {
            return Err(FilesystemIssue::ReparsePoint);
        }
        if !metadata.is_dir() {
            return Err(FilesystemIssue::UnexpectedType);
        }
        last = Some(metadata);
    }
    last.ok_or(FilesystemIssue::UnsafePath)
}

fn same_metadata(before: &Metadata, after: &Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if (before.dev(), before.ino()) != (after.dev(), after.ino()) {
            return false;
        }
    }
    before
        .modified()
        .is_ok_and(|time| after.modified().ok() == Some(time))
        && before.created().ok() == after.created().ok()
}

fn reparse(metadata: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    metadata.file_type().is_symlink()
}

fn io_issue(error: io::Error) -> FilesystemIssue {
    match error.kind() {
        io::ErrorKind::NotFound => FilesystemIssue::Missing,
        _ => FilesystemIssue::Inaccessible,
    }
}
