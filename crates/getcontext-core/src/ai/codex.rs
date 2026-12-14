//! Codex CLI drafts, with its ChatGPT login or with the user's stored OpenAI
//! key in its environment.
//!
//! The run is `codex exec` in an empty folder outside any repository, with
//! the user's config and rules ignored, every tool surface turned off (shell,
//! code mode, apps, plugins, MCP, web search, browser, computer use, image
//! generation, hooks, memories), a read-only sandbox, approvals refused and
//! no session file. On Windows the read-only sandbox refused even reads in
//! the checkout (docs/spikes/ai-commit/MODULAR-AI.md), so Codex drafts only.
//! Every event is checked: any tool item discards the draft.

use super::DraftKind;
use super::ManualFallback::{self, *};
use super::Secret;
use super::draft;
use super::host::{Budget, CliOutput, Sandbox, base_env, isolated, native_exe, version};
use super::runner;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

/// The version whose flags and events were verified.
const OLDEST: (u32, u32, u32) = (0, 176, 0);
/// An invalid key makes Codex retry for about 17 seconds before it fails.
const TIMEOUT: Duration = Duration::from_secs(60);
/// The native binary inside npm's package, below the npm prefix. The
/// `codex` shim beside it would need a shell or Node.
fn npm_exe() -> String {
    let suffix = std::env::consts::EXE_SUFFIX;
    format!(
        "node_modules/@openai/codex/node_modules/@openai/codex-{PACKAGE}/vendor/{TRIPLE}/bin/codex{suffix}"
    )
}
#[cfg(all(windows, target_arch = "x86_64"))]
const PACKAGE: &str = "win32-x64";
#[cfg(all(windows, target_arch = "aarch64"))]
const PACKAGE: &str = "win32-arm64";
#[cfg(all(target_os = "macos", target_arch = "x86_64"))]
const PACKAGE: &str = "darwin-x64";
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
const PACKAGE: &str = "darwin-arm64";
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
const PACKAGE: &str = "linux-x64";
#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
const PACKAGE: &str = "linux-arm64";
#[cfg(all(windows, target_arch = "x86_64"))]
const TRIPLE: &str = "x86_64-pc-windows-msvc";
#[cfg(all(windows, target_arch = "aarch64"))]
const TRIPLE: &str = "aarch64-pc-windows-msvc";
#[cfg(all(target_os = "macos", target_arch = "x86_64"))]
const TRIPLE: &str = "x86_64-apple-darwin";
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
const TRIPLE: &str = "aarch64-apple-darwin";
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
const TRIPLE: &str = "x86_64-unknown-linux-musl";
#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
const TRIPLE: &str = "aarch64-unknown-linux-musl";
const SCHEMA: &str = r#"{"type":"object","properties":{"text":{"type":"string"}},"required":["text"],"additionalProperties":false}"#;
const ANSWER: &str =
    "Answer with one JSON object whose \"text\" field holds exactly that plain text.";

#[derive(Clone, Copy)]
pub(super) enum Auth<'a> {
    ChatGpt,
    ApiKey(&'a Secret),
}

pub(super) const EXEC_ARGS: &[&str] = &[
    "exec",
    "--json",
    "--ephemeral",
    "--sandbox",
    "read-only",
    "--skip-git-repo-check",
    "--ignore-user-config",
    "--ignore-rules",
    "--disable",
    "shell_tool",
    "--disable",
    "code_mode_host",
    "--disable",
    "apps",
    "--disable",
    "plugins",
    "--disable",
    "browser_use",
    "--disable",
    "computer_use",
    "--disable",
    "image_generation",
    "--disable",
    "hooks",
    "--disable",
    "memories",
    // Stable on 0.176 and not covered by name otherwise.
    "--disable",
    "unified_exec",
    "--disable",
    "view_image",
    "--disable",
    "multi_agent",
    "-c",
    "web_search=\"disabled\"",
    "-c",
    "approval_policy=\"never\"",
    "-c",
    "mcp_servers={}",
    "--color",
    "never",
];

/// Where npm puts the native binary. The `codex.cmd` shim would need a shell.
#[cfg(windows)]
pub(super) fn launcher() -> Result<PathBuf, ManualFallback> {
    let appdata = super::host::required_directory("APPDATA")?;
    native_exe(&appdata.join("npm"), &npm_exe(), None)
}

/// The first of: the install script's binary, Homebrew's, and the native
/// binary inside a global npm install.
#[cfg(unix)]
pub(super) fn launcher() -> Result<PathBuf, ManualFallback> {
    let home = super::host::home()?;
    let mut found = native_exe(&home, ".local/bin/codex", None);
    for prefix in ["/opt/homebrew", "/usr/local", "/home/linuxbrew/.linuxbrew"] {
        found = found.or_else(|_| native_exe(Path::new(prefix), "bin/codex", None));
    }
    for prefix in ["/opt/homebrew/lib", "/usr/local/lib", "/usr/lib"] {
        found = found.or_else(|_| native_exe(Path::new(prefix), &npm_exe(), None));
    }
    found
}

pub(super) fn installed() -> bool {
    launcher().is_ok()
}

pub(super) fn generate(
    input: &str,
    cancelled: &AtomicBool,
    kind: DraftKind,
    auth: Auth<'_>,
) -> Result<String, ManualFallback> {
    let budget = Budget {
        deadline: Instant::now() + TIMEOUT,
        cancelled,
    };
    let launcher = launcher()?;
    let env = base_env()?;
    let sandbox = Sandbox::new(None, "igc-ai-codex-")?;
    let schema = sandbox.scratch.path().join("draft.schema.json");
    std::fs::write(&schema, SCHEMA).map_err(|_| IsolationUnverified)?;
    let key: Option<OsString> = match auth {
        Auth::ChatGpt => None,
        Auth::ApiKey(secret) => Some(secret.expose().into()),
    };
    let mut invoke = |args: &[&str], stdin: &[u8]| {
        sandbox.check_empty()?;
        let command = command(
            &launcher,
            &env,
            sandbox.cwd.path(),
            sandbox.scratch.path(),
            key.as_ref(),
            args,
        );
        runner::run(command, stdin, &budget, runner::OUTPUT_LIMIT)
    };
    let message = draft::framed(&format!("{} {ANSWER}", draft::prompt(kind)), input);
    run(
        &mut invoke,
        &schema,
        &message,
        &budget,
        matches!(auth, Auth::ChatGpt),
    )
}

fn command(
    launcher: &Path,
    env: &[(&'static str, OsString)],
    cwd: &Path,
    scratch: &Path,
    key: Option<&OsString>,
    args: &[&str],
) -> Command {
    let mut command = isolated(launcher, env, cwd, scratch);
    command
        .args(args)
        .env("NO_COLOR", "1")
        .env("GIT_OPTIONAL_LOCKS", "0");
    // A configured Codex home holds the user's sign-in.
    if let Some(home) = std::env::var_os("CODEX_HOME") {
        command.env("CODEX_HOME", home);
    }
    if let Some(key) = key {
        command.env("CODEX_API_KEY", key);
    }
    command
}

/// Version, then (for the ChatGPT route) the sign-in, then the one request.
/// `codex login status` reads the stored login only: with no key in the
/// environment that is what `exec` uses, so it must say ChatGPT. A stored
/// API-key login would bill per request and is refused for this route.
pub(super) fn run(
    invoke: &mut impl FnMut(&[&str], &[u8]) -> Result<CliOutput, ManualFallback>,
    schema: &Path,
    message: &str,
    budget: &Budget<'_>,
    chatgpt: bool,
) -> Result<String, ManualFallback> {
    budget.check()?;
    let banner = invoke(&["--version"], b"")?;
    let supported =
        version(&banner.stdout).is_some_and(|found| found.0 == OLDEST.0 && found >= OLDEST);
    if !banner.success || !supported {
        return Err(UnsupportedVersion);
    }
    if chatgpt {
        budget.check()?;
        let status = invoke(&["login", "status"], b"")?;
        // 0.176 prints the status on stderr.
        let mut text = String::from_utf8_lossy(&status.stdout).to_ascii_lowercase();
        text.push_str(&String::from_utf8_lossy(&status.stderr).to_ascii_lowercase());
        if !status.success || text.contains("not logged in") {
            return Err(AuthenticationRequired);
        }
        if !text.contains("logged in using chatgpt") {
            return Err(UnsupportedAuthentication);
        }
    }
    budget.check()?;
    let schema = schema.to_string_lossy();
    let mut args = EXEC_ARGS.to_vec();
    args.extend(["--output-schema", &schema, "-"]);
    let output = invoke(&args, message.as_bytes())?;
    budget.check()?;
    parse(&output)
}

/// The JSONL events of one turn. Allowed: the thread and turn markers,
/// agent messages, reasoning, and the notice that code mode is off. Any
/// tool, file, web or MCP item, or a second turn, discards the run.
pub(super) fn parse(output: &CliOutput) -> Result<String, ManualFallback> {
    let text = std::str::from_utf8(&output.stdout).map_err(|_| InvalidResponse)?;
    let mut answer = None;
    let mut turns = 0;
    let mut failure = None;
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let event: serde_json::Value = serde_json::from_str(line).map_err(|_| InvalidResponse)?;
        match event["type"].as_str().unwrap_or_default() {
            "thread.started" | "turn.completed" => {}
            "turn.started" => {
                turns += 1;
                if turns > 1 {
                    return Err(IsolationUnverified);
                }
            }
            // Connection retries report here; the turn's outcome decides.
            "error" => {}
            "turn.failed" => {
                failure = Some(classify(
                    event["error"]["message"].as_str().unwrap_or_default(),
                ));
            }
            "item.started" | "item.updated" | "item.completed" => {
                let item = &event["item"];
                match item["type"].as_str().unwrap_or_default() {
                    "agent_message" => {
                        if event["type"] == "item.completed" {
                            answer = item["text"].as_str().map(str::to_owned);
                        }
                    }
                    "reasoning" => {}
                    "error" => {
                        let message = item["message"].as_str().unwrap_or_default();
                        // Expected with the code-mode host off; anything else
                        // is a failure of this run.
                        if !message.starts_with("Code Mode is unavailable")
                            && !message.starts_with("Model metadata for")
                        {
                            failure.get_or_insert(classify(message));
                        }
                    }
                    _ => return Err(IsolationUnverified),
                }
            }
            _ => return Err(InvalidResponse),
        }
    }
    if let Some(failure) = failure {
        return Err(failure);
    }
    if !output.success {
        return Err(CliFailed);
    }
    let answer = answer.ok_or(InvalidResponse)?;
    let value: serde_json::Value = serde_json::from_str(&answer).map_err(|_| InvalidResponse)?;
    value["text"]
        .as_str()
        .map(str::to_owned)
        .ok_or(InvalidResponse)
}

/// The category of a failed turn, from Codex's message. The message itself
/// (which can echo part of a key) never leaves this function.
fn classify(message: &str) -> ManualFallback {
    let lower = message.to_ascii_lowercase();
    if lower.contains("401") || lower.contains("unauthorized") || lower.contains("api key") {
        InvalidCredentials
    } else if lower.contains("model")
        && (lower.contains("not supported")
            || lower.contains("not found")
            || lower.contains("does not exist"))
    {
        ModelUnavailable
    } else if lower.contains("429")
        || lower.contains("rate limit")
        || lower.contains("usage limit")
        || lower.contains("quota")
    {
        RateLimited
    } else if lower.contains("log in") || lower.contains("login") {
        AuthenticationRequired
    } else {
        ProviderFailed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn output(lines: &[&str]) -> CliOutput {
        CliOutput {
            success: true,
            stdout: lines.join("\n").into_bytes(),
            ..CliOutput::default()
        }
    }

    const STARTED: &str = r#"{"type":"thread.started","thread_id":"t"}"#;
    const CODE_MODE: &str = r#"{"type":"item.completed","item":{"id":"item_0","type":"error","message":"Code Mode is unavailable because code-mode host is disabled."}}"#;
    const TURN: &str = r#"{"type":"turn.started"}"#;
    const DONE: &str = r#"{"type":"turn.completed","usage":{}}"#;

    #[test]
    fn reads_the_schema_answer_from_a_tool_free_turn() {
        let answer = r#"{"type":"item.completed","item":{"id":"item_1","type":"agent_message","text":"{\"text\":\"Convert cents to dollars before charging\"}","phase":"final_answer"}}"#;
        assert_eq!(
            parse(&output(&[STARTED, CODE_MODE, TURN, answer, DONE])),
            Ok("Convert cents to dollars before charging".into())
        );
    }

    #[test]
    fn any_tool_item_discards_the_run() {
        for kind in [
            "command_execution",
            "file_change",
            "mcp_tool_call",
            "web_search",
            "todo_list",
        ] {
            let item = format!(r#"{{"type":"item.started","item":{{"id":"i","type":"{kind}"}}}}"#);
            assert_eq!(
                parse(&output(&[STARTED, TURN, &item, DONE])),
                Err(IsolationUnverified),
                "{kind}"
            );
        }
    }

    #[test]
    fn failed_turns_become_categories_without_their_text() {
        let failed = |message: &str| {
            let line =
                serde_json::json!({"type":"turn.failed","error":{"message":message}}).to_string();
            let mut out = output(&[STARTED, TURN, &line]);
            out.success = false;
            parse(&out)
        };
        assert_eq!(
            failed(
                "unexpected status 401 Unauthorized: Incorrect API key provided: sk-inval******ture."
            ),
            Err(InvalidCredentials)
        );
        assert_eq!(
            failed(
                "The 'no-such-model' model is not supported when using Codex with a ChatGPT account."
            ),
            Err(ModelUnavailable)
        );
        assert_eq!(failed("You've hit your usage limit."), Err(RateLimited));
        assert_eq!(failed("stream disconnected"), Err(ProviderFailed));
    }

    #[test]
    fn checks_version_and_chatgpt_login_before_sending() {
        let cancelled = AtomicBool::new(false);
        let budget = Budget {
            deadline: Instant::now() + Duration::from_secs(5),
            cancelled: &cancelled,
        };
        let schema = Path::new("schema.json");
        let reply = |text: &str| {
            Ok(CliOutput {
                success: true,
                stdout: text.as_bytes().to_vec(),
                ..CliOutput::default()
            })
        };
        // An API-key login bills per request: refused for the ChatGPT route.
        let mut sent = false;
        let mut stored_key = |args: &[&str], _: &[u8]| match args[0] {
            "--version" => reply("codex-cli 0.176.0"),
            "login" => reply("Logged in using an API key - sk-***"),
            _ => {
                sent = true;
                reply("")
            }
        };
        assert_eq!(
            run(&mut stored_key, schema, "m", &budget, true),
            Err(UnsupportedAuthentication)
        );
        assert!(!sent);
        let mut old = |_: &[&str], _: &[u8]| reply("codex-cli 0.150.2");
        assert_eq!(
            run(&mut old, schema, "m", &budget, true),
            Err(UnsupportedVersion)
        );
        let mut signed_out = |args: &[&str], _: &[u8]| match args[0] {
            "--version" => reply("codex-cli 0.176.0"),
            _ => reply("Not logged in"),
        };
        assert_eq!(
            run(&mut signed_out, schema, "m", &budget, true),
            Err(AuthenticationRequired)
        );
        // The request itself carries the fixed flags and the message on stdin.
        let mut seen = Vec::new();
        let mut good = |args: &[&str], stdin: &[u8]| match args[0] {
            "--version" => reply("codex-cli 0.176.0"),
            "login" => reply("Logged in using ChatGPT"),
            _ => {
                seen = args.iter().map(|arg| arg.to_string()).collect();
                assert_eq!(stdin, b"message");
                Ok(output(&[
                    STARTED,
                    TURN,
                    r#"{"type":"item.completed","item":{"type":"agent_message","text":"{\"text\":\"Fix it\"}"}}"#,
                    DONE,
                ]))
            }
        };
        assert_eq!(
            run(&mut good, schema, "message", &budget, true),
            Ok("Fix it".into())
        );
        for flag in [
            "--ephemeral",
            "--ignore-user-config",
            "shell_tool",
            "code_mode_host",
            "read-only",
            "--output-schema",
        ] {
            assert!(seen.iter().any(|arg| arg == flag), "{flag}");
        }
        assert_eq!(seen.last().map(String::as_str), Some("-"));
    }
}
