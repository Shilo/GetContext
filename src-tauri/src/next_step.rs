//! The next step after reading: push a branch, and open, read, edit and show
//! its pull request through the user's `gh`. Every command here runs on a
//! click. The pull request's state is read when a checkout is opened or
//! fetched, never in the background. The app never merges.
//!
//! Drafting a commit message or a pull request's text goes through the route
//! chosen in Settings › AI (`super::ai`, `getcontext_core::ai`). It is on by
//! default with Claude Code's subscription login, and the user can choose
//! another tool or turn it off. Without one, or turned off, the user writes
//! the text.

use std::ffi::{OsStr, OsString};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use getcontext_core::ai::{
    DraftCheck, DraftKind, DraftRequest, MAX_DIFF_BYTES, ManualFallback, draft,
};
use getcontext_core::git::sync::{SyncAction, SyncProgress, Transfer};
use getcontext_core::git::{Git, shown_output};
use getcontext_core::repositories::CheckoutIdentity;
use serde::{Deserialize, Serialize};
use tauri::ipc::JavaScriptChannelId;
use tauri::{AppHandle, Manager, Webview};

use super::actions::{sync_error, with_transfer};
use super::ai;
use super::catalog::{for_checkout, for_checkout_write};
use super::commit::pending_patch;
use super::github::{self, Created, Gh, NewPullRequest, Trouble};
use super::review::blocking;

pub(super) const GH_READ_TIMEOUT: Duration = Duration::from_secs(20);
pub(super) const GH_WRITE_TIMEOUT: Duration = Duration::from_secs(90);
const MAX_TITLE: usize = 256;
const MAX_BODY: usize = 64 * 1024;

/// An optional build-time pin to one reviewed Claude Code binary. Without it
/// the version range and the per-run init check apply (getcontext_core::ai).
pub(super) fn reviewed_digest() -> Option<[u8; 32]> {
    let hex = option_env!("GETCONTEXT_REVIEWED_CLAUDE_SHA256")?.trim();
    if hex.len() != 64 {
        return None;
    }
    let mut digest = [0; 32];
    for (index, byte) in digest.iter_mut().enumerate() {
        *byte = u8::from_str_radix(hex.get(index * 2..index * 2 + 2)?, 16).ok()?;
    }
    Some(digest)
}

/// What a draft request came back with: text, or why the user writes it.
#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Draft {
    text: Option<String>,
    fallback: Option<String>,
    /// What to look at before using the text. With one, the text goes into
    /// the form and nothing happens on its own.
    check: Option<DraftCheck>,
}

impl Draft {
    fn fallback(text: impl Into<String>) -> Self {
        Self {
            text: None,
            fallback: Some(text.into()),
            check: None,
        }
    }
}

/// Run one draft through the route the user saw, if Settings and the
/// one-time notice still name it. `still_current` is checked after the
/// answer: a draft for a selection or branch that moved is not returned.
fn draft_with(
    app: &AppHandle,
    request: u64,
    route: &str,
    checkout: &Path,
    input: &[u8],
    kind: DraftKind,
    still_current: impl FnOnce() -> bool,
) -> Draft {
    let requests = &app.state::<ai::DraftRequests>().inner().0;
    let cancelled = requests.start(request);
    let result = (|| {
        let (route, consent, secret) =
            match ai::authorize(app, ai::Scope::Drafts, route, kind.capability()) {
                Ok(authorized) => authorized,
                Err(reason) => return Draft::fallback(reason),
            };
        let outcome = draft(
            DraftRequest {
                route: &route,
                consent: &consent,
                kind,
                checkout,
                input,
                secret: secret.as_ref(),
                reviewed_claude_sha256: reviewed_digest(),
            },
            &cancelled,
        );
        match outcome {
            Ok(_) if cancelled.load(Ordering::Acquire) => {
                Draft::fallback(ai::fallback_text(&route, ManualFallback::Cancelled))
            }
            Ok(_) if !ai::still_chosen(app, ai::Scope::Drafts, &route.key()) => {
                Draft::fallback(ai::SETTINGS_CHANGED)
            }
            Ok(_) if !still_current() => Draft::fallback(STALE),
            Ok(drafted) => Draft {
                text: Some(drafted.text),
                fallback: None,
                check: drafted.check,
            },
            Err(reason) => Draft::fallback(ai::fallback_text(&route, reason)),
        }
    })();
    requests.finish(request);
    result
}

const STALE: &str = "The changes moved while the text was being written, so it wasn’t used. Write it here or try again.";

#[tauri::command]
pub async fn draft_commit_message(
    app: AppHandle,
    checkout_id: String,
    confirmation: u64,
    route: String,
    request: u64,
) -> Result<Draft, String> {
    blocking(move || {
        let patch = pending_patch(&app, &checkout_id, confirmation)
            .ok_or("This selection expired. Prepare the commit again.")?;
        let root = for_checkout(&app, &checkout_id, |_, checkout| Ok(checkout.root.clone()))?;
        let current = || pending_patch(&app, &checkout_id, confirmation).is_some();
        Ok(draft_with(
            &app,
            request,
            &route,
            &root,
            &patch,
            DraftKind::Commit,
            current,
        ))
    })
    .await
}

/// Drafts the pull request text for the branch at `expected_head`. If the
/// branch is elsewhere before or after drafting, no text comes back.
#[tauri::command]
pub async fn draft_pull_request(
    app: AppHandle,
    checkout_id: String,
    route: String,
    request: u64,
    expected_head: String,
) -> Result<Draft, String> {
    blocking(move || {
        if app
            .state::<ai::DraftRequests>()
            .inner()
            .0
            .cancelled(request)
        {
            return Ok(Draft::fallback(
                "Stopped. Your changes weren’t sent after that.",
            ));
        }
        let head = |app: &AppHandle| {
            for_checkout(app, &checkout_id, |git, checkout| {
                git.checkout_state(&checkout.root)
                    .map(|state| state.head.oid().map(str::to_owned))
                    .map_err(sync_error)
            })
        };
        if head(&app)?.as_ref() != Some(&expected_head) {
            return Ok(Draft::fallback(STALE));
        }
        let (root, input) = for_checkout(&app, &checkout_id, |git, checkout| {
            let string_error = super::review::string_error;
            let work = git.work_base(&checkout.root, 0).map_err(string_error)?;
            let input = git
                .pull_request_input(&checkout.root, &work, MAX_DIFF_BYTES)
                .map_err(string_error)?;
            Ok((checkout.root.clone(), input.into_bytes()))
        })?;
        let current = || head(&app).is_ok_and(|now| now.as_ref() == Some(&expected_head));
        Ok(draft_with(
            &app,
            request,
            &route,
            &root,
            &input,
            DraftKind::PullRequest,
            current,
        ))
    })
    .await
}

/// The repository's pull request template at `expected_head`, for the user to
/// fill in. It never goes to an AI.
#[tauri::command]
pub async fn pull_request_template(
    app: AppHandle,
    checkout_id: String,
    expected_head: String,
) -> Result<Option<String>, String> {
    blocking(move || {
        for_checkout(&app, &checkout_id, |git, checkout| {
            git.pull_request_template(&checkout.root, &expected_head)
                .map_err(super::review::string_error)
        })
    })
    .await
}

#[tauri::command]
pub fn cancel_draft(app: AppHandle, request: u64) {
    app.state::<ai::DraftRequests>().inner().0.cancel(request);
}

/// Pushes the checkout's branch to the remote branch of the same name. When
/// there is none yet, or the branch follows another one such as the base
/// branch, this publishes it, which `set_upstream` has to allow.
pub(super) fn push(
    git: &Git,
    checkout: &CheckoutIdentity,
    expected_head: &str,
    expected_branch: &str,
    set_upstream: bool,
    transfer: &Transfer,
) -> Result<(), String> {
    let target = git.sync_target(&checkout.root).map_err(sync_error)?;
    if target.head != expected_head
        || target.branch.strip_prefix(b"refs/heads/") != Some(expected_branch.as_bytes())
        || target.common_dir != checkout.common_dir
    {
        return Err(
            "This folder changed since you looked. Refresh the review and try again.".into(),
        );
    }
    if !target.needs_publish() {
        git.sync(&target, SyncAction::Push, transfer)
            .map_err(sync_error)
    } else if !set_upstream {
        Err(
            "This branch has no remote branch of its own yet. Refresh the review and confirm before publishing it."
                .into(),
        )
    } else {
        git.publish(&target, transfer)
            .map(|_| ())
            .map_err(sync_error)
    }
}

/// Publishes or pushes the branch. `progress` is optional; `cancel_sync`
/// stops it either way.
#[tauri::command]
pub async fn push_branch(
    app: AppHandle,
    webview: Webview,
    checkout_id: String,
    expected_head: String,
    expected_branch: String,
    set_upstream: bool,
    progress: Option<JavaScriptChannelId>,
) -> Result<(), String> {
    let progress = progress.map(|id| id.channel_on::<_, SyncProgress>(webview));
    blocking(move || {
        for_checkout_write(&app, &checkout_id, |git, checkout| {
            with_transfer(&checkout_id, progress.as_ref(), |transfer| {
                push(
                    git,
                    checkout,
                    &expected_head,
                    &expected_branch,
                    set_upstream,
                    transfer,
                )
            })
        })
    })
    .await
}

/// `gh` as the app finds it: on PATH, signed in or not.
#[derive(Serialize)]
#[serde(tag = "gh", rename_all = "camelCase")]
pub enum PullRequestState {
    /// No remote of this repository is on GitHub.
    NoGitHub,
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
    pub(super) number: u64,
    title: String,
    body: String,
    url: String,
    /// OPEN, CLOSED or MERGED.
    pub(super) state: String,
    draft: bool,
    /// A code: the interface words it.
    check_state: CheckState,
    /// The last commit of the pull request. On a merged or closed one, a
    /// branch at another commit has work the pull request never had.
    pub(super) head: Option<String>,
}

#[derive(Clone, Copy, Serialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
enum CheckState {
    Passing,
    Failing,
    Pending,
    None,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct GhPullRequest {
    number: u64,
    title: String,
    #[serde(default)]
    body: String,
    url: String,
    state: String,
    #[serde(default)]
    is_draft: bool,
    #[serde(default)]
    head_ref_oid: Option<String>,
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

pub(super) const PR_FIELDS: &str =
    "number,title,body,url,state,isDraft,headRefOid,statusCheckRollup";

fn check_state(checks: &[GhCheck]) -> CheckState {
    let upper = |value: &Option<String>| value.as_deref().unwrap_or_default().to_ascii_uppercase();
    if checks.is_empty() {
        return CheckState::None;
    }
    let failing = checks.iter().any(|check| {
        matches!(
            upper(&check.conclusion).as_str(),
            "FAILURE" | "CANCELLED" | "TIMED_OUT" | "ACTION_REQUIRED" | "STARTUP_FAILURE"
        ) || matches!(upper(&check.state).as_str(), "FAILURE" | "ERROR")
    });
    if failing {
        return CheckState::Failing;
    }
    let running = checks.iter().any(|check| {
        let status = upper(&check.status);
        (!status.is_empty() && status != "COMPLETED")
            || matches!(upper(&check.state).as_str(), "PENDING" | "EXPECTED")
    });
    if running {
        CheckState::Pending
    } else {
        CheckState::Passing
    }
}

pub(super) fn parse_pull_request(stdout: &[u8]) -> Result<PullRequest, String> {
    serde_json::from_slice::<GhPullRequest>(stdout)
        .map(PullRequest::from)
        .map_err(|_| {
            "gh answered in a form the app doesn’t know. Update GitHub CLI and try again.".into()
        })
}

impl From<GhPullRequest> for PullRequest {
    fn from(found: GhPullRequest) -> Self {
        Self {
            number: found.number,
            title: found.title,
            body: found.body,
            url: found.url,
            state: found.state.to_ascii_uppercase(),
            draft: found.is_draft,
            check_state: check_state(&found.status_check_rollup),
            head: found.head_ref_oid.filter(|oid| !oid.is_empty()),
        }
    }
}

/// Finds `gh` on PATH: `gh.exe`, or a `gh.cmd` shim.
pub(super) fn find_gh(path: Option<OsString>) -> Option<PathBuf> {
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
    // It would silently point every command at another repository.
    command.env_remove("GH_REPO");
    command.envs([
        // gh runs Git too. A repository's own file watcher must not start.
        ("GIT_CONFIG_COUNT", "1"),
        ("GIT_CONFIG_KEY_0", "core.fsmonitor"),
        ("GIT_CONFIG_VALUE_0", "false"),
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
pub(super) fn run_gh(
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
    let mut child = command.spawn().map_err(|_| {
        "The app couldn’t start gh. Reinstall GitHub CLI and try again.".to_string()
    })?;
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
                return Err("gh took too long to answer. Try again.".into());
            }
        }
    };
    Ok(Output {
        status,
        stdout: stdout.join().unwrap_or_default(),
        stderr: stderr.join().unwrap_or_default(),
    })
}

pub(super) fn gh_failure(output: &Output, doing: &str) -> String {
    // gh repeats what Git said, which can name a remote with its password.
    let detail = shown_output(&String::from_utf8_lossy(&output.stderr));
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

/// Runs `task` with the user's `gh` in the checkout, naming where its branch
/// is pushed. The error is the user's message.
fn with_gh<T>(
    app: &AppHandle,
    checkout_id: &str,
    task: impl FnOnce(&Gh<'_>) -> Result<T, String>,
) -> Result<T, String> {
    let path = find_gh(std::env::var_os("PATH")).ok_or(github::INSTALL)?;
    let (root, hosting) = for_checkout(app, checkout_id, |git, checkout| {
        let state = git.checkout_state(&checkout.root).map_err(sync_error)?;
        let branch = state
            .head
            .branch()
            .and_then(|name| std::str::from_utf8(name.strip_prefix(b"refs/heads/")?).ok());
        let hosting = git.hosting(&checkout.root, branch).map_err(sync_error)?;
        Ok((checkout.root.clone(), hosting))
    })?;
    task(&Gh {
        path: &path,
        cwd: &root,
        hosting: &hosting,
    })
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
        let (root, head, hosting) = for_checkout(&app, &checkout_id, |git, checkout| {
            let state = git.checkout_state(&checkout.root).map_err(sync_error)?;
            let hosting = git
                .hosting(&checkout.root, branch.as_deref())
                .map_err(sync_error)?;
            let head = state.head.oid().map(str::to_owned);
            Ok((checkout.root.clone(), head, hosting))
        })?;
        Ok(github::state(
            find_gh(std::env::var_os("PATH")).as_deref(),
            &root,
            branch.as_deref(),
            head.as_deref(),
            &hosting,
        ))
    })
    .await
}

fn checked_text(title: &str, body: &str) -> Result<(), String> {
    if title.trim().is_empty() {
        return Err("A pull request needs a title.".into());
    }
    // GitHub counts characters, not bytes.
    if title.trim().chars().count() > MAX_TITLE || title.contains(['\n', '\r']) {
        return Err(
            "A title is one line of at most 256 characters. Shorten it and try again.".into(),
        );
    }
    if body.len() > MAX_BODY {
        return Err("The description is too long for GitHub. Shorten it and try again.".into());
    }
    Ok(())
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
    draft: bool,
) -> Result<Created, String> {
    blocking(move || {
        checked_text(&title, &body)?;
        if base.is_empty() || base.starts_with('-') || base == expected_branch {
            return Err("This branch has no base branch to open a pull request against.".into());
        }
        // GitHub answers which repository this is before anything is pushed.
        let push_branch = || {
            for_checkout_write(&app, &checkout_id, |git, checkout| {
                with_transfer(&checkout_id, None, |transfer| {
                    push(
                        git,
                        checkout,
                        &expected_head,
                        &expected_branch,
                        set_upstream,
                        transfer,
                    )
                })
            })
        };
        let new = NewPullRequest {
            branch: &expected_branch,
            base: &base,
            title: &title,
            body: &body,
            draft,
        };
        with_gh(&app, &checkout_id, |gh| {
            gh.create(&new, push_branch, super::history::open_browser)
        })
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
        with_gh(&app, &checkout_id, |gh| {
            gh.edit(number, &title, &body).map_err(Trouble::text)
        })
    })
    .await
}

/// The pull request as GitHub has it now, read before it is edited and again
/// before it is changed.
#[tauri::command]
pub async fn read_pull_request(
    app: AppHandle,
    checkout_id: String,
    number: u64,
) -> Result<PullRequest, String> {
    blocking(move || {
        with_gh(&app, &checkout_id, |gh| {
            gh.read(number).map_err(Trouble::text)
        })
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
        with_gh(&app, &checkout_id, |gh| {
            gh.open_in_browser(number).map_err(Trouble::text)
        })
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
        assert_eq!(check_state(&[]), CheckState::None);
        assert_eq!(
            check_state(&[check("COMPLETED", "SUCCESS")]),
            CheckState::Passing
        );
        assert_eq!(
            check_state(&[check("COMPLETED", "SUCCESS"), check("IN_PROGRESS", "")]),
            CheckState::Pending
        );
        assert_eq!(
            check_state(&[check("IN_PROGRESS", ""), check("COMPLETED", "FAILURE")]),
            CheckState::Failing
        );
        let status = GhCheck {
            status: None,
            conclusion: None,
            state: Some("PENDING".into()),
        };
        assert_eq!(check_state(&[status]), CheckState::Pending);
    }

    #[test]
    fn reads_a_pull_request_from_gh_json() {
        let parsed = parse_pull_request(
            br#"{"number":7,"title":"Add login","url":"https://github.com/o/r/pull/7","state":"OPEN","isDraft":false,"statusCheckRollup":[]}"#,
        )
        .unwrap();
        assert_eq!(parsed.number, 7);
        assert_eq!(parsed.head, None);
        // A finished pull request keeps its state and its last commit.
        let merged = parse_pull_request(
            br#"{"number":7,"title":"Add login","url":"https://github.com/o/r/pull/7","state":"MERGED","headRefOid":"abc","statusCheckRollup":[{"status":"COMPLETED","conclusion":"SUCCESS"}]}"#,
        )
        .unwrap();
        let json = serde_json::to_value(merged).unwrap();
        assert_eq!(json["state"], "MERGED");
        assert_eq!(json["head"], "abc");
        assert_eq!(json["checkState"], "passing");
        assert_eq!(json.get("checks"), None, "the interface words it");
        assert!(parse_pull_request(b"not json").is_err());
    }

    #[test]
    fn a_push_for_a_pull_request_never_reaches_the_base_branch() {
        let temp = std::env::temp_dir().join(format!("getcontext-push-{}", std::process::id()));
        let root = temp.join("work");
        std::fs::create_dir_all(&root).unwrap();
        let git = Git::detect().unwrap();
        let run = |args: &[&str]| {
            let mut command = Command::new(git.executable());
            for (name, _) in std::env::vars_os() {
                if name.to_string_lossy().to_uppercase().starts_with("GIT_") {
                    command.env_remove(name);
                }
            }
            let output = command.current_dir(&root).args(args).output().unwrap();
            assert!(output.status.success(), "{args:?}: {output:?}");
            String::from_utf8(output.stdout).unwrap().trim().to_owned()
        };
        let commit = |subject: &str| {
            let author = ["-c", "user.name=F", "-c", "user.email=f@example.invalid"];
            let rest = [
                "-c",
                "commit.gpgsign=false",
                "commit",
                "--allow-empty",
                "-m",
                subject,
            ];
            run(&[&author[..], &rest].concat());
        };
        run(&["init", "--bare", "--initial-branch=main", "../remote.git"]);
        run(&["init", "--initial-branch=main"]);
        run(&["remote", "add", "origin", "../remote.git"]);
        commit("base");
        run(&["push", "-u", "origin", "main"]);
        run(&["checkout", "-b", "feat", "origin/main"]);
        commit("feature");
        let state = git.checkout_state(&root).unwrap();
        let checkout = CheckoutIdentity {
            root: state.root.clone(),
            common_dir: state.common_dir.clone(),
            git_dir: state.git_dir.clone(),
            bare: false,
        };
        let head = state.head.oid().unwrap();
        let attempt = |set_upstream| {
            push(
                &git,
                &checkout,
                head,
                "feat",
                set_upstream,
                &Transfer::default(),
            )
        };
        let refused = attempt(false);
        let published = attempt(true);
        let again = attempt(false);
        let main = run(&["ls-remote", "origin", "refs/heads/main"]);
        let feat = run(&["ls-remote", "origin", "refs/heads/feat"]);
        // GitHub deletes a merged branch, and the next fetch drops it here.
        run(&["push", "origin", "--delete", "feat"]);
        run(&["fetch", "--prune", "origin"]);
        let gone_refused = attempt(false);
        let gone_published = attempt(true);
        let back = run(&["ls-remote", "origin", "refs/heads/feat"]);
        let _ = std::fs::remove_dir_all(&temp);
        assert!(refused.unwrap_err().contains("no remote branch of its own"));
        assert_eq!((published, again), (Ok(()), Ok(())));
        assert!(!main.starts_with(head) && feat.starts_with(head));
        assert!(
            gone_refused
                .unwrap_err()
                .contains("no remote branch of its own")
        );
        assert_eq!(gone_published, Ok(()));
        assert!(back.starts_with(head));
    }

    #[test]
    #[cfg(windows)]
    fn a_failure_of_gh_shows_no_password() {
        use std::os::windows::process::ExitStatusExt;
        let output = Output {
            status: std::process::ExitStatus::from_raw(1),
            stdout: Vec::new(),
            stderr: b"fatal: unable to access 'https://me:hunter2@example.com/o/r/'\xE2\x80\xAE"
                .to_vec(),
        };
        assert_eq!(
            gh_failure(&output, "read this repository"),
            "gh couldn’t read this repository: fatal: unable to access 'https://***@example.com/o/r/'"
        );
    }

    #[test]
    fn finds_gh_only_in_absolute_path_entries() {
        let dir = std::env::temp_dir().join(format!("getcontext-find-gh-{}", std::process::id()));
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
        // 256 characters, which is more bytes than that.
        assert!(checked_text(&"é".repeat(256), "").is_ok());
        assert!(checked_text(&"é".repeat(257), "").is_err());
    }
}
