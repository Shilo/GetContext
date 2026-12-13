//! "Ask … to review" and "Walk me through it": the route chosen for review
//! in Settings › AI reads the unread changes read-only in the checkout and
//! answers with findings beside lines, or a reading order. Claude Code (Read,
//! Grep and Glob in `dontAsk` mode) and OpenCode (read, grep, glob and list,
//! reads outside the checkout refused) are the routes proven for it. Only on
//! a click, behind the Settings switch and a one-time notice for that route.
//! Nothing here commits, pushes or edits a file; the answer is shown as
//! suggestions and kept nowhere but on screen.

use std::path::PathBuf;
use std::sync::atomic::Ordering;

use getcontext_core::ai::{ManualFallback, ReviewKind, ReviewOutcome, ReviewRequest, review};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use super::ai;
use super::catalog::for_checkout;
use super::next_step::reviewed_digest;
use super::review::blocking;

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

/// Runs the read-only review over `input` (the unread files and their
/// patch, built by the page) in the checkout's folder, through `route` if
/// Settings and the notice still name it. `paths` are the unread files: an
/// answer about any other file is dropped.
#[tauri::command]
pub async fn ai_review(
    app: AppHandle,
    checkout_id: String,
    ask: Ask,
    input: String,
    paths: Vec<String>,
    route: String,
    request: u64,
) -> Result<Help, String> {
    blocking(move || {
        let kind = match ask {
            Ask::Review => ReviewKind::Findings,
            Ask::Walk => ReviewKind::ReadingOrder,
        };
        let requests = &app.state::<ai::ReviewRequests>().inner().0;
        let cancelled = requests.start(request);
        let result = (|| {
            let (route, consent, secret) =
                match ai::authorize(&app, ai::Scope::Review, &route, kind.capability()) {
                    Ok(authorized) => authorized,
                    Err(reason) => return Ok(Help::fallback(reason)),
                };
            let root: PathBuf =
                for_checkout(&app, &checkout_id, |_, checkout| Ok(checkout.root.clone()))?;
            let outcome = review(
                ReviewRequest {
                    route: &route,
                    consent: &consent,
                    kind,
                    checkout: &root,
                    input: input.as_bytes(),
                    paths: &paths,
                    secret: secret.as_ref(),
                    reviewed_claude_sha256: reviewed_digest(),
                },
                &cancelled,
            );
            Ok(match outcome {
                Ok(_) if cancelled.load(Ordering::Acquire) => {
                    Help::fallback(&ai::fallback_text(&route, ManualFallback::Cancelled))
                }
                Ok(_) if !ai::still_chosen(&app, ai::Scope::Review, &route.key()) => {
                    Help::fallback(ai::SETTINGS_CHANGED)
                }
                Ok(outcome) => Help {
                    outcome: Some(outcome),
                    fallback: None,
                },
                Err(reason) => Help::fallback(&format!(
                    "{} Nothing was changed.",
                    ai::fallback_text(&route, reason)
                )),
            })
        })();
        requests.finish(request);
        result
    })
    .await
}

#[tauri::command]
pub fn cancel_ai_review(app: AppHandle, request: u64) {
    app.state::<ai::ReviewRequests>().inner().0.cancel(request);
}

#[cfg(test)]
mod tests {
    use super::*;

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
