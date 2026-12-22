//! Claude Code, with its Claude subscription login or with the user's stored
//! Anthropic key in its environment. Drafts run with no tools in an empty
//! folder; review runs Read, Grep and Glob in the checkout, which the CLI's
//! `dontAsk` mode keeps inside it (docs/spikes/ai-commit/MODULAR-AI.md).

use super::DraftKind;
use super::ManualFallback::{self, *};
use super::Secret;
use super::host::{
    Budget, CliOutput, Installs, Place, Sandbox, absent, base_env, check_version, find,
    local_canonical, required_directory, version,
};
use super::review::{self, ReviewKind};
use super::runner;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::env;
use std::ffi::OsString;
use std::fs::{File, OpenOptions};
use std::io::Read;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;
use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY, RegCloseKey,
    RegOpenKeyExW,
};
use windows_sys::w;

/// Which account Claude Code uses. The environment decides it: with
/// `ANTHROPIC_API_KEY` set, `-p` uses the key ahead of a stored login, so the
/// subscription route never passes one and the key route always does. Every
/// run checks `auth status` agrees before anything is sent.
#[derive(Clone, Copy)]
pub(super) enum Auth<'a> {
    Subscription,
    ApiKey(&'a Secret),
}

/// The oldest Claude Code whose isolation was proven (docs/spikes/ai-commit).
/// Later 2.x releases are accepted because every run also checks the CLI's
/// own init event for an empty tool list before the draft is used.
const OLDEST: (u32, u32, u32) = (2, 1, 332);
const MAX_EXE_BYTES: u64 = 512 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(30);
const SAFE_ARGS: &[&str] = &["--safe-mode", "--setting-sources", ""];
macro_rules! generate_args {
    ($prompt:expr) => {
        &[
            "-p",
            "--no-session-persistence",
            "--disable-slash-commands",
            "--tools",
            "",
            "--strict-mcp-config",
            "--mcp-config",
            r#"{"mcpServers":{}}"#,
            "--disallowedTools",
            "*",
            "--permission-mode",
            "dontAsk",
            "--permission-prompts",
            "none",
            "--no-chrome",
            "--settings",
            r#"{"disableAllHooks":true}"#,
            "--max-turns",
            "1",
            "--input-format",
            "text",
            "--output-format",
            "stream-json",
            "--verbose",
            "--system-prompt-snapshot",
            "off",
            "--system-prompt",
            $prompt,
        ]
    };
}
const GENERATE_ARGS: &[&str] = generate_args!(super::draft::COMMIT_PROMPT);
const PULL_REQUEST_ARGS: &[&str] = generate_args!(super::draft::PULL_REQUEST_PROMPT);

/// Reading around the change takes longer than a draft.
const REVIEW_TIMEOUT: Duration = Duration::from_secs(300);
/// Every other tool, the files named in [`crate::secrets::GLOBS`], and Git's
/// own folder, whose settings can hold a token.
const REVIEW_DENIED: &str = "Bash,PowerShell,Write,Edit,NotebookEdit,WebFetch,WebSearch,mcp__*,Read(**/.env),Read(**/.env.*),Read(**/.envrc),Read(**/*.env),Read(**/*.pem),Read(**/*.key),Read(**/*.pfx),Read(**/*.p12),Read(**/*.p8),Read(**/*.jks),Read(**/*.keystore),Read(**/*.ppk),Read(**/*.kdbx),Read(**/id_rsa*),Read(**/id_dsa*),Read(**/id_ecdsa*),Read(**/id_ed25519*),Read(**/.npmrc),Read(**/.netrc),Read(**/_netrc),Read(**/.pypirc),Read(**/.git-credentials),Read(**/.pgpass),Read(**/.htpasswd),Read(**/credentials),Read(**/credentials.json),Read(**/credentials.yml),Read(**/credentials.yaml),Read(**/credentials.toml),Read(**/credentials.ini),Read(**/credentials.xml),Read(**/credentials.csv),Read(**/secrets.json),Read(**/secrets.yml),Read(**/secrets.yaml),Read(**/secrets.toml),Read(**/*.tfvars),Read(**/*.tfvars.json),Read(**/*.tfstate),Read(**/*.tfstate.backup),Read(**/service-account.json),Read(**/service_account.json),Read(**/serviceaccount.json),Read(**/.git/**)";
/// The read-only command proven in docs/spikes/ai-commit: Read, Grep and Glob
/// only, in the checkout, with every other tool refused by name as well.
macro_rules! review_args {
    ($prompt:expr) => {
        &[
            "-p",
            "--no-session-persistence",
            "--disable-slash-commands",
            "--tools",
            "Read,Grep,Glob",
            "--strict-mcp-config",
            "--mcp-config",
            r#"{"mcpServers":{}}"#,
            "--disallowedTools",
            REVIEW_DENIED,
            "--permission-mode",
            "dontAsk",
            "--permission-prompts",
            "none",
            "--no-chrome",
            "--settings",
            r#"{"disableAllHooks":true}"#,
            "--max-turns",
            "20",
            "--input-format",
            "text",
            "--output-format",
            "stream-json",
            "--verbose",
            "--system-prompt-snapshot",
            "off",
            "--system-prompt",
            $prompt,
        ]
    };
}
const REVIEW_ARGS: &[&str] = review_args!(review::REVIEW_PROMPT);
const ORDER_ARGS: &[&str] = review_args!(review::ORDER_PROMPT);

fn review_args(kind: ReviewKind) -> &'static [&'static str] {
    match kind {
        ReviewKind::Findings => REVIEW_ARGS,
        ReviewKind::ReadingOrder => ORDER_ARGS,
    }
}

pub(super) fn generate(
    checkout: &Path,
    digest: Option<[u8; 32]>,
    diff: &str,
    cancelled: &AtomicBool,
    kind: DraftKind,
    auth: Auth<'_>,
) -> Result<String, ManualFallback> {
    let budget = Budget {
        deadline: Instant::now() + TIMEOUT,
        cancelled,
    };
    let paths = HostPaths::discover(auth)?;
    let checkout = local_canonical(checkout).map_err(|_| NotStarted)?;
    let launcher = find(places(&Installs::discover()?), Some(&checkout))?;
    let _verified_file = verify_executable(&launcher, digest, &budget)?;
    paths.check_policy()?;
    // The CLI writes its own scratch files under TEMP (a file-watch probe
    // since 2.1.34x), so TEMP is a sibling and the working folder stays empty.
    let sandbox = Sandbox::new(Some(&checkout), "getcontext-ai-claude-")?;
    let mut invoke = |args: &[&str], input: &[u8]| {
        paths.check_policy()?;
        sandbox.check_empty()?;
        let command = paths.command(&launcher, sandbox.cwd.path(), sandbox.scratch.path(), args);
        runner::run(command, input, &budget, runner::OUTPUT_LIMIT)
    };
    let args = match kind {
        DraftKind::Commit => GENERATE_ARGS,
        DraftKind::PullRequest => PULL_REQUEST_ARGS,
    };
    let key = paths.api_key.is_some();
    generate_using_cli(&mut invoke, args, diff, &budget, key)
}

/// Run the read-only command with the checkout as its working folder. Its
/// scratch files go to a temp folder outside the checkout and outside Git.
pub(super) fn review(
    checkout: &Path,
    digest: Option<[u8; 32]>,
    kind: ReviewKind,
    input: &str,
    cancelled: &AtomicBool,
    auth: Auth<'_>,
) -> Result<String, ManualFallback> {
    let budget = Budget {
        deadline: Instant::now() + REVIEW_TIMEOUT,
        cancelled,
    };
    let paths = HostPaths::discover(auth)?;
    let checkout = local_canonical(checkout).map_err(|_| NotStarted)?;
    if !checkout.is_dir() {
        return Err(NotStarted);
    }
    let launcher = find(places(&Installs::discover()?), Some(&checkout))?;
    let _verified_file = verify_executable(&launcher, digest, &budget)?;
    paths.check_policy()?;
    let sandbox = Sandbox::new(Some(&checkout), "getcontext-ai-review-")?;
    let folder = checkout.to_string_lossy().into_owned();
    let mut invoke = |args: &[&str], input: &[u8]| {
        paths.check_policy()?;
        let command = paths.command(&launcher, &checkout, sandbox.scratch.path(), args);
        runner::run(command, input, &budget, review::OUTPUT_LIMIT)
    };
    let key = paths.api_key.is_some();
    run_cli(
        &mut invoke,
        review_args(kind),
        input,
        &budget,
        key,
        |stdout| review::check_stream(stdout, Some(&folder)),
    )
}

/// Where Claude Code's documented installs put its executable: the native
/// installer, WinGet, a global npm install and Scoop. npm's
/// `claude-code\bin\claude.exe` is only a copy of the platform package's.
fn places(installs: &Installs) -> Vec<Place> {
    let mut places = vec![installs.profile(r".local\bin", "claude.exe")];
    places.extend(installs.winget("Anthropic.ClaudeCode", "claude.exe"));
    for package in ["claude-code-win32-x64", "claude-code-win32-arm64"] {
        for parent in ["", r"@anthropic-ai\claude-code\node_modules\"] {
            places.extend(installs.npm(&format!(r"{parent}@anthropic-ai\{package}\claude.exe")));
        }
    }
    places.push(installs.scoop("claude-code", "claude.exe"));
    places
}

fn verify_executable(
    launcher: &Path,
    digest: Option<[u8; 32]>,
    budget: &Budget<'_>,
) -> Result<File, ManualFallback> {
    // Pin the reviewed file across both probes and generation. Allow the OS
    // loader to read it while denying replacement and writes to the file.
    let mut file = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(launcher)
        .map_err(|_| UnverifiedLauncher)?;
    let metadata = file.metadata().map_err(|_| UnverifiedLauncher)?;
    if !metadata.is_file() || metadata.len() > MAX_EXE_BYTES {
        return Err(UnverifiedLauncher);
    }
    // A build may pin one reviewed binary. Without a pin, the version range
    // and the per-run init check carry the proof (docs/spikes/ai-commit).
    let Some(digest) = digest else {
        return Ok(file);
    };
    let mut hash = Sha256::new();
    let mut buffer = [0; 64 * 1024];
    loop {
        budget.check()?;
        let count = file.read(&mut buffer).map_err(|_| UnverifiedLauncher)?;
        if count == 0 {
            break;
        }
        hash.update(&buffer[..count]);
    }
    let actual: [u8; 32] = hash.finalize().into();
    if actual != digest {
        return Err(UnverifiedLauncher);
    }
    Ok(file)
}

struct HostPaths {
    home: PathBuf,
    system_root: PathBuf,
    env: Vec<(&'static str, OsString)>,
    policy_dirs: Vec<PathBuf>,
    /// The stored key for the API-key route, only ever set in the child's
    /// environment.
    api_key: Option<OsString>,
}

impl HostPaths {
    fn discover(auth: Auth<'_>) -> Result<Self, ManualFallback> {
        let env = base_env()?;
        let home = env[0].1.clone().into();
        let system_root = env[1].1.clone().into();
        let mut policy_dirs = vec![required_directory("ProgramFiles")?.join("ClaudeCode")];
        for key in ["ProgramW6432", "ProgramFiles(x86)", "ProgramData"] {
            if env::var_os(key).is_some() {
                policy_dirs.push(required_directory(key)?.join("ClaudeCode"));
            }
        }
        Ok(Self {
            home,
            system_root,
            env,
            policy_dirs,
            api_key: match auth {
                Auth::Subscription => None,
                Auth::ApiKey(secret) => Some(secret.expose().into()),
            },
        })
    }

    fn check_policy(&self) -> Result<(), ManualFallback> {
        for dir in &self.policy_dirs {
            for marker in [
                "managed-settings.json",
                "managed-settings.d",
                "managed-mcp.json",
            ] {
                if !absent(&dir.join(marker)) {
                    return Err(ManagedSettings);
                }
            }
        }
        if !absent(&self.home.join(r".claude\remote-settings.json")) {
            return Err(ManagedSettings);
        }
        for hive in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
            for view in [KEY_WOW64_32KEY, KEY_WOW64_64KEY] {
                let mut key = std::ptr::null_mut();
                // A present policy key or an unreadable registry view both
                // leave managed isolation unverified.
                let status = unsafe {
                    RegOpenKeyExW(
                        hive,
                        w!(r"SOFTWARE\Policies\ClaudeCode"),
                        0,
                        KEY_READ | view,
                        &mut key,
                    )
                };
                if status != ERROR_FILE_NOT_FOUND {
                    if !key.is_null() {
                        unsafe { RegCloseKey(key) };
                    }
                    return Err(ManagedSettings);
                }
            }
        }
        Ok(())
    }

    fn command(&self, launcher: &Path, cwd: &Path, scratch: &Path, args: &[&str]) -> Command {
        let mut command = Command::new(launcher);
        let system = self.system_root.join("System32");
        command
            .args(SAFE_ARGS)
            .args(args)
            .current_dir(cwd)
            .env_clear()
            .envs(self.env.iter().map(|(key, value)| (*key, value)))
            .env("PATH", &system)
            .env("ComSpec", system.join("cmd.exe"))
            // Claude Code sets this itself. It keeps Windows from starting a
            // `git.exe` that lies in the checkout.
            .env("NoDefaultCurrentDirectoryInExePath", "1")
            .env("DISABLE_AUTOUPDATER", "1")
            .env("DISABLE_ERROR_REPORTING", "1")
            .env("ENABLE_CLAUDEAI_MCP_SERVERS", "false")
            // Anything the CLI asks of Git in a checkout takes no optional lock.
            .env("GIT_OPTIONAL_LOCKS", "0")
            .env("TEMP", scratch)
            .env("TMP", scratch);
        if let Some(key) = &self.api_key {
            command.env("ANTHROPIC_API_KEY", key);
        }
        command
    }
}

fn generate_using_cli(
    invoke: &mut impl FnMut(&[&str], &[u8]) -> Result<CliOutput, ManualFallback>,
    args: &[&str],
    diff: &str,
    budget: &Budget<'_>,
    key: bool,
) -> Result<String, ManualFallback> {
    // A draft gets one turn and no tools. A run that wanted another tried to
    // use one, so it is no answer rather than a long read.
    run_cli(invoke, args, diff, budget, key, parse_draft).map_err(|reason| match reason {
        TurnLimit => InvalidResponse,
        reason => reason,
    })
}

/// Version and sign-in first, then the one request with `input` on stdin,
/// whose output `parse` checks. Nothing is sent before both checks pass.
fn run_cli<T>(
    invoke: &mut impl FnMut(&[&str], &[u8]) -> Result<CliOutput, ManualFallback>,
    args: &[&str],
    input: &str,
    budget: &Budget<'_>,
    key: bool,
    parse: impl FnOnce(&[u8]) -> Result<T, ManualFallback>,
) -> Result<T, ManualFallback> {
    budget.check()?;
    let banner = invoke(&["--version"], b"")?;
    if !banner.success {
        return Err(UnreadableVersion);
    }
    supported_version(&banner.stdout)?;
    budget.check()?;
    let auth = invoke(&["auth", "status", "--json"], b"")?;
    verify_auth(auth, key)?;
    budget.check()?;
    let output = invoke(args, input.as_bytes())?;
    budget.check()?;
    if !output.success {
        return Err(failure(&output.stdout));
    }
    let parsed = parse(&output.stdout)?;
    budget.check()?;
    Ok(parsed)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AuthStatus {
    logged_in: bool,
    auth_method: Option<String>,
    api_provider: Option<String>,
    subscription_type: Option<String>,
    api_key_source: Option<String>,
}

/// The account Claude Code reports must be the one the route promised: the
/// subscription login with no key in play, or exactly the key the app set.
fn verify_auth(output: CliOutput, key: bool) -> Result<(), ManualFallback> {
    let auth: AuthStatus =
        serde_json::from_slice(&output.stdout).map_err(|_| UnsupportedAuthentication)?;
    if !auth.logged_in {
        return Err(AuthenticationRequired);
    }
    if key {
        return if output.success
            && auth.auth_method.as_deref() == Some("api_key")
            && auth.api_provider.as_deref() == Some("firstParty")
            && auth.api_key_source.as_deref() == Some("ANTHROPIC_API_KEY")
        {
            Ok(())
        } else {
            Err(UnsupportedAuthentication)
        };
    }
    if !output.success
        || auth.api_key_source.is_some()
        || auth.auth_method.as_deref() != Some("claude.ai")
        || auth.api_provider.as_deref() != Some("firstParty")
        || !matches!(
            auth.subscription_type.as_deref(),
            Some("pro" | "max" | "ultra" | "team" | "enterprise")
        )
    {
        return Err(UnsupportedAuthentication);
    }
    Ok(())
}

/// `2.1.345 (Claude Code)` at or after [`OLDEST`] within major version 2.
fn supported_version(stdout: &[u8]) -> Result<(), ManualFallback> {
    let number = std::str::from_utf8(stdout)
        .ok()
        .and_then(|text| text.trim().strip_suffix(" (Claude Code)"))
        .filter(|number| !number.contains(char::is_whitespace));
    check_version(number.and_then(|number| version(number.as_bytes())), OLDEST)
}

/// Whether Claude Code is where the app runs it from. A cheap check for
/// offering the button; generation repeats every check.
pub(super) fn installed() -> bool {
    Installs::discover()
        .and_then(|installs| find(places(&installs), None))
        .is_ok()
}

#[derive(Deserialize)]
struct ClaudeResult {
    #[serde(rename = "type")]
    event_type: String,
    subtype: String,
    is_error: bool,
    num_turns: u32,
    result: String,
}

#[derive(Deserialize)]
struct ClaudeInit {
    tools: Vec<serde_json::Value>,
    mcp_servers: Vec<serde_json::Value>,
    #[serde(rename = "permissionMode")]
    permission_mode: String,
}

/// Read the `stream-json` events. The CLI's own init event must report no
/// tools, no MCP servers and `dontAsk`, no assistant turn may request a tool,
/// and exactly one result must follow. Anything else discards the draft.
fn parse_draft(stdout: &[u8]) -> Result<String, ManualFallback> {
    let text = std::str::from_utf8(stdout).map_err(|_| InvalidResponse)?;
    let mut init = None;
    let mut result = None;
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let event: serde_json::Value = serde_json::from_str(line).map_err(|_| InvalidResponse)?;
        match event["type"].as_str() {
            Some("system") if event["subtype"] == "init" => {
                if init.is_some() {
                    return Err(IsolationUnverified);
                }
                let fields: ClaudeInit =
                    serde_json::from_value(event).map_err(|_| IsolationUnverified)?;
                init = Some(fields);
            }
            Some("assistant") => {
                let blocks = event["message"]["content"].as_array();
                let uses_tool = |block: &serde_json::Value| {
                    block["type"]
                        .as_str()
                        .is_none_or(|kind| kind.ends_with("tool_use"))
                };
                if blocks.is_some_and(|blocks| blocks.iter().any(uses_tool)) {
                    return Err(IsolationUnverified);
                }
            }
            Some("user") => return Err(IsolationUnverified),
            Some("result") => {
                if result.is_some() {
                    return Err(InvalidResponse);
                }
                result = Some(line);
            }
            _ => {}
        }
    }
    let init = init.ok_or(IsolationUnverified)?;
    if !init.tools.is_empty() || !init.mcp_servers.is_empty() || init.permission_mode != "dontAsk" {
        return Err(IsolationUnverified);
    }
    parse_result(result.ok_or(InvalidResponse)?.as_bytes())
}

/// Why a run that exited with an error failed, from its result event. The
/// CLI's own text never reaches the user.
fn failure(stdout: &[u8]) -> ManualFallback {
    let results: Vec<serde_json::Value> = std::str::from_utf8(stdout)
        .ok()
        .into_iter()
        .flat_map(str::lines)
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter(|event| event["type"] == "result")
        .collect();
    let status = results
        .iter()
        .find_map(|event| event["api_error_status"].as_u64());
    match status {
        Some(401 | 403) => InvalidCredentials,
        Some(404) => ModelUnavailable,
        Some(402 | 429) => RateLimited,
        Some(_) => ProviderFailed,
        None if results
            .iter()
            .any(|event| event["subtype"] == "error_max_turns") =>
        {
            TurnLimit
        }
        None if results.iter().any(unreachable) => NetworkFailed,
        None => CliFailed,
    }
}

/// The CLI's documented words for a request that never got an answer
/// (code.claude.com/docs/en/errors). A run with no HTTP status and other
/// words stays a plain failure.
fn unreachable(event: &serde_json::Value) -> bool {
    let text = event["result"].as_str().unwrap_or_default().to_lowercase();
    [
        "unable to connect to api",
        "can't reach the api server",
        "can’t reach the api server",
        "no internet route",
        "connection refused",
        "couldn't connect through your proxy",
        "couldn’t connect through your proxy",
        "connection dropped",
        "check your internet connection",
    ]
    .iter()
    .any(|words| text.contains(words))
}

fn parse_result(stdout: &[u8]) -> Result<String, ManualFallback> {
    let envelope: ClaudeResult = serde_json::from_slice(stdout).map_err(|_| InvalidResponse)?;
    if envelope.event_type != "result"
        || envelope.subtype != "success"
        || envelope.is_error
        || envelope.num_turns != 1
    {
        return Err(InvalidResponse);
    }
    Ok(envelope.result)
}

#[cfg(test)]
mod tests;
