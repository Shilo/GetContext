//! "Ask Claude to review" and "Walk me through it": the user's Claude Code
//! reads the unread changes read-only in the checkout (Read, Grep and Glob)
//! and answers with findings beside lines, or a reading order. Only on a
//! click, through the same gate, Settings switch and one-time notice as AI
//! commit. Nothing here commits, pushes or edits a file; the answer is shown
//! as suggestions and kept nowhere but on screen.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use igc_core::ai_commit::{
    DiffConsent, ManualFallback, Provider, ReviewKind, ReviewOutcome, ReviewRequest,
    proven_provider, review_changes,
};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use super::catalog::for_checkout;
use super::next_step::{drafts_turned_off, reviewed_digest};
use super::review::blocking;

const TURNED_OFF: &str = "The agent’s help is off in Settings › AI.";
const NOT_INSTALLED: &str =
    "AI review needs Claude Code, the only agent CLI the app has verified to read without writing.";

/// What the user asked for.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Ask {
    Review,
    Walk,
}

/// Claude's answer, or why there is none. Nothing changed either way.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Help {
    outcome: Option<ReviewOutcome>,
    fallback: Option<String>,
}

impl Help {
    fn fallback(text: &str) -> Self {
        Self {
            outcome: None,
            fallback: Some(text.into()),
        }
    }
}

#[derive(Default)]
pub struct Reviewing(Mutex<Option<Arc<AtomicBool>>>);

/// Whether the review may run: Claude Code proven and installed, and the
/// user's switch not off. Codex has no read-only route, so it never runs.
fn gate(installed: Option<Provider>, turned_off: bool) -> Result<Provider, &'static str> {
    if turned_off {
        return Err(TURNED_OFF);
    }
    installed.ok_or(NOT_INSTALLED)
}

fn fallback_text(reason: ManualFallback) -> &'static str {
    match reason {
        ManualFallback::Cancelled => "Stopped. Nothing was changed.",
        ManualFallback::DiffTooLarge => {
            "These changes are too large to send in one review. Nothing was changed."
        }
        ManualFallback::LauncherMissing => {
            "Claude Code isn’t installed where the app looks for it."
        }
        ManualFallback::AuthenticationRequired => {
            "Run claude auth login and choose your Claude subscription, then try again."
        }
        ManualFallback::TimedOut => {
            "Claude Code took longer than three minutes, so the app stopped it. Nothing was changed."
        }
        ManualFallback::UnsupportedVersion => {
            "This Claude Code version is older than the one the app verified (2.1.332)."
        }
        ManualFallback::UnsupportedAuthentication => {
            "Claude Code is signed in another way than a Claude subscription."
        }
        ManualFallback::UnverifiedLauncher | ManualFallback::IsolationUnverified => {
            "The app couldn’t confirm that Claude Code would only read here, so its answer was not used."
        }
        ManualFallback::InvalidResponse => {
            "Claude Code’s answer wasn’t in the expected form, so it was not used."
        }
        _ => "Claude Code couldn’t answer this time. Nothing was changed.",
    }
}

/// Runs the read-only review over `input` (the unread files and their
/// patch, built by the page) in the checkout's folder. `paths` are the
/// unread files: an answer about any other file is dropped.
#[tauri::command]
pub async fn ai_review(
    app: AppHandle,
    checkout_id: String,
    ask: Ask,
    input: String,
    paths: Vec<String>,
) -> Result<Help, String> {
    blocking(move || {
        let kind = match ask {
            Ask::Review => ReviewKind::Findings,
            Ask::Walk => ReviewKind::ReadingOrder,
        };
        let provider = match gate(proven_provider(kind.capability()), drafts_turned_off(&app)) {
            Ok(provider) => provider,
            Err(reason) => return Ok(Help::fallback(reason)),
        };
        let root: PathBuf =
            for_checkout(&app, &checkout_id, |_, checkout| Ok(checkout.root.clone()))?;
        let cancelled = Arc::new(AtomicBool::new(false));
        if let Ok(mut current) = app.state::<Reviewing>().0.lock()
            && let Some(previous) = current.replace(cancelled.clone())
        {
            previous.store(true, Ordering::Release);
        }
        let request = ReviewRequest {
            provider,
            // The click follows the one-time notice naming the tool and what it reads.
            consent: DiffConsent::GrantedFor(provider),
            kind,
            checkout: &root,
            input: input.as_bytes(),
            paths: &paths,
            reviewed_claude_sha256: reviewed_digest(),
        };
        Ok(match review_changes(request, &cancelled) {
            Ok(outcome) => Help {
                outcome: Some(outcome),
                fallback: None,
            },
            Err(reason) => Help::fallback(fallback_text(reason)),
        })
    })
    .await
}

#[tauri::command]
pub fn cancel_ai_review(app: AppHandle) {
    if let Ok(current) = app.state::<Reviewing>().0.lock()
        && let Some(flag) = current.as_ref()
    {
        flag.store(true, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn review_runs_only_with_proven_claude_code_and_the_switch_on() {
        assert_eq!(
            gate(Some(Provider::ClaudeCode), false),
            Ok(Provider::ClaudeCode)
        );
        assert_eq!(gate(Some(Provider::ClaudeCode), true), Err(TURNED_OFF));
        assert_eq!(gate(None, false), Err(NOT_INSTALLED));
        assert_eq!(gate(None, true), Err(TURNED_OFF));
    }

    #[test]
    fn every_failure_says_nothing_was_used_or_changed() {
        assert_eq!(
            fallback_text(ManualFallback::Cancelled),
            "Stopped. Nothing was changed."
        );
        assert!(fallback_text(ManualFallback::IsolationUnverified).contains("not used"));
        assert!(fallback_text(ManualFallback::InvalidResponse).contains("not used"));
    }

    #[test]
    fn asks_arrive_by_name() {
        assert_eq!(
            serde_json::from_str::<Ask>(r#""review""#).unwrap(),
            Ask::Review
        );
        assert_eq!(serde_json::from_str::<Ask>(r#""walk""#).unwrap(), Ask::Walk);
        assert!(serde_json::from_str::<Ask>(r#""commit""#).is_err());
    }
}
