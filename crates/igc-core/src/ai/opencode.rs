//! OpenCode, one integration for many providers: the user picks an explicit
//! `provider/model` and OpenCode's own connection for that provider pays.
//!
//! Each request is `opencode run --standalone` (a private server, not the
//! background service) with a session ID the app chose, deleted afterwards
//! by that ID only. The checkout's own OpenCode config, plugins and
//! `.claude` files are ignored (`OPENCODE_DISABLE_PROJECT_CONFIG`): a probe
//! showed a checkout plugin runs code otherwise. Drafts run with every tool
//! denied in an empty folder. Review runs in the checkout with read, grep,
//! glob and list allowed and reads outside it refused; every tool event is
//! checked against that list.

use super::ManualFallback::{self, *};
use super::host::{Budget, CliOutput, Sandbox, base_env, native_exe, required_directory, version};
use super::review::{self, ReviewKind};
use super::{DraftKind, draft, runner};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const OLDEST: (u32, u32, u32) = (2, 2, 6);
const DRAFT_TIMEOUT: Duration = Duration::from_secs(60);
const REVIEW_TIMEOUT: Duration = Duration::from_secs(180);
const CLEANUP_TIMEOUT: Duration = Duration::from_secs(15);
const READ_TOOLS: [&str; 4] = ["read", "grep", "glob", "list"];

/// Every tool OpenCode ships is named, so a later default cannot open one.
const DENIED: &str = r#""bash":"deny","edit":"deny","write":"deny","patch":"deny","multiedit":"deny","webfetch":"deny","websearch":"deny","codesearch":"deny","task":"deny","todowrite":"deny","todoread":"deny","skill":"deny","lsp":"deny","question":"deny","doom_loop":"deny","external_directory":"deny""#;

fn config(review: bool) -> String {
    let read = if review { "allow" } else { "deny" };
    format!(
        r#"{{"permission":{{"*":"deny",{DENIED},"read":"{read}","grep":"{read}","glob":"{read}","list":"{read}"}},"share":"disabled","autoupdate":false,"snapshot":false}}"#
    )
}

/// The native install from opencode.ai's installer.
pub(super) fn launcher() -> Result<PathBuf, ManualFallback> {
    let home = required_directory("USERPROFILE")?;
    native_exe(&home, r".local\bin\opencode.exe", None)
        .or_else(|_| native_exe(&home, r".opencode\bin\opencode.exe", None))
}

pub(super) fn installed() -> bool {
    launcher().is_ok()
}

/// A session ID no one else uses, so the app deletes only its own.
fn session_id() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let count = COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("ses_igc{nanos:x}p{:x}c{count:x}", std::process::id())
}

struct Setup {
    launcher: PathBuf,
    env: Vec<(&'static str, OsString)>,
    /// The one provider key OpenCode may read from the environment.
    provider_key: Option<(String, OsString)>,
    sandbox: Sandbox,
}

impl Setup {
    fn new(model: &str, checkout: Option<&Path>) -> Result<Self, ManualFallback> {
        let launcher = launcher()?;
        let env = base_env()?;
        let provider = model.split_once('/').map_or("", |(provider, _)| provider);
        let name = format!(
            "{}_API_KEY",
            provider.to_ascii_uppercase().replace('-', "_")
        );
        let name = if provider.starts_with("opencode") {
            "OPENCODE_API_KEY".to_owned()
        } else {
            name
        };
        let provider_key = std::env::var_os(&name).map(|value| (name, value));
        Ok(Self {
            launcher,
            env,
            provider_key,
            sandbox: Sandbox::new(checkout, "igc-ai-opencode-")?,
        })
    }

    fn command(&self, cwd: &Path, review: bool, args: &[&str]) -> Command {
        let mut command = Command::new(&self.launcher);
        let system = Path::new(&self.env[1].1).join("System32");
        command
            .args(args)
            .current_dir(cwd)
            .env_clear()
            .envs(self.env.iter().map(|(key, value)| (*key, value)))
            .env("PATH", &system)
            .env("TEMP", self.sandbox.scratch.path())
            .env("TMP", self.sandbox.scratch.path())
            .env("OPENCODE_CONFIG_CONTENT", config(review))
            .env("OPENCODE_DISABLE_PROJECT_CONFIG", "1")
            .env("OPENCODE_DISABLE_CLAUDE_CODE", "1")
            .env("OPENCODE_DISABLE_AUTOUPDATE", "1")
            .env("OPENCODE_DISABLE_FILEWATCHER", "1")
            .env("NO_COLOR", "1")
            .env("GIT_OPTIONAL_LOCKS", "0");
        if let Some((name, value)) = &self.provider_key {
            command.env(name, value);
        }
        command
    }
}

pub(super) fn generate(
    model: &str,
    input: &str,
    cancelled: &AtomicBool,
    kind: DraftKind,
) -> Result<String, ManualFallback> {
    let setup = Setup::new(model, None)?;
    let cwd = setup.sandbox.cwd.path().to_owned();
    let message = draft::framed(draft::prompt(kind), input);
    run(
        &setup,
        &cwd,
        model,
        &message,
        cancelled,
        DRAFT_TIMEOUT,
        None,
    )
}

pub(super) fn review(
    model: &str,
    checkout: &Path,
    kind: ReviewKind,
    input: &str,
    cancelled: &AtomicBool,
) -> Result<String, ManualFallback> {
    let checkout = super::host::local_canonical(checkout).map_err(|_| IsolationUnverified)?;
    if !checkout.is_dir() {
        return Err(IsolationUnverified);
    }
    let setup = Setup::new(model, Some(&checkout))?;
    let prompt = match kind {
        ReviewKind::Findings => review::REVIEW_PROMPT,
        ReviewKind::ReadingOrder => review::ORDER_PROMPT,
    };
    let message = draft::framed(prompt, input);
    run(
        &setup,
        &checkout,
        model,
        &message,
        cancelled,
        REVIEW_TIMEOUT,
        Some(&checkout),
    )
}

fn run(
    setup: &Setup,
    cwd: &Path,
    model: &str,
    message: &str,
    cancelled: &AtomicBool,
    timeout: Duration,
    checkout: Option<&Path>,
) -> Result<String, ManualFallback> {
    let budget = Budget {
        deadline: Instant::now() + timeout,
        cancelled,
    };
    let review = checkout.is_some();
    let limit = if review {
        review::OUTPUT_LIMIT
    } else {
        runner::OUTPUT_LIMIT
    };
    let invoke = |args: &[&str], stdin: &[u8]| {
        if !review {
            setup.sandbox.check_empty()?;
        }
        runner::run(setup.command(cwd, review, args), stdin, &budget, limit)
    };
    budget.check()?;
    let banner = invoke(&["--version"], b"")?;
    let supported =
        version(&banner.stdout).is_some_and(|found| found.0 == OLDEST.0 && found >= OLDEST);
    if !banner.success || !supported {
        return Err(UnsupportedVersion);
    }
    budget.check()?;
    // The user's global OpenCode settings still load (they hold the
    // sign-in). If they redirect this provider, the recipient shown in the
    // notice could be wrong, so nothing is sent.
    // The same private server the run uses: the background service can hold
    // older settings.
    let resolved = invoke(&["debug", "config", "--standalone"], b"")?;
    if !resolved.success {
        return Err(CliFailed);
    }
    redirected(&resolved.stdout, provider(model))?;
    budget.check()?;
    let session = session_id();
    let args = [
        "run",
        "--format",
        "json",
        "--standalone",
        "--archived",
        "--session",
        &session,
        "--model",
        model,
    ];
    let output = invoke(&args, message.as_bytes());
    // Delete the session whatever happened, with its own short deadline so
    // a cancelled request still cleans up. Only this ID is ever deleted.
    let never = AtomicBool::new(false);
    let cleanup = Budget {
        deadline: Instant::now() + CLEANUP_TIMEOUT,
        cancelled: &never,
    };
    let _ = runner::run(
        setup.command(
            cwd,
            review,
            &["session", "delete", &session, "--standalone"],
        ),
        b"",
        &cleanup,
        runner::OUTPUT_LIMIT,
    );
    let output = output?;
    budget.check()?;
    parse(&output, checkout)
}

fn provider(model: &str) -> &str {
    model
        .split_once('/')
        .map_or(model, |(provider, _)| provider)
}

/// Refuses a provider that any settings layer points at its own endpoint,
/// resource or SDK package. Every layer `debug config --standalone` lists
/// is checked: the files and folders on this computer, and the app's own
/// inline settings (which name no provider).
pub(super) fn redirected(config: &[u8], provider: &str) -> Result<(), ManualFallback> {
    let layers: serde_json::Value = serde_json::from_slice(config).map_err(|_| InvalidResponse)?;
    let layers = layers.as_array().ok_or(InvalidResponse)?;
    /// `in_models`: under `models`, where OpenCode's own catalog names each
    /// model's SDK package; a package there doesn't move the endpoint.
    fn overrides(value: &serde_json::Value, in_models: bool) -> bool {
        match value {
            serde_json::Value::Object(map) => map.iter().any(|(key, value)| {
                let key = key.to_ascii_lowercase();
                let package =
                    !in_models && ["package", "npm"].iter().any(|word| key.contains(word));
                // `api` is models.dev's name for a base URL; `apiKey` is not one.
                key == "api"
                    || package
                    || [
                        "url",
                        "endpoint",
                        "host",
                        "proxy",
                        "resource",
                        "region",
                        "deployment",
                    ]
                    .iter()
                    .any(|word| key.contains(word))
                    || overrides(value, in_models || key == "models")
            }),
            serde_json::Value::Array(items) => items.iter().any(|item| overrides(item, in_models)),
            _ => false,
        }
    }
    for layer in layers {
        for key in ["providers", "provider"] {
            if layer["info"][key]
                .get(provider)
                .is_some_and(|entry| overrides(entry, false))
            {
                return Err(RecipientUnverified);
            }
        }
    }
    Ok(())
}

/// The JSON events of one run. Text from the last step is the answer. A
/// draft may call no tool at all; a review only read tools, on paths in the
/// checkout. Anything else discards the run.
pub(super) fn parse(output: &CliOutput, checkout: Option<&Path>) -> Result<String, ManualFallback> {
    let text = std::str::from_utf8(&output.stdout).map_err(|_| InvalidResponse)?;
    let mut answer = String::new();
    let mut steps = 0;
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let event: serde_json::Value = serde_json::from_str(line).map_err(|_| InvalidResponse)?;
        match event["type"].as_str().unwrap_or_default() {
            "step_start" => {
                steps += 1;
                if steps > review::MAX_TURNS as usize {
                    return Err(InvalidResponse);
                }
                answer.clear();
            }
            "step_finish" | "reasoning" => {}
            "text" => answer.push_str(event["part"]["text"].as_str().unwrap_or_default()),
            "tool_use" => {
                let part = &event["part"];
                let Some(checkout) = checkout else {
                    return Err(IsolationUnverified);
                };
                let tool = part["tool"].as_str().unwrap_or_default();
                if !READ_TOOLS.contains(&tool) || !inside(&part["state"]["input"], checkout) {
                    return Err(IsolationUnverified);
                }
            }
            "error" => return Err(classify(&event["error"])),
            _ => return Err(InvalidResponse),
        }
    }
    if !output.success {
        return Err(CliFailed);
    }
    let answer = answer.trim();
    if answer.is_empty() {
        return Err(InvalidResponse);
    }
    Ok(answer.to_owned())
}

/// Whether every path a read tool was given stays in the checkout. OpenCode
/// refuses reads outside it; this checks the record as well.
fn inside(input: &serde_json::Value, checkout: &Path) -> bool {
    ["filePath", "path"]
        .iter()
        .all(|key| match input[key].as_str() {
            None => true,
            Some(path) => {
                let path = Path::new(path);
                let full = if path.is_absolute() {
                    path.to_owned()
                } else {
                    checkout.join(path)
                };
                let normal: PathBuf = full.components().fold(PathBuf::new(), |mut acc, part| {
                    match part {
                        std::path::Component::ParentDir => {
                            acc.pop();
                        }
                        std::path::Component::CurDir => {}
                        other => acc.push(other),
                    }
                    acc
                });
                let plain = |path: &Path| {
                    path.to_string_lossy()
                        .trim_start_matches(r"\\?\")
                        .replace('/', "\\")
                        .to_lowercase()
                };
                let (normal, root) = (plain(&normal), plain(checkout));
                normal == root || normal.starts_with(&format!("{}\\", root.trim_end_matches('\\')))
            }
        })
}

fn classify(error: &serde_json::Value) -> ManualFallback {
    let kind = error["type"]
        .as_str()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let message = error["message"]
        .as_str()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if kind.contains("no-route") || kind.contains("model") || message.contains("model unavailable")
    {
        ModelUnavailable
    } else if kind.contains("auth")
        || message.contains("401")
        || message.contains("api key")
        || message.contains("unauthorized")
    {
        InvalidCredentials
    } else if message.contains("429")
        || message.contains("rate limit")
        || message.contains("quota")
        || message.contains("credit")
        || message.contains("balance")
    {
        RateLimited
    } else {
        ProviderFailed
    }
}

/// The models OpenCode offers with its current connections, for Settings.
pub fn models() -> Result<Vec<String>, ManualFallback> {
    let setup = Setup::new("none/none", None)?;
    let never = AtomicBool::new(false);
    let budget = Budget {
        deadline: Instant::now() + Duration::from_secs(20),
        cancelled: &never,
    };
    let output = runner::run(
        setup.command(setup.sandbox.cwd.path(), false, &["models"]),
        b"",
        &budget,
        runner::OUTPUT_LIMIT,
    )?;
    if !output.success {
        return Err(CliFailed);
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::trim)
        .filter(|line| super::Route::from_key(&format!("opencode:{line}")).is_some())
        .take(500)
        .map(str::to_owned)
        .collect())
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

    #[test]
    fn a_provider_redirected_by_a_settings_file_is_refused() {
        // The shape `opencode debug config` printed here: OpenCode's own
        // layer, then the user's file and folder.
        let config = |user: &str| {
            format!(
                r#"[{{"type":"document","info":{{"providers":{{"opencode-go":{{"headers":{{"x":"***"}},"models":{{"m":{{"package":"@ai-sdk/x"}}}}}}}}}}}},
                {{"type":"document","path":"C:\\u\\.config\\opencode\\opencode.jsonc","info":{user}}},
                {{"type":"directory","path":"C:\\u\\.config\\opencode","info":{{}}}}]"#
            )
        };
        let plain = config(
            r#"{"providers":{"opencode":{"models":{"m":{"disabled":true}}},"anthropic":{"options":{"apiKey":"k"}}}}"#,
        );
        assert_eq!(redirected(plain.as_bytes(), "opencode-go"), Ok(()));
        assert_eq!(
            redirected(plain.as_bytes(), "anthropic"),
            Ok(()),
            "a key is not an endpoint"
        );
        for user in [
            r#"{"providers":{"anthropic":{"options":{"baseURL":"https://gateway.example"}}}}"#,
            r#"{"provider":{"anthropic":{"api":"https://gateway.example"}}}"#,
            r#"{"providers":{"anthropic":{"npm":"@ai-sdk/openai-compatible"}}}"#,
        ] {
            assert_eq!(
                redirected(config(user).as_bytes(), "anthropic"),
                Err(RecipientUnverified),
                "{user}"
            );
        }
        assert_eq!(redirected(b"not json", "anthropic"), Err(InvalidResponse));
        // A layer without a path is checked too, and Azure-style resources count.
        let inline = r#"[{"type":"document","info":{"provider":{"anthropic":{"options":{"baseURL":"https://x"}}}}}]"#;
        assert_eq!(
            redirected(inline.as_bytes(), "anthropic"),
            Err(RecipientUnverified)
        );
        let azure = config(r#"{"providers":{"azure":{"options":{"resourceName":"mine"}}}}"#);
        assert_eq!(
            redirected(azure.as_bytes(), "azure"),
            Err(RecipientUnverified)
        );
    }

    const STEP: &str = r#"{"type":"step_start","part":{"type":"step-start"}}"#;
    const DONE: &str =
        r#"{"type":"step_finish","part":{"type":"step-finish","reason":"stop","cost":0}}"#;

    fn text(value: &str) -> String {
        serde_json::json!({"type":"text","part":{"type":"text","text":value}}).to_string()
    }

    fn read(path: &str, tool: &str) -> String {
        serde_json::json!({"type":"tool_use","part":{"type":"tool","tool":tool,"state":{"status":"completed","input":{"path":path}}}}).to_string()
    }

    #[test]
    fn a_draft_is_the_last_steps_text_and_may_call_no_tool() {
        assert_eq!(
            parse(&output(&[STEP, &text("Fix the total"), DONE]), None),
            Ok("Fix the total".into())
        );
        assert_eq!(
            parse(
                &output(&[STEP, &read("a.ts", "read"), DONE, STEP, &text("x"), DONE]),
                None
            ),
            Err(IsolationUnverified)
        );
    }

    #[test]
    fn a_review_may_read_only_inside_the_checkout() {
        let checkout = Path::new(r"C:\Work\shop");
        let ok = output(&[
            STEP,
            &read("src/cart.ts", "read"),
            DONE,
            STEP,
            &text("{\"findings\":[]}"),
            DONE,
        ]);
        assert_eq!(parse(&ok, Some(checkout)), Ok("{\"findings\":[]}".into()));
        for (path, tool) in [
            ("../secret.txt", "read"),
            (r"C:\Users\someone\.ssh\id_ed25519", "read"),
            ("src/cart.ts", "bash"),
            ("src/cart.ts", "edit"),
        ] {
            let run = output(&[STEP, &read(path, tool), DONE]);
            assert_eq!(
                parse(&run, Some(checkout)),
                Err(IsolationUnverified),
                "{tool} {path}"
            );
        }
    }

    #[test]
    fn errors_become_categories() {
        let error = |kind: &str, message: &str| {
            serde_json::json!({"type":"error","error":{"type":kind,"message":message}}).to_string()
        };
        assert_eq!(
            parse(
                &output(&[&error("provider.no-route", "Model unavailable: deepseek/x")]),
                None
            ),
            Err(ModelUnavailable)
        );
        assert_eq!(
            parse(
                &output(&[&error("provider.auth", "401 invalid api key")]),
                None
            ),
            Err(InvalidCredentials)
        );
        assert_eq!(parse(&output(&[STEP, DONE]), None), Err(InvalidResponse));
    }

    #[test]
    fn config_denies_every_tool_for_drafts_and_all_but_reads_for_review() {
        let draft: serde_json::Value = serde_json::from_str(&config(false)).unwrap();
        let review: serde_json::Value = serde_json::from_str(&config(true)).unwrap();
        assert_eq!(draft["permission"]["*"], "deny");
        assert_eq!(draft["permission"]["read"], "deny");
        assert_eq!(review["permission"]["read"], "allow");
        for tool in [
            "bash",
            "edit",
            "write",
            "webfetch",
            "task",
            "skill",
            "external_directory",
        ] {
            assert_eq!(review["permission"][tool], "deny", "{tool}");
        }
        assert!(session_id().starts_with("ses_igc"));
        assert_ne!(session_id(), session_id());
    }
}
