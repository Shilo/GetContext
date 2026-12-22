//! One-shot AI assistance on a click: commit and pull request drafts, review
//! findings and a reading order, through the route the user chose.
//!
//! A [`Route`] fixes the tool, the recipient of the data and the account
//! that pays. Each capability is routed separately, every route earns its
//! capabilities with evidence (docs/spikes/ai-commit/MODULAR-AI.md), and
//! nothing falls back to another route. The transports share the input
//! checks, cancellation, deadlines, byte limits, answer validation and error
//! categories here; each adapter checks its own tool's sign-in and events.
//!
//! Call from a worker with a fresh cancellation flag per request. The caller
//! owns the Git snapshot, must recheck it and cancellation before using a
//! draft, and owns every Git write. This module never invokes Git.

use serde::Serialize;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

mod route;
pub use route::{Credential, DEFAULT_DEEPSEEK_MODEL, Route, Service};

pub const MAX_DIFF_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Capability {
    CommitDraft,
    PullRequestDraft,
    ReviewFindings,
    ReadingOrder,
}

/// An API key held only as long as one request needs it. It is never
/// printed, and its memory is cleared when it is dropped.
pub struct Secret(String);

impl Secret {
    pub fn new(value: &str) -> Self {
        Self(value.to_owned())
    }

    pub(crate) fn expose(&self) -> &str {
        &self.0
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        // SAFETY: zero bytes are valid UTF-8.
        unsafe { self.0.as_bytes_mut() }.fill(0);
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Secret(…)")
    }
}

/// The user acknowledged, for this exact route, where the input goes and
/// who pays. A different route needs a fresh acknowledgement.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Consent {
    #[default]
    NotGranted,
    GrantedFor(String),
}

impl Consent {
    fn covers(&self, route: &Route) -> bool {
        matches!(self, Self::GrantedFor(key) if *key == route.key())
    }
}

/// Why there is no answer. Each leads back to writing the text by hand or
/// to the unchanged review page. None carries provider text or a secret.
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
    /// The tool is older than the app supports. Nothing was sent.
    OlderVersion,
    /// A newer major version, which the app hasn't checked. Nothing was sent.
    NewerVersion,
    /// The tool didn't say which version it is. Nothing was sent.
    UnreadableVersion,
    /// The app couldn't set up the separate folder or process it runs the
    /// tool in. Nothing was sent.
    NotStarted,
    /// Settings managed for this computer apply to the tool, and the app
    /// can't turn them off for its run. Nothing was sent.
    ManagedSettings,
    /// The tool ran with something the app turns off, or the app couldn't
    /// tell. The answer was discarded.
    IsolationUnverified,
    /// A review read around for too long without answering.
    TurnLimit,
    AuthenticationRequired,
    UnsupportedAuthentication,
    /// The route needs a key the credential store doesn't hold.
    CredentialMissing,
    /// The service refused the key or sign-in.
    InvalidCredentials,
    /// The service doesn't offer the chosen model to this account.
    ModelUnavailable,
    /// Rate, usage or balance limit.
    RateLimited,
    /// The service answered with an error.
    ProviderFailed,
    /// The service could not be reached.
    NetworkFailed,
    /// The tool's own settings send the provider's requests somewhere the
    /// app can't name, so the recipient shown to the user may be wrong.
    RecipientUnverified,
    /// The user's own settings for the tool turn this model or provider off.
    TurnedOffInTool,
    Cancelled,
    TimedOut,
    OutputTooLarge,
    InvalidResponse,
    CliFailed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DraftKind {
    Commit,
    /// `input` carries the branch's commit messages and changed files.
    PullRequest,
}

impl DraftKind {
    pub fn capability(self) -> Capability {
        match self {
            Self::Commit => Capability::CommitDraft,
            Self::PullRequest => Capability::PullRequestDraft,
        }
    }
}

pub struct DraftRequest<'a> {
    pub route: &'a Route,
    pub consent: &'a Consent,
    pub kind: DraftKind,
    /// The checkout supplying the input. Never a draft's working folder.
    pub checkout: &'a Path,
    /// Complete UTF-8 input, supplied by the caller.
    pub input: &'a [u8],
    /// The route's key from the credential store, when it needs one.
    pub secret: Option<&'a Secret>,
    /// Optional digest pinning one reviewed Claude Code binary, from trusted
    /// build configuration.
    pub reviewed_claude_sha256: Option<[u8; 32]>,
}

/// Whether the route's tool is where the app runs it from. A cheap check for
/// offering a button; every request repeats the full checks.
pub fn installed(route: &Route) -> bool {
    #[cfg(windows)]
    {
        match route {
            Route::ClaudeSubscription | Route::ClaudeApiKey => claude::installed(),
            Route::CodexChatGpt | Route::CodexApiKey => codex::installed(),
            Route::OpenCode { .. } => opencode::installed(),
            Route::Api { .. } => true,
        }
    }
    #[cfg(not(windows))]
    {
        matches!(route, Route::Api { .. })
    }
}

/// Return a validated plain-text draft: a subject or title on the first
/// line, optionally a blank line and a body. Or the category for writing it
/// by hand. A draft with a [`DraftCheck`] is for the form, never for
/// committing or opening on the click.
pub fn draft(request: DraftRequest<'_>, cancelled: &AtomicBool) -> Result<Drafted, ManualFallback> {
    let input = checked_input(
        request.route,
        request.kind.capability(),
        request.consent,
        request.input,
        cancelled,
    )?;
    let secret = || request.secret.ok_or(ManualFallback::CredentialMissing);
    if request.route.credential().is_some() {
        secret()?;
    }
    let text = match request.route {
        Route::Api { service, model } => {
            http::generate(*service, model, secret()?, input, cancelled, request.kind)?
        }
        #[cfg(windows)]
        Route::ClaudeSubscription | Route::ClaudeApiKey => claude::generate(
            request.checkout,
            request.reviewed_claude_sha256,
            input,
            cancelled,
            request.kind,
            match request.route {
                Route::ClaudeApiKey => claude::Auth::ApiKey(secret()?),
                _ => claude::Auth::Subscription,
            },
        )?,
        #[cfg(windows)]
        Route::CodexChatGpt => {
            codex::generate(input, cancelled, request.kind, codex::Auth::ChatGpt)?
        }
        #[cfg(windows)]
        Route::CodexApiKey => codex::generate(
            input,
            cancelled,
            request.kind,
            codex::Auth::ApiKey(secret()?),
        )?,
        #[cfg(windows)]
        Route::OpenCode { model } => opencode::generate(model, input, cancelled, request.kind)?,
        #[cfg(not(windows))]
        _ => return Err(ManualFallback::UnsupportedPlatform),
    };
    let draft = draft::validate(request.kind, &text)?;
    if cancelled.load(Ordering::Acquire) {
        return Err(ManualFallback::Cancelled);
    }
    Ok(draft)
}

/// AI review or a reading order over a checkout's unread changes.
pub struct ReviewRequest<'a> {
    pub route: &'a Route,
    pub consent: &'a Consent,
    pub kind: ReviewKind,
    /// The checkout under review: the tool's working folder, and the only
    /// folder its read-only tools may read.
    pub checkout: &'a Path,
    /// The list of unread files and their patch, supplied by the caller.
    pub input: &'a [u8],
    /// The unread files' paths, as the page names them. An answer about any
    /// other path is dropped.
    pub paths: &'a [String],
    pub secret: Option<&'a Secret>,
    pub reviewed_claude_sha256: Option<[u8; 32]>,
}

/// Run the route's tool read-only in the checkout over the unread changes.
/// Nothing is written; the answer is untrusted text, checked and bounded.
pub fn review(
    request: ReviewRequest<'_>,
    cancelled: &AtomicBool,
) -> Result<ReviewOutcome, ManualFallback> {
    let input = checked_input(
        request.route,
        request.kind.capability(),
        request.consent,
        request.input,
        cancelled,
    )?;
    review::checked_paths(request.paths)?;
    if request.route.credential().is_some() && request.secret.is_none() {
        return Err(ManualFallback::CredentialMissing);
    }
    #[cfg(windows)]
    {
        let answer = match request.route {
            Route::ClaudeSubscription => claude::review(
                request.checkout,
                request.reviewed_claude_sha256,
                request.kind,
                input,
                cancelled,
                claude::Auth::Subscription,
            )?,
            Route::ClaudeApiKey => claude::review(
                request.checkout,
                request.reviewed_claude_sha256,
                request.kind,
                input,
                cancelled,
                claude::Auth::ApiKey(request.secret.ok_or(ManualFallback::CredentialMissing)?),
            )?,
            Route::OpenCode { model } => {
                opencode::review(model, request.checkout, request.kind, input, cancelled)?
            }
            _ => return Err(ManualFallback::UnsupportedProvider),
        };
        let outcome = review::parse_answer(request.kind, &answer, request.paths)?;
        if cancelled.load(Ordering::Acquire) {
            return Err(ManualFallback::Cancelled);
        }
        Ok(outcome)
    }
    #[cfg(not(windows))]
    {
        let _ = input;
        Err(ManualFallback::UnsupportedPlatform)
    }
}

/// The models OpenCode offers with its current connections.
pub fn opencode_models() -> Result<Vec<String>, ManualFallback> {
    #[cfg(windows)]
    return opencode::models();
    #[cfg(not(windows))]
    Err(ManualFallback::UnsupportedPlatform)
}

fn checked_input<'a>(
    route: &Route,
    capability: Capability,
    consent: &Consent,
    input: &'a [u8],
    cancelled: &AtomicBool,
) -> Result<&'a str, ManualFallback> {
    if cancelled.load(Ordering::Acquire) {
        return Err(ManualFallback::Cancelled);
    }
    if !consent.covers(route) {
        return Err(ManualFallback::ConsentRequired);
    }
    if !route.supports(capability) {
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

mod draft;
pub use draft::{DraftCheck, Drafted};
mod http;
mod review;
pub use review::{Finding, MAX_FINDINGS, ReviewKind, ReviewOutcome, Step};

#[cfg(windows)]
mod claude;
#[cfg(windows)]
mod codex;
#[cfg(windows)]
pub mod credentials;
#[cfg(windows)]
mod host;
#[cfg(windows)]
mod opencode;
#[cfg(windows)]
mod runner;
#[cfg(windows)]
mod sessions;
#[cfg(windows)]
pub use sessions::remember_sessions_in;
