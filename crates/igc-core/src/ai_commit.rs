//! One-shot commit-message generation through a verified, locally installed CLI.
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
pub fn proven_provider() -> Option<Provider> {
    #[cfg(windows)]
    return windows::installed().then_some(Provider::ClaudeCode);
    #[cfg(not(windows))]
    None
}

/// Return a validated plain-text draft or a category suitable for manual entry.
/// The fallback never includes environment values or raw CLI diagnostics.
pub fn generate_commit_message(
    request: CommitMessageRequest<'_>,
    cancelled: &AtomicBool,
) -> Result<String, ManualFallback> {
    #[cfg(windows)]
    return generate(request, cancelled, windows::Draft::CommitMessage);
    #[cfg(not(windows))]
    generate(request, cancelled)
}

/// The same one-shot generation for a pull request: a title on the first
/// line, a blank line, then the description. `request.diff` carries the
/// branch's commit messages and its patch.
pub fn generate_pull_request_text(
    request: CommitMessageRequest<'_>,
    cancelled: &AtomicBool,
) -> Result<String, ManualFallback> {
    #[cfg(windows)]
    return generate(request, cancelled, windows::Draft::PullRequest);
    #[cfg(not(windows))]
    generate(request, cancelled)
}

fn generate(
    request: CommitMessageRequest<'_>,
    cancelled: &AtomicBool,
    #[cfg(windows)] draft: windows::Draft,
) -> Result<String, ManualFallback> {
    if cancelled.load(Ordering::Acquire) {
        return Err(ManualFallback::Cancelled);
    }
    if request.consent != DiffConsent::GrantedFor(request.provider) {
        return Err(ManualFallback::ConsentRequired);
    }
    if request.provider != Provider::ClaudeCode {
        return Err(ManualFallback::UnsupportedProvider);
    }
    if request.diff.len() > MAX_DIFF_BYTES {
        return Err(ManualFallback::DiffTooLarge);
    }
    let diff = std::str::from_utf8(request.diff).map_err(|_| ManualFallback::InvalidDiff)?;
    if diff.trim().is_empty() || diff.contains('\0') {
        return Err(ManualFallback::InvalidDiff);
    }

    #[cfg(windows)]
    {
        windows::generate(
            request.checkout,
            request.reviewed_claude_sha256,
            diff,
            cancelled,
            draft,
        )
    }
    #[cfg(not(windows))]
    Err(ManualFallback::UnsupportedPlatform)
}

#[cfg(windows)]
mod windows;
