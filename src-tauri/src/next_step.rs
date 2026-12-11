//! The next step after reading: push a branch, and open, read, edit and show
//! its pull request through the user's `gh`. Every command here runs on a
//! click. The pull request's state is read when a checkout is opened or
//! fetched, never in the background. The app never merges.
//!
//! Drafting a commit message or a pull request's text goes through the
//! agent-CLI path in `igc_core::ai_commit`. It is on by default when an agent
//! CLI whose isolation was proven is installed (Claude Code; see
//! docs/spikes/ai-commit), and the user can turn it off in Settings. Without
//! one, or turned off, the user writes the text.

use std::ffi::{OsStr, OsString};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use igc_core::ai_commit::{
    Capability, CommitMessageRequest, DiffConsent, MAX_DIFF_BYTES, ManualFallback, Provider,
    generate_commit_message, generate_pull_request_text, proven_provider,
};
use igc_core::git::Git;
use igc_core::git::sync::{SyncAction, SyncCredentials, SyncError};
use igc_core::repositories::CheckoutIdentity;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use super::actions::sync_error;
use super::catalog::for_checkout;
use super::commit::pending_patch;
use super::review::blocking;

const GH_READ_TIMEOUT: Duration = Duration::from_secs(20);
const GH_WRITE_TIMEOUT: Duration = Duration::from_secs(90);
const MAX_TITLE: usize = 256;
const MAX_BODY: usize = 64 * 1024;

/// The agent CLI that drafts text, when this build has verified one.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Assist {
    commit_draft: Option<&'static str>,
    pull_request_draft: Option<&'static str>,
    review_findings: Option<&'static str>,
    reading_order: Option<&'static str>,
    reason: Option<&'static str>,
}

/// An optional build-time pin to one reviewed Claude Code binary. Without it
/// the version range and the per-run init check apply (igc_core::ai_commit).
pub(super) fn reviewed_digest() -> Option<[u8; 32]> {
    let hex = option_env!("IGC_REVIEWED_CLAUDE_SHA256")?.trim();
    if hex.len() != 64 {
        return None;
    }
    let mut digest = [0; 32];
    for (index, byte) in digest.iter_mut().enumerate() {
        *byte = u8::from_str_radix(hex.get(index * 2..index * 2 + 2)?, 16).ok()?;
    }
    Some(digest)
}

const GATE_OFF: &str =
    "The app couldn’t confirm that Claude Code runs without tools here, so you write the message.";
const NOT_INSTALLED: &str = "Automatic messages need Claude Code, the only agent CLI the app has verified, so you write the message.";
const TURNED_OFF: &str = "Automatic messages are off in Settings, so you write the message.";

/// The drafting tool, from what is installed and the user's setting.
fn assist(turned_off: bool, installed: impl Fn(Capability) -> Option<Provider>) -> Assist {
    let tool = |capability| {
        if turned_off {
            None
        } else {
            installed(capability).map(Provider::name)
        }
    };
    let commit_draft = tool(Capability::CommitDraft);
    let pull_request_draft = tool(Capability::PullRequestDraft);
    let review_findings = tool(Capability::ReviewFindings);
    let reading_order = tool(Capability::ReadingOrder);
    Assist {
        commit_draft,
        pull_request_draft,
        review_findings,
        reading_order,
        reason: if turned_off {
            Some(TURNED_OFF)
        } else if [
            commit_draft,
            pull_request_draft,
            review_findings,
            reading_order,
        ]
        .into_iter()
        .all(|tool| tool.is_none())
        {
            Some(NOT_INSTALLED)
        } else {
            None
        },
    }
}

pub(super) fn drafts_turned_off(app: &AppHandle) -> bool {
    app.state::<Mutex<igc_core::store::Store>>()
        .lock()
        .ok()
        .and_then(|store| store.setting("aiDrafts").ok().flatten())
        .is_some_and(|value| value == "off")
}

#[tauri::command]
pub fn commit_assist(app: AppHandle) -> Assist {
    assist(drafts_turned_off(&app), proven_provider)
}

/// What a draft request came back with: text, or why the user writes it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Draft {
    text: Option<String>,
    fallback: Option<String>,
}

#[derive(Default)]
pub struct Drafting(Mutex<Option<Arc<AtomicBool>>>);

fn fallback_text(reason: ManualFallback) -> &'static str {
    match reason {
        ManualFallback::Cancelled => "Stopped.",
        ManualFallback::DiffTooLarge => "The change exceeds Claude Code’s draft limit.",
        ManualFallback::LauncherMissing => "Install Claude Code to generate drafts.",
        ManualFallback::AuthenticationRequired => {
            "Run claude auth login and choose your Claude subscription, then try again."
        }
        ManualFallback::TimedOut => "Claude Code timed out.",
        ManualFallback::UnsupportedVersion => {
            "This Claude Code version is older than the one the app verified (2.1.332), so you write the message."
        }
        ManualFallback::UnsupportedAuthentication => {
            "Drafting requires a Claude subscription login."
        }
        ManualFallback::UnverifiedLauncher | ManualFallback::IsolationUnverified => GATE_OFF,
        _ => "Claude Code couldn’t generate a draft.",
    }
}

fn draft_with(
    app: &AppHandle,
    checkout: &Path,
    input: &[u8],
    capability: Capability,
    generate: fn(CommitMessageRequest<'_>, &AtomicBool) -> Result<String, ManualFallback>,
) -> Draft {
    if drafts_turned_off(app) {
        return Draft {
            text: None,
            fallback: Some(TURNED_OFF.into()),
        };
    }
    let Some(provider) = proven_provider(capability) else {
        return Draft {
            text: None,
            fallback: Some(NOT_INSTALLED.into()),
        };
    };
    let cancelled = Arc::new(AtomicBool::new(false));
    if let Ok(mut current) = app.state::<Drafting>().0.lock()
        && let Some(previous) = current.replace(cancelled.clone())
    {
        previous.store(true, Ordering::Release);
    }
    let request = CommitMessageRequest {
        provider,
        // The click follows the one-time notice naming the tool that gets the diff.
        consent: DiffConsent::GrantedFor(provider),
        checkout,
        diff: input,
        reviewed_claude_sha256: reviewed_digest(),
    };
    match generate(request, &cancelled) {
        Ok(text) => Draft {
            text: Some(text),
            fallback: None,
        },
        Err(reason) => Draft {
            text: None,
            fallback: Some(fallback_text(reason).into()),
        },
    }
}

#[tauri::command]
pub async fn draft_commit_message(
    app: AppHandle,
    checkout_id: String,
    confirmation: u64,
) -> Result<Draft, String> {
    blocking(move || {
        let patch = pending_patch(&app, &checkout_id, confirmation)
            .ok_or("This selection expired. Prepare the commit again.")?;
        let root = for_checkout(&app, &checkout_id, |_, checkout| Ok(checkout.root.clone()))?;
        Ok(draft_with(
            &app,
            &root,
            &patch,
            Capability::CommitDraft,
            generate_commit_message,
        ))
    })
    .await
}

#[tauri::command]
pub async fn draft_pull_request(app: AppHandle, checkout_id: String) -> Result<Draft, String> {
    blocking(move || {
        let (root, input) = for_checkout(&app, &checkout_id, |git, checkout| {
            let work = git
                .work_base(&checkout.root, 0)
                .map_err(super::review::string_error)?;
            let mut input = String::from("Commits on this branch, newest first:\n");
            for commit in &work.commits {
                input.push_str("- ");
                input.push_str(&commit.subject);
                input.push('\n');
            }
            input.truncate(input.floor_char_boundary(MAX_DIFF_BYTES));
            Ok((checkout.root.clone(), input.into_bytes()))
        })?;
        Ok(draft_with(
            &app,
            &root,
            &input,
            Capability::PullRequestDraft,
            generate_pull_request_text,
        ))
    })
    .await
}

#[tauri::command]
pub fn cancel_draft(app: AppHandle) {
    if let Ok(current) = app.state::<Drafting>().0.lock()
        && let Some(flag) = current.as_ref()
    {
        flag.store(true, Ordering::Release);
    }
}

/// Pushes the checkout's branch: through its upstream, or to its push
/// remote with an upstream recorded when it has none yet.
fn push(
    git: &Git,
    checkout: &CheckoutIdentity,
    expected_head: &str,
    expected_branch: &str,
    set_upstream: bool,
) -> Result<(), String> {
    let target = git.sync_target(&checkout.root).map_err(sync_error)?;
    if target.head != expected_head
        || target.branch.strip_prefix(b"refs/heads/") != Some(expected_branch.as_bytes())
        || target.common_dir != checkout.common_dir
    {
        return Err("The checkout changed. Refresh the review and try again.".into());
    }
    let credentials = SyncCredentials::default();
    if target.upstream.is_some() {
        git.sync(&target, SyncAction::Push, &credentials)
            .map_err(sync_error)
    } else if !set_upstream {
        Err(
            "The branch has no upstream. Refresh the review and confirm before publishing it."
                .into(),
        )
    } else {
        git.publish(&target, &credentials).map(|_| ()).map_err(|error| match error {
            SyncError::NoUpstream => "This repository has no remote to push to.".into(),
            SyncError::UnsupportedUpstream => {
                "The app can’t tell which remote to push this branch to. Push it from your agent or a terminal.".into()
            }
            other => sync_error(other),
        })
    }
}

#[tauri::command]
pub async fn push_branch(
    app: AppHandle,
    checkout_id: String,
    expected_head: String,
    expected_branch: String,
    set_upstream: bool,
) -> Result<(), String> {
    blocking(move || {
        for_checkout(&app, &checkout_id, |git, checkout| {
            push(
                git,
                checkout,
                &expected_head,
                &expected_branch,
                set_upstream,
            )
        })
    })
    .await
}

/// `gh` as the app finds it: on PATH, signed in or not.
#[derive(Serialize)]
#[serde(tag = "gh", rename_all = "camelCase")]
pub enum PullRequestState {
    Missing,
    SignedOut,
    Ready {
        #[serde(rename = "pullRequest")]
        pull_request: Option<PullRequest>,
    },
    Unavailable {
        reason: String,
    },
}

#[derive(Serialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PullRequest {
    number: u64,
    title: String,
    body: String,
    url: String,
    /// OPEN, CLOSED or MERGED.
    state: String,
    draft: bool,
    /// "Checks passing", "Checks failing", "Checks running" or "No checks".
    checks: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GhPullRequest {
    number: u64,
    title: String,
    #[serde(default)]
    body: String,
    url: String,
    state: String,
    #[serde(default)]
    is_draft: bool,
    #[serde(default)]
    status_check_rollup: Vec<GhCheck>,
}

#[derive(Deserialize)]
struct GhCheck {
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    conclusion: Option<String>,
    #[serde(default)]
    state: Option<String>,
}

const PR_FIELDS: &str = "number,title,body,url,state,isDraft,statusCheckRollup";

fn checks_summary(checks: &[GhCheck]) -> &'static str {
    let upper = |value: &Option<String>| value.as_deref().unwrap_or_default().to_ascii_uppercase();
    if checks.is_empty() {
        return "No checks";
    }
    let failing = checks.iter().any(|check| {
        matches!(
            upper(&check.conclusion).as_str(),
            "FAILURE" | "CANCELLED" | "TIMED_OUT" | "ACTION_REQUIRED" | "STARTUP_FAILURE"
        ) || matches!(upper(&check.state).as_str(), "FAILURE" | "ERROR")
    });
    if failing {
        return "Checks failing";
    }
    let running = checks.iter().any(|check| {
        let status = upper(&check.status);
        (!status.is_empty() && status != "COMPLETED") || upper(&check.state) == "PENDING"
    });
    if running {
        "Checks running"
    } else {
        "Checks passing"
    }
}

fn parse_pull_request(stdout: &[u8]) -> Result<PullRequest, String> {
    let found: GhPullRequest = serde_json::from_slice(stdout)
        .map_err(|_| "gh answered in a form the app doesn’t know.")?;
    Ok(PullRequest {
        number: found.number,
        title: found.title,
        body: found.body,
        url: found.url,
        state: found.state.to_ascii_uppercase(),
        draft: found.is_draft,
        checks: checks_summary(&found.status_check_rollup).into(),
    })
}

/// Finds `gh` on PATH: `gh.exe`, or a `gh.cmd` shim.
fn find_gh(path: Option<OsString>) -> Option<PathBuf> {
    let path = path?;
    for dir in std::env::split_paths(&path) {
        if !dir.is_absolute() {
            continue;
        }
        for name in ["gh.exe", "gh.cmd"] {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn gh_command(gh: &Path, cwd: &Path) -> Command {
    let mut command = Command::new(gh);
    command.current_dir(cwd);
    for (name, _) in std::env::vars_os() {
        if name
            .to_string_lossy()
            .get(..4)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("GIT_"))
        {
            command.env_remove(name);
        }
    }
    command.envs([
        ("GH_PROMPT_DISABLED", "1"),
        ("GH_NO_UPDATE_NOTIFIER", "1"),
        ("GH_NO_EXTENSION_UPDATE_NOTIFIER", "1"),
        ("GH_SPINNER_DISABLED", "1"),
        ("NO_COLOR", "1"),
        ("CLICOLOR", "0"),
        ("GIT_TERMINAL_PROMPT", "0"),
        ("GIT_OPTIONAL_LOCKS", "0"),
    ]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// Runs `gh` with a deadline. Its output is read on threads so a full pipe
/// cannot stall it, and it is stopped when the deadline passes.
fn run_gh(
    gh: &Path,
    cwd: &Path,
    args: &[&OsStr],
    input: Option<&[u8]>,
    timeout: Duration,
) -> Result<Output, String> {
    let mut command = gh_command(gh, cwd);
    command
        .args(args)
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command
        .spawn()
        .map_err(|_| "The app couldn’t start gh.".to_string())?;
    if let Some(bytes) = input
        && let Some(mut stdin) = child.stdin.take()
    {
        let _ = stdin.write_all(bytes);
    }
    let reader = |pipe: Option<Box<dyn Read + Send>>| {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            if let Some(pipe) = pipe {
                let _ = pipe.take(4 * 1024 * 1024).read_to_end(&mut bytes);
            }
            bytes
        })
    };
    let stdout = reader(
        child
            .stdout
            .take()
            .map(|pipe| Box::new(pipe) as Box<dyn Read + Send>),
    );
    let stderr = reader(
        child
            .stderr
            .take()
            .map(|pipe| Box::new(pipe) as Box<dyn Read + Send>),
    );
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("gh took too long to answer.".into());
            }
        }
    };
    Ok(Output {
        status,
        stdout: stdout.join().unwrap_or_default(),
        stderr: stderr.join().unwrap_or_default(),
    })
}

fn signed_in(gh: &Path, cwd: &Path) -> Result<bool, String> {
    let output = run_gh(
        gh,
        cwd,
        &[OsStr::new("auth"), OsStr::new("status")],
        None,
        GH_READ_TIMEOUT,
    )?;
    Ok(output.status.success())
}

fn view(gh: &Path, cwd: &Path, selector: &OsStr) -> Result<Option<PullRequest>, String> {
    let output = run_gh(
        gh,
        cwd,
        &[
            OsStr::new("pr"),
            OsStr::new("view"),
            selector,
            OsStr::new("--json"),
            OsStr::new(PR_FIELDS),
        ],
        None,
        GH_READ_TIMEOUT,
    )?;
    if output.status.success() {
        return parse_pull_request(&output.stdout).map(Some);
    }
    if String::from_utf8_lossy(&output.stderr)
        .to_ascii_lowercase()
        .contains("no pull requests found")
    {
        return Ok(None);
    }
    Err(gh_failure(&output, "read the pull request"))
}

fn gh_failure(output: &Output, doing: &str) -> String {
    let detail = String::from_utf8_lossy(&output.stderr);
    let line = detail
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default();
    let line: String = line
        .chars()
        .filter(|ch| !ch.is_control())
        .take(240)
        .collect();
    if line.is_empty() {
        format!("gh couldn’t {doing}.")
    } else {
        format!("gh couldn’t {doing}: {line}")
    }
}

fn state_for(gh: Option<PathBuf>, cwd: &Path, branch: Option<&str>) -> PullRequestState {
    let Some(gh) = gh else {
        return PullRequestState::Missing;
    };
    match signed_in(&gh, cwd) {
        Ok(false) => return PullRequestState::SignedOut,
        Err(reason) => return PullRequestState::Unavailable { reason },
        Ok(true) => {}
    }
    let Some(branch) = branch else {
        return PullRequestState::Ready { pull_request: None };
    };
    match view(&gh, cwd, OsStr::new(branch)) {
        Ok(pull_request) => PullRequestState::Ready { pull_request },
        Err(reason) => PullRequestState::Unavailable { reason },
    }
}

fn checkout_root(app: &AppHandle, checkout_id: &str) -> Result<PathBuf, String> {
    for_checkout(app, checkout_id, |_, checkout| Ok(checkout.root.clone()))
}

/// Read when a checkout is opened or fetched, and after the app's own
/// pull request actions. Never polled.
#[tauri::command]
pub async fn pull_request_state(
    app: AppHandle,
    checkout_id: String,
    branch: Option<String>,
) -> Result<PullRequestState, String> {
    blocking(move || {
        let root = checkout_root(&app, &checkout_id)?;
        Ok(state_for(
            find_gh(std::env::var_os("PATH")),
            &root,
            branch.as_deref(),
        ))
    })
    .await
}

fn checked_text(title: &str, body: &str) -> Result<(), String> {
    if title.trim().is_empty() {
        return Err("A pull request needs a title.".into());
    }
    if title.len() > MAX_TITLE || title.contains(['\n', '\r']) || body.len() > MAX_BODY {
        return Err("The title or description is too long.".into());
    }
    Ok(())
}

fn ready_gh(cwd: &Path) -> Result<PathBuf, String> {
    let gh = find_gh(std::env::var_os("PATH")).ok_or(
        "Install GitHub CLI (gh) and sign in with “gh auth login” to open pull requests from here.",
    )?;
    if !signed_in(&gh, cwd)? {
        return Err(
            "Sign in to GitHub CLI with “gh auth login” to open pull requests from here.".into(),
        );
    }
    Ok(gh)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn create_pull_request(
    app: AppHandle,
    checkout_id: String,
    expected_head: String,
    expected_branch: String,
    base: String,
    title: String,
    body: String,
    set_upstream: bool,
) -> Result<PullRequest, String> {
    blocking(move || {
        checked_text(&title, &body)?;
        if base.is_empty() || base.starts_with('-') || base == expected_branch {
            return Err("This branch has no base branch to open a pull request against.".into());
        }
        let root = checkout_root(&app, &checkout_id)?;
        let gh = ready_gh(&root)?;
        for_checkout(&app, &checkout_id, |git, checkout| {
            push(
                git,
                checkout,
                &expected_head,
                &expected_branch,
                set_upstream,
            )
        })?;
        let output = run_gh(
            &gh,
            &root,
            &[
                OsStr::new("pr"),
                OsStr::new("create"),
                OsStr::new("--head"),
                OsStr::new(&expected_branch),
                OsStr::new("--base"),
                OsStr::new(&base),
                OsStr::new("--title"),
                OsStr::new(title.trim()),
                OsStr::new("--body-file"),
                OsStr::new("-"),
            ],
            Some(body.as_bytes()),
            GH_WRITE_TIMEOUT,
        )?;
        if !output.status.success() {
            return Err(format!(
                "The branch was pushed. {}",
                gh_failure(&output, "open the pull request")
            ));
        }
        let url = String::from_utf8_lossy(&output.stdout)
            .lines()
            .map(str::trim)
            .rfind(|line| line.starts_with("https://"))
            .map(str::to_owned)
            .ok_or("The branch was pushed, but gh didn’t say which pull request it opened.")?;
        view(&gh, &root, OsStr::new(&url))?
            .ok_or_else(|| "The pull request was opened, but gh couldn’t read it back.".into())
    })
    .await
}

#[tauri::command]
pub async fn edit_pull_request(
    app: AppHandle,
    checkout_id: String,
    number: u64,
    title: String,
    body: String,
) -> Result<PullRequest, String> {
    blocking(move || {
        checked_text(&title, &body)?;
        let root = checkout_root(&app, &checkout_id)?;
        let gh = ready_gh(&root)?;
        let number = OsString::from(number.to_string());
        let output = run_gh(
            &gh,
            &root,
            &[
                OsStr::new("pr"),
                OsStr::new("edit"),
                &number,
                OsStr::new("--title"),
                OsStr::new(title.trim()),
                OsStr::new("--body-file"),
                OsStr::new("-"),
            ],
            Some(body.as_bytes()),
            GH_WRITE_TIMEOUT,
        )?;
        if !output.status.success() {
            return Err(gh_failure(&output, "change the pull request"));
        }
        view(&gh, &root, &number)?.ok_or_else(|| "gh couldn’t read the pull request back.".into())
    })
    .await
}

/// Opens the pull request in the browser through `gh pr view --web`.
#[tauri::command]
pub async fn open_pull_request(
    app: AppHandle,
    checkout_id: String,
    number: u64,
) -> Result<(), String> {
    blocking(move || {
        let root = checkout_root(&app, &checkout_id)?;
        let gh = find_gh(std::env::var_os("PATH")).ok_or("GitHub CLI (gh) isn’t installed.")?;
        let number = OsString::from(number.to_string());
        let output = run_gh(
            &gh,
            &root,
            &[
                OsStr::new("pr"),
                OsStr::new("view"),
                &number,
                OsStr::new("--web"),
            ],
            None,
            GH_READ_TIMEOUT,
        )?;
        if output.status.success() {
            Ok(())
        } else {
            Err(gh_failure(&output, "open the pull request"))
        }
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summarizes_checks() {
        let check = |status: &str, conclusion: &str| GhCheck {
            status: Some(status.into()),
            conclusion: Some(conclusion.into()),
            state: None,
        };
        assert_eq!(checks_summary(&[]), "No checks");
        assert_eq!(
            checks_summary(&[check("COMPLETED", "SUCCESS")]),
            "Checks passing"
        );
        assert_eq!(
            checks_summary(&[check("COMPLETED", "SUCCESS"), check("IN_PROGRESS", "")]),
            "Checks running"
        );
        assert_eq!(
            checks_summary(&[check("IN_PROGRESS", ""), check("COMPLETED", "FAILURE")]),
            "Checks failing"
        );
        let status = GhCheck {
            status: None,
            conclusion: None,
            state: Some("PENDING".into()),
        };
        assert_eq!(checks_summary(&[status]), "Checks running");
    }

    #[test]
    fn reads_a_pull_request_from_gh_json() {
        let parsed = parse_pull_request(
            br#"{"number":7,"title":"Add login","url":"https://github.com/o/r/pull/7","state":"OPEN","isDraft":false,"statusCheckRollup":[]}"#,
        )
        .unwrap();
        assert_eq!(parsed.number, 7);
        assert_eq!(parsed.checks, "No checks");
        assert!(parse_pull_request(b"not json").is_err());
    }

    #[test]
    fn finds_gh_only_in_absolute_path_entries() {
        let dir = std::env::temp_dir().join(format!("igc-find-gh-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(find_gh(Some(dir.as_os_str().into())), None);
        std::fs::write(dir.join("gh.cmd"), "@echo off\r\n").unwrap();
        let found = find_gh(Some(dir.as_os_str().into()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(found, Some(dir.join("gh.cmd")));
        assert_eq!(find_gh(Some(OsString::from("relative"))), None);
        assert_eq!(find_gh(None), None);
    }

    #[test]
    fn rejects_empty_or_multiline_titles() {
        assert!(checked_text("", "").is_err());
        assert!(checked_text("Two\nlines", "").is_err());
        assert!(checked_text("Fine", "Body\nwith lines").is_ok());
    }

    #[test]
    fn drafting_is_on_by_default_with_a_proven_tool_and_off_when_turned_off() {
        let installed =
            |capability| (capability == Capability::CommitDraft).then_some(Provider::ClaudeCode);
        let on = assist(false, installed);
        assert_eq!(on.commit_draft, Some("Claude Code"));
        assert_eq!(on.pull_request_draft, None);
        assert_eq!(on.review_findings, None);
        assert_eq!(on.reading_order, None);
        assert_eq!(on.reason, None);
        let off = assist(true, installed);
        assert_eq!((off.commit_draft, off.reason), (None, Some(TURNED_OFF)));
        let none = assist(false, |_| None);
        assert_eq!(
            (none.commit_draft, none.reason),
            (None, Some(NOT_INSTALLED))
        );
    }
}
