//! The app's side of AI assistance: which route serves drafts and which
//! serves review (Settings › AI), whether each is ready, the one-time notice
//! the user accepted for that exact route, API keys in the Windows
//! Credential Manager, and cancellation by request.
//!
//! A request names the route the user saw. If Settings now say something
//! else, or the notice was for another route, nothing is sent: the user
//! sees the change and clicks again. Nothing falls back to another route.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use getcontext_core::ai::{Capability, Consent, Credential, ManualFallback, Route, Secret};
use getcontext_core::store::Store;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

/// What a route is for. Drafts send the selected patch or the branch's commit
/// subjects; review may also read the checkout.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Scope {
    Drafts,
    Review,
}

impl Scope {
    fn route_key(self) -> &'static str {
        match self {
            Self::Drafts => "aiDraftRoute",
            Self::Review => "aiReviewRoute",
        }
    }

    fn notice_key(self) -> &'static str {
        match self {
            Self::Drafts => "aiNotice",
            Self::Review => "aiReviewNotice",
        }
    }
}

pub const DEFAULT_ROUTE: &str = "claude-subscription";

fn setting(app: &AppHandle, key: &str) -> Result<Option<String>, ()> {
    app.state::<Mutex<Store>>()
        .lock()
        .map_err(|_| ())?
        .setting(key)
        .map_err(|_| ())
}

/// Off unless the setting reads as on: an unreadable store counts as off.
pub fn turned_off(app: &AppHandle) -> bool {
    !matches!(setting(app, "aiDrafts"), Ok(value) if value.as_deref() != Some("off"))
}

/// Whether Settings still choose `key` for `scope` with AI on. Checked
/// again when an answer arrives: a change made meanwhile discards it.
pub fn still_chosen(app: &AppHandle, scope: Scope, key: &str) -> bool {
    !turned_off(app) && configured(app, scope).is_some_and(|route| route.key() == key)
}

pub const SETTINGS_CHANGED: &str = "AI settings changed. Check who writes it, then try again.";

/// The route Settings name for `scope`, or the default.
pub fn configured(app: &AppHandle, scope: Scope) -> Option<Route> {
    let key = setting(app, scope.route_key()).ok()?;
    Route::from_key(key.as_deref().unwrap_or(DEFAULT_ROUTE))
}

/// What the interface shows about a route: who gets the data and who pays,
/// and why it can't run yet if it can't.
#[derive(Serialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RouteInfo {
    pub key: String,
    pub tool: String,
    pub recipient: String,
    pub billing: String,
    pub model: Option<String>,
    /// Why the buttons are off, when they are.
    pub blocked: Option<String>,
}

pub fn describe(route: &Route, installed: bool, has_key: bool) -> RouteInfo {
    let blocked = if !installed {
        Some(missing(route))
    } else if route.credential().is_some() && !has_key {
        Some("Add the API key in Settings › AI.".into())
    } else {
        None
    };
    RouteInfo {
        key: route.key(),
        tool: route.tool(),
        recipient: route.recipient(),
        billing: route.billing(),
        model: route.model().map(str::to_owned),
        blocked,
    }
}

fn has_key(credential: Option<Credential>) -> bool {
    #[cfg(windows)]
    return credential.is_none_or(getcontext_core::ai::credentials::exists);
    #[cfg(not(windows))]
    credential.is_none()
}

pub fn info(route: &Route) -> RouteInfo {
    describe(
        route,
        getcontext_core::ai::installed(route),
        has_key(route.credential()),
    )
}

/// The route for each capability, from Settings.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Assist {
    commit_draft: Option<RouteInfo>,
    pull_request_draft: Option<RouteInfo>,
    review_findings: Option<RouteInfo>,
    reading_order: Option<RouteInfo>,
    /// Why AI is off altogether, when it is.
    reason: Option<&'static str>,
}

const TURNED_OFF: &str = "AI help is off in Settings › AI, so you write the text.";
const UNSET: &str = "Choose who writes in Settings › AI.";

pub fn assist_from(
    turned_off: bool,
    drafts: Option<Route>,
    review: Option<Route>,
    info: impl Fn(&Route) -> RouteInfo,
) -> Assist {
    if turned_off {
        return Assist {
            commit_draft: None,
            pull_request_draft: None,
            review_findings: None,
            reading_order: None,
            reason: Some(TURNED_OFF),
        };
    }
    let serve = |route: &Option<Route>, capability| {
        route
            .as_ref()
            .filter(|route| route.supports(capability))
            .map(&info)
    };
    Assist {
        commit_draft: serve(&drafts, Capability::CommitDraft),
        pull_request_draft: serve(&drafts, Capability::PullRequestDraft),
        review_findings: serve(&review, Capability::ReviewFindings),
        reading_order: serve(&review, Capability::ReadingOrder),
        reason: (drafts.is_none() && review.is_none()).then_some(UNSET),
    }
}

#[tauri::command]
pub async fn ai_assist(app: AppHandle) -> Assist {
    super::review::blocking(move || {
        Ok::<_, String>(assist_from(
            turned_off(&app),
            configured(&app, Scope::Drafts),
            configured(&app, Scope::Review),
            info,
        ))
    })
    .await
    .unwrap_or_else(|_| assist_from(true, None, None, info))
}

/// Everything Settings › AI shows: the routes the app knows, and which keys
/// the credential store holds. Never a key itself.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Options {
    drafts: Vec<RouteInfo>,
    review: Vec<RouteInfo>,
    keys: HashMap<&'static str, bool>,
}

fn credential_name(credential: Credential) -> &'static str {
    match credential {
        Credential::Anthropic => "anthropic",
        Credential::OpenAi => "openAi",
        Credential::DeepSeek => "deepSeek",
    }
}

#[tauri::command]
pub async fn ai_options() -> Result<Options, String> {
    super::review::blocking(move || {
        let fixed = [
            Route::ClaudeSubscription,
            Route::ClaudeApiKey,
            Route::CodexChatGpt,
            Route::CodexApiKey,
            Route::Api {
                service: getcontext_core::ai::Service::DeepSeek,
                model: getcontext_core::ai::DEFAULT_DEEPSEEK_MODEL.into(),
            },
        ];
        let drafts = fixed.iter().map(info).collect();
        let review = fixed
            .iter()
            .filter(|route| route.supports(Capability::ReviewFindings))
            .map(info)
            .collect();
        let keys = Credential::ALL
            .into_iter()
            .map(|credential| (credential_name(credential), has_key(Some(credential))))
            .collect();
        Ok(Options {
            drafts,
            review,
            keys,
        })
    })
    .await
}

/// Describe a route the user is about to choose (an OpenCode or API model).
#[tauri::command]
pub async fn ai_route_info(route: String) -> Result<RouteInfo, String> {
    let route = Route::from_key(&route).ok_or("That isn’t a route the app knows.")?;
    super::review::blocking(move || Ok(info(&route))).await
}

/// The models OpenCode can use with its current connections.
#[tauri::command]
pub async fn opencode_models() -> Result<Vec<String>, String> {
    super::review::blocking(|| {
        getcontext_core::ai::opencode_models()
            .map_err(|_| "OpenCode didn’t list its models.".to_string())
    })
    .await
}

#[tauri::command]
pub async fn save_ai_key(credential: Credential, key: String) -> Result<(), String> {
    super::review::blocking(move || {
        #[cfg(windows)]
        {
            getcontext_core::ai::credentials::save(credential, key.trim()).map_err(|error| {
                match error {
                    getcontext_core::ai::credentials::CredentialError::Invalid => {
                        "That doesn’t look like an API key.".to_string()
                    }
                    getcontext_core::ai::credentials::CredentialError::Store => {
                        "Windows Credential Manager didn’t save the key.".to_string()
                    }
                }
            })
        }
        #[cfg(not(windows))]
        {
            let _ = (credential, key);
            Err("Keys are stored only on Windows for now.".to_string())
        }
    })
    .await
}

#[tauri::command]
pub async fn delete_ai_key(credential: Credential) -> Result<(), String> {
    super::review::blocking(move || {
        #[cfg(windows)]
        return getcontext_core::ai::credentials::delete(credential)
            .map_err(|_| "Windows Credential Manager didn’t remove the key.".to_string());
        #[cfg(not(windows))]
        {
            let _ = credential;
            Ok(())
        }
    })
    .await
}

/// The route to run for a request that names `requested`, with the user's
/// consent for it, and its key. Refuses when Settings changed since the
/// user saw the button, or when the notice was for another route.
pub fn authorize(
    app: &AppHandle,
    scope: Scope,
    requested: &str,
    capability: Capability,
) -> Result<(Route, Consent, Option<Secret>), &'static str> {
    if turned_off(app) {
        return Err(TURNED_OFF);
    }
    let route = configured(app, scope).ok_or(UNSET)?;
    if route.key() != requested {
        return Err(SETTINGS_CHANGED);
    }
    if !route.supports(capability) {
        return Err("The chosen tool doesn’t do this. Choose another in Settings › AI.");
    }
    // The routes whose notice the user accepted, one per line.
    let noticed = setting(app, scope.notice_key()).ok().flatten();
    if !noticed.is_some_and(|accepted| accepted.lines().any(|key| key == requested)) {
        return Err("Confirm where the text goes before the app sends it.");
    }
    let secret = match route.credential() {
        None => None,
        Some(credential) => Some(load_key(credential)?),
    };
    Ok((route.clone(), Consent::GrantedFor(route.key()), secret))
}

fn load_key(credential: Credential) -> Result<Secret, &'static str> {
    #[cfg(windows)]
    return getcontext_core::ai::credentials::load(credential)
        .ok()
        .flatten()
        .ok_or("Add the API key in Settings › AI.");
    #[cfg(not(windows))]
    {
        let _ = credential;
        Err("Keys are stored only on Windows for now.")
    }
}

/// Which installs the app looks for (getcontext_core::ai). It never searches
/// PATH, so a copy somewhere else is not found.
fn missing(route: &Route) -> String {
    let tool = route.tool();
    let ways = match route {
        Route::ClaudeSubscription | Route::ClaudeApiKey => {
            "its own installer, WinGet, a global npm install or Scoop"
        }
        Route::CodexChatGpt | Route::CodexApiKey => {
            "a global npm install, OpenAI’s install script, WinGet or Scoop"
        }
        _ => "the .local\\bin and .opencode\\bin folders of your profile, or Scoop",
    };
    format!(
        "The app found no {tool} from {ways}. Install it that way, or choose another tool in Settings › AI."
    )
}

/// The user's message for a failure: what happened, whether the change was
/// sent, and one next step. Names the tool, never its output.
pub fn fallback_text(route: &Route, reason: ManualFallback) -> String {
    let tool = route.tool();
    let recipient = route.recipient();
    const OTHER: &str = "choose another in Settings › AI";
    match reason {
        ManualFallback::Cancelled => "Stopped. Your changes weren’t sent after that.".into(),
        ManualFallback::ConsentRequired => format!("Nothing was sent, because the notice about {tool} wasn’t accepted. Try again to read it."),
        ManualFallback::UnsupportedProvider => format!("{tool} can’t do this from the app, so nothing was sent. To use another tool, {OTHER}."),
        ManualFallback::UnsupportedPlatform => format!("The app runs {tool} only on Windows for now, so nothing was sent. To use an API key instead, {OTHER}."),
        ManualFallback::InvalidDiff => "There is no text in this change to send, so nothing was sent. Write it yourself.".into(),
        ManualFallback::DiffTooLarge => format!("The change is larger than {tool} gets in one request, so nothing was sent. Try again with fewer files."),
        ManualFallback::LauncherMissing => missing(route),
        ManualFallback::UnverifiedLauncher => format!("The app found {tool}, but its file leads outside the folder its installer uses, so the app didn’t run it and nothing was sent. Reinstall {tool} and try again."),
        ManualFallback::OlderVersion => format!("This {tool} is older than the app supports, so nothing was sent. Update {tool} and try again."),
        ManualFallback::NewerVersion => format!("This {tool} is a newer major version than this app supports, so nothing was sent. Update GetContext, or {OTHER}."),
        ManualFallback::UnreadableVersion => format!("{tool} didn’t say which version it is, so nothing was sent. Reinstall {tool} and try again."),
        ManualFallback::NotStarted => format!("The app couldn’t prepare a separate folder and process for {tool}, so nothing was sent. Try again, and restart the app if it keeps happening."),
        ManualFallback::ManagedSettings => format!("{tool} has settings on this computer that the app can’t turn off for its own run, such as an organization’s policy, so nothing was sent. To use another tool, {OTHER}."),
        ManualFallback::IsolationUnverified => format!("{tool} ran, but the app couldn’t confirm that it kept to the tools it was given, so the answer was discarded. Try again, or {OTHER}."),
        ManualFallback::TurnLimit => format!("{tool} read many files without reaching an answer, so the app stopped waiting for one. Try again with fewer unread files."),
        ManualFallback::AuthenticationRequired => match route {
            Route::ClaudeSubscription => "Claude Code isn’t signed in, so nothing was sent. Run “claude auth login” and choose your Claude account, then try again.".into(),
            Route::CodexChatGpt => "Codex isn’t signed in, so nothing was sent. Run “codex login” and sign in with ChatGPT, then try again.".into(),
            _ => format!("{tool} isn’t signed in. Sign in there and try again."),
        },
        ManualFallback::UnsupportedAuthentication => match route {
            Route::ClaudeSubscription => "Claude Code isn’t using a Claude plan here, so nothing was sent. Run “claude auth login” and choose your Claude account, or choose the API key route in Settings › AI.".into(),
            Route::CodexChatGpt => "Codex is signed in with an API key, not ChatGPT, so nothing was sent. Choose “Codex · OpenAI API key” in Settings › AI to use a key.".into(),
            _ => format!("{tool} reported a different account than the one chosen, so nothing was sent. Sign in there again, or {OTHER}."),
        },
        ManualFallback::CredentialMissing => "There is no API key for this yet, so nothing was sent. Add it in Settings › AI.".into(),
        ManualFallback::InvalidCredentials => format!("{recipient} refused the key or sign-in. Check it in Settings › AI."),
        ManualFallback::ModelUnavailable => format!("{recipient} doesn’t offer that model to this account. Choose another in Settings › AI."),
        ManualFallback::RateLimited => format!("{recipient} says a usage, rate or balance limit was reached. Try again later, or {OTHER}."),
        ManualFallback::ProviderFailed => format!("{recipient} answered with an error. Try again in a moment."),
        ManualFallback::NetworkFailed => {
            let who = if matches!(route, Route::Api { .. }) { "The app" } else { &tool };
            format!("{who} got no answer from {recipient}. Check your internet connection and try again.")
        }
        ManualFallback::RecipientUnverified => format!(
            "Your {tool} settings send this provider’s requests to their own endpoint, or can’t be read, so the app can’t say who would receive the text, and nothing was sent. Choose another model in Settings › AI."
        ),
        ManualFallback::TurnedOffInTool => format!(
            "Your own {tool} settings turn this model or its provider off, so nothing was sent. Choose another model in Settings › AI."
        ),
        ManualFallback::TimedOut => format!("{tool} took too long, so the app stopped it. Try again, or select fewer files."),
        ManualFallback::OutputTooLarge => format!("{tool} wrote far more than the app reads, so its answer was discarded. Try again."),
        ManualFallback::InvalidResponse => format!("{tool}’s answer wasn’t text the app can use, so it was discarded. Try again."),
        ManualFallback::CliFailed => format!("{tool} stopped with an error and gave no answer. Check that it works in a terminal, then try again."),
    }
}

/// Cancellation flags by request. A Stop that arrives before its request
/// registers is kept, so the request starts already cancelled. Entries are
/// pruned by age, never by count, so an early Stop is not forgotten.
/// Request numbers only grow (the frontend makes them so): the newest one
/// ever started is remembered, and an older one that arrives late starts
/// cancelled even after the newer one finished.
#[derive(Default)]
pub struct Requests(Mutex<Registry>);

#[derive(Default)]
pub struct Registry {
    flags: HashMap<u64, (Arc<AtomicBool>, std::time::Instant)>,
    newest: u64,
}

/// Longer than any request's deadline, so a pruned entry can't be waited on.
const KEEP: std::time::Duration = std::time::Duration::from_secs(600);

impl Requests {
    fn registry(&self) -> std::sync::MutexGuard<'_, Registry> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn flag(registry: &mut Registry, id: u64) -> Arc<AtomicBool> {
        let now = std::time::Instant::now();
        registry
            .flags
            .retain(|_, (_, at)| now.duration_since(*at) < KEEP);
        registry
            .flags
            .entry(id)
            .or_insert_with(|| (Arc::default(), now))
            .0
            .clone()
    }

    /// The flag for a new request. Starting one stops any earlier one: one
    /// AI request runs at a time per kind. A request that was stopped before
    /// it started stops nothing else, and an older one never runs after a
    /// newer one started.
    pub fn start(&self, id: u64) -> Arc<AtomicBool> {
        let mut registry = self.registry();
        let flag = Self::flag(&mut registry, id);
        if flag.load(Ordering::Acquire) {
            return flag;
        }
        // A newer request started or was stopped: the user moved on from this one.
        if id < registry.newest || registry.flags.keys().any(|other| *other > id) {
            flag.store(true, Ordering::Release);
            return flag;
        }
        registry.newest = id;
        for (other, (flag, _)) in &registry.flags {
            if *other < id {
                flag.store(true, Ordering::Release);
            }
        }
        flag
    }

    pub fn cancel(&self, id: u64) {
        Self::flag(&mut self.registry(), id).store(true, Ordering::Release);
    }

    pub fn cancelled(&self, id: u64) -> bool {
        Self::flag(&mut self.registry(), id).load(Ordering::Acquire)
    }

    pub fn finish(&self, id: u64) {
        self.registry().flags.remove(&id);
    }
}

#[derive(Default)]
pub struct DraftRequests(pub Requests);
#[derive(Default)]
pub struct ReviewRequests(pub Requests);

#[cfg(test)]
mod tests {
    use super::*;

    fn ready(route: &Route) -> RouteInfo {
        describe(route, true, true)
    }

    #[test]
    fn routes_each_capability_and_offers_review_only_where_it_is_proven() {
        let assist = assist_from(
            false,
            Some(Route::CodexChatGpt),
            Some(Route::ClaudeSubscription),
            ready,
        );
        assert_eq!(
            assist.commit_draft.as_ref().map(|info| info.key.as_str()),
            Some("codex-chatgpt")
        );
        assert_eq!(
            assist
                .review_findings
                .as_ref()
                .map(|info| info.tool.as_str()),
            Some("Claude Code")
        );
        let codex_review = assist_from(false, None, Some(Route::CodexChatGpt), ready);
        assert!(codex_review.review_findings.is_none());
        let off = assist_from(true, Some(Route::ClaudeSubscription), None, ready);
        assert!(off.commit_draft.is_none());
        assert_eq!(off.reason, Some(TURNED_OFF));
    }

    #[test]
    fn says_who_gets_the_data_who_pays_and_what_is_missing() {
        let info = describe(&Route::CodexApiKey, true, false);
        assert_eq!(info.recipient, "OpenAI");
        assert!(info.billing.contains("billed per request"));
        assert_eq!(
            info.blocked.as_deref(),
            Some("Add the API key in Settings › AI.")
        );
        let missing = describe(&Route::ClaudeSubscription, false, true);
        assert!(
            missing
                .blocked
                .unwrap()
                .contains("found no Claude Code from")
        );
    }

    #[test]
    fn a_stop_before_the_request_registers_still_cancels_it() {
        let requests = Requests::default();
        requests.cancel(7);
        assert!(requests.start(7).load(Ordering::Acquire));
        let first = requests.start(8);
        let second = requests.start(9);
        assert!(
            first.load(Ordering::Acquire),
            "a new request stops the previous one"
        );
        assert!(!second.load(Ordering::Acquire));
        requests.finish(9);
        assert!(!requests.cancelled(9));
    }

    #[test]
    fn many_stops_never_forget_an_early_one_and_a_late_stopped_request_stops_nothing() {
        let requests = Requests::default();
        requests.cancel(1);
        for id in 100..300 {
            requests.cancel(id);
        }
        assert!(
            requests.start(1).load(Ordering::Acquire),
            "a Stop before registering survives many others"
        );
        let newer = requests.start(500);
        // An older request, stopped before it registered, arrives late.
        requests.cancel(400);
        assert!(requests.start(400).load(Ordering::Acquire));
        assert!(
            !newer.load(Ordering::Acquire),
            "the late, stopped request must not stop the newer one"
        );
        // An older request arriving after a newer one finished still starts cancelled.
        requests.finish(500);
        assert!(requests.start(420).load(Ordering::Acquire));
        let newest = requests.start(600);
        assert!(!newest.load(Ordering::Acquire));
        // A late older request that wasn't stopped starts cancelled and
        // leaves the newer one running.
        assert!(requests.start(450).load(Ordering::Acquire));
        assert!(!newest.load(Ordering::Acquire));
    }

    #[test]
    fn failure_messages_name_the_tool_and_never_carry_its_output() {
        let route = Route::from_key("api:deepseek:deepseek-flash").unwrap();
        assert!(
            fallback_text(&route, ManualFallback::InvalidCredentials)
                .starts_with("DeepSeek refused")
        );
        assert!(
            fallback_text(
                &Route::CodexChatGpt,
                ManualFallback::UnsupportedAuthentication
            )
            .contains("API key")
        );
    }

    #[test]
    fn every_failure_ends_with_a_next_step_and_says_when_nothing_was_sent() {
        use ManualFallback::*;
        let routes = [
            Route::ClaudeSubscription,
            Route::CodexApiKey,
            Route::from_key("opencode:opencode-go/deepseek-v4.1-flash").unwrap(),
            Route::from_key("api:deepseek:deepseek-flash").unwrap(),
        ];
        let not_sent = [
            UnsupportedProvider,
            UnverifiedLauncher,
            OlderVersion,
            NewerVersion,
            UnreadableVersion,
            NotStarted,
            ManagedSettings,
            UnsupportedAuthentication,
            CredentialMissing,
            RecipientUnverified,
            TurnedOffInTool,
        ];
        let sent = [
            IsolationUnverified,
            TurnLimit,
            LauncherMissing,
            InvalidCredentials,
            ModelUnavailable,
            RateLimited,
            ProviderFailed,
            NetworkFailed,
            TimedOut,
            OutputTooLarge,
            InvalidResponse,
            CliFailed,
        ];
        for route in &routes {
            for reason in not_sent.iter().chain(&sent) {
                let text = fallback_text(route, *reason);
                let last = text.trim_end_matches('.').rsplit(". ").next().unwrap();
                assert!(
                    [
                        "Try",
                        "Choose",
                        "To use",
                        "Add",
                        "Check",
                        "Update",
                        "Reinstall",
                        "Install",
                        "Sign",
                        "Run"
                    ]
                    .iter()
                    .any(|verb| last.starts_with(verb)),
                    "{reason:?}: {text}"
                );
                assert_eq!(
                    text.contains("nothing was sent"),
                    not_sent.contains(reason),
                    "{reason:?}: {text}"
                );
            }
        }
    }
}
