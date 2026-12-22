//! Guarded local Git reads. Each new command or option needs an explicit read-safety review.

pub mod branches;
pub mod cleanup_branches;
pub mod cleanup_trees;
#[cfg(windows)]
pub mod clone;
pub mod commit;
pub mod history_actions;
mod ignored;
pub mod integrate;
mod isolation;
mod review;
mod room;
mod runner;
pub mod setup;
mod status;
pub mod sync;
mod text;
pub mod turns;
pub mod web;
pub mod worktree_files;
pub mod write;

pub(crate) use isolation::starting;
pub use isolation::{started_processes, stop_starting_processes};
pub use review::*;

pub use text::shown_output;
use write::shown_path;

pub use status::{
    Branch, BranchHead, BranchOid, ChangeCode, Conflict, FileChange, IndexStage, Rename,
    RenameKind, Status, StatusEntry, StatusParseError, Submodule, parse_status,
};

use serde::Serialize;
use std::collections::{BTreeSet, HashSet};
use std::env;
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(15);
/// Network and WSL folders answer file reads many times slower.
const REMOTE_TIMEOUT: Duration = Duration::from_secs(60);
const DEFAULT_READ_LIMIT: usize = 16 * 1024 * 1024;

/// Whether this build requires a single-process job for background Git reads.
/// Other platforms use a development fallback that can only reap the Git process.
pub const BACKGROUND_READ_PROCESS_ISOLATION: bool = cfg!(windows);

/// One minimum for everything. Commits need 2.47, and a version that can show
/// changes but not commit them would only fail later.
pub const MINIMUM: GitVersion = GitVersion {
    major: 2,
    minor: 47,
};
const NO_LAZY_FETCH: GitVersion = GitVersion {
    major: 2,
    minor: 45,
};
const STATUS_OPTIONS: &[&str] = &[
    "--porcelain=v2",
    "-z",
    "--branch",
    // Without the counts, `status.aheadBehind=false` looks like a gone upstream.
    "--ahead-behind",
    "--show-stash",
    "--untracked-files=all",
];
const STATUS_SAFETY_KEYS: &str =
    r"^filter\..*\.(clean|process|required)$|^extensions\.partialclone$|^remote\..*\.promisor$";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct GitVersion {
    pub major: u16,
    pub minor: u16,
}

impl fmt::Display for GitVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.major, self.minor)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum GitError {
    NotFound,
    InvalidVersion {
        executable: PathBuf,
        output: String,
    },
    UnsupportedVersion {
        executable: PathBuf,
        version: GitVersion,
    },
    UnsupportedRead {
        command: String,
    },
    PartialCloneRequiresNewerGit {
        version: GitVersion,
    },
    InvalidConfigKey,
    OutputLimit {
        command: String,
        bytes: usize,
    },
    Io {
        command: String,
        stage: &'static str,
        message: String,
    },
    Timeout {
        command: String,
        millis: u64,
    },
    /// The user stopped a step that has no time limit.
    Stopped {
        command: String,
    },
    NotRepository {
        cwd: PathBuf,
    },
    DubiousOwnership {
        cwd: PathBuf,
        stderr: String,
    },
    Failed {
        command: String,
        code: Option<i32>,
        stderr: String,
    },
    InvalidStatus {
        error: StatusParseError,
    },
}

impl fmt::Display for GitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound => f.write_str("Git was not found. Install Git, then try again."),
            Self::InvalidVersion { executable, output } => {
                write!(
                    f,
                    "{} does not answer like Git: {}",
                    shown_path(executable),
                    shown_output(output)
                )
            }
            Self::UnsupportedVersion {
                executable,
                version,
            } => write!(
                f,
                "Git {version} at {} is too old. Update it to Git {MINIMUM} or later.",
                shown_path(executable)
            ),
            Self::UnsupportedRead { command } => {
                write!(f, "The app does not allow this Git command here: {command}.")
            }
            Self::PartialCloneRequiresNewerGit { .. } => {
                write!(
                    f,
                    "This is a partial clone. Update Git to version 2.45 or later to open it."
                )
            }
            Self::InvalidConfigKey => f.write_str(
                "The app could not read the filter settings in this repository's Git configuration.",
            ),
            Self::OutputLimit { command, .. } => {
                write!(f, "There is too much here for the app to read (git {command}).")
            }
            Self::Io {
                command,
                stage,
                message,
            } => write!(f, "Git could not be run here ({stage}, git {command}): {message}"),
            Self::Timeout { command, millis } => {
                let seconds = millis.div_ceil(1000);
                write!(
                    f,
                    "Git took longer than {seconds} {} and was stopped (git {command}). Try again in a moment.",
                    if seconds == 1 { "second" } else { "seconds" }
                )
            }
            Self::Stopped { command } => write!(f, "You stopped {command}."),
            Self::NotRepository { cwd } => {
                write!(f, "{} is not in a Git repository.", shown_path(cwd))
            }
            Self::DubiousOwnership { cwd, stderr } => {
                write!(
                    f,
                    "Git does not trust {}, because another account owns it.\n\n{}",
                    shown_path(cwd),
                    shown_output(stderr)
                )
            }
            Self::Failed {
                command, stderr, ..
            } if stderr.is_empty() => {
                write!(f, "Git stopped without saying why (git {command}).")
            }
            Self::Failed {
                command, stderr, ..
            } => write!(
                f,
                "Git could not finish (git {command}).\n\n{}",
                shown_output(stderr)
            ),
            Self::InvalidStatus { error } => error.fmt(f),
        }
    }
}

impl GitError {
    /// The value for `safe.directory` that makes Git accept this folder, as
    /// Git itself spells it. Network paths need Git's own form.
    pub fn safe_directory(&self) -> Option<String> {
        let Self::DubiousOwnership { stderr, .. } = self else {
            return None;
        };
        let value = stderr
            .lines()
            .find_map(|line| line.trim().strip_prefix(SAFE_DIRECTORY_COMMAND))?
            .trim();
        // Git quotes for a shell, where a quote inside becomes '\''.
        let value = match value.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')) {
            Some(quoted) => quoted.replace(r"'\''", "'").replace(r"'\!'", "!"),
            None => value.to_owned(),
        };
        (!value.is_empty() && value != "*").then_some(value)
    }
}

impl std::error::Error for GitError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::InvalidStatus { error } => Some(error),
            _ => None,
        }
    }
}

const SAFE_DIRECTORY_COMMAND: &str = "git config --global --add safe.directory ";

#[derive(Debug, Clone)]
pub struct Git {
    executable: PathBuf,
    version: GitVersion,
}

impl Git {
    /// Finds an absolute Git executable and probes it from its own directory.
    /// Absolute PATH entries are assumed to be under the user's control.
    pub fn detect() -> Result<Self, GitError> {
        let mut visited = HashSet::new();
        let mut first_error = None;
        for path in executable_candidates() {
            let Ok(executable) = fs::canonicalize(path) else {
                continue;
            };
            if !executable.is_file() || !visited.insert(executable.clone()) {
                continue;
            }
            if cfg!(windows)
                && !executable
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
            {
                continue;
            }
            match Self::probe(executable) {
                Ok(git) => return Ok(git),
                Err(error) => {
                    first_error.get_or_insert(error);
                }
            }
        }
        Err(first_error.unwrap_or(GitError::NotFound))
    }

    pub fn executable(&self) -> &Path {
        &self.executable
    }

    pub fn version(&self) -> GitVersion {
        self.version
    }

    /// Fixed local reads for cleanup. Keep all paths and tags so hidden entries
    /// and case variants cannot slip past a directory pathspec. Pass the name
    /// as data on stdin, never as a Git option.
    #[cfg(windows)]
    pub(crate) fn compression_index(
        &self,
        cwd: &Path,
        directory: &Path,
    ) -> Result<(Vec<u8>, Vec<u8>), GitError> {
        let started = Instant::now();
        self.check_old_partial_clone(cwd, started)?;
        let mut command = background_command(&self.executable, cwd);
        command.args(["ls-files", "--stage", "-v", "-z", "--full-name"]);
        let index = run(&mut command, "ls-files", started)?.checked("ls-files", cwd)?;
        let mut command = background_command(&self.executable, cwd);
        command.args(["check-ignore", "--verbose", "-z", "--stdin"]);
        let mut input = directory.as_os_str().as_encoded_bytes().to_owned();
        input.push(0);
        let rule = run_bounded(&mut command, "check-ignore", started, 65536, Some(input))?
            .checked("check-ignore", cwd)?;
        Ok((index, rule))
    }

    fn probe(executable: PathBuf) -> Result<Self, GitError> {
        match Self::probe_direct(executable.clone()) {
            // Package managers such as Scoop put a small launcher on PATH. It
            // starts the real Git, which a single-process job does not allow.
            Err(error) if !matches!(error, GitError::UnsupportedVersion { .. }) => {
                match launched_executable(&executable) {
                    Some(real) if real != executable => Self::probe_direct(real),
                    _ => Err(error),
                }
            }
            result => result,
        }
    }

    fn probe_direct(executable: PathBuf) -> Result<Self, GitError> {
        let cwd = executable
            .parent()
            .expect("absolute executable has a parent");
        let mut command = background_command(&executable, cwd);
        command.arg("--version");
        let output = run(&mut command, "--version", Instant::now())?.checked("--version", cwd)?;
        let version = parse_version(&output).ok_or_else(|| GitError::InvalidVersion {
            executable: executable.clone(),
            output: String::from_utf8_lossy(&output).trim().to_owned(),
        })?;
        if version < MINIMUM {
            return Err(GitError::UnsupportedVersion {
                executable,
                version,
            });
        }
        Ok(Self {
            executable,
            version,
        })
    }

    /// Adds one folder to the user's global `safe.directory` list. Only for an
    /// explicit request that showed this exact value.
    pub fn trust_directory(&self, directory: &str) -> Result<(), GitError> {
        let cwd = self.executable.parent().expect("absolute executable");
        let label = "config --global";
        let mut command = background_command(&self.executable, cwd);
        command.args(["config", "--global", "-z", "--get-all", "safe.directory"]);
        let listed = run(&mut command, label, Instant::now())?;
        if listed
            .stdout
            .split(|byte| *byte == 0)
            .any(|value| value == directory.as_bytes())
        {
            return Ok(());
        }
        let mut command = background_command(&self.executable, cwd);
        command.args(["config", "--global", "--add", "safe.directory", directory]);
        run(&mut command, label, Instant::now())?
            .checked(label, cwd)
            .map(|_| ())
    }

    /// Match possible local clones without exporting remote URLs (which can
    /// contain credentials). Use a fresh key for each scan. Relative paths and
    /// multiple origins cannot identify the same target across repositories.
    pub fn cleanup_origin_key(
        &self,
        cwd: &Path,
        key: &std::collections::hash_map::RandomState,
    ) -> Option<u64> {
        use std::hash::BuildHasher;
        let mut command = background_command(&self.executable, cwd);
        command.args([
            "config",
            "--local",
            "--no-includes",
            "-z",
            "--get-all",
            "remote.origin.url",
        ]);
        let label = "read local origin";
        let output = run(&mut command, label, Instant::now())
            .ok()?
            .checked(label, cwd)
            .ok()?;
        let url = output.strip_suffix(&[0])?;
        if url.contains(&0)
            || url.len() > 4096
            || ![b"https://".as_slice(), b"ssh://", b"git@", b"git://"]
                .iter()
                .any(|prefix| url.starts_with(prefix))
        {
            return None;
        }
        Some(key.hash_one(url))
    }

    /// Runs an allowlisted local query and returns its stdout verbatim.
    /// Supported forms are status (allowlisted flags and optional `--` pathspecs),
    /// rev-parse (repository metadata flags or `--verify HEAD`), and
    /// `worktree list --porcelain` with an optional trailing `-z`.
    /// The 15-second deadline covers any config preflight and the final query.
    /// On Windows, failure to establish the single-process job aborts the launch.
    /// On other platforms, timeout cleanup reaps only the direct child.
    pub fn read(&self, cwd: &Path, args: &[&OsStr]) -> Result<Vec<u8>, GitError> {
        let name = args
            .first()
            .and_then(|arg| arg.to_str())
            .unwrap_or_default();
        if !allowed_read(name, args.get(1..).unwrap_or_default()) {
            return Err(GitError::UnsupportedRead {
                command: name.to_owned(),
            });
        }
        let started = Instant::now();
        if name == "status" {
            return self
                .read_status(cwd, &args[1..], started, false)
                .map(|(output, _)| output);
        }
        let mut command = background_command(&self.executable, cwd);
        command.arg(args[0]);
        if name == "rev-parse" && same_args(&args[1..], &["--verify", "HEAD"]) {
            // An older Git may fetch a missing object while resolving a revision.
            self.check_old_partial_clone(cwd, started)?;
        }
        command.args(&args[1..]);
        run(&mut command, name, started)?.checked(name, cwd)
    }

    /// Reads porcelain v2 status. The guarded query includes submodule commit
    /// changes and skips recursive submodule worktree scans.
    /// External filters are disabled using a snapshot of configured driver names.
    /// Working-tree comparisons that require external conversion can differ from
    /// a foreground Git status. If a new driver appears after the snapshot, the
    /// Windows job still blocks external processes. Use local repositories under
    /// user control.
    pub fn status(&self, cwd: &Path) -> Result<Status, GitError> {
        self.status_snapshot(cwd, false).map(|(status, _)| status)
    }

    /// Also reports whether status has an upstream or the config preflight saw
    /// a named remote. This is a snapshot for display.
    pub fn status_with_remote(&self, cwd: &Path) -> Result<(Status, bool), GitError> {
        let (status, configured_remote) = self.status_snapshot(cwd, true)?;
        let has_remote = configured_remote || status.branch.upstream.is_some();
        Ok((status, has_remote))
    }

    fn status_snapshot(&self, cwd: &Path, with_remote: bool) -> Result<(Status, bool), GitError> {
        let options: Vec<_> = STATUS_OPTIONS.iter().map(OsStr::new).collect();
        let (output, has_remote) = self.read_status(cwd, &options, Instant::now(), with_remote)?;
        let status = parse_status(&output).map_err(|error| GitError::InvalidStatus { error })?;
        Ok((status, has_remote))
    }

    fn read_status(
        &self,
        cwd: &Path,
        options: &[&OsStr],
        started: Instant,
        with_remote: bool,
    ) -> Result<(Vec<u8>, bool), GitError> {
        let mut command = background_command(&self.executable, cwd);
        command.args(["status", "--ignore-submodules=dirty"]);
        let has_remote = self.status_config(cwd, started, &mut command, with_remote)?;
        command.args(options);
        let output = run(&mut command, "status", started)?.checked("status", cwd)?;
        Ok((output, has_remote))
    }

    fn check_old_partial_clone(&self, cwd: &Path, started: Instant) -> Result<(), GitError> {
        if self.version < NO_LAZY_FETCH {
            let output = self.config_names(
                cwd,
                started,
                r"^extensions\.partialclone$|^remote\..*\.promisor$",
            )?;
            if !output.is_empty() {
                return Err(GitError::PartialCloneRequiresNewerGit {
                    version: self.version,
                });
            }
        }
        Ok(())
    }

    fn disable_status_filters(
        &self,
        cwd: &Path,
        started: Instant,
        command: &mut Command,
    ) -> Result<(), GitError> {
        self.status_config(cwd, started, command, false).map(|_| ())
    }

    fn status_config(
        &self,
        cwd: &Path,
        started: Instant,
        command: &mut Command,
        with_remote: bool,
    ) -> Result<bool, GitError> {
        let remote_keys;
        let pattern = if with_remote {
            remote_keys = format!(r"{STATUS_SAFETY_KEYS}|^remote\..*\.[^.]+$");
            &remote_keys
        } else {
            STATUS_SAFETY_KEYS
        };
        let names = self.config_names(cwd, started, pattern)?;
        let mut overrides = BTreeSet::new();
        let mut has_remote = false;
        if !names.is_empty() {
            let records = names.strip_suffix(&[0]).ok_or(GitError::InvalidConfigKey)?;
            for name in records.split(|byte| *byte == 0) {
                let Some(separator) = name.iter().rposition(|byte| *byte == b'.') else {
                    return Err(GitError::InvalidConfigKey);
                };
                if name.starts_with(b"filter.") {
                    overrides
                        .insert(os_string(&name[..separator]).ok_or(GitError::InvalidConfigKey)?);
                    continue;
                }
                if self.version < NO_LAZY_FETCH
                    && (name == b"extensions.partialclone" || name.ends_with(b".promisor"))
                {
                    return Err(GitError::PartialCloneRequiresNewerGit {
                        version: self.version,
                    });
                }
                // Git lists a name for any key in a remote subsection, even
                // without a URL. Names beginning with '/' are ignored.
                if let Some(remote_name) = name[..separator].strip_prefix(b"remote.")
                    && !remote_name.starts_with(b"/")
                {
                    has_remote = true;
                }
            }
        }
        // Config names come from Git (including includes and worktree config). A new
        // driver installed between this query and status is outside this snapshot.
        let filter_settings = [(".clean", ""), (".process", ""), (".required", "false")];
        command.env(
            "GIT_CONFIG_COUNT",
            (overrides.len() * filter_settings.len()).to_string(),
        );
        for (driver, prefix) in overrides.into_iter().enumerate() {
            for (setting, (suffix, value)) in filter_settings.iter().enumerate() {
                let index = driver * filter_settings.len() + setting;
                let mut key = prefix.clone();
                key.push(suffix);
                command.env(format!("GIT_CONFIG_KEY_{index}"), key);
                command.env(format!("GIT_CONFIG_VALUE_{index}"), value);
            }
        }
        Ok(has_remote)
    }

    fn config_names(
        &self,
        cwd: &Path,
        started: Instant,
        pattern: &str,
    ) -> Result<Vec<u8>, GitError> {
        let label = "config (read safety)";
        let mut command = background_command(&self.executable, cwd);
        command.args([
            "config",
            "--includes",
            "--null",
            "--name-only",
            "--get-regexp",
            pattern,
        ]);
        let output = run_bounded(&mut command, label, started, 1024 * 1024, None)?;
        if output.status.code() == Some(1) && output.stderr.is_empty() && output.stdout.is_empty() {
            return Ok(Vec::new());
        }
        output.checked(label, cwd)
    }
}

fn allowed_read(name: &str, options: &[&OsStr]) -> bool {
    match name {
        "status" => options.iter().take_while(|arg| **arg != "--").all(|arg| {
            matches!(
                arg.to_str(),
                Some(
                    "--porcelain"
                        | "--porcelain=v1"
                        | "--porcelain=1"
                        | "--porcelain=v2"
                        | "--porcelain=2"
                        | "-z"
                        | "--null"
                        | "-b"
                        | "--branch"
                        | "--show-stash"
                        | "--ahead-behind"
                        | "--no-ahead-behind"
                        | "--untracked-files=no"
                        | "--untracked-files=normal"
                        | "--untracked-files=all"
                        | "--ignored"
                        | "--ignored=traditional"
                        | "--ignored=matching"
                        | "--ignored=no"
                        | "--no-renames"
                        | "--find-renames"
                        | "--ignore-submodules=dirty"
                        | "--ignore-submodules=all"
                )
            )
        }),
        "rev-parse" => {
            same_args(options, &["--verify", "HEAD"])
                || (!options.is_empty()
                    && options.iter().all(|arg| {
                        matches!(
                            arg.to_str(),
                            Some(
                                "--show-toplevel"
                                    | "--show-cdup"
                                    | "--absolute-git-dir"
                                    | "--git-common-dir"
                                    | "--git-dir"
                                    | "--path-format=absolute"
                                    | "--is-inside-work-tree"
                                    | "--is-bare-repository"
                                    | "--show-object-format"
                            )
                        )
                    }))
        }
        "worktree" => {
            same_args(options, &["list", "--porcelain"])
                || same_args(options, &["list", "--porcelain", "-z"])
        }
        "remote" => options.is_empty(),
        "config" => same_args(
            options,
            &["--null", "--no-includes", "--file", ".gitmodules", "--list"],
        ),
        _ => false,
    }
}

fn same_args(args: &[&OsStr], expected: &[&str]) -> bool {
    args.len() == expected.len()
        && args
            .iter()
            .zip(expected)
            .all(|(actual, expected)| *actual == OsStr::new(expected))
}

fn parse_version(output: &[u8]) -> Option<GitVersion> {
    let version = std::str::from_utf8(output)
        .ok()?
        .trim()
        .strip_prefix("git version ")?;
    let mut pieces = version.split('.');
    let major = pieces.next()?.parse().ok()?;
    let minor = pieces.next()?.parse().ok()?;
    let patch = pieces.next()?;
    if !patch.starts_with(|ch: char| ch.is_ascii_digit()) || version.contains(char::is_whitespace) {
        return None;
    }
    Some(GitVersion { major, minor })
}

/// Ask a launcher where the Git it starts lives.
fn launched_executable(launcher: &Path) -> Option<PathBuf> {
    let cwd = launcher.parent()?;
    let mut command = background_command(launcher, cwd);
    command.arg("--exec-path");
    let label = "--exec-path";
    let output = run_process(
        &mut command,
        label,
        Instant::now(),
        TIMEOUT,
        64 * 1024,
        None,
        Capture::Launcher,
    )
    .and_then(|output| output.checked(label, cwd))
    .ok()?;
    // <prefix>/libexec/git-core
    let core = PathBuf::from(std::str::from_utf8(&output).ok()?.trim());
    let prefix = core
        .is_absolute()
        .then_some(core.as_path())?
        .ancestors()
        .nth(2)?;
    let name = if cfg!(windows) { "git.exe" } else { "git" };
    fs::canonicalize(prefix.join("bin").join(name))
        .ok()
        .filter(|path| path.is_file())
}

fn executable_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    #[cfg(windows)]
    for (root, relative) in [
        ("ProgramW6432", "Git/cmd"),
        ("ProgramFiles", "Git/cmd"),
        ("LOCALAPPDATA", "Programs/Git/cmd"),
        ("SCOOP", "apps/git/current/cmd"),
        ("USERPROFILE", "scoop/apps/git/current/cmd"),
        ("SCOOP_GLOBAL", "apps/git/current/cmd"),
        ("ProgramData", "scoop/apps/git/current/cmd"),
    ] {
        if let Some(root) = env::var_os(root)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
        {
            add_candidates(&mut candidates, &root.join(relative));
        }
    }
    if let Some(path) = env::var_os("PATH") {
        for directory in env::split_paths(&path).filter(|directory| directory.is_absolute()) {
            add_candidates(&mut candidates, &directory);
        }
    }
    candidates
}

#[cfg(windows)]
fn add_candidates(candidates: &mut Vec<PathBuf>, directory: &Path) {
    // Prefer the actual Git for Windows binary over its cmd/bin redirector.
    if directory
        .file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case("cmd") || name.eq_ignore_ascii_case("bin"))
        && let Some(root) = directory.parent()
    {
        for platform in ["ucrt64", "mingw64", "clangarm64", "mingw32"] {
            candidates.push(root.join(platform).join("bin/git.exe"));
        }
    }
    candidates.push(directory.join("git.exe"));
}

#[cfg(not(windows))]
fn add_candidates(candidates: &mut Vec<PathBuf>, directory: &Path) {
    candidates.push(directory.join("git"));
}

fn os_string(bytes: &[u8]) -> Option<OsString> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        Some(OsStr::from_bytes(bytes).to_owned())
    }
    #[cfg(not(unix))]
    std::str::from_utf8(bytes).ok().map(OsString::from)
}

fn background_command(executable: &Path, cwd: &Path) -> Command {
    let mut command = Command::new(executable);
    command.current_dir(cwd);
    for (name, _) in env::vars_os() {
        if name
            .to_string_lossy()
            .get(..4)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("GIT_"))
        {
            command.env_remove(name);
        }
    }
    command.envs([
        ("GIT_OPTIONAL_LOCKS", "0"),
        ("GIT_TERMINAL_PROMPT", "0"),
        ("GIT_NO_LAZY_FETCH", "1"),
        ("GIT_ALLOW_PROTOCOL", ""),
        ("GIT_TRACE2", "0"),
        ("GIT_TRACE2_EVENT", "0"),
        ("GIT_TRACE2_PERF", "0"),
        ("LC_ALL", "C"),
        ("LANGUAGE", "C"),
    ]);
    command.args([
        "--no-pager",
        "--no-optional-locks",
        "-c",
        "gc.auto=0",
        "-c",
        "maintenance.auto=false",
        "-c",
        "core.fsmonitor=false",
        "-c",
        "core.quotepath=off",
        "-c",
        "diff.external=",
        "-c",
        "status.submoduleSummary=false",
    ]);
    command
}

/// The environment a hook gets from native Git: the user's own, without the
/// limits of the app's reads. Only variables that would point Git at another
/// repository or change its configuration are dropped.
fn hook_command(executable: &Path, cwd: &Path) -> Command {
    let mut command = Command::new(executable);
    command.current_dir(cwd);
    for (name, _) in env::vars_os() {
        let upper = name.to_string_lossy().to_ascii_uppercase();
        if upper.starts_with("GIT_CONFIG")
            || matches!(
                upper.as_str(),
                "GIT_ALTERNATE_OBJECT_DIRECTORIES"
                    | "GIT_COMMON_DIR"
                    | "GIT_DIR"
                    | "GIT_GRAFT_FILE"
                    | "GIT_IMPLICIT_WORK_TREE"
                    | "GIT_INDEX_FILE"
                    | "GIT_NAMESPACE"
                    | "GIT_NO_REPLACE_OBJECTS"
                    | "GIT_OBJECT_DIRECTORY"
                    | "GIT_PREFIX"
                    | "GIT_REPLACE_REF_BASE"
                    | "GIT_SHALLOW_FILE"
                    | "GIT_WORK_TREE"
            )
        {
            command.env_remove(name);
        }
    }
    // Nobody can answer a terminal prompt or an editor here.
    command.envs([("GIT_TERMINAL_PROMPT", "0"), ("GIT_EDITOR", ":")]);
    command.arg("--no-pager");
    command
}

struct Output {
    status: ExitStatus,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    stdout_limited: bool,
}

impl Output {
    fn checked(self, command: &str, cwd: &Path) -> Result<Vec<u8>, GitError> {
        if self.status.success() {
            return Ok(self.stdout);
        }
        let stderr = String::from_utf8_lossy(&self.stderr).trim().to_owned();
        if stderr.starts_with("fatal: not a git repository") {
            return Err(GitError::NotRepository {
                cwd: cwd.to_owned(),
            });
        }
        if stderr.starts_with("fatal: detected dubious ownership") {
            return Err(GitError::DubiousOwnership {
                cwd: cwd.to_owned(),
                stderr,
            });
        }
        Err(GitError::Failed {
            command: command.to_owned(),
            code: self.status.code(),
            stderr,
        })
    }
}

fn run(command: &mut Command, label: &str, started: Instant) -> Result<Output, GitError> {
    let timeout = read_timeout(command);
    run_with_timeout(command, label, started, timeout)
}

fn read_timeout(command: &Command) -> Duration {
    match command.get_current_dir() {
        Some(cwd) if crate::cleanup::volume::remote(cwd) => REMOTE_TIMEOUT,
        _ => TIMEOUT,
    }
}

fn run_with_timeout(
    command: &mut Command,
    label: &str,
    started: Instant,
    timeout: Duration,
) -> Result<Output, GitError> {
    run_process(
        command,
        label,
        started,
        timeout,
        DEFAULT_READ_LIMIT,
        None,
        Capture::Complete,
    )
}

fn run_bounded(
    command: &mut Command,
    label: &str,
    started: Instant,
    limit: usize,
    stdin: Option<Vec<u8>>,
) -> Result<Output, GitError> {
    let timeout = read_timeout(command);
    run_process(
        command,
        label,
        started,
        timeout,
        limit,
        stdin,
        Capture::Complete,
    )
}

// Revision traversal silently ignores some non-commit objects. Require one
// commit response per full, validated hex ID before relying on rev-list.
fn cleanup_commits(command: &mut Command, started: Instant, ids: &[u8]) -> bool {
    if ids.is_empty() {
        return true;
    }
    let count = ids.iter().filter(|&&byte| byte == b'\n').count();
    const COMMIT: &[u8] = b"commit\n";
    run_bounded(
        command.args(["cat-file", "--batch-check=%(objecttype)"]),
        "cat-file",
        started,
        DEFAULT_READ_LIMIT,
        Some(ids.to_vec()),
    )
    .is_ok_and(|output| {
        output.status.success()
            && output.stderr.is_empty()
            && output.stdout.len() == count * COMMIT.len()
            && output
                .stdout
                .chunks(COMMIT.len())
                .all(|kind| kind == COMMIT)
    })
}

// A patch carries a NUL-terminated raw file header before its potentially
// large body. Its caller can still use that header when the body is cut off.
fn run_patch_output(
    command: &mut Command,
    label: &str,
    started: Instant,
    limit: usize,
    stdin: Option<Vec<u8>>,
) -> Result<Output, GitError> {
    run_process(
        command,
        label,
        started,
        TIMEOUT,
        limit,
        stdin,
        Capture::Partial,
    )
}

fn run_with_stdin(
    command: &mut Command,
    label: &str,
    started: Instant,
    timeout: Duration,
    stdin: Stdio,
) -> Result<Output, GitError> {
    run_process(
        command,
        label,
        started,
        timeout,
        DEFAULT_READ_LIMIT,
        None,
        Capture::Redirected(stdin),
    )
}

/// How much of the end of each stream [`run_unlimited`] keeps.
const KEPT_OUTPUT: usize = 256 * 1024;
/// How long output may trail behind a finished step.
const TRAILING_OUTPUT: Duration = Duration::from_millis(500);

/// What happens to programs a finished step left behind.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Afterwards {
    EndTree,
    /// Native Git leaves a hook's formatter daemon, a signing agent or a
    /// background job running. So does the app, also after it exits.
    LeaveRunning,
}

/// Runs a step of a write the user clicked: a hook, a signature or a clean
/// filter. These take as long as they need, so nothing but `stop` ends one
/// early. Stopping ends every program the step started and returns once they
/// are gone. Only the end of long output is kept, and output held open by a
/// background program is not waited for.
fn run_unlimited(
    command: &mut Command,
    label: &str,
    stdin: Option<Vec<u8>>,
    stop: &AtomicBool,
    afterwards: Afterwards,
) -> Result<Output, GitError> {
    let io_error = |stage, error: io::Error| GitError::Io {
        command: label.to_owned(),
        stage,
        message: error.to_string(),
    };
    let stopped = || GitError::Stopped {
        command: label.to_owned(),
    };
    if stop.load(Ordering::Acquire) {
        return Err(stopped());
    }
    let input = if stdin.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    };
    let mut process =
        isolation::spawn(command, input, true).map_err(|(stage, error)| io_error(stage, error))?;
    let stdout = tail_reader(process.child.stdout.take().expect("stdout was piped"))
        .map_err(|error| io_error("start stdout reader", error))?;
    let stderr = tail_reader(process.child.stderr.take().expect("stderr was piped"))
        .map_err(|error| io_error("start stderr reader", error))?;
    if let Some(bytes) = stdin {
        let mut pipe = process.child.stdin.take().expect("stdin was piped");
        // A step that exits early closes the pipe; its status says why.
        thread::Builder::new()
            .spawn(move || {
                let _ = pipe.write_all(&bytes);
            })
            .map_err(|error| io_error("start stdin writer", error))?;
    }
    let started = Instant::now();
    let status = loop {
        if let Some(status) = process
            .child
            .try_wait()
            .map_err(|error| io_error("wait", error))?
        {
            break status;
        }
        if stop.load(Ordering::Acquire) {
            process.finish().map_err(|error| io_error("stop", error))?;
            return Err(stopped());
        }
        // Quick steps answer quickly; long ones cost nothing to wait for.
        let pause = if started.elapsed() < Duration::from_secs(1) {
            5
        } else {
            50
        };
        thread::sleep(Duration::from_millis(pause));
    };
    let finished = Instant::now();
    while !(stdout.reader.is_finished() && stderr.reader.is_finished())
        && finished.elapsed() < TRAILING_OUTPUT
    {
        thread::sleep(Duration::from_millis(5));
    }
    if afterwards == Afterwards::LeaveRunning {
        process
            .release()
            .map_err(|error| io_error("finish this step", error))?;
    }
    Ok(Output {
        status,
        stdout: stdout.take(),
        stderr: stderr.take(),
        stdout_limited: false,
    })
}

struct Tail {
    bytes: Arc<Mutex<Vec<u8>>>,
    reader: thread::JoinHandle<()>,
}

impl Tail {
    fn take(&self) -> Vec<u8> {
        let mut bytes = self
            .bytes
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let start = bytes.len().saturating_sub(KEPT_OUTPUT);
        bytes.split_off(start)
    }
}

/// Reads until the pipe closes, so a program is never blocked by its output.
fn tail_reader(mut pipe: impl Read + Send + 'static) -> io::Result<Tail> {
    let bytes = Arc::new(Mutex::new(Vec::new()));
    let kept = Arc::clone(&bytes);
    let reader = thread::Builder::new().spawn(move || {
        let mut chunk = [0; 16 * 1024];
        while let Ok(read) = pipe.read(&mut chunk) {
            if read == 0 {
                break;
            }
            let mut kept = kept.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            kept.extend_from_slice(&chunk[..read]);
            if kept.len() > 2 * KEPT_OUTPUT {
                let excess = kept.len() - KEPT_OUTPUT;
                kept.drain(..excess);
            }
        }
    })?;
    Ok(Tail { bytes, reader })
}

enum Capture {
    Complete,
    Partial,
    Redirected(Stdio),
    /// A launcher such as a Scoop shim has to start the real Git.
    Launcher,
}

fn run_process(
    command: &mut Command,
    label: &str,
    started: Instant,
    timeout: Duration,
    limit: usize,
    stdin: Option<Vec<u8>>,
    capture: Capture,
) -> Result<Output, GitError> {
    let io_error = |stage, error: io::Error| GitError::Io {
        command: label.to_owned(),
        stage,
        message: error.to_string(),
    };
    let timed_out = || GitError::Timeout {
        command: label.to_owned(),
        millis: timeout.as_millis().try_into().unwrap_or(u64::MAX),
    };
    if started.elapsed() >= timeout {
        return Err(timed_out());
    }
    let allow_partial_stdout = matches!(capture, Capture::Partial);
    let allow_children = matches!(capture, Capture::Launcher);
    let input = match capture {
        Capture::Redirected(input) => input,
        _ if stdin.is_some() => Stdio::piped(),
        _ => Stdio::null(),
    };
    let mut process = isolation::spawn(command, input, allow_children)
        .map_err(|(stage, error)| io_error(stage, error))?;
    let child = &mut process.child;

    let result = (|| {
        let stdout = pipe_reader(child.stdout.take().expect("stdout was piped"), limit + 1)
            .map_err(|error| io_error("start stdout reader", error))?;
        let stderr = pipe_reader(
            child.stderr.take().expect("stderr was piped"),
            64 * 1024 + 1,
        )
        .map_err(|error| io_error("start stderr reader", error))?;
        let writer = if let Some(bytes) = stdin {
            let mut pipe = child.stdin.take().expect("stdin was piped");
            Some(
                thread::Builder::new()
                    .spawn(move || pipe.write_all(&bytes))
                    .map_err(|error| io_error("start stdin writer", error))?,
            )
        } else {
            None
        };
        let mut stdout = Some(stdout);
        let mut stderr = Some(stderr);
        let mut captured_stdout = Vec::new();
        let mut captured_stderr = Vec::new();
        loop {
            for (reader, captured, cap, stage) in [
                (&mut stdout, &mut captured_stdout, limit, "read stdout"),
                (&mut stderr, &mut captured_stderr, 64 * 1024, "read stderr"),
            ] {
                if reader.as_ref().is_some_and(|reader| reader.is_finished()) {
                    *captured = reader
                        .take()
                        .unwrap()
                        .join()
                        .expect("pipe reader panicked")
                        .map_err(|error| io_error(stage, error))?;
                    if captured.len() > cap {
                        if allow_partial_stdout && stage == "read stdout" {
                            captured.truncate(cap);
                            let _ = child.kill();
                            let status = child.wait().map_err(|error| io_error("wait", error))?;
                            return Ok(Output {
                                status,
                                stdout: std::mem::take(captured),
                                stderr: Vec::new(),
                                stdout_limited: true,
                            });
                        }
                        return Err(GitError::OutputLimit {
                            command: label.to_owned(),
                            bytes: cap,
                        });
                    }
                }
            }
            if let Some(status) = child.try_wait().map_err(|error| io_error("wait", error))?
                && stdout.is_none()
                && stderr.is_none()
                && writer.as_ref().is_none_or(|writer| writer.is_finished())
            {
                if let Some(writer) = writer {
                    let result = writer.join().expect("stdin writer panicked");
                    if status.success() {
                        result.map_err(|error| io_error("write stdin", error))?;
                    }
                }
                return Ok(Output {
                    status,
                    stdout: captured_stdout,
                    stderr: captured_stderr,
                    stdout_limited: false,
                });
            }
            let remaining = timeout.saturating_sub(started.elapsed());
            if remaining.is_zero() {
                return Err(timed_out());
            }
            thread::sleep(remaining.min(Duration::from_millis(5)));
        }
    })();
    // Reap Git on failure. On platforms without a job, a descendant holding a
    // pipe can keep a reader thread blocked after this function returns.
    if result.is_err() && child.kill().is_ok() {
        let _ = child.wait();
    }
    result
}

fn pipe_reader(
    pipe: impl Read + Send + 'static,
    limit: usize,
) -> io::Result<thread::JoinHandle<io::Result<Vec<u8>>>> {
    thread::Builder::new().spawn(move || {
        let mut bytes = Vec::new();
        pipe.take(limit as u64).read_to_end(&mut bytes)?;
        Ok(bytes)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_git_versions_and_minimum() {
        assert_eq!(parse_version(b"git version 2.47.0\r\n"), Some(MINIMUM));
        assert!(parse_version(b"git version 2.56.0.windows.4\n").unwrap() > MINIMUM);
        assert!(parse_version(b"git version 2.46.9\n").unwrap() < MINIMUM);
        assert_eq!(parse_version(b"git version 2.37.fake\n"), None);
        assert_eq!(parse_version(b"some program version 2.37.0\n"), None);
    }

    /// Git for Windows ships a launcher in `cmd` that starts the real Git as a
    /// child, which is what a Scoop shim does too.
    #[cfg(windows)]
    #[test]
    fn a_launcher_on_path_leads_to_the_real_git() {
        let git = Git::detect().unwrap();
        let install = git.executable().ancestors().nth(3).unwrap();
        let launcher = install.join("cmd/git.exe").canonicalize().unwrap();
        assert!(
            Git::probe_direct(launcher.clone()).is_err(),
            "the single-process job should stop a launcher"
        );
        let found = Git::probe(launcher).unwrap();
        assert_eq!(found.executable(), git.executable());
        assert_eq!(found.version(), git.version());
    }

    #[test]
    fn the_safe_directory_value_is_git_s_own() {
        let error = |line: &str| GitError::DubiousOwnership {
            cwd: PathBuf::from("repo"),
            stderr: format!(
                "fatal: detected dubious ownership in repository at 'x'\nTo add an exception for this directory, call:\n\n\t{line}"
            ),
        };
        let value = |line: &str| error(line).safe_directory();
        let command = "git config --global --add safe.directory";
        assert_eq!(
            value(&format!("{command} C:/work/repo")).as_deref(),
            Some("C:/work/repo")
        );
        assert_eq!(
            value(&format!("{command} '%(prefix)///server/share/it'\\''s'")).as_deref(),
            Some("%(prefix)///server/share/it's")
        );
        assert_eq!(value(&format!("{command} '*'")), None);
        assert_eq!(value("something else"), None);
        assert_eq!(GitError::NotFound.safe_directory(), None);
    }

    #[test]
    fn status_remote_snapshot_uses_includes_without_relaxing_partial_clone_checks() {
        let fixture = tempfile::tempdir().unwrap();
        let root = fixture.path();
        let git = Git::detect().unwrap();
        let mut init = background_command(git.executable(), root);
        init.args(["init", "--template=", "--initial-branch=main"]);
        run(&mut init, "fixture init", Instant::now())
            .unwrap()
            .checked("fixture init", root)
            .unwrap();

        let (_, original) = git.status_with_remote(root).unwrap();
        let config = root.join(".git/config");
        let mut config = fs::OpenOptions::new().append(true).open(config).unwrap();
        writeln!(
            config,
            "\n[remote]\n\tpushDefault = unused\n[include]\n\tpath = status-config"
        )
        .unwrap();
        drop(config);
        let include = root.join(".git/status-config");
        fs::write(&include, "[remote \"/ignored\"]\n\turl = unused\n").unwrap();
        assert_eq!(git.status_with_remote(root).unwrap().1, original);

        fs::write(&include, "[remote \"Dotted.Name\"]\n\tpushurl = unused\n").unwrap();
        let (status, has_remote) = git.status_with_remote(root).unwrap();
        assert!(has_remote);
        assert_eq!(status, git.status(root).unwrap());
        assert!(status.branch.upstream.is_none());

        let older = GitVersion {
            major: 2,
            minor: 44,
        };
        let older_git = Git {
            version: older,
            ..git
        };
        // Exercise the compatibility gate with the installed executable and
        // an older version as the cached version.
        assert!(older_git.status_with_remote(root).unwrap().1);
        fs::write(&include, "[remote \"Dotted.Name\"]\n\tpromisor = true\n").unwrap();
        assert!(matches!(
            older_git.status_with_remote(root),
            Err(GitError::PartialCloneRequiresNewerGit { version }) if version == older
        ));
    }

    #[test]
    fn times_out_and_reaps_direct_child() {
        let mut command = Command::new(env::current_exe().unwrap());
        command.args(["--exact", "git::tests::timeout_sleeper"]);
        command.env("GETCONTEXT_TIMEOUT_FIXTURE", "yes");
        let timeout = Duration::from_millis(250);
        let started = Instant::now();
        assert!(matches!(
            run_with_timeout(&mut command, "fixture", started, timeout),
            Err(GitError::Timeout { millis: 250, .. })
        ));
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    /// This test binary in one of the roles of `left_program_fixture`.
    fn left_program(role: &str, marker: &Path) -> Command {
        let mut command = Command::new(env::current_exe().unwrap());
        command
            .args(["--exact", "git::tests::left_program_fixture"])
            .env("GETCONTEXT_LEFT_PROGRAM", role)
            .env("GETCONTEXT_LEFT_MARKER", marker);
        command
    }

    #[test]
    fn a_program_a_hook_leaves_running_survives_the_app() {
        let temp = tempfile::tempdir().unwrap();
        let marker = temp.path().join("marker");
        let status = left_program("app", &marker)
            .stdout(Stdio::null())
            .status()
            .unwrap();
        assert!(status.success());
        assert!(!marker.exists(), "the program ended before the app did");
        let started = Instant::now();
        while !marker.exists() {
            assert!(started.elapsed() < Duration::from_secs(20));
            thread::sleep(Duration::from_millis(50));
        }
    }

    #[test]
    #[allow(clippy::zombie_processes, reason = "the hook ends before its program")]
    fn left_program_fixture() {
        let Some(role) = env::var_os("GETCONTEXT_LEFT_PROGRAM") else {
            return;
        };
        let marker = PathBuf::from(env::var_os("GETCONTEXT_LEFT_MARKER").unwrap());
        match role.to_str().unwrap() {
            "app" => {
                let output = run_unlimited(
                    &mut left_program("hook", &marker),
                    "commit",
                    None,
                    &AtomicBool::new(false),
                    Afterwards::LeaveRunning,
                );
                assert!(output.unwrap().status.success());
            }
            "hook" => {
                left_program("daemon", &marker)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .unwrap();
            }
            _ => {
                thread::sleep(Duration::from_secs(4));
                fs::write(marker, "").unwrap();
            }
        }
    }

    #[test]
    fn timeout_sleeper() {
        if env::var_os("GETCONTEXT_TIMEOUT_FIXTURE").is_some() {
            thread::sleep(Duration::from_secs(10));
        }
    }
}
