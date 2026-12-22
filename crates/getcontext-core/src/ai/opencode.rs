//! OpenCode, one integration for many providers: the user picks an explicit
//! `provider/model` and OpenCode's own connection for that provider pays.
//!
//! Each request is `opencode run --standalone` (a private server, not the
//! background service) with a session ID the app chose, deleted afterwards
//! by that ID only. The checkout's own OpenCode config, plugins and
//! `.claude` files are ignored (`OPENCODE_DISABLE_PROJECT_CONFIG`): a probe
//! showed a checkout plugin runs code otherwise. The user's global config
//! folder is replaced by an empty one the app owns (`OPENCODE_CONFIG_DIR`),
//! so global plugins (which see every session event), instructions, agents
//! and provider remaps don't load either; the sign-in lives in OpenCode's
//! data folder and still works. Each run uses the app's own agent, whose
//! rules come last and so win. Review never reads `.env` files, and grep is
//! denied because its rule can't exclude them. Drafts run with every tool
//! denied in an empty folder. Review runs in the checkout with read,
//! glob and list allowed and reads outside it refused; every tool event is
//! checked against that list.

use super::ManualFallback::{self, *};
use super::host::{
    Budget, CliOutput, Installs, Place, Sandbox, base_env, check_version, find, required_directory,
    version,
};
use super::review::{self, ReviewKind};
use super::sessions::{self, Session};
use super::{DraftKind, draft, runner};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const OLDEST: (u32, u32, u32) = (2, 2, 6);
const DRAFT_TIMEOUT: Duration = Duration::from_secs(60);
const REVIEW_TIMEOUT: Duration = Duration::from_secs(300);
const CLEANUP_TIMEOUT: Duration = Duration::from_secs(15);
const READ_TOOLS: [&str; 4] = ["read", "grep", "glob", "list"];
/// The app's own agent: user agents can't load, and its rules win anyway.
const AGENT: &str = "getcontext-readonly";
/// Names that would make OpenCode load code or instructions from its config folder.
const CONFIG_ENTRIES: [&str; 11] = [
    "plugin",
    "plugins",
    "agent",
    "agents",
    "command",
    "commands",
    "mode",
    "modes",
    "agents.md",
    "opencode.json",
    "opencode.jsonc",
];

/// Every tool OpenCode ships is named, so a later default cannot open one.
const DENIED: &str = r#""bash":"deny","edit":"deny","write":"deny","patch":"deny","multiedit":"deny","webfetch":"deny","websearch":"deny","codesearch":"deny","task":"deny","todowrite":"deny","todoread":"deny","skill":"deny","lsp":"deny","question":"deny","doom_loop":"deny","external_directory":"deny""#;

/// Other spellings of a file that no rule on its name would match: Windows'
/// short names (`ENV~1`), and streams (`.env::$DATA`). A probe read `.env`
/// through both. And Git's own folder, whose settings can hold a token.
const DENIED_READS: [&str; 4] = ["*~*", "*:*", ".git/*", "*/.git/*"];
/// More links that leave the checkout than this can't be named in the rules.
const MAX_LINKS: usize = 200;

/// Links in the checkout that lead out of it, or to a file or folder a review
/// must not read. OpenCode checks a link's own place, not where it leads.
fn links(checkout: &Path, budget: &Budget<'_>) -> Result<Vec<String>, ManualFallback> {
    let mut found = Vec::new();
    let mut folders = vec![checkout.to_owned()];
    while let Some(folder) = folders.pop() {
        budget.check()?;
        // What the app can't list, the same user's OpenCode can't either.
        let Ok(entries) = std::fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                if entry.file_name() != ".git" {
                    folders.push(path);
                }
                continue;
            }
            if !kind.is_symlink() {
                continue;
            }
            // A link to nowhere can start to lead somewhere, so it counts.
            let safe = path.canonicalize().is_ok_and(|target| {
                target.strip_prefix(checkout).is_ok_and(|inside| {
                    !crate::secrets::looks_secret(inside.as_os_str().as_encoded_bytes())
                        && !inside.components().any(|part| part.as_os_str() == ".git")
                })
            });
            if !safe {
                let name = path.strip_prefix(checkout).map_err(|_| NotStarted)?;
                let name = name.to_string_lossy().replace('\\', "/");
                found.push(name.replace('\u{fffd}', "*"));
                if found.len() > MAX_LINKS {
                    return Err(NotStarted);
                }
            }
        }
    }
    Ok(found)
}

fn config(review: bool, links: &[String]) -> String {
    // OpenCode's own default asks before reading `.env` files; a review keeps
    // that refused, with every other name that usually holds a secret. Its
    // `*` also crosses folders, so a leading one covers them all.
    let (read, list) = if review {
        let denied: String = crate::secrets::GLOBS
            .iter()
            .map(|glob| format!("*{}", glob.trim_start_matches('*')))
            .chain(DENIED_READS.map(str::to_owned))
            .chain(
                links
                    .iter()
                    .flat_map(|link| [link.clone(), format!("{link}/*")]),
            )
            .map(|glob| format!(r#",{}:"deny""#, serde_json::Value::from(glob)))
            .collect();
        (format!(r#"{{"*":"allow"{denied}}}"#), "allow")
    } else {
        (r#""deny""#.to_owned(), "deny")
    };
    // Grep stays denied: its rule matches the search, not the file, so a
    // probe showed it returning a `.env` line that `read` refused.
    let permission = format!(
        r#"{{"*":"deny",{DENIED},"read":{read},"grep":"deny","glob":"{list}","list":"{list}"}}"#
    );
    format!(
        r#"{{"permission":{permission},"agent":{{"{AGENT}":{{"mode":"primary","permission":{permission}}}}},"default_agent":"{AGENT}","share":"disabled","autoupdate":false,"snapshot":false}}"#
    )
}

/// OpenCode's installer folders and Scoop. For Windows its documentation
/// offers a zip and says package managers aren't supported; npm still has
/// only version 1, which this route can't use.
fn places(installs: &Installs) -> [Place; 3] {
    [
        installs.profile(r".local\bin", "opencode.exe"),
        installs.profile(r".opencode\bin", "opencode.exe"),
        installs.scoop("opencode", "opencode.exe"),
    ]
}

pub(super) fn launcher() -> Result<PathBuf, ManualFallback> {
    find(places(&Installs::discover()?), None)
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
    format!(
        "{}{nanos:x}p{:x}c{count:x}",
        sessions::PREFIX,
        std::process::id()
    )
}

struct Setup {
    launcher: PathBuf,
    env: Vec<(&'static str, OsString)>,
    sandbox: Sandbox,
    /// Stands in for the user's global config folder; stays free of plugins.
    config_dir: tempfile::TempDir,
    /// Links a review must not follow.
    links: Vec<String>,
}

impl Setup {
    /// No provider key passes from the app's own environment: a key there
    /// would pay instead of the account OpenCode is signed in with, which is
    /// the one the notice names.
    fn new(checkout: Option<&Path>) -> Result<Self, ManualFallback> {
        let launcher = launcher()?;
        let env = base_env()?;
        let sandbox = Sandbox::new(checkout, "getcontext-ai-opencode-")?;
        let config_dir = tempfile::Builder::new()
            .prefix("getcontext-ai-opencode-config-")
            .tempdir_in(sandbox.cwd.path().parent().ok_or(NotStarted)?)
            .map_err(|_| NotStarted)?;
        Ok(Self {
            launcher,
            env,
            sandbox,
            config_dir,
            links: Vec::new(),
        })
    }

    /// The stand-in config folder must hold nothing OpenCode would load.
    fn check_config_dir(&self) -> Result<(), ManualFallback> {
        let entries = std::fs::read_dir(self.config_dir.path()).map_err(|_| NotStarted)?;
        for entry in entries {
            let name = entry.map_err(|_| NotStarted)?.file_name();
            let name = name.to_string_lossy().to_ascii_lowercase();
            if CONFIG_ENTRIES.contains(&name.as_str()) {
                return Err(NotStarted);
            }
        }
        Ok(())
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
            // OpenCode looks for `git` in its working folder before PATH, so a
            // `git.exe` in the checkout would run. With no extension to try, it
            // finds none anywhere, as it does with this PATH. The other two
            // cover Windows' own search.
            .env("PATHEXT", ".GETCONTEXT-NONE")
            .env("NoDefaultCurrentDirectoryInExePath", "1")
            .env("ComSpec", system.join("cmd.exe"))
            .env("TEMP", self.sandbox.scratch.path())
            .env("TMP", self.sandbox.scratch.path())
            .env("OPENCODE_CONFIG_CONTENT", config(review, &self.links))
            .env("OPENCODE_CONFIG_DIR", self.config_dir.path())
            .env("OPENCODE_DISABLE_PROJECT_CONFIG", "1")
            .env("OPENCODE_DISABLE_CLAUDE_CODE", "1")
            .env("OPENCODE_DISABLE_AUTOUPDATE", "1")
            .env("OPENCODE_DISABLE_FILEWATCHER", "1")
            .env("NO_COLOR", "1")
            .env("GIT_OPTIONAL_LOCKS", "0");
        command
    }
}

pub(super) fn generate(
    model: &str,
    input: &str,
    cancelled: &AtomicBool,
    kind: DraftKind,
) -> Result<String, ManualFallback> {
    let setup = Setup::new(None)?;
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
    let checkout = super::host::local_canonical(checkout).map_err(|_| NotStarted)?;
    if !checkout.is_dir() {
        return Err(NotStarted);
    }
    let mut setup = Setup::new(Some(&checkout))?;
    setup.links = links(
        &checkout,
        &Budget {
            deadline: Instant::now() + REVIEW_TIMEOUT,
            cancelled,
        },
    )?;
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
        setup.check_config_dir()?;
        runner::run(setup.command(cwd, review, args), stdin, &budget, limit)
    };
    budget.check()?;
    if !user_allows(&user_settings()?, model) {
        return Err(TurnedOffInTool);
    }
    let banner = invoke(&["--version"], b"")?;
    let found = version(&banner.stdout).filter(|_| banner.success);
    check_version(found, OLDEST)?;
    budget.check()?;
    // Only the app's own settings may load: its empty folder and its inline
    // settings. Any other layer (a managed or future config source) could add
    // a plugin or redirect the provider, so nothing is sent. The same private
    // server the run uses: the background service can hold older settings.
    let resolved = invoke(&["debug", "config", "--standalone"], b"")?;
    if !resolved.success {
        return Err(CliFailed);
    }
    only_own_layers(&resolved.stdout, setup.config_dir.path())?;
    redirected(&resolved.stdout, provider(model))?;
    budget.check()?;
    let session = Session::start(session_id());
    let args = [
        "run",
        "--format",
        "json",
        "--standalone",
        "--archived",
        "--session",
        &session.id,
        "--model",
        model,
        "--agent",
        AGENT,
    ];
    let output = invoke(&args, message.as_bytes());
    // Delete the session whatever happened, with its own short deadline so
    // a cancelled request still cleans up. Only IDs the app made are ever
    // deleted: this one, and one an earlier run could not delete.
    let never = AtomicBool::new(false);
    let cleanup = Budget {
        deadline: Instant::now() + CLEANUP_TIMEOUT,
        cancelled: &never,
    };
    session.delete(|id| {
        runner::run(
            setup.command(cwd, review, &["session", "delete", id, "--standalone"]),
            b"",
            &cleanup,
            runner::OUTPUT_LIMIT,
        )
        .is_ok_and(|output| output.success)
    });
    let output = output?;
    budget.check()?;
    parse(&output, checkout)
}

/// Every settings layer is the app's: the stand-in folder, or inline settings with no file.
pub(super) fn only_own_layers(config: &[u8], own: &Path) -> Result<(), ManualFallback> {
    let layers: serde_json::Value = serde_json::from_slice(config).map_err(|_| InvalidResponse)?;
    let layers = layers.as_array().ok_or(InvalidResponse)?;
    let plain = |path: &str| {
        path.replace('/', "\\")
            .trim_end_matches('\\')
            .to_lowercase()
    };
    let own = plain(&own.to_string_lossy());
    let foreign =
        layers.iter().any(
            |layer| match (layer["type"].as_str(), layer["path"].as_str()) {
                (Some("directory"), Some(path)) => plain(path) != own,
                (Some("document"), None) => false,
                _ => true,
            },
        );
    if foreign {
        Err(ManagedSettings)
    } else {
        Ok(())
    }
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
                    return Err(TurnLimit);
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
                if !READ_TOOLS.contains(&tool) || !inside(tool, &part["state"]["input"], checkout) {
                    return Err(IsolationUnverified);
                }
                // Grep is denied; one that ran anyway discards the run.
                if tool == "grep" && part["state"]["status"].as_str() != Some("error") {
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
fn inside(tool: &str, input: &serde_json::Value, checkout: &Path) -> bool {
    // A glob's pattern and grep's file filter are paths too; grep's pattern is a regex.
    let keys: &[&str] = if tool == "glob" {
        &["filePath", "path", "pattern"]
    } else {
        &["filePath", "path", "include"]
    };
    // A path given in a shape this check doesn't know counts as outside.
    input.is_object()
        && keys.iter().all(|key| match &input[key] {
            serde_json::Value::Null => true,
            serde_json::Value::String(path) => {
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
                let within = normal == root
                    || normal.starts_with(&format!("{}\\", root.trim_end_matches('\\')));
                // Nor may it lead out through a link.
                let leaves = || {
                    let real = full.canonicalize().ok().zip(checkout.canonicalize().ok());
                    real.is_some_and(|(real, checkout)| !real.starts_with(checkout))
                };
                within && !leaves()
            }
            _ => false,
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
    } else if [
        "unable to connect",
        "econnrefused",
        "enotfound",
        "etimedout",
        "fetch failed",
    ]
    .iter()
    .any(|words| message.contains(words))
    {
        // The runtime's words for a request that got no answer. Not seen live
        // from OpenCode: without them this stays a provider failure.
        NetworkFailed
    } else {
        ProviderFailed
    }
}

/// The user's global OpenCode settings files, read as data only. They never
/// load into a run (their plugins, agents and providers stay out); the app
/// only honours what they turn off.
fn user_settings() -> Result<Vec<serde_json::Value>, ManualFallback> {
    let folder = required_directory("USERPROFILE")?.join(r".config\opencode");
    let mut found = Vec::new();
    for name in ["config.json", "opencode.json", "opencode.jsonc"] {
        let path = folder.join(name);
        match std::fs::read_to_string(&path) {
            Ok(text) => found.push(
                serde_json::from_str(&without_comments(&text)).map_err(|_| RecipientUnverified)?,
            ),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            // Settings that exist but can't be read might turn this model off.
            Err(_) => return Err(RecipientUnverified),
        }
    }
    Ok(found)
}

/// JSONC to JSON: comments and trailing commas removed, strings untouched.
pub(super) fn without_comments(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let (mut i, mut string) = (0, false);
    while i < chars.len() {
        let c = chars[i];
        if string {
            out.push(c);
            if c == '\\' && i + 1 < chars.len() {
                out.push(chars[i + 1]);
                i += 1;
            } else if c == '"' {
                string = false;
            }
        } else if c == '"' {
            string = true;
            out.push(c);
        } else if c == '/' && chars.get(i + 1) == Some(&'/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        } else if c == '/' && chars.get(i + 1) == Some(&'*') {
            i += 2;
            while i < chars.len() && !(chars[i] == '*' && chars.get(i + 1) == Some(&'/')) {
                i += 1;
            }
            i += 2;
            continue;
        } else if c == ',' {
            let next = chars[i + 1..].iter().find(|c| !c.is_whitespace());
            if !matches!(next, Some('}' | ']')) {
                out.push(c);
            }
        } else {
            out.push(c);
        }
        i += 1;
    }
    out
}

/// Whether the user's own OpenCode settings leave `provider/model` on:
/// a denied or disabled provider, a provider outside an allow list, or a
/// model marked disabled turns it off.
pub(super) fn user_allows(settings: &[serde_json::Value], model: &str) -> bool {
    let Some((provider, name)) = model.split_once('/') else {
        return false;
    };
    let names = |value: &serde_json::Value| -> Vec<String> {
        value
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| item.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default()
    };
    settings.iter().all(|layer| {
        let denied = layer["policies"].as_array().is_some_and(|rules| {
            rules.iter().any(|rule| {
                rule["effect"] == "deny"
                    && rule["action"] == "provider.use"
                    && (rule["resource"] == provider || rule["resource"] == "*")
            })
        });
        let disabled = names(&layer["disabled_providers"])
            .iter()
            .any(|p| p == provider);
        let outside = layer.get("enabled_providers").is_some()
            && !names(&layer["enabled_providers"])
                .iter()
                .any(|p| p == provider);
        let model_off = ["providers", "provider"]
            .iter()
            .any(|key| layer[key][provider]["models"][name]["disabled"] == true);
        !(denied || disabled || outside || model_off)
    })
}

/// The models OpenCode offers with its current connections, for Settings.
pub fn models() -> Result<Vec<String>, ManualFallback> {
    let settings = user_settings()?;
    let setup = Setup::new(None)?;
    let never = AtomicBool::new(false);
    let budget = Budget {
        deadline: Instant::now() + Duration::from_secs(20),
        cancelled: &never,
    };
    let output = runner::run(
        setup.command(setup.sandbox.cwd.path(), false, &["models", "--standalone"]),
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
        .filter(|line| user_allows(&settings, line))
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
    fn no_program_is_looked_for_in_the_checkout() {
        let setup = Setup {
            launcher: "opencode.exe".into(),
            env: base_env().unwrap(),
            sandbox: Sandbox::new(None, "getcontext-ai-opencode-test-").unwrap(),
            config_dir: tempfile::tempdir().unwrap(),
            links: Vec::new(),
        };
        let command = setup.command(Path::new("."), true, &[]);
        let env = |name: &str| {
            command
                .get_envs()
                .find(|(key, _)| *key == name)
                .and_then(|(_, value)| value)
                .map(|value| value.to_string_lossy().into_owned())
        };
        assert_eq!(env("PATHEXT").as_deref(), Some(".GETCONTEXT-NONE"));
        assert_eq!(
            env("NoDefaultCurrentDirectoryInExePath").as_deref(),
            Some("1")
        );
        assert!(Path::new(&env("ComSpec").unwrap()).is_absolute());
    }

    #[test]
    fn a_review_follows_no_link_out_of_the_checkout() {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().canonicalize().unwrap();
        let checkout = base.join("shop");
        std::fs::create_dir_all(checkout.join("docs")).unwrap();
        std::fs::create_dir(base.join("private")).unwrap();
        std::fs::write(base.join("private/notes.txt"), "x").unwrap();
        // Junctions need no special right, unlike symbolic links.
        for (link, target) in [("docs/out", "private"), ("docs/in", "shop/docs")] {
            let made = Command::new("cmd.exe")
                .current_dir(&base)
                .args(["/D", "/C", "mklink", "/J"])
                .args([format!("shop/{link}"), target.into()].map(|path| path.replace('/', "\\")))
                .output()
                .unwrap();
            assert!(made.status.success(), "{made:?}");
        }
        let never = AtomicBool::new(false);
        let budget = Budget {
            deadline: Instant::now() + DRAFT_TIMEOUT,
            cancelled: &never,
        };
        assert_eq!(links(&checkout, &budget).unwrap(), ["docs/out"]);
        let read = |path: &str| inside("read", &serde_json::json!({ "path": path }), &checkout);
        assert!(!read("docs/out/notes.txt"));
        assert!(read("docs/in") && read("docs/missing.txt"));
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
        // A glob's pattern and grep's file filter are paths; grep's pattern is a regex.
        let glob = serde_json::json!({ "pattern": r"C:\Users\someone\**" });
        assert!(!inside("glob", &glob, checkout));
        assert!(inside(
            "glob",
            &serde_json::json!({ "pattern": "**/*.ts" }),
            checkout
        ));
        assert!(!inside(
            "grep",
            &serde_json::json!({ "pattern": "x", "include": "../../**" }),
            checkout
        ));
        assert!(inside(
            "grep",
            &serde_json::json!({ "pattern": "/api/users" }),
            checkout
        ));
        assert!(!inside(
            "read",
            &serde_json::json!({ "filePath": 123 }),
            checkout
        ));
        assert!(!inside(
            "read",
            &serde_json::json!({ "filePath": ["../x"] }),
            checkout
        ));
        assert!(!inside("read", &serde_json::json!("../x"), checkout));
        // A grep that ran (it is denied) discards the run.
        let grep = output(&[STEP, &read("src", "grep"), DONE]);
        assert_eq!(parse(&grep, Some(checkout)), Err(IsolationUnverified));
    }

    #[test]
    fn the_users_own_settings_can_turn_models_off_but_never_on() {
        // The shape of this machine's opencode.jsonc, with comments.
        let text = r#"{
          // deny one provider
          "policies": [{ "action": "provider.use", "resource": "deepseek", "effect": "deny" }],
          /* and some models */
          "providers": { "opencode": { "models": { "deepseek-v4.1-flash-free": { "disabled": true, }, }, }, },
          "url": "https://example.invalid/a//b",
        }"#;
        let layer: serde_json::Value = serde_json::from_str(&without_comments(text)).unwrap();
        assert_eq!(layer["url"], "https://example.invalid/a//b");
        let settings = [layer];
        assert!(!user_allows(&settings, "deepseek/deepseek-flash"));
        assert!(!user_allows(&settings, "opencode/deepseek-v4.1-flash-free"));
        assert!(user_allows(&settings, "opencode-go/deepseek-v4.1-flash"));
        assert!(user_allows(&[], "anthropic/claude-x"));
        let lists = [
            serde_json::json!({ "disabled_providers": ["openai"] }),
            serde_json::json!({ "enabled_providers": ["opencode-go"] }),
        ];
        assert!(!user_allows(&lists, "openai/gpt-x"));
        assert!(!user_allows(&lists, "anthropic/claude-x"));
        assert!(user_allows(&lists, "opencode-go/m"));
        assert!(!user_allows(&[], "no-slash"));
    }

    #[test]
    fn only_the_apps_own_settings_layers_may_load() {
        let own = Path::new(r"C:\Temp\getcontext-ai-opencode-config-1");
        let ok = r#"[{"type":"directory","path":"C:\\Temp/getcontext-ai-opencode-config-1"},{"type":"document","info":{"share":"disabled"}}]"#;
        assert_eq!(only_own_layers(ok.as_bytes(), own), Ok(()));
        for foreign in [
            r#"[{"type":"directory","path":"C:\\Users\\a\\.config\\opencode"}]"#,
            r#"[{"type":"document","path":"C:\\Users\\a\\.config\\opencode\\opencode.jsonc","info":{}}]"#,
            r#"[{"type":"managed","info":{}}]"#,
        ] {
            assert_eq!(
                only_own_layers(foreign.as_bytes(), own),
                Err(ManagedSettings),
                "{foreign}"
            );
        }
        assert_eq!(only_own_layers(b"{}", own), Err(InvalidResponse));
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
        assert_eq!(
            parse(
                &output(&[&error(
                    "unknown",
                    "Unable to connect. Is the computer able to access the url?"
                )]),
                None
            ),
            Err(NetworkFailed)
        );
        assert_eq!(parse(&output(&[STEP, DONE]), None), Err(InvalidResponse));
        let endless: Vec<&str> = [STEP, DONE].repeat(review::MAX_TURNS as usize + 1);
        assert_eq!(
            parse(&output(&endless), Some(Path::new(r"C:\Work"))),
            Err(TurnLimit)
        );
    }

    #[test]
    fn config_denies_every_tool_for_drafts_and_all_but_reads_for_review() {
        let draft: serde_json::Value = serde_json::from_str(&config(false, &[])).unwrap();
        let review: serde_json::Value =
            serde_json::from_str(&config(true, &["docs/out".into()])).unwrap();
        assert_eq!(draft["permission"]["*"], "deny");
        assert_eq!(draft["permission"]["read"], "deny");
        assert_eq!(review["permission"]["read"]["*"], "allow");
        assert_eq!(review["permission"]["read"]["*.env"], "deny");
        assert_eq!(review["permission"]["read"]["*.env.*"], "deny");
        for name in [
            "*.pem",
            "*id_ed25519*",
            "*credentials.json",
            "*.npmrc",
            "*~*",
            "*:*",
            ".git/*",
            "docs/out",
            "docs/out/*",
        ] {
            assert_eq!(review["permission"]["read"][name], "deny", "{name}");
        }
        // The app's own agent carries the same rules and is the default.
        assert_eq!(review["default_agent"], AGENT);
        assert_eq!(review["agent"][AGENT]["permission"], review["permission"]);
        assert_eq!(draft["agent"][AGENT]["permission"]["read"], "deny");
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
        assert!(session_id().starts_with("ses_getcontext"));
        assert_ne!(session_id(), session_id());
    }
}
