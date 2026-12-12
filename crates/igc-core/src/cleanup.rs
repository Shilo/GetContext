//! Read-only cleanup inventory. Eligibility is evidence from a scan, never a
//! token authorizing a later filesystem operation.

pub mod compress;
mod filesystem;
pub mod origin;
pub mod preflight;
mod registration;
pub mod volume;

pub use registration::{Registration, RegistrationParseError, parse_registrations};

use filesystem::{Budget, WalkReport, directory, git_pointer, tool_checkouts, walk};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Tool {
    Claude,
    Codex,
    T3,
    T3Local,
    Cursor,
    Grok,
    OpenCode,
}

/// An explicitly configured worktree storage root, never an agent app-data
/// root. Claude uses one checkout level. Codex and T3 use a grouping level.
pub struct ToolRoot {
    pub path: PathBuf,
    pub tool: Tool,
}

/// Git evidence from a guarded, local reader. The caller must check the exact
/// checkout, its registration and common Git directory identity, and capture
/// complete index and status evidence, including ignored and untracked paths,
/// before returning this snapshot. Return None if those checks cannot be made.
/// Return None for hidden index states such as sparse or assume-unchanged
/// entries, or filters that prevent safe, accurate status. Paths use their
/// exact, checkout-relative spellings. For each regular file classify the
/// current index or status. Include both sides of renames in changed_paths.
pub struct CheckoutEvidence {
    pub head: String,
    pub branch: Option<Vec<u8>>,
    pub operation: Operation,
    pub activity: Activity,
    pub ancestry: Ancestry,
    pub external_removal_supported: bool,
    pub paths: BTreeMap<PathBuf, GitPath>,
    pub changed_paths: BTreeSet<PathBuf>,
    pub manifests: Vec<BuildManifest>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GitPath {
    Tracked,
    Untracked,
    Ignored,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Operation {
    Clear,
    InProgress,
    Unknown,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Activity {
    Inactive,
    Active,
    Unknown,
}

#[derive(Debug, Eq, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Ancestry {
    /// The guard proved that checkout HEAD is an ancestor of this resolved base.
    Merged {
        base_ref: String,
        base_oid: String,
    },
    Unmerged {
        base_ref: String,
        base_oid: String,
    },
    Unknown,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BuildKind {
    Npm,
    Cargo,
    SvelteKit,
    Vite,
}

impl BuildKind {
    const ALL: [Self; 4] = [Self::Npm, Self::Cargo, Self::SvelteKit, Self::Vite];

    fn directory(self) -> &'static Path {
        Path::new(match self {
            Self::Npm => "node_modules",
            Self::Cargo => "target",
            Self::SvelteKit => ".svelte-kit",
            Self::Vite => "dist",
        })
    }

    fn required_inputs(self) -> &'static [&'static str] {
        match self {
            Self::Npm => &["package.json", "package-lock.json"],
            Self::Cargo => &["Cargo.toml", "Cargo.lock"],
            Self::SvelteKit => &["svelte.config.js", "package.json", "package-lock.json"],
            Self::Vite => &["vite.config.ts", "package.json", "package-lock.json"],
        }
    }
}

/// Checkout-relative file names and metadata recorded by a trusted
/// build/install. Inventorying the directory itself cannot establish this
/// provenance. Missing manifests leave candidates ineligible for cleanup.
pub struct BuildManifest {
    pub kind: BuildKind,
    pub generated_files: BTreeMap<PathBuf, FileStamp>,
}

pub struct FileStamp {
    pub logical_bytes: u64,
    pub modified: SystemTime,
}

pub struct ScanRequest<'a> {
    /// Include registrations from all known repositories that own worktrees
    /// under the tool roots. Unmatched folders are reported for review.
    pub registrations: &'a [Registration],
    pub tool_roots: &'a [ToolRoot],
    pub protected_paths: &'a [PathBuf],
}

#[derive(Clone, Copy, Debug)]
pub struct ScanLimits {
    pub max_entries: usize,
    pub max_depth: usize,
    pub max_duration: Duration,
    pub quiet_period: Duration,
}

impl Default for ScanLimits {
    fn default() -> Self {
        Self {
            max_entries: 250_000,
            max_depth: 64,
            max_duration: Duration::from_secs(10),
            quiet_period: Duration::from_secs(24 * 60 * 60),
        }
    }
}

/// The guard can use the same cancellation and time budget for its own I/O.
pub struct ScanControl<'a> {
    pub is_cancelled: &'a dyn Fn() -> bool,
    pub remaining_time: Duration,
    pub max_paths: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ScanOutcome {
    Complete,
    Cancelled,
    EntryLimit,
    TimeLimit,
    ProtectionUnverified,
}

#[derive(Debug, Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum ScanEvent {
    Checkout(Box<Checkout>),
    RootIssue {
        path: PathBuf,
        issue: FilesystemIssue,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
    Finished,
    Review,
    Kept,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FilesystemIssue {
    Missing,
    ReparsePoint,
    Inaccessible,
    UnexpectedType,
    UnsafePath,
    NestedRepository,
    DepthLimit,
    ChangedDuringScan,
    TimestampUnavailable,
    Interrupted,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    MainCheckout,
    ProtectedPath,
    Bare,
    Locked,
    PrunableRegistration,
    UnmatchedToolFolder,
    GitEvidenceUnavailable,
    GitEvidenceMismatch,
    GitEvidenceLimit,
    InProgress,
    OperationUnknown,
    Active,
    ActivityUnknown,
    RecentChanges,
    QuietTimeUnknown,
    Dirty,
    Untracked,
    IgnoredDataUnverified,
    Unmerged,
    AncestryUnknown,
    ToolLifecycleUnverified,
    FilesystemUnverified,
    BuildManifestUnverified,
    BuildInputsUnverified,
    ArtifactPathsUnverified,
}

#[derive(Debug, Default, Serialize)]
pub struct Size {
    /// True if the walker completed without skipped or unreadable data.
    pub complete: bool,
    pub logical_bytes: u64,
    pub files: u64,
    pub issues: BTreeSet<FilesystemIssue>,
    /// Physical reclaim is unknown without allocation and sharing evidence.
    pub reclaimable_bytes: Option<u64>,
}

#[derive(Debug, Serialize)]
pub struct Artifact {
    pub kind: BuildKind,
    pub directory: PathBuf,
    pub eligible: bool,
    pub reasons: BTreeSet<Reason>,
    pub size: Size,
}

#[derive(Debug, Serialize)]
pub struct Checkout {
    pub path: PathBuf,
    pub registration: Option<Registration>,
    pub tool: Option<Tool>,
    pub tier: Tier,
    pub reasons: BTreeSet<Reason>,
    pub size: Size,
    pub quiet_for_secs: Option<u64>,
    pub operation: Operation,
    pub activity: Activity,
    pub ancestry: Ancestry,
    pub changed_paths: usize,
    pub untracked_paths: usize,
    pub unverified_ignored_paths: usize,
    pub artifacts: Vec<Artifact>,
}

/// Stream checkout summaries and tool-root issues. The scanner reads
/// filesystem metadata only. The guard is responsible for bounded read-only Git
/// queries. An in-flight I/O operation may finish after cancellation. A
/// path-based walk cannot provide an atomic snapshot.
pub fn scan(
    request: ScanRequest<'_>,
    limits: ScanLimits,
    is_cancelled: impl Fn() -> bool,
    mut guard: impl FnMut(&Registration, &Path, &ScanControl<'_>) -> Option<CheckoutEvidence>,
    mut emit: impl FnMut(ScanEvent) -> ControlFlow<()>,
) -> ScanOutcome {
    let started = Instant::now();
    let mut budget = Budget {
        remaining: limits.max_entries,
        started,
        duration: limits.max_duration,
        is_cancelled: &is_cancelled,
    };
    let now = SystemTime::now();
    let mut seen = BTreeSet::new();
    let mut protected = BTreeSet::new();
    for path in request.protected_paths {
        if let Err(outcome) = budget.consume() {
            return outcome;
        }
        match directory(path) {
            Ok(path) => {
                protected.insert(path);
            }
            Err(issue) => {
                if emit(ScanEvent::RootIssue {
                    path: path.clone(),
                    issue,
                })
                .is_break()
                {
                    return ScanOutcome::Cancelled;
                }
                // An unresolved protection might be an alias of another path.
                return ScanOutcome::ProtectionUnverified;
            }
        }
    }

    let mut roots = Vec::new();
    for root in request.tool_roots {
        if let Err(outcome) = budget.consume() {
            return outcome;
        }
        match directory(&root.path) {
            Ok(path) => roots.push((path, root.tool)),
            Err(issue) => {
                if emit(ScanEvent::RootIssue {
                    path: root.path.clone(),
                    issue,
                })
                .is_break()
                {
                    return ScanOutcome::Cancelled;
                }
            }
        }
    }

    for registration in request.registrations {
        if let Err(outcome) = budget.consume() {
            return outcome;
        }
        let mut checkout = Checkout::new(registration.path.clone());
        checkout.registration = Some(registration.clone());
        checkout.add_registration_reasons(registration);
        if registration.bare {
            if emit(ScanEvent::Checkout(Box::new(checkout))).is_break() {
                return ScanOutcome::Cancelled;
            }
            continue;
        }
        let path = match directory(&registration.path) {
            Ok(path) => path,
            Err(issue) => {
                checkout.size.issues.insert(issue);
                checkout.reasons.insert(Reason::FilesystemUnverified);
                if emit(ScanEvent::Checkout(Box::new(checkout))).is_break() {
                    return ScanOutcome::Cancelled;
                }
                continue;
            }
        };
        if !seen.insert(path.clone()) {
            continue;
        }
        checkout.path = path.clone();
        checkout.tool = tool_for_path(&path, &roots);
        if protected
            .iter()
            .any(|root| path.starts_with(root) || root.starts_with(&path))
        {
            checkout.keep(Reason::ProtectedPath);
        }
        // Main and protected checkouts are already Kept. Avoid their Git queries
        // and directory walks (which could overlap the registered child paths).
        if checkout.reasons.contains(&Reason::MainCheckout)
            || checkout.reasons.contains(&Reason::ProtectedPath)
        {
            if emit(ScanEvent::Checkout(Box::new(checkout))).is_break() {
                return ScanOutcome::Cancelled;
            }
            continue;
        }
        let evidence = git_pointer(&path).ok().and_then(|_| {
            guard(
                registration,
                &path,
                &ScanControl {
                    is_cancelled: &is_cancelled,
                    remaining_time: limits.max_duration.saturating_sub(started.elapsed()),
                    max_paths: budget.remaining,
                },
            )
        });
        if let Err(outcome) = budget.check() {
            return outcome;
        }
        let evidence = match evidence {
            Some(evidence) if !evidence.fits(budget.remaining) => {
                checkout.reasons.insert(Reason::GitEvidenceLimit);
                None
            }
            Some(evidence)
                if Some(&evidence.head) == registration.head.as_ref()
                    && registration::valid_oid(evidence.head.as_bytes())
                    && evidence.head.bytes().any(|byte| byte != b'0')
                    && evidence.branch == registration.branch =>
            {
                Some(evidence)
            }
            Some(_) => {
                checkout.reasons.insert(Reason::GitEvidenceMismatch);
                None
            }
            None => {
                checkout.reasons.insert(Reason::GitEvidenceUnavailable);
                None
            }
        };
        let report = walk(
            &path,
            evidence.as_ref(),
            true,
            limits.max_depth,
            &mut budget,
        );
        let outcome = report.outcome;
        checkout.add_report(report, evidence, now, limits.quiet_period);
        if emit(ScanEvent::Checkout(Box::new(checkout))).is_break() {
            return ScanOutcome::Cancelled;
        }
        if let Err(outcome) = outcome {
            return outcome;
        }
    }
    for (root, tool) in roots {
        let result = tool_checkouts(&root, tool, &mut budget, |result, budget| {
            let path = match result {
                Ok(path) => path,
                Err((path, issue)) => {
                    return emit(ScanEvent::RootIssue { path, issue })
                        .continue_value()
                        .ok_or(ScanOutcome::Cancelled);
                }
            };
            if !seen.insert(path.clone()) {
                return Ok(());
            }
            let mut checkout = Checkout::new(path.clone());
            checkout.tool = Some(tool);
            checkout.reasons.insert(Reason::UnmatchedToolFolder);
            let outcome = if protected
                .iter()
                .any(|root| path.starts_with(root) || root.starts_with(&path))
            {
                checkout.keep(Reason::ProtectedPath);
                Ok(())
            } else {
                let report = walk(&path, None, false, limits.max_depth, budget);
                let outcome = report.outcome;
                checkout.add_report(report, None, now, limits.quiet_period);
                outcome
            };
            emit(ScanEvent::Checkout(Box::new(checkout)))
                .continue_value()
                .ok_or(ScanOutcome::Cancelled)?;
            outcome
        });
        if let Err(outcome) = result {
            return outcome;
        }
    }
    budget.check().err().unwrap_or(ScanOutcome::Complete)
}

impl CheckoutEvidence {
    fn fits(&self, max_paths: usize) -> bool {
        self.manifests.len() <= BuildKind::ALL.len()
            && self.manifests.iter().fold(
                self.paths.len().saturating_add(self.changed_paths.len()),
                |count, manifest| count.saturating_add(manifest.generated_files.len()),
            ) <= max_paths
    }
}

fn tool_for_path(path: &Path, roots: &[(PathBuf, Tool)]) -> Option<Tool> {
    let configured = roots.iter().filter_map(|(root, tool)| {
        let relative = path.strip_prefix(root).ok()?;
        (relative.components().count() == tool.depth()).then_some(*tool)
    });
    let components: Vec<_> = path.components().map(|part| part.as_os_str()).collect();
    let conventional = components.windows(2).filter_map(|pair| {
        if !pair[1].eq_ignore_ascii_case("worktrees") {
            return None;
        }
        [
            (".claude", Tool::Claude),
            (".codex", Tool::Codex),
            (".t3", Tool::T3),
        ]
        .into_iter()
        .find_map(|(name, tool)| pair[0].eq_ignore_ascii_case(name).then_some(tool))
    });
    configured
        .chain(conventional)
        .max_by_key(|tool| matches!(tool, Tool::T3 | Tool::Codex))
}

impl Tool {
    fn depth(self) -> usize {
        match self {
            Self::Claude | Self::T3Local => 1,
            Self::Codex | Self::T3 | Self::Cursor | Self::Grok | Self::OpenCode => 2,
        }
    }
}

impl Checkout {
    fn new(path: PathBuf) -> Self {
        Self {
            path,
            registration: None,
            tool: None,
            tier: Tier::Review,
            reasons: BTreeSet::new(),
            size: Size::default(),
            quiet_for_secs: None,
            operation: Operation::Unknown,
            activity: Activity::Unknown,
            ancestry: Ancestry::Unknown,
            changed_paths: 0,
            untracked_paths: 0,
            unverified_ignored_paths: 0,
            artifacts: Vec::new(),
        }
    }

    fn keep(&mut self, reason: Reason) {
        self.tier = Tier::Kept;
        self.reasons.insert(reason);
    }

    fn add_registration_reasons(&mut self, registration: &Registration) {
        if registration.main {
            self.keep(Reason::MainCheckout);
        }
        if registration.bare {
            self.keep(Reason::Bare);
        }
        if registration.locked {
            self.keep(Reason::Locked);
        }
        if registration.prunable {
            self.reasons.insert(Reason::PrunableRegistration);
        }
    }

    fn add_report(
        &mut self,
        report: WalkReport,
        evidence: Option<CheckoutEvidence>,
        now: SystemTime,
        quiet_period: Duration,
    ) {
        self.size = report.size;
        let mut shared = self.reasons.clone();
        if !self.size.complete {
            shared.insert(Reason::FilesystemUnverified);
        }
        if self.size.complete {
            self.quiet_for_secs = report
                .latest
                .and_then(|time| now.duration_since(time).ok())
                .map(|age| age.as_secs());
        }
        match self.quiet_for_secs {
            None => {
                shared.insert(Reason::QuietTimeUnknown);
            }
            Some(seconds) if Duration::from_secs(seconds) < quiet_period => {
                shared.insert(Reason::RecentChanges);
            }
            Some(_) => {}
        }
        if !report.all_files_accounted_for {
            shared.insert(Reason::GitEvidenceMismatch);
        }
        let Some(evidence) = evidence else {
            self.artifacts = report
                .artifacts
                .into_iter()
                .map(|candidate| candidate.finish(None, &report.tracked_inputs, &shared))
                .collect();
            self.reasons = shared;
            return;
        };
        self.operation = evidence.operation;
        self.activity = evidence.activity;
        match self.operation {
            Operation::Clear => {}
            Operation::InProgress => self.keep(Reason::InProgress),
            Operation::Unknown => {
                shared.insert(Reason::OperationUnknown);
            }
        }
        match self.activity {
            Activity::Inactive => {}
            Activity::Active => self.keep(Reason::Active),
            Activity::Unknown => {
                shared.insert(Reason::ActivityUnknown);
            }
        }
        shared.extend(&self.reasons);
        self.artifacts = report
            .artifacts
            .into_iter()
            .map(|candidate| candidate.finish(Some(&evidence), &report.tracked_inputs, &shared))
            .collect();

        // Only ignored files covered by an eligible artifact have proved provenance.
        let verified: u64 = self
            .artifacts
            .iter()
            .filter(|item| item.eligible)
            .map(|item| item.size.files)
            .sum();
        let mut ignored = 0usize;
        for kind in evidence.paths.values() {
            match kind {
                GitPath::Ignored => ignored += 1,
                GitPath::Untracked => self.untracked_paths += 1,
                GitPath::Tracked => {}
            }
        }
        // A manifest's paths and the Git evidence must both match actual files.
        self.unverified_ignored_paths = ignored.saturating_sub(verified as usize);
        self.changed_paths = evidence.changed_paths.len();
        self.ancestry = evidence.ancestry;
        self.reasons = shared;
        for (value, reason) in [
            (self.changed_paths, Reason::Dirty),
            (self.untracked_paths, Reason::Untracked),
            (self.unverified_ignored_paths, Reason::IgnoredDataUnverified),
        ] {
            if value > 0 {
                self.reasons.insert(reason);
            }
        }
        match self.ancestry {
            Ancestry::Merged {
                ref base_ref,
                ref base_oid,
            } if base_ref.starts_with("refs/")
                && registration::valid_oid(base_oid.as_bytes())
                && base_oid.bytes().any(|byte| byte != b'0') => {}
            Ancestry::Unmerged { .. } => {
                self.reasons.insert(Reason::Unmerged);
            }
            _ => {
                self.ancestry = Ancestry::Unknown;
                self.reasons.insert(Reason::AncestryUnknown);
            }
        }
        if !evidence.external_removal_supported || self.tool.is_some() {
            self.reasons.insert(Reason::ToolLifecycleUnverified);
        }
        if self.reasons.is_empty() {
            self.tier = Tier::Finished;
        }
    }
}
