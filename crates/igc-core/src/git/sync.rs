//! Explicit, user-triggered synchronization of a checkout's configured upstream.

use super::{Git, GitError, GitVersion, Output, background_command, os_string, run};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{LazyLock, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const SYNC_TIMEOUT: Duration = Duration::from_secs(120);
const OUTPUT_LIMIT: u64 = 64 * 1024;
const FETCH_PORCELAIN: GitVersion = GitVersion {
    major: 2,
    minor: 41,
};
static WRITE_REPOS: LazyLock<Mutex<HashSet<PathBuf>>> = LazyLock::new(Mutex::default);

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SyncTarget {
    pub root: PathBuf,
    pub git_dir: PathBuf,
    pub common_dir: PathBuf,
    /// Full branch ref, as raw Git bytes.
    pub branch: Vec<u8>,
    pub head: String,
    pub upstream: Option<SyncUpstream>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SyncUpstream {
    pub remote: Vec<u8>,
    pub remote_ref: Vec<u8>,
    pub tracking_ref: Vec<u8>,
}

/// Optional executable paths for user-controlled Git and SSH prompt callbacks.
/// With default settings, Git uses its regular credential helpers, askpass
/// configuration and inherited SSH environment. The app never handles replies.
#[derive(Debug, Clone, Default)]
pub struct SyncCredentials {
    pub git_askpass: Option<PathBuf>,
    pub ssh_askpass: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncAction {
    Fetch,
    PullFastForward,
    Push,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SyncError {
    NotCheckout,
    DubiousOwnership,
    DetachedHead,
    UnbornBranch,
    CheckoutChanged,
    NoUpstream,
    UnsupportedUpstream,
    UpstreamGone,
    OperationInProgress {
        operation: &'static str,
    },
    AppWriteInProgress,
    Locked,
    Diverged,
    LocalChanges,
    PushRejected,
    RemoteRejected,
    Authentication,
    HostKeyVerification,
    Transport,
    InvalidAskpass,
    Timeout {
        stage: &'static str,
    },
    Io {
        stage: &'static str,
    },
    GitFailed {
        stage: &'static str,
        code: Option<i32>,
    },
}

impl fmt::Display for SyncError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for SyncError {}

/// Repository-wide application write guard, shared by linked worktrees.
/// Entry points for other app writes can acquire this same guard with their
/// verified common Git directory. External tools still use Git's own locks.
pub struct RepoWriteGuard(PathBuf);

impl Drop for RepoWriteGuard {
    fn drop(&mut self) {
        write_repos().remove(&self.0);
    }
}

pub fn try_lock_repo_write(common_dir: &Path) -> Result<RepoWriteGuard, SyncError> {
    let key = canonicalize(common_dir)?;
    if !write_repos().insert(key.clone()) {
        return Err(SyncError::AppWriteInProgress);
    }
    Ok(RepoWriteGuard(key))
}

fn write_repos() -> std::sync::MutexGuard<'static, HashSet<PathBuf>> {
    WRITE_REPOS
        .lock()
        .unwrap_or_else(|error| error.into_inner())
}

impl Git {
    /// Read a snapshot when presenting the sync action, then pass that same
    /// snapshot back on the click. Existing status reads supply ahead/behind.
    pub fn sync_target(&self, cwd: &Path) -> Result<SyncTarget, SyncError> {
        let started = Instant::now();
        let reported = self
            .sync_query(
                cwd,
                [
                    "rev-parse",
                    "--path-format=absolute",
                    "--show-toplevel",
                    "--absolute-git-dir",
                    "--git-common-dir",
                ],
                started,
            )?
            .ok_or(SyncError::NotCheckout)?;
        let paths: Vec<_> = reported
            .split_terminator_lines()
            .map(|path| {
                let value = os_string(path).ok_or(SyncError::NotCheckout)?;
                canonicalize(Path::new(&value))
            })
            .collect::<Result<_, _>>()?;
        let [root, git_dir, common_dir]: [PathBuf; 3] =
            paths.try_into().map_err(|_| SyncError::NotCheckout)?;
        if canonicalize(cwd)? != root {
            return Err(SyncError::NotCheckout);
        }
        let branch = self
            .sync_query(&root, ["symbolic-ref", "-q", "HEAD"], started)?
            .ok_or(SyncError::DetachedHead)?;
        let branch = git_line(&branch).to_vec();
        if !branch.starts_with(b"refs/heads/") {
            return Err(SyncError::NotCheckout);
        }
        self.check_old_partial_clone(&root, started)
            .map_err(|error| read_error(error, "resolve HEAD"))?;
        let head = self
            .sync_query(&root, ["rev-parse", "--verify", "-q", "HEAD"], started)?
            .ok_or(SyncError::UnbornBranch)
            .and_then(|bytes| oid(git_line(&bytes), "resolve HEAD"))?;
        let upstream = self.sync_upstream(&root, &branch, started)?;
        Ok(SyncTarget {
            root,
            git_dir,
            common_dir,
            branch,
            head,
            upstream,
        })
    }

    /// Synchronizes the selected branch's configured upstream. Pull fetches
    /// first, then validates the checkout again before merging a pinned commit.
    /// A failed pull can still have updated the remote-tracking ref. Git 2.41+
    /// reports the fetched OID, which is checked against the tracking ref.
    /// Earlier Git versions use the tracking ref read immediately after fetch.
    /// Local validation and Git's own locking are separate steps, so an external
    /// checkout switch between the last validation and Git startup can race.
    pub fn sync(
        &self,
        target: &SyncTarget,
        action: SyncAction,
        credentials: &SyncCredentials,
    ) -> Result<(), SyncError> {
        validate_credentials(credentials)?;
        let started = Instant::now();
        let _guard = try_lock_repo_write(&target.common_dir)?;
        self.check_target(target)?;
        let upstream = target.upstream.as_ref().ok_or(SyncError::NoUpstream)?;
        let remote = os_string(&upstream.remote).ok_or(SyncError::UnsupportedUpstream)?;
        let tracking = os_string(&upstream.tracking_ref).ok_or(SyncError::UnsupportedUpstream)?;
        let mut refspec = os_string(&upstream.remote_ref).ok_or(SyncError::UnsupportedUpstream)?;
        self.check_tracking_ref(target, &tracking)?;
        self.check_remote(target, &remote, action, started)?;
        if action == SyncAction::Push {
            // A missing local upstream requires a refresh. If the remote alone
            // deleted the branch, ordinary Git push semantics can recreate it.
            self.tracking_oid(target, &tracking)?;
            self.check_target(target)?;
            let mut spec = OsString::from(&target.head);
            spec.push(":");
            spec.push(refspec);
            let mut command = self.sync_command(target, credentials);
            command
                .args([
                    "push",
                    "--porcelain",
                    "--no-mirror",
                    "--no-follow-tags",
                    "--no-recurse-submodules",
                    "--",
                ])
                .arg(remote)
                .arg(spec);
            return run_write(&mut command, "push", started).map(|_| ());
        }

        self.check_target(target)?;
        refspec.push(":");
        refspec.push(&tracking);
        let mut command = self.sync_command(target, credentials);
        command.arg("fetch");
        let pin_fetch = action == SyncAction::PullFastForward && self.version >= FETCH_PORCELAIN;
        if pin_fetch {
            command.args(["--porcelain", "--verbose"]);
        }
        command
            .args([
                "--no-all",
                "--no-tags",
                "--no-prune",
                "--no-prune-tags",
                "--no-recurse-submodules",
                "--no-auto-maintenance",
                "--no-write-commit-graph",
                "--no-write-fetch-head",
                "--refmap=",
                "--",
            ])
            .arg(remote)
            .arg(refspec);
        let fetched = run_write(&mut command, "fetch", started)?;

        if action == SyncAction::PullFastForward {
            let commit = self.tracking_oid(target, &tracking)?;
            if pin_fetch && fetched_oid(&fetched, &upstream.tracking_ref)? != commit {
                return Err(SyncError::CheckoutChanged);
            }
            self.check_target(target)?;
            let mut merge_options = OsString::from("branch.");
            merge_options.push(
                os_string(&target.branch[b"refs/heads/".len()..])
                    .ok_or(SyncError::CheckoutChanged)?,
            );
            merge_options.push(".mergeOptions");
            let mut command = background_command(&self.executable, &target.root);
            config_override(&mut command, merge_options, "");
            command
                .args(["-c", "submodule.recurse=false"])
                .args([
                    "merge",
                    "--ff-only",
                    "--no-autostash",
                    "--no-overwrite-ignore",
                    "--",
                ])
                .arg(commit);
            run_write(&mut command, "fast-forward", started)?;
        }
        Ok(())
    }

    fn sync_upstream(
        &self,
        root: &Path,
        branch: &[u8],
        started: Instant,
    ) -> Result<Option<SyncUpstream>, SyncError> {
        let branch_arg = os_string(branch).ok_or(SyncError::NotCheckout)?;
        let output = self
            .sync_query(
                root,
                [
                    OsStr::new("for-each-ref"),
                    OsStr::new("--format=%(refname)%00%(upstream)%00%(upstream:remotename)%00%(upstream:remoteref)"),
                    OsStr::new("--"),
                    &branch_arg,
                ],
                started,
            )?
            .unwrap_or_default();
        let Some(line) = output
            .split_terminator_lines()
            .find(|line| line.split(|byte| *byte == 0).next() == Some(branch))
        else {
            return Err(SyncError::CheckoutChanged);
        };
        let fields: Vec<_> = line.split(|byte| *byte == 0).collect();
        let [_, tracking, remote, source] = fields.as_slice() else {
            return Err(SyncError::UnsupportedUpstream);
        };
        if tracking.is_empty() && remote.is_empty() && source.is_empty() {
            return Ok(None);
        }
        // A sync may only update a remote-tracking ref and one remote branch.
        if !tracking.starts_with(b"refs/remotes/")
            || !source.starts_with(b"refs/heads/")
            || remote.is_empty()
            || *remote == b"."
            || starts_refspec_metacharacter(source)
            || starts_refspec_metacharacter(tracking)
        {
            return Err(SyncError::UnsupportedUpstream);
        }
        Ok(Some(SyncUpstream {
            remote: remote.to_vec(),
            remote_ref: source.to_vec(),
            tracking_ref: tracking.to_vec(),
        }))
    }

    fn check_target(&self, target: &SyncTarget) -> Result<(), SyncError> {
        for delay in [15, 35, 70, 0] {
            let actual = self
                .sync_target(&target.root)
                .map_err(|error| match error {
                    SyncError::DetachedHead
                    | SyncError::UnbornBranch
                    | SyncError::NotCheckout
                    | SyncError::NoUpstream
                    | SyncError::UnsupportedUpstream => SyncError::CheckoutChanged,
                    other => other,
                })?;
            if target != &actual {
                return Err(SyncError::CheckoutChanged);
            }
            match check_state(target) {
                Err(SyncError::Locked) if delay != 0 => {
                    let jitter = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_or(0, |elapsed| u64::from(elapsed.subsec_nanos() % 11));
                    thread::sleep(Duration::from_millis(delay + jitter));
                }
                result => return result,
            }
        }
        unreachable!()
    }

    fn check_tracking_ref(&self, target: &SyncTarget, tracking: &OsStr) -> Result<(), SyncError> {
        let output = self.sync_query(
            &target.root,
            [OsStr::new("symbolic-ref"), OsStr::new("-q"), tracking],
            Instant::now(),
        )?;
        if output.is_some() {
            return Err(SyncError::UnsupportedUpstream);
        }
        Ok(())
    }

    fn tracking_oid(&self, target: &SyncTarget, tracking: &OsStr) -> Result<String, SyncError> {
        let mut commit = tracking.to_os_string();
        commit.push("^{commit}");
        self.sync_query(
            &target.root,
            [
                OsStr::new("rev-parse"),
                OsStr::new("--verify"),
                OsStr::new("-q"),
                OsStr::new("--end-of-options"),
                &commit,
            ],
            Instant::now(),
        )?
        .ok_or(SyncError::UpstreamGone)
        .and_then(|bytes| oid(git_line(&bytes), "resolve upstream"))
    }

    fn check_remote(
        &self,
        target: &SyncTarget,
        remote: &OsStr,
        action: SyncAction,
        started: Instant,
    ) -> Result<(), SyncError> {
        // Confirm the resolved value is a configured remote, and prevent a push
        // that Git would send to multiple configured destinations.
        let mut command = background_command(&self.executable, &target.root);
        command.args(["remote", "get-url", "--all"]);
        if action == SyncAction::Push {
            command.arg("--push");
        }
        command.arg("--").arg(remote);
        match run_write(&mut command, "resolve remote", started) {
            Ok(url)
                if !url.is_empty()
                    && (url.len() as u64) < OUTPUT_LIMIT
                    && url.split_terminator_lines().count() == 1 =>
            {
                Ok(())
            }
            Ok(_) | Err(SyncError::GitFailed { .. }) => Err(SyncError::UnsupportedUpstream),
            Err(error) => Err(error),
        }
    }

    fn sync_query(
        &self,
        cwd: &Path,
        args: impl IntoIterator<Item = impl AsRef<OsStr>>,
        started: Instant,
    ) -> Result<Option<Vec<u8>>, SyncError> {
        let stage = "read sync metadata";
        let mut command = background_command(&self.executable, cwd);
        command.args(args);
        let output = run(&mut command, stage, started).map_err(|error| read_error(error, stage))?;
        if output.status.code() == Some(1) && output.stdout.is_empty() && output.stderr.is_empty() {
            return Ok(None);
        }
        output
            .checked(stage, cwd)
            .map(Some)
            .map_err(|error| read_error(error, stage))
    }

    fn sync_command(&self, target: &SyncTarget, credentials: &SyncCredentials) -> Command {
        let mut command = background_command(&self.executable, &target.root);
        command.env("GIT_ALLOW_PROTOCOL", "file:git:http:https:ssh");
        for key in [
            "GIT_ASKPASS",
            "GIT_SSH",
            "GIT_SSH_COMMAND",
            "GIT_SSH_VARIANT",
            "GIT_SSL_CAINFO",
            "GIT_SSL_CAPATH",
            "GIT_SSL_CERT",
            "GIT_SSL_KEY",
            "GIT_SSL_CERT_PASSWORD_PROTECTED",
        ] {
            if let Some(value) = std::env::var_os(key) {
                command.env(key, value);
            }
        }
        if let Some(helper) = &credentials.git_askpass {
            command.env("GIT_ASKPASS", helper);
        }
        if let Some(helper) = &credentials.ssh_askpass {
            command.env("SSH_ASKPASS", helper);
            command.env("SSH_ASKPASS_REQUIRE", "force");
        }
        if let Some(upstream) = &target.upstream
            && let Some(remote) = os_string(&upstream.remote)
        {
            let mut setting = OsString::from("remote.");
            setting.push(remote);
            setting.push(".mirror");
            config_override(&mut command, setting, "false");
        }
        command
    }
}

fn config_override(command: &mut Command, key: OsString, value: &str) {
    command.env("GIT_CONFIG_COUNT", "1");
    command.env("GIT_CONFIG_KEY_0", key);
    command.env("GIT_CONFIG_VALUE_0", value);
}

fn fetched_oid(output: &[u8], tracking: &[u8]) -> Result<String, SyncError> {
    for line in output.split_terminator_lines() {
        let mut fields = line.splitn(5, |byte| *byte == b' ');
        let flag = fields.next();
        // A fast-forward has a space as its flag followed by a separator.
        if flag == Some(b"") {
            fields.next();
        }
        if matches!(flag, Some(b"" | b"*" | b"=" | b"+"))
            && let (Some(_old), Some(new), Some(reference)) =
                (fields.next(), fields.next(), fields.next())
            && reference == tracking
        {
            return oid(new, "resolve fetched commit");
        }
    }
    Err(SyncError::GitFailed {
        stage: "resolve fetched commit",
        code: None,
    })
}

fn starts_refspec_metacharacter(value: &[u8]) -> bool {
    value.iter().any(|byte| matches!(byte, b':' | b'*'))
}

fn validate_credentials(credentials: &SyncCredentials) -> Result<(), SyncError> {
    for path in [&credentials.git_askpass, &credentials.ssh_askpass]
        .into_iter()
        .flatten()
    {
        if !path.is_absolute() || !path.is_file() {
            return Err(SyncError::InvalidAskpass);
        }
    }
    Ok(())
}

fn check_state(target: &SyncTarget) -> Result<(), SyncError> {
    for (marker, operation) in [
        ("rebase-merge", "rebase"),
        ("rebase-apply", "rebase or am"),
        ("MERGE_HEAD", "merge"),
        ("CHERRY_PICK_HEAD", "cherry-pick"),
        ("REVERT_HEAD", "revert"),
        ("sequencer", "sequencer"),
        ("BISECT_START", "bisect"),
    ] {
        if exists(&target.git_dir.join(marker))? {
            return Err(SyncError::OperationInProgress { operation });
        }
    }
    for (dir, locks) in [
        (
            &target.git_dir,
            &[
                "index.lock",
                "HEAD.lock",
                "ORIG_HEAD.lock",
                "config.worktree.lock",
            ][..],
        ),
        (
            &target.common_dir,
            &[
                "packed-refs.lock",
                "config.lock",
                "shallow.lock",
                "reftable/tables.list.lock",
            ][..],
        ),
    ] {
        for lock in locks {
            if exists(&dir.join(lock))? {
                return Err(SyncError::Locked);
            }
        }
    }
    for bytes in std::iter::once(&target.branch).chain(
        target
            .upstream
            .as_ref()
            .map(|upstream| &upstream.tracking_ref),
    ) {
        let mut name = os_string(bytes).ok_or(SyncError::NotCheckout)?;
        name.push(".lock");
        if exists(&target.common_dir.join(&name))?
            || exists(&target.common_dir.join("logs").join(name))?
        {
            return Err(SyncError::Locked);
        }
    }
    Ok(())
}

fn exists(path: &Path) -> Result<bool, SyncError> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(_) => Err(SyncError::Io {
            stage: "check Git state",
        }),
    }
}

fn canonicalize(path: &Path) -> Result<PathBuf, SyncError> {
    fs::canonicalize(path).map_err(|error| match error.kind() {
        io::ErrorKind::NotFound => SyncError::NotCheckout,
        _ => SyncError::Io {
            stage: "check checkout identity",
        },
    })
}

trait GitLines {
    fn split_terminator_lines(&self) -> impl Iterator<Item = &[u8]>;
}

impl GitLines for [u8] {
    fn split_terminator_lines(&self) -> impl Iterator<Item = &[u8]> {
        self.strip_suffix(b"\n")
            .unwrap_or(self)
            .split(|byte| *byte == b'\n')
            .map(|line| line.strip_suffix(b"\r").unwrap_or(line))
    }
}

fn git_line(bytes: &[u8]) -> &[u8] {
    let line = bytes.strip_suffix(b"\n").unwrap_or(bytes);
    line.strip_suffix(b"\r").unwrap_or(line)
}

fn oid(bytes: &[u8], stage: &'static str) -> Result<String, SyncError> {
    if matches!(bytes.len(), 40 | 64) && bytes.iter().all(|byte| byte.is_ascii_hexdigit()) {
        return Ok(String::from_utf8_lossy(bytes).into_owned());
    }
    Err(SyncError::GitFailed { stage, code: None })
}

fn read_error(error: GitError, stage: &'static str) -> SyncError {
    match error {
        GitError::NotRepository { .. } => SyncError::NotCheckout,
        GitError::DubiousOwnership { .. } => SyncError::DubiousOwnership,
        GitError::Failed { code, stderr, .. } => {
            if stderr.contains("must be run in a work tree") {
                SyncError::NotCheckout
            } else {
                SyncError::GitFailed { stage, code }
            }
        }
        GitError::Timeout { .. } => SyncError::Timeout { stage },
        GitError::Io { .. } => SyncError::Io { stage },
        _ => SyncError::GitFailed { stage, code: None },
    }
}

/// Drain both pipes while retaining a bounded amount for classification. Never
/// attach raw transport or hook output to an error: both can echo credentials.
fn run_write(
    command: &mut Command,
    stage: &'static str,
    started: Instant,
) -> Result<Vec<u8>, SyncError> {
    let io_error = || SyncError::Io { stage };
    let timeout = || SyncError::Timeout { stage };
    if started.elapsed() >= SYNC_TIMEOUT {
        return Err(timeout());
    }
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| io_error())?;
    let result = (|| {
        let stdout = drain(child.stdout.take().expect("piped stdout")).map_err(|_| io_error())?;
        let stderr = drain(child.stderr.take().expect("piped stderr")).map_err(|_| io_error())?;
        loop {
            let status = child.try_wait().map_err(|_| io_error())?;
            if let Some(status) = status
                && stdout.is_finished()
                && stderr.is_finished()
            {
                let stdout = stdout
                    .join()
                    .map_err(|_| io_error())?
                    .map_err(|_| io_error())?;
                let stderr = stderr
                    .join()
                    .map_err(|_| io_error())?
                    .map_err(|_| io_error())?;
                if status.success() {
                    return Ok(stdout);
                }
                return Err(write_error(
                    stage,
                    Output {
                        status,
                        stdout,
                        stderr,
                        stdout_limited: false,
                    },
                ));
            }
            let remaining = SYNC_TIMEOUT
                .checked_sub(started.elapsed())
                .ok_or_else(timeout)?;
            thread::sleep(remaining.min(Duration::from_millis(10)));
        }
    })();
    // Reap the direct Git child. A credential helper or hook can outlive it.
    // Leave on-disk locks to Git's normal ownership and recovery rules.
    if result.is_err() && child.kill().is_ok() {
        let _ = child.wait();
    }
    result
}

fn drain(
    mut pipe: impl Read + Send + 'static,
) -> io::Result<thread::JoinHandle<io::Result<Vec<u8>>>> {
    thread::Builder::new().spawn(move || {
        let mut bytes = Vec::new();
        pipe.by_ref().take(OUTPUT_LIMIT).read_to_end(&mut bytes)?;
        io::copy(&mut pipe, &mut io::sink())?;
        Ok(bytes)
    })
}

fn write_error(stage: &'static str, output: Output) -> SyncError {
    let stderr = String::from_utf8_lossy(&output.stderr).to_ascii_lowercase();
    let push_status = String::from_utf8_lossy(&output.stdout);
    if stderr.contains("cannot lock ref")
        || stderr.contains("another git process")
        || (stderr.contains(".lock") && stderr.contains("file exists"))
    {
        return SyncError::Locked;
    }
    if stderr.contains("couldn't find remote ref") {
        return SyncError::UpstreamGone;
    }
    if stderr.contains("not possible to fast-forward") {
        return SyncError::Diverged;
    }
    if stderr.contains("would be overwritten by merge") || stderr.contains("you have local changes")
    {
        return SyncError::LocalChanges;
    }
    if stage == "push" {
        for line in push_status.lines().filter(|line| line.starts_with("!\t")) {
            match line.split('\t').nth(2).unwrap_or_default() {
                "[rejected] (non-fast-forward)" | "[rejected] (fetch first)" => {
                    return SyncError::PushRejected;
                }
                status if status.starts_with("[remote rejected]") => {
                    return SyncError::RemoteRejected;
                }
                _ => {}
            }
        }
    }
    if [
        "authentication failed",
        "permission denied (publickey",
        "could not read username",
        "could not read password",
        "terminal prompts disabled",
        "http 401",
        "http 403",
        "returned error: 401",
        "returned error: 403",
    ]
    .iter()
    .any(|message| stderr.contains(message))
    {
        return SyncError::Authentication;
    }
    if stderr.contains("host key verification failed") {
        return SyncError::HostKeyVerification;
    }
    if [
        "could not resolve host",
        "could not resolve hostname",
        "failed to connect",
        "connection refused",
        "connection timed out",
        "could not read from remote repository",
        "unable to access",
        "not a git repository",
    ]
    .iter()
    .any(|message| stderr.contains(message))
    {
        return SyncError::Transport;
    }
    SyncError::GitFailed {
        stage,
        code: output.status.code(),
    }
}
