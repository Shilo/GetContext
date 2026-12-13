//! Explicit, user-triggered synchronization of a checkout's configured upstream.

use super::{Git, GitError, GitVersion, Output, background_command, isolation, os_string, run};
use serde::{Deserialize, Serialize};
use std::collections::{HashSet, hash_map::RandomState};
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::fs;
use std::hash::BuildHasher;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::Command;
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

#[derive(Clone, PartialEq, Eq)]
pub struct SyncTarget {
    pub root: PathBuf,
    pub git_dir: PathBuf,
    pub common_dir: PathBuf,
    /// Full branch ref, as raw Git bytes.
    pub branch: Vec<u8>,
    pub head: String,
    pub upstream: Option<SyncUpstream>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct SyncUpstream {
    pub remote: Vec<u8>,
    pub remote_ref: Vec<u8>,
    pub tracking_ref: Vec<u8>,
    destination: RemoteDestination,
}

#[derive(Clone, PartialEq, Eq)]
struct RemoteDestination {
    configured: Vec<(String, Vec<u8>)>,
    fetch_urls: Vec<u8>,
    push_urls: Vec<u8>,
}

impl RemoteDestination {
    fn url(&self, action: SyncAction) -> Result<OsString, SyncError> {
        let urls = if action == SyncAction::Push {
            &self.push_urls
        } else {
            &self.fetch_urls
        };
        let url = urls.strip_suffix(b"\n").unwrap_or(urls);
        if url.is_empty() || url.iter().any(u8::is_ascii_control) {
            return Err(SyncError::UnsupportedUpstream);
        }
        os_string(url).ok_or(SyncError::UnsupportedUpstream)
    }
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
    PathTooLong,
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
        let tracking = os_string(&upstream.tracking_ref).ok_or(SyncError::UnsupportedUpstream)?;
        let refspec = os_string(&upstream.remote_ref).ok_or(SyncError::UnsupportedUpstream)?;
        self.check_tracking_ref(target, &tracking)?;
        let mut spec = refspec.clone();
        spec.push(":");
        spec.push(&tracking);
        let (mut command, remote) =
            self.sync_command(target, credentials, &upstream.destination, action, &spec)?;
        if action == SyncAction::Push {
            // A missing local upstream requires a refresh. If the remote alone
            // deleted the branch, ordinary Git push semantics can recreate it.
            self.tracking_oid(target, &tracking)?;
            let mut spec = OsString::from(&target.head);
            spec.push(":");
            spec.push(refspec);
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
            self.check_write_identity(target, started)?;
            return run_write(&mut command, "push", started, SYNC_TIMEOUT).map(|_| ());
        }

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
            .arg(spec);
        self.check_write_identity(target, started)?;
        let fetched = run_write(&mut command, "fetch", started, SYNC_TIMEOUT)?;

        if action == SyncAction::PullFastForward {
            let commit = self.tracking_oid(target, &tracking)?;
            if pin_fetch && fetched_oid(&fetched, &upstream.tracking_ref)? != commit {
                return Err(SyncError::CheckoutChanged);
            }
            self.check_target(target)?;
            let local_started = Instant::now();
            // Even an ff-only merge writes ORIG_HEAD before rejecting divergence.
            // Classify the pinned commits without invoking merge in that case.
            let base = self.sync_query(
                &target.root,
                ["merge-base", &target.head, &commit],
                local_started,
            )?;
            let base = base.as_deref().map(git_line);
            if base == Some(commit.as_bytes()) {
                return Ok(());
            }
            if base != Some(target.head.as_bytes()) {
                return Err(SyncError::Diverged);
            }
            let mut merge_options = OsString::from("branch.");
            merge_options.push(
                os_string(&target.branch[b"refs/heads/".len()..])
                    .ok_or(SyncError::CheckoutChanged)?,
            );
            merge_options.push(".mergeOptions");
            let mut command = self.checkout_command(target)?;
            config_overrides(&mut command, [(merge_options, OsString::new())]);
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
            self.check_write_identity(target, local_started)?;
            run_write(&mut command, "fast-forward", started, SYNC_TIMEOUT)?;
        }
        Ok(())
    }

    /// Pushes a branch that has no upstream yet to the repository's push
    /// remote, then records that branch as its upstream, as
    /// `git push --set-upstream` would. Returns the remote's name. Later
    /// pushes and pulls go through [`Git::sync`].
    pub fn publish(
        &self,
        target: &SyncTarget,
        credentials: &SyncCredentials,
    ) -> Result<Vec<u8>, SyncError> {
        validate_credentials(credentials)?;
        let started = Instant::now();
        let _guard = try_lock_repo_write(&target.common_dir)?;
        self.check_target(target)?;
        if target.upstream.is_some() {
            return Err(SyncError::CheckoutChanged);
        }
        let name = target
            .branch
            .strip_prefix(b"refs/heads/")
            .ok_or(SyncError::NotCheckout)?;
        let remote = self.push_remote(&target.root, name, started)?;
        if remote.is_empty()
            || remote == b"."
            || starts_refspec_metacharacter(&remote)
            || starts_refspec_metacharacter(name)
            || remote
                .iter()
                .any(|byte| byte.is_ascii_control() || *byte == b'/')
        {
            return Err(SyncError::UnsupportedUpstream);
        }
        let destination = self.sync_destination(&target.root, &remote, started)?;
        let tracking = [b"refs/remotes/".as_slice(), &remote, b"/", name].concat();
        let tracking_arg = os_string(&tracking).ok_or(SyncError::UnsupportedUpstream)?;
        self.check_tracking_ref(target, &tracking_arg)?;
        let mut spec = os_string(&target.branch).ok_or(SyncError::UnsupportedUpstream)?;
        spec.push(":");
        spec.push(&tracking_arg);
        let (mut command, pinned) =
            self.sync_command(target, credentials, &destination, SyncAction::Push, &spec)?;
        let mut push = OsString::from(&target.head);
        push.push(":");
        push.push(os_string(&target.branch).ok_or(SyncError::UnsupportedUpstream)?);
        command
            .args([
                "push",
                "--porcelain",
                "--no-mirror",
                "--no-follow-tags",
                "--no-recurse-submodules",
                "--",
            ])
            .arg(pinned)
            .arg(push);
        self.check_write_identity(target, started)?;
        run_write(&mut command, "push", started, SYNC_TIMEOUT)?;
        let key = |field: &str| {
            let mut key = OsString::from("branch.");
            key.push(os_string(name).unwrap_or_default());
            key.push(format!(".{field}"));
            key
        };
        for (field, value) in [
            ("remote", remote.as_slice()),
            ("merge", target.branch.as_slice()),
        ] {
            let mut command = self.checkout_command(target)?;
            command
                .args(["config", "--local", "--replace-all"])
                .arg(key(field))
                .arg(os_string(value).ok_or(SyncError::UnsupportedUpstream)?);
            run_write(&mut command, "set upstream", started, SYNC_TIMEOUT)?;
        }
        Ok(remote)
    }

    /// The remote a new branch is pushed to: its pushRemote, the repository's
    /// pushDefault, its only remote, or `origin`.
    fn push_remote(
        &self,
        root: &Path,
        name: &[u8],
        started: Instant,
    ) -> Result<Vec<u8>, SyncError> {
        let mut branch_key = OsString::from("branch.");
        branch_key.push(os_string(name).ok_or(SyncError::NotCheckout)?);
        branch_key.push(".pushRemote");
        for key in [branch_key, OsString::from("remote.pushDefault")] {
            if let Some(value) = self.sync_query(
                root,
                [OsStr::new("config"), OsStr::new("--get"), &key],
                started,
            )? && !git_line(&value).is_empty()
            {
                return Ok(git_line(&value).to_vec());
            }
        }
        let remotes = self
            .sync_query(root, ["remote"], started)?
            .unwrap_or_default();
        let remotes: Vec<_> = remotes
            .split_terminator_lines()
            .filter(|line| !line.is_empty())
            .collect();
        match remotes.as_slice() {
            [] => Err(SyncError::NoUpstream),
            [only] => Ok(only.to_vec()),
            many => many
                .iter()
                .find(|remote| **remote == b"origin")
                .map(|remote| remote.to_vec())
                .ok_or(SyncError::UnsupportedUpstream),
        }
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
            destination: self.sync_destination(root, remote, started)?,
        }))
    }

    fn check_write_identity(&self, target: &SyncTarget, started: Instant) -> Result<(), SyncError> {
        let actual = self
            .sync_query(
                &target.root,
                [
                    "rev-parse",
                    "--path-format=absolute",
                    "--show-toplevel",
                    "--absolute-git-dir",
                    "--git-common-dir",
                    "HEAD",
                    "--symbolic-full-name",
                    "HEAD",
                ],
                started,
            )
            .map_err(|error| match error {
                SyncError::NotCheckout | SyncError::GitFailed { .. } => SyncError::CheckoutChanged,
                other => other,
            })?
            .unwrap_or_default();
        let lines: Vec<_> = actual.split_terminator_lines().collect();
        let [root, git_dir, common_dir, head, branch] = lines.as_slice() else {
            return Err(SyncError::CheckoutChanged);
        };
        for (reported, expected) in [
            (root, &target.root),
            (git_dir, &target.git_dir),
            (common_dir, &target.common_dir),
        ] {
            let path = os_string(reported).ok_or(SyncError::CheckoutChanged)?;
            if canonicalize(Path::new(&path))? != *expected {
                return Err(SyncError::CheckoutChanged);
            }
        }
        if *head != target.head.as_bytes() || *branch != target.branch {
            return Err(SyncError::CheckoutChanged);
        }
        check_state(target)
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

    fn sync_destination(
        &self,
        root: &Path,
        remote: &[u8],
        started: Instant,
    ) -> Result<RemoteDestination, SyncError> {
        let prefix = [b"remote.", remote, b"."].concat();
        let config = self
            .sync_query(
                root,
                ["config", "--null", "--get-regexp", r"^remote\."],
                started,
            )?
            .unwrap_or_default();
        if config.len() as u64 >= OUTPUT_LIMIT {
            return Err(SyncError::UnsupportedUpstream);
        }
        let configured = config
            .split(|byte| *byte == 0)
            .filter_map(|entry| {
                let entry = entry.strip_prefix(&prefix[..])?;
                let mut fields = entry.splitn(2, |byte| *byte == b'\n');
                let key = std::str::from_utf8(fields.next()?).ok()?;
                let value = fields.next()?;
                match key {
                    "url" | "pushurl" | "uploadpack" | "receivepack" | "proxy"
                    | "proxyauthmethod" | "vcs" | "serveroption" => {
                        Some((key.to_owned(), value.to_vec()))
                    }
                    _ => None,
                }
            })
            .collect();
        let remote = os_string(remote).ok_or(SyncError::UnsupportedUpstream)?;
        let get_urls = |mode: &[&str]| {
            let args = ["remote", "get-url", "--all"]
                .iter()
                .chain(mode)
                .chain(&["--"])
                .map(OsStr::new)
                .chain(std::iter::once(remote.as_os_str()));
            match self.sync_query(root, args, started) {
                Ok(Some(urls)) if (urls.len() as u64) < OUTPUT_LIMIT => Ok(urls),
                Ok(_) | Err(SyncError::GitFailed { .. }) => Err(SyncError::UnsupportedUpstream),
                Err(error) => Err(error),
            }
        };
        Ok(RemoteDestination {
            configured,
            fetch_urls: get_urls(&[])?,
            push_urls: get_urls(&["--push"])?,
        })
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

    fn checkout_command(&self, target: &SyncTarget) -> Result<Command, SyncError> {
        let mut command = background_command(&self.executable, &target.root);
        command.env("GIT_DIR", git_directory(&target.git_dir)?);
        command.env("GIT_COMMON_DIR", git_directory(&target.common_dir)?);
        command.env("GIT_WORK_TREE", git_directory(&target.root)?);
        Ok(command)
    }

    fn sync_command(
        &self,
        target: &SyncTarget,
        credentials: &SyncCredentials,
        destination: &RemoteDestination,
        action: SyncAction,
        refspec: &OsStr,
    ) -> Result<(Command, String), SyncError> {
        let mut command = self.checkout_command(target)?;
        command.env("GIT_ALLOW_PROTOCOL", "file:git:http:https:ssh");
        inherit_transport_environment(&mut command);
        if let Some(helper) = &credentials.git_askpass {
            command.env("GIT_ASKPASS", helper);
        }
        if let Some(helper) = &credentials.ssh_askpass {
            command.env("SSH_ASKPASS", helper);
            command.env("SSH_ASKPASS_REQUIRE", "force");
        }
        // Rewriting a fresh, command-only URL to the reviewed endpoint applies
        // insteadOf exactly once. Passing the resolved URL directly can apply a
        // second rewrite or select a configured remote with the same spelling.
        let remote = format!("igc-sync-{:016x}", RandomState::new().hash_one(0));
        let placeholder = format!("{remote}:pinned-destination");
        let setting = |name| OsString::from(format!("remote.{remote}.{name}"));
        let mut rewrite = OsString::from("url.");
        rewrite.push(destination.url(action)?);
        rewrite.push(".insteadOf");
        let mut config = vec![
            (rewrite, placeholder.clone().into()),
            (setting("url"), placeholder.clone().into()),
            (setting("pushurl"), placeholder.into()),
            (setting("fetch"), refspec.to_os_string()),
            (setting("followRemoteHEAD"), "never".into()),
        ];
        for (key, value) in &destination.configured {
            if !matches!(key.as_str(), "url" | "pushurl") {
                let value = os_string(value).ok_or(SyncError::UnsupportedUpstream)?;
                config.push((setting(key), value));
            }
        }
        config_overrides(&mut command, config);
        Ok((command, remote))
    }
}

pub(super) fn inherit_transport_environment(command: &mut Command) {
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
}

fn config_overrides(command: &mut Command, values: impl IntoIterator<Item = (OsString, OsString)>) {
    let values = values.into_iter();
    let mut count = 0;
    for (index, (key, value)) in values.enumerate() {
        command.env(format!("GIT_CONFIG_KEY_{index}"), key);
        command.env(format!("GIT_CONFIG_VALUE_{index}"), value);
        count += 1;
    }
    command.env("GIT_CONFIG_COUNT", count.to_string());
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

fn git_directory(path: &Path) -> Result<PathBuf, SyncError> {
    #[cfg(windows)]
    {
        let raw = path.to_str().ok_or(SyncError::NotCheckout)?;
        let ordinary = if let Some(unc) = raw.strip_prefix(r"\\?\UNC\") {
            format!(r"\\{unc}")
        } else {
            raw.strip_prefix(r"\\?\").unwrap_or(raw).to_owned()
        };
        let directory = PathBuf::from(ordinary);
        if !directory.is_absolute() || canonicalize(&directory)? != path {
            return Err(SyncError::CheckoutChanged);
        }
        Ok(directory)
    }
    #[cfg(not(windows))]
    Ok(path.to_owned())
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
pub(super) fn run_write(
    command: &mut Command,
    stage: &'static str,
    started: Instant,
    budget: Duration,
) -> Result<Vec<u8>, SyncError> {
    let io_error = || SyncError::Io { stage };
    let timeout = || SyncError::Timeout { stage };
    if started.elapsed() >= budget {
        return Err(timeout());
    }
    let mut process = isolation::spawn_foreground(command).map_err(|_| io_error())?;
    let child = &mut process.child;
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
            let remaining = budget.checked_sub(started.elapsed()).ok_or_else(timeout)?;
            thread::sleep(remaining.min(Duration::from_millis(10)));
        }
    })();
    // The caller still holds the repo write guard. Finish the tree even if Git
    // already exited and a helper is holding a pipe or running independently.
    process.finish().map_err(|_| io_error())?;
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
    if stderr.contains("'$git_dir' too big") || stderr.contains("filename too long") {
        return SyncError::PathTooLong;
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

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::process::{self, Stdio};
    use windows_sys::Win32::Foundation::{ERROR_INVALID_PARAMETER, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
    };

    const FIXTURE_ROLE: &str = "IGC_SYNC_TREE_FIXTURE_ROLE";
    const FIXTURE_PIDS: &str = "IGC_SYNC_TREE_FIXTURE_PIDS";

    fn fixture_child(role: &str, pids: &Path) -> Command {
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args(["--exact", "git::sync::tests::process_tree_fixture"])
            .env(FIXTURE_ROLE, role)
            .env(FIXTURE_PIDS, pids);
        command
    }

    #[test]
    fn sync_timeout_stops_descendants_after_git_exits() {
        let temp = tempfile::tempdir().unwrap();
        let pids = temp.path().join("descendant-pids");
        let mut command = fixture_child("root", &pids);
        let result = run_write(
            &mut command,
            "fetch",
            Instant::now(),
            Duration::from_secs(5),
        );
        assert_eq!(result, Err(SyncError::Timeout { stage: "fetch" }));

        let pids = fs::read_to_string(pids).expect("both descendants started before the timeout");
        assert_eq!(pids.lines().count(), 2);
        for (index, pid) in pids.lines().map(|line| line.parse().unwrap()).enumerate() {
            // SAFETY: A successful OpenProcess gives this test its own handle.
            let handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
            if handle.is_null() {
                assert_eq!(
                    io::Error::last_os_error().raw_os_error(),
                    Some(ERROR_INVALID_PARAMETER as i32)
                );
            } else {
                // SAFETY: The handle is valid and remains live for the wait.
                let process = unsafe { OwnedHandle::from_raw_handle(handle) };
                assert_eq!(
                    unsafe { WaitForSingleObject(process.as_raw_handle(), 0) },
                    WAIT_OBJECT_0,
                    "descendant {index} (PID {pid}) still running"
                );
            }
        }
    }

    #[test]
    #[expect(
        clippy::zombie_processes,
        reason = "the fixture root must exit before its Windows child"
    )]
    fn process_tree_fixture() {
        let Ok(role) = std::env::var(FIXTURE_ROLE) else {
            return;
        };
        let pids = PathBuf::from(std::env::var_os(FIXTURE_PIDS).unwrap());
        match role.as_str() {
            "root" => {
                // This direct child exits, leaving a descendant with both pipes.
                let _ = fixture_child("pipe-holder", &pids).spawn().unwrap();
            }
            "pipe-holder" => {
                let mut leaf = fixture_child("leaf", &pids)
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .unwrap();
                fs::write(&pids, format!("{}\n{}\n", process::id(), leaf.id())).unwrap();
                assert!(leaf.wait().unwrap().success());
            }
            "leaf" => thread::sleep(Duration::from_secs(20)),
            _ => panic!("unknown fixture role"),
        }
    }
}
