//! One-shot AI assistance through verified, locally installed CLIs.
//!
//! Call from a worker and use a fresh cancellation flag for each request. The
//! caller owns the included Git snapshot and must recheck it and cancellation
//! before using a draft. This module never invokes Git.

use serde::Serialize;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

pub const MAX_DIFF_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Provider {
    ClaudeCode,
    Codex,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Capability {
    CommitDraft,
    PullRequestDraft,
    ReviewFindings,
    ReadingOrder,
}

impl Provider {
    /// Eligibility comes from evidence for this job. Installation and sign-in
    /// are checked separately, and every invocation verifies its own policy.
    pub fn supports(self, capability: Capability) -> bool {
        match capability {
            Capability::CommitDraft => self == Self::ClaudeCode,
            Capability::PullRequestDraft => self == Self::ClaudeCode,
            Capability::ReviewFindings => self == Self::ClaudeCode,
            Capability::ReadingOrder => self == Self::ClaudeCode,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::ClaudeCode => "Claude Code",
            Self::Codex => "Codex",
        }
    }
}

/// Obtain fresh approval after explaining where the included diff may be sent.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DiffConsent {
    #[default]
    NotGranted,
    GrantedFor(Provider),
}

pub struct CommitMessageRequest<'a> {
    pub provider: Provider,
    pub consent: DiffConsent,
    /// The checkout supplying the diff. Never becomes the process cwd.
    pub checkout: &'a Path,
    /// Complete UTF-8 patch for the included changes, supplied by the caller.
    pub diff: &'a [u8],
    /// Optional digest pinning one reviewed Claude Code binary. Supply it from
    /// trusted build configuration, never from a checkout. Without it, any
    /// Claude Code from 2.1.332 within major version 2 is used, and each run
    /// still checks the CLI's init event for an empty tool list.
    pub reviewed_claude_sha256: Option<[u8; 32]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ManualFallback {
    ConsentRequired,
    UnsupportedProvider,
    UnsupportedPlatform,
    InvalidDiff,
    DiffTooLarge,
    LauncherMissing,
    UnverifiedLauncher,
    UnsupportedVersion,
    IsolationUnverified,
    AuthenticationRequired,
    UnsupportedAuthentication,
    Cancelled,
    TimedOut,
    OutputTooLarge,
    InvalidResponse,
    CliFailed,
}

/// Whether a provider whose isolation was proven is installed where the app
/// runs it from. Only Claude Code is proven (docs/spikes/ai-commit).
pub fn proven_provider(capability: Capability) -> Option<Provider> {
    #[cfg(windows)]
    return Some(Provider::ClaudeCode)
        .filter(|provider| provider.supports(capability) && windows::installed());
    #[cfg(not(windows))]
    {
        let _ = capability;
        None
    }
}

/// Return a validated plain-text draft or a category suitable for manual entry.
/// The fallback never includes environment values or raw CLI diagnostics.
pub fn generate_commit_message(
    request: CommitMessageRequest<'_>,
    cancelled: &AtomicBool,
) -> Result<String, ManualFallback> {
    generate(request, cancelled, DraftKind::Commit)
}

/// The same one-shot generation for a pull request: a title on the first
/// line, a blank line, then the description. `request.diff` carries the
/// branch's commit subjects.
pub fn generate_pull_request_text(
    request: CommitMessageRequest<'_>,
    cancelled: &AtomicBool,
) -> Result<String, ManualFallback> {
    generate(request, cancelled, DraftKind::PullRequest)
}

#[derive(Clone, Copy)]
enum DraftKind {
    Commit,
    PullRequest,
}

impl DraftKind {
    fn capability(self) -> Capability {
        match self {
            Self::Commit => Capability::CommitDraft,
            Self::PullRequest => Capability::PullRequestDraft,
        }
    }
}

fn generate(
    request: CommitMessageRequest<'_>,
    cancelled: &AtomicBool,
    kind: DraftKind,
) -> Result<String, ManualFallback> {
    let _diff = checked_input(
        request.provider,
        kind.capability(),
        request.consent,
        request.diff,
        cancelled,
    )?;

    #[cfg(windows)]
    {
        let text = match request.provider {
            Provider::ClaudeCode => windows::generate(
                request.checkout,
                request.reviewed_claude_sha256,
                _diff,
                cancelled,
                kind,
            )?,
            Provider::Codex => return Err(ManualFallback::UnsupportedProvider),
        };
        let draft = draft::validate(kind, &text)?;
        if cancelled.load(Ordering::Acquire) {
            return Err(ManualFallback::Cancelled);
        }
        Ok(draft)
    }
    #[cfg(not(windows))]
    Err(ManualFallback::UnsupportedPlatform)
}

/// AI review or a reading order over a checkout's unread changes.
pub struct ReviewRequest<'a> {
    pub provider: Provider,
    pub consent: DiffConsent,
    pub kind: ReviewKind,
    /// The checkout under review. It is the CLI's working folder, and the
    /// only folder its read-only tools may read.
    pub checkout: &'a Path,
    /// The list of unread files and their patch, supplied by the caller.
    pub input: &'a [u8],
    /// The unread files' paths, as the page names them. An answer about any
    /// other path is dropped.
    pub paths: &'a [String],
    pub reviewed_claude_sha256: Option<[u8; 32]>,
}

/// Run Claude Code read-only in the checkout (Read, Grep and Glob) over the
/// unread changes. Nothing is written; the answer is untrusted text, checked
/// and bounded before it is returned.
pub fn review_changes(
    request: ReviewRequest<'_>,
    cancelled: &AtomicBool,
) -> Result<ReviewOutcome, ManualFallback> {
    let _input = checked_input(
        request.provider,
        request.kind.capability(),
        request.consent,
        request.input,
        cancelled,
    )?;
    review::checked_paths(request.paths)?;
    #[cfg(windows)]
    {
        let answer = match request.provider {
            Provider::ClaudeCode => windows::review(
                request.checkout,
                request.reviewed_claude_sha256,
                request.kind,
                _input,
                cancelled,
            )?,
            Provider::Codex => return Err(ManualFallback::UnsupportedProvider),
        };
        let outcome = review::parse_answer(request.kind, &answer, request.paths)?;
        if cancelled.load(Ordering::Acquire) {
            return Err(ManualFallback::Cancelled);
        }
        Ok(outcome)
    }
    #[cfg(not(windows))]
    Err(ManualFallback::UnsupportedPlatform)
}

fn checked_input<'a>(
    provider: Provider,
    capability: Capability,
    consent: DiffConsent,
    input: &'a [u8],
    cancelled: &AtomicBool,
) -> Result<&'a str, ManualFallback> {
    if cancelled.load(Ordering::Acquire) {
        return Err(ManualFallback::Cancelled);
    }
    if consent != DiffConsent::GrantedFor(provider) {
        return Err(ManualFallback::ConsentRequired);
    }
    if !provider.supports(capability) {
        return Err(ManualFallback::UnsupportedProvider);
    }
    if input.len() > MAX_DIFF_BYTES {
        return Err(ManualFallback::DiffTooLarge);
    }
    let input = std::str::from_utf8(input).map_err(|_| ManualFallback::InvalidDiff)?;
    if input.trim().is_empty() || input.contains('\0') {
        return Err(ManualFallback::InvalidDiff);
    }
    Ok(input)
}

mod review;
pub use review::{Finding, MAX_FINDINGS, ReviewKind, ReviewOutcome, Step};

#[cfg(windows)]
mod draft;
#[cfg(windows)]
mod windows;
