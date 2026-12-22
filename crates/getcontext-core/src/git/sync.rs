//! Fetch, pull, push and publish, each on a click.
//!
//! Every push goes to a remote branch with the same name as the local one.
//! A branch that follows another one, as `git checkout -b feat origin/main`
//! sets it up, is published to a branch of its own and never pushed to `main`.
//!
//! The repository write guard is not held while data moves. A fetch only
//! writes objects and remote-tracking refs, and a push sends a commit that was
//! chosen before it starts, so commits and other local work can go on. Pull
//! and publish take the guard for their local end, after checking the
//! checkout again. One transfer runs per repository at a time.

pub use super::runner::{SyncProgress, SyncStage, Transfer};
pub use super::write::{RepoWriteGuard, WriteError as SyncError, try_lock_repo_write};

mod hosting;
pub use hosting::{HostedRepository, Hosting};

use super::runner::{Finished, run_local, run_transfer};
use super::text::shown_output;
use super::write::{
    CheckoutState, CheckoutWrite, HeadState, canonicalize, check_locks, classify_local, git_line,
    git_lines, object_id, wait_lock_repo_write,
};
use super::{Git, GitVersion, os_string};
use serde::{Deserialize, Serialize};
use std::collections::{HashSet, hash_map::RandomState};
use std::ffi::{OsStr, OsString};
use std::hash::BuildHasher;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{LazyLock, Mutex};
use std::time::Instant;

const FETCH_PORCELAIN: GitVersion = GitVersion {
    major: 2,
    minor: 41,
};
const REPLACED_LIMIT: usize = 50;
static TRANSFERS: LazyLock<Mutex<HashSet<PathBuf>>> = LazyLock::new(Mutex::default);

#[derive(Clone, PartialEq, Eq)]
pub struct SyncTarget {
    pub root: PathBuf,
    pub git_dir: PathBuf,
    pub common_dir: PathBuf,
    /// Full branch ref, as raw Git bytes.
    pub branch: Vec<u8>,
    pub head: String,
    /// The remote branch this one follows. None also when it follows a local
    /// branch, or a remote branch that no fetch setting covers.
    pub upstream: Option<SyncUpstream>,
}

#[derive(Clone, PartialEq, Eq)]
pub struct SyncUpstream {
    pub remote: Vec<u8>,
    pub remote_ref: Vec<u8>,
    pub tracking_ref: Vec<u8>,
    /// Where the remote branch was at the last fetch. None when it is gone.
    pub oid: Option<String>,
    destination: RemoteDestination,
}

impl SyncTarget {
    pub fn state(&self) -> CheckoutState {
        CheckoutState {
            root: self.root.clone(),
            git_dir: self.git_dir.clone(),
            common_dir: self.common_dir.clone(),
            head: HeadState::Branch {
                name: self.branch.clone(),
                oid: self.head.clone(),
            },
        }
    }

    /// Whether a push must first give this branch a remote branch of its own.
    pub fn needs_publish(&self) -> bool {
        self.upstream
            .as_ref()
            .is_none_or(|upstream| upstream.oid.is_none() || upstream.remote_ref != self.branch)
    }

    fn name(&self) -> &[u8] {
        short_name(&self.branch)
    }
}

impl SyncUpstream {
    /// As Git shows it: `origin/main`.
    fn shown(&self) -> String {
        let tracking = &self.tracking_ref[..];
        shown(tracking.strip_prefix(b"refs/remotes/").unwrap_or(tracking))
    }
}

#[derive(Clone, PartialEq, Eq)]
struct RemoteDestination {
    configured: Vec<(String, Vec<u8>)>,
    fetch_urls: Vec<u8>,
    push_urls: Vec<u8>,
}

impl RemoteDestination {
    fn url(&self, push: bool) -> Result<OsString, SyncError> {
        let urls = if push {
            &self.push_urls
        } else {
            &self.fetch_urls
        };
        let url = urls.strip_suffix(b"\n").unwrap_or(urls);
        // More than one URL is one transfer per URL, which has no single result.
        if url.is_empty() || url.iter().any(u8::is_ascii_control) {
            return Err(SyncError::UnsupportedRemote);
        }
        os_string(url).ok_or(SyncError::UnsupportedRemote)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncAction {
    PullFastForward,
    Push,
    /// Replaces the remote branch, only if it is still at the commit the user
    /// reviewed (`--force-with-lease=<ref>:<oid>`).
    ForcePush,
}

/// What a force push would drop from the remote branch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReplacedCommits {
    pub upstream: String,
    /// The remote branch's commit that this list was read from.
    pub oid: String,
    /// Newest first.
    pub commits: Vec<ReplacedCommit>,
    pub more: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplacedCommit {
    pub oid: String,
    pub subject: String,
    pub author_name: String,
    /// Seconds since the Unix epoch.
    pub authored_at: i64,
}

/// One transfer per repository, held apart from the write guard.
struct TransferGuard(PathBuf);

impl Drop for TransferGuard {
    fn drop(&mut self) {
        transfers().remove(&self.0);
    }
}

fn begin_transfer(common_dir: &Path) -> Result<TransferGuard, SyncError> {
    let key = canonicalize(common_dir)?;
    if !transfers().insert(key.clone()) {
        return Err(SyncError::SyncInProgress);
    }
    Ok(TransferGuard(key))
}

fn transfers() -> std::sync::MutexGuard<'static, HashSet<PathBuf>> {
    TRANSFERS.lock().unwrap_or_else(|error| error.into_inner())
}

/// The `remote.*` and `branch.*` settings, in Git's order.
pub(super) struct RemoteConfig(Vec<(Vec<u8>, Vec<u8>)>);

impl RemoteConfig {
    fn all<'a>(&'a self, key: &'a [u8]) -> impl Iterator<Item = &'a [u8]> {
        self.0
            .iter()
            .filter(move |(name, _)| name == key)
            .map(|(_, value)| value.as_slice())
    }

    /// The effective value of a setting with one value.
    fn value(&self, parts: &[&[u8]]) -> Option<&[u8]> {
        let key = parts.concat();
        self.0
            .iter()
            .rfind(|(name, _)| *name == key)
            .map(|(_, value)| value.as_slice())
            .filter(|value| !value.is_empty())
    }

    pub(super) fn remotes(&self) -> Vec<&[u8]> {
        let mut names = Vec::new();
        for (key, _) in &self.0 {
            if let Some(name) = key
                .strip_prefix(b"remote.")
                .and_then(|key| key.strip_suffix(b".url"))
                && !names.contains(&name)
            {
                names.push(name);
            }
        }
        names
    }

    pub(super) fn followed_remote(&self, branch: &[u8]) -> Option<&[u8]> {
        self.value(&[b"branch.", branch, b".remote"])
            .filter(|remote| *remote != b".")
    }

    pub(super) fn push_remote(&self, branch: &[u8]) -> Option<&[u8]> {
        self.value(&[b"branch.", branch, b".pushremote"])
            .or_else(|| self.value(&[b"remote.pushdefault"]))
    }

    /// The repository's only remote, or `origin`.
    pub(super) fn default_remote(&self) -> Result<&[u8], SyncError> {
        match self.remotes().as_slice() {
            [] => Err(SyncError::NoRemote),
            [only] => Ok(only),
            many => many
                .iter()
                .find(|remote| **remote == b"origin")
                .copied()
                .ok_or(SyncError::UnclearRemote),
        }
    }
}

impl Git {
    /// Read a snapshot when presenting the sync action, then pass that same
    /// snapshot back on the click. Existing status reads supply ahead/behind.
    pub fn sync_target(&self, cwd: &Path) -> Result<SyncTarget, SyncError> {
        let CheckoutState {
            root,
            git_dir,
            common_dir,
            head,
        } = self.checkout_state(cwd)?;
        let (branch, head) = match head {
            HeadState::Branch { name, oid } => (name, oid),
            HeadState::Unborn { .. } => return Err(SyncError::UnbornBranch),
            HeadState::Detached { .. } => return Err(SyncError::DetachedHead),
        };
        let upstream = self.sync_upstream(&root, &branch)?;
        Ok(SyncTarget {
            root,
            git_dir,
            common_dir,
            branch,
            head,
            upstream,
        })
    }

    /// Updates every remote-tracking branch of the checkout's remote with its
    /// configured refspecs and removes those whose remote branch is gone.
    /// It touches no file, index or local branch, so it needs no upstream and
    /// works on a detached HEAD and while another tool holds `index.lock`.
    pub fn fetch(&self, cwd: &Path, transfer: &Transfer) -> Result<(), SyncError> {
        let state = self.checkout_state(cwd)?;
        let config = self.remote_config(&state.root)?;
        let remotes = config.remotes();
        let branch = state.head.branch().map(short_name);
        let remote = branch
            .into_iter()
            .flat_map(|branch| [config.followed_remote(branch), config.push_remote(branch)])
            .chain([config.value(&[b"remote.pushdefault"])])
            .flatten()
            .find(|remote| remotes.contains(remote))
            .map_or_else(|| config.default_remote(), Ok)?;
        let key = [b"remote.", remote, b".fetch"].concat();
        // With --prune, a refspec that writes elsewhere (a mirror, or tags)
        // would delete local branches and tags.
        let refspecs: Vec<_> = config
            .all(&key)
            .filter(|spec| {
                spec.starts_with(b"^")
                    || spec
                        .iter()
                        .position(|byte| *byte == b':')
                        .is_some_and(|colon| spec[colon + 1..].starts_with(b"refs/remotes/"))
            })
            .map(|spec| os_string(spec).ok_or(SyncError::UnsupportedRemote))
            .collect::<Result<_, _>>()?;
        if refspecs
            .iter()
            .all(|spec| spec.as_encoded_bytes().starts_with(b"^"))
        {
            return Err(SyncError::UnsupportedRemote);
        }
        let _transfer = begin_transfer(&state.common_dir)?;
        let mut command = self.user_command(&state)?;
        command
            .args([
                "fetch",
                "--progress",
                "--prune",
                "--no-prune-tags",
                "--no-all",
                "--no-recurse-submodules",
                "--no-auto-maintenance",
                "--no-write-commit-graph",
                "--no-write-fetch-head",
                "--refmap=",
                "--",
            ])
            .arg(os_string(remote).ok_or(SyncError::UnsupportedRemote)?)
            .args(refspecs);
        let finished = run_transfer(&mut command, transfer, false)?;
        transfer_result(finished, "update every remote branch").map(|_| ())
    }

    /// Synchronizes the selected branch's configured upstream. Pull fetches
    /// first, then validates the checkout again before merging a pinned commit.
    /// A failed pull can still have updated the remote-tracking ref. Git 2.41+
    /// reports the fetched OID, which is checked against the tracking ref.
    /// Earlier Git versions use the tracking ref read immediately after fetch.
    pub fn sync(
        &self,
        target: &SyncTarget,
        action: SyncAction,
        transfer: &Transfer,
    ) -> Result<(), SyncError> {
        let _transfer = begin_transfer(&target.common_dir)?;
        drop(self.open_target(target, try_lock_repo_write(&target.common_dir)?)?);
        let upstream = target.upstream.as_ref().ok_or(SyncError::NoUpstream)?;
        self.check_tracking_ref(target, &upstream.tracking_ref)?;
        if action == SyncAction::PullFastForward {
            return self.pull(target, upstream, transfer);
        }
        if upstream.remote_ref != target.branch {
            return Err(SyncError::OtherUpstream {
                upstream: upstream.shown(),
            });
        }
        // A missing tracking ref requires a decision. If the remote alone
        // deleted the branch, ordinary Git push semantics can recreate it.
        let reviewed = upstream.oid.as_ref().ok_or(SyncError::UpstreamGone)?;
        let lease = (action == SyncAction::ForcePush).then_some(reviewed.as_str());
        match self.push(
            target,
            &upstream.destination,
            &upstream.tracking_ref,
            lease,
            transfer,
        ) {
            Err(SyncError::PushRejected)
                if self
                    .tracking_oid(target, &upstream.tracking_ref)?
                    .is_some_and(|remote| {
                        self.merge_base(target, &remote)
                            .is_ok_and(|base| base.as_ref() == Some(&target.head))
                    }) =>
            {
                Err(SyncError::Behind)
            }
            result => result,
        }
    }

    fn pull(
        &self,
        target: &SyncTarget,
        upstream: &SyncUpstream,
        transfer: &Transfer,
    ) -> Result<(), SyncError> {
        let (mut command, remote) = self.sync_command(
            target,
            &upstream.destination,
            false,
            &upstream.remote_ref,
            &upstream.tracking_ref,
        )?;
        let pin_fetch = self.version >= FETCH_PORCELAIN;
        command.args(["fetch", "--progress"]);
        if pin_fetch {
            command.args(["--porcelain", "--verbose"]);
        }
        fetch_one(
            &mut command,
            &remote,
            &upstream.remote_ref,
            &upstream.tracking_ref,
        )?;
        let finished = run_transfer(&mut command, transfer, false)?;
        let fetched = transfer_result(finished, "download the remote branch")?;
        let commit = self
            .tracking_oid(target, &upstream.tracking_ref)?
            .ok_or(SyncError::UpstreamGone)?;
        if pin_fetch && fetched_oid(&fetched, &upstream.tracking_ref) != Some(commit.as_bytes()) {
            return Err(SyncError::CheckoutChanged);
        }

        if transfer.cancelled() {
            return Err(SyncError::Cancelled { push: false });
        }
        // From here on the work is local. Nothing stops it anymore.
        transfer.report(SyncProgress {
            stage: SyncStage::Updating,
            percent: None,
        });
        let write = self.open_target(target, wait_lock_repo_write(&target.common_dir)?)?;
        // Even an ff-only merge writes ORIG_HEAD before rejecting divergence.
        // Classify the pinned commits without invoking merge in that case.
        let base = self.merge_base(target, &commit)?;
        if base.as_ref() == Some(&commit) {
            return Ok(());
        }
        if base.as_ref() != Some(&target.head) {
            return Err(SyncError::Diverged);
        }
        let changed = self.changed(write.state(), &target.head, &commit)?;
        self.paths_fit(write.state(), &changed.added)?;
        self.replaceable(write.state(), &changed.all)?;
        let mut merge_options = OsString::from("branch.");
        merge_options.push(os_string(target.name()).ok_or(SyncError::CheckoutChanged)?);
        merge_options.push(".mergeOptions");
        let mut command = self.user_command(write.state())?;
        config_overrides(&mut command, [(merge_options, OsString::new())]);
        command
            .args(["-c", "submodule.recurse=false"])
            .args([
                "merge",
                "--ff-only",
                "--no-autostash",
                "--no-overwrite-ignore",
                "--progress",
                "--",
            ])
            .arg(commit);
        write.recheck()?;
        let finished = run_local(&mut command, None, &mut |progress| {
            transfer.report(progress)
        })?;
        if finished.status.success() {
            return Ok(());
        }
        if finished
            .output
            .to_ascii_lowercase()
            .contains("not possible to fast-forward")
        {
            return Err(SyncError::Diverged);
        }
        Err(
            classify_local(&finished.output).unwrap_or_else(|| SyncError::GitFailed {
                step: "update the files in this folder",
                output: shown_output(&finished.output),
            }),
        )
    }

    /// Pushes the branch to a remote branch with its own name and records that
    /// one as its upstream, as `git push --set-upstream` would. For a branch
    /// without an upstream, with one that is gone, or one with another name.
    /// Returns the remote's name. An existing remote branch is only ever
    /// fast-forwarded. Later pushes and pulls go through [`Git::sync`].
    pub fn publish(&self, target: &SyncTarget, transfer: &Transfer) -> Result<Vec<u8>, SyncError> {
        let _transfer = begin_transfer(&target.common_dir)?;
        drop(self.open_target(target, try_lock_repo_write(&target.common_dir)?)?);
        if !target.needs_publish() {
            return Err(SyncError::CheckoutChanged);
        }
        let name = target.name();
        let config = self.remote_config(&target.root)?;
        let remote = match config
            .push_remote(name)
            .or_else(|| config.followed_remote(name))
        {
            Some(remote) if config.remotes().contains(&remote) => remote,
            Some(_) => return Err(SyncError::UnsupportedRemote),
            None => config.default_remote()?,
        };
        if has_refspec_syntax(remote)
            || has_refspec_syntax(name)
            || remote
                .iter()
                .any(|byte| byte.is_ascii_control() || *byte == b'/')
        {
            return Err(SyncError::UnsupportedRemote);
        }
        let destination = self.sync_destination(&target.root, &config, remote)?;
        let tracking = [b"refs/remotes/".as_slice(), remote, b"/", name].concat();
        self.check_tracking_ref(target, &tracking)?;
        match self.push(target, &destination, &tracking, None, transfer) {
            Err(SyncError::PushRejected) => {
                return Err(SyncError::NameTaken {
                    branch: shown(name),
                    remote: shown(remote),
                });
            }
            result => result?,
        }
        self.record_upstream(target, remote, &tracking)
            .map_err(|reason| SyncError::UpstreamNotSet {
                reason: Box::new(reason),
            })?;
        Ok(remote.to_vec())
    }

    /// Lists what a force push of `target` would drop from the remote branch.
    pub fn replaced_commits(&self, target: &SyncTarget) -> Result<ReplacedCommits, SyncError> {
        let upstream = target.upstream.as_ref().ok_or(SyncError::NoUpstream)?;
        if upstream.remote_ref != target.branch {
            return Err(SyncError::OtherUpstream {
                upstream: upstream.shown(),
            });
        }
        let oid = upstream.oid.clone().ok_or(SyncError::UpstreamGone)?;
        let output = self
            .write_query(
                &target.root,
                [
                    "log",
                    "--no-show-signature",
                    "--no-notes",
                    "--no-decorate",
                    "--encoding=UTF-8",
                    "-z",
                    "--format=%H%x00%an%x00%at%x00%s",
                    &format!("--max-count={}", REPLACED_LIMIT + 1),
                    &oid,
                    &format!("^{}", target.head),
                    "--",
                ],
                Instant::now(),
            )?
            .unwrap_or_default();
        let output = output.strip_suffix(b"\0").unwrap_or(&output);
        let fields: Vec<_> = if output.is_empty() {
            Vec::new()
        } else {
            output.split(|byte| *byte == 0).collect()
        };
        let (rows, _) = fields.as_chunks::<4>();
        let mut commits = rows
            .iter()
            .map(|[oid, author, time, subject]| {
                Ok(ReplacedCommit {
                    oid: object_id(oid)?,
                    author_name: shown(author),
                    authored_at: shown(time).parse().unwrap_or_default(),
                    subject: shown(subject),
                })
            })
            .collect::<Result<Vec<_>, SyncError>>()?;
        let more = commits.len() > REPLACED_LIMIT;
        commits.truncate(REPLACED_LIMIT);
        Ok(ReplacedCommits {
            upstream: upstream.shown(),
            oid,
            commits,
            more,
        })
    }

    /// Pushes the reviewed commit to the branch of the same name.
    fn push(
        &self,
        target: &SyncTarget,
        destination: &RemoteDestination,
        tracking: &[u8],
        lease: Option<&str>,
        transfer: &Transfer,
    ) -> Result<(), SyncError> {
        let branch = os_string(&target.branch).ok_or(SyncError::UnsupportedUpstream)?;
        let (mut command, remote) =
            self.sync_command(target, destination, true, &target.branch, tracking)?;
        command.args([
            "push",
            "--porcelain",
            "--progress",
            "--no-mirror",
            "--no-follow-tags",
            "--no-recurse-submodules",
        ]);
        if let Some(oid) = lease {
            let mut option = OsString::from("--force-with-lease=");
            option.push(&branch);
            option.push(format!(":{oid}"));
            command.arg(option);
        }
        let mut spec = OsString::from(&target.head);
        spec.push(":");
        spec.push(&branch);
        command.arg("--").arg(remote).arg(spec);
        let finished = run_transfer(&mut command, transfer, true)?;
        let result = push_result(finished);
        if matches!(
            result,
            Err(SyncError::PushRejected | SyncError::ReviewedRemoteMoved)
        ) {
            // Show the user what is there now. The refusal stands either way.
            let _ = self
                .sync_command(target, destination, false, &target.branch, tracking)
                .and_then(|(mut command, remote)| {
                    command.args(["fetch", "--progress"]);
                    fetch_one(&mut command, &remote, &target.branch, tracking)?;
                    run_transfer(&mut command, transfer, false)
                });
        }
        result
    }

    /// Writes the upstream settings, if the branch still exists.
    fn record_upstream(
        &self,
        target: &SyncTarget,
        remote: &[u8],
        tracking: &[u8],
    ) -> Result<(), SyncError> {
        let _guard = wait_lock_repo_write(&target.common_dir)?;
        let branch = os_string(&target.branch).ok_or(SyncError::UnsupportedUpstream)?;
        let exists = [OsStr::new("rev-parse"), "--verify".as_ref(), "-q".as_ref()]
            .into_iter()
            .chain([branch.as_os_str()]);
        if self
            .write_query(&target.root, exists, Instant::now())?
            .is_none()
        {
            return Err(SyncError::CheckoutChanged);
        }
        let set = |mode: &str, parts: &[&[u8]], value: &[u8]| {
            let argument = |bytes: &[u8]| os_string(bytes).ok_or(SyncError::UnsupportedUpstream);
            let mut command = self.user_command(&target.state())?;
            command
                .args(["config", "--local", mode])
                .arg(argument(&parts.concat())?)
                .arg(argument(value)?);
            let finished = run_local(&mut command, None, &mut |_| {})?;
            if finished.status.success() {
                return Ok(());
            }
            Err(
                classify_local(&finished.output).unwrap_or_else(|| SyncError::GitFailed {
                    step: "save the branch's upstream",
                    output: shown_output(&finished.output),
                }),
            )
        };
        let name = target.name();
        set("--replace-all", &[b"branch.", name, b".remote"], remote)?;
        set(
            "--replace-all",
            &[b"branch.", name, b".merge"],
            &target.branch,
        )?;
        // A single-branch clone fetches only that branch. Without this the new
        // upstream would exist in the settings but never be updated.
        if self.sync_upstream(&target.root, &target.branch)?.is_none() {
            let refspec = [b"+", target.branch.as_slice(), b":", tracking].concat();
            set("--add", &[b"remote.", remote, b".fetch"], &refspec)?;
        }
        Ok(())
    }

    pub(super) fn remote_config(&self, root: &Path) -> Result<RemoteConfig, SyncError> {
        let output = self
            .write_query(
                root,
                ["config", "--null", "--get-regexp", r"^(remote|branch)\."],
                Instant::now(),
            )?
            .unwrap_or_default();
        Ok(RemoteConfig(
            output
                .split(|byte| *byte == 0)
                .filter(|entry| !entry.is_empty())
                .map(|entry| {
                    let mut fields = entry.splitn(2, |byte| *byte == b'\n');
                    let key = fields.next().unwrap_or_default().to_vec();
                    (key, fields.next().unwrap_or_default().to_vec())
                })
                .collect(),
        ))
    }

    fn sync_upstream(&self, root: &Path, branch: &[u8]) -> Result<Option<SyncUpstream>, SyncError> {
        let branch_arg = os_string(branch).ok_or(SyncError::NotCheckout)?;
        let output = self
            .write_query(
                root,
                [
                    OsStr::new("for-each-ref"),
                    OsStr::new("--format=%(refname)%00%(upstream)%00%(upstream:remotename)%00%(upstream:remoteref)"),
                    OsStr::new("--"),
                    &branch_arg,
                ],
                Instant::now(),
            )?
            .unwrap_or_default();
        let fields: Vec<_> = git_lines(&output)
            .map(|line| line.split(|byte| *byte == 0).collect::<Vec<_>>())
            .find(|fields| fields[0] == branch)
            .ok_or(SyncError::CheckoutChanged)?;
        let [_, tracking, remote, source] = fields.as_slice() else {
            return Err(SyncError::UnsupportedUpstream);
        };
        let config = self.remote_config(root)?;
        let Some(followed) = config.followed_remote(short_name(branch)) else {
            return Ok(None);
        };
        // `gh pr checkout` can record a plain address instead of a remote.
        if !config.remotes().contains(&followed) {
            return Err(SyncError::UnsupportedUpstream);
        }
        if tracking.is_empty() {
            return Ok(None);
        }
        // A sync may only update a remote-tracking ref and one remote branch.
        if !tracking.starts_with(b"refs/remotes/")
            || !source.starts_with(b"refs/heads/")
            || *remote != followed
            || has_refspec_syntax(source)
            || has_refspec_syntax(tracking)
        {
            return Err(SyncError::UnsupportedUpstream);
        }
        Ok(Some(SyncUpstream {
            remote: remote.to_vec(),
            remote_ref: source.to_vec(),
            tracking_ref: tracking.to_vec(),
            oid: self.commit_at(root, tracking)?,
            destination: self.sync_destination(root, &config, remote)?,
        }))
    }

    /// Opens the write only if the checkout, its upstream and the remote's
    /// address are the reviewed ones. The upstream may have been fetched since.
    fn open_target(
        &self,
        target: &SyncTarget,
        guard: RepoWriteGuard,
    ) -> Result<CheckoutWrite<'_>, SyncError> {
        let state = target.state();
        let write = self.open_write(&state, None, guard)?;
        let fixed = |upstream: Option<SyncUpstream>| {
            upstream.map(|upstream| SyncUpstream {
                oid: None,
                ..upstream
            })
        };
        let actual =
            self.sync_upstream(&target.root, &target.branch)
                .map_err(|error| match error {
                    SyncError::UnsupportedUpstream => SyncError::CheckoutChanged,
                    other => other,
                })?;
        if fixed(actual) != fixed(target.upstream.clone()) {
            return Err(SyncError::CheckoutChanged);
        }
        if let Some(upstream) = &target.upstream {
            check_locks(&state, &[&upstream.tracking_ref])?;
        }
        Ok(write)
    }

    fn check_tracking_ref(&self, target: &SyncTarget, tracking: &[u8]) -> Result<(), SyncError> {
        let tracking = os_string(tracking).ok_or(SyncError::UnsupportedUpstream)?;
        let output = self.write_query(
            &target.root,
            [OsStr::new("symbolic-ref"), OsStr::new("-q"), &tracking],
            Instant::now(),
        )?;
        if output.is_some() {
            return Err(SyncError::UnsupportedUpstream);
        }
        Ok(())
    }

    fn tracking_oid(
        &self,
        target: &SyncTarget,
        tracking: &[u8],
    ) -> Result<Option<String>, SyncError> {
        self.commit_at(&target.root, tracking)
    }

    fn commit_at(&self, root: &Path, reference: &[u8]) -> Result<Option<String>, SyncError> {
        let mut commit = os_string(reference).ok_or(SyncError::UnsupportedUpstream)?;
        commit.push("^{commit}");
        self.write_query(
            root,
            [
                OsStr::new("rev-parse"),
                OsStr::new("--verify"),
                OsStr::new("-q"),
                OsStr::new("--end-of-options"),
                &commit,
            ],
            Instant::now(),
        )?
        .map(|bytes| object_id(git_line(&bytes)))
        .transpose()
    }

    fn merge_base(&self, target: &SyncTarget, commit: &str) -> Result<Option<String>, SyncError> {
        self.write_query(
            &target.root,
            ["merge-base", &target.head, commit],
            Instant::now(),
        )?
        .map(|bytes| object_id(git_line(&bytes)))
        .transpose()
    }

    fn sync_destination(
        &self,
        root: &Path,
        config: &RemoteConfig,
        remote: &[u8],
    ) -> Result<RemoteDestination, SyncError> {
        let prefix = [b"remote.", remote, b"."].concat();
        let configured = config
            .0
            .iter()
            .filter_map(|(key, value)| {
                let key = std::str::from_utf8(key.strip_prefix(&prefix[..])?).ok()?;
                matches!(
                    key,
                    "url"
                        | "pushurl"
                        | "uploadpack"
                        | "receivepack"
                        | "proxy"
                        | "proxyauthmethod"
                        | "vcs"
                        | "serveroption"
                )
                .then(|| (key.to_owned(), value.clone()))
            })
            .collect();
        let remote = os_string(remote).ok_or(SyncError::UnsupportedRemote)?;
        let get_urls = |mode: &[&str]| {
            let args = ["remote", "get-url", "--all"]
                .iter()
                .chain(mode)
                .chain(&["--"])
                .map(OsStr::new)
                .chain(std::iter::once(remote.as_os_str()));
            match self.write_query(root, args, Instant::now()) {
                Ok(Some(urls)) => Ok(urls),
                Ok(None) | Err(SyncError::GitFailed { .. }) => Err(SyncError::UnsupportedRemote),
                Err(error) => Err(error),
            }
        };
        Ok(RemoteDestination {
            configured,
            fetch_urls: get_urls(&[])?,
            push_urls: get_urls(&["--push"])?,
        })
    }

    /// A transfer with exactly the reviewed address, whatever the settings say
    /// by now. Returns the remote name that stands for it in this command.
    fn sync_command(
        &self,
        target: &SyncTarget,
        destination: &RemoteDestination,
        push: bool,
        remote_ref: &[u8],
        tracking: &[u8],
    ) -> Result<(Command, String), SyncError> {
        let mut command = self.user_command(&target.state())?;
        // Rewriting a fresh, command-only URL to the reviewed endpoint applies
        // insteadOf exactly once. Passing the resolved URL directly can apply a
        // second rewrite or select a configured remote with the same spelling.
        let remote = format!("getcontext-sync-{:016x}", RandomState::new().hash_one(0));
        let placeholder = format!("{remote}:pinned-destination");
        let setting = |name| OsString::from(format!("remote.{remote}.{name}"));
        let mut rewrite = OsString::from("url.");
        rewrite.push(destination.url(push)?);
        rewrite.push(".insteadOf");
        let mut config = vec![
            (rewrite, placeholder.clone().into()),
            (setting("url"), placeholder.clone().into()),
            (setting("pushurl"), placeholder.into()),
            (setting("fetch"), refspec(remote_ref, tracking)?),
            (setting("followRemoteHEAD"), "never".into()),
        ];
        for (key, value) in &destination.configured {
            if !matches!(key.as_str(), "url" | "pushurl") {
                let value = os_string(value).ok_or(SyncError::UnsupportedRemote)?;
                config.push((setting(key), value));
            }
        }
        config_overrides(&mut command, config);
        Ok((command, remote))
    }
}

/// Adds the arguments that fetch one branch into its tracking ref. The remote
/// may have rewritten it, so the ref also moves without a fast-forward.
fn fetch_one(
    command: &mut Command,
    remote: &str,
    remote_ref: &[u8],
    tracking: &[u8],
) -> Result<(), SyncError> {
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
        .arg(refspec(remote_ref, tracking)?);
    Ok(())
}

fn refspec(remote_ref: &[u8], tracking: &[u8]) -> Result<OsString, SyncError> {
    os_string(&[b"+", remote_ref, b":", tracking].concat()).ok_or(SyncError::UnsupportedUpstream)
}

fn config_overrides(command: &mut Command, values: impl IntoIterator<Item = (OsString, OsString)>) {
    let mut count = 0;
    for (index, (key, value)) in values.into_iter().enumerate() {
        command.env(format!("GIT_CONFIG_KEY_{index}"), key);
        command.env(format!("GIT_CONFIG_VALUE_{index}"), value);
        count += 1;
    }
    command.env("GIT_CONFIG_COUNT", count.to_string());
}

fn fetched_oid<'a>(output: &'a [u8], tracking: &[u8]) -> Option<&'a [u8]> {
    git_lines(output).find_map(|line| {
        let mut fields = line.splitn(5, |byte| *byte == b' ');
        let flag = fields.next()?;
        // A fast-forward has a space as its flag followed by a separator.
        if flag.is_empty() {
            fields.next();
        }
        let (_old, new, reference) = (fields.next()?, fields.next()?, fields.next()?);
        (matches!(flag, b"" | b"*" | b"=" | b"+") && reference == tracking).then_some(new)
    })
}

fn has_refspec_syntax(value: &[u8]) -> bool {
    value.iter().any(|byte| matches!(byte, b':' | b'*'))
}

fn short_name(branch: &[u8]) -> &[u8] {
    branch.strip_prefix(b"refs/heads/").unwrap_or(branch)
}

fn shown(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Reads the outcome of a push from its porcelain status and its messages.
fn push_result(finished: Finished) -> Result<(), SyncError> {
    if finished.hook_failed {
        return Err(SyncError::HookFailed {
            output: messages(&finished.output),
        });
    }
    if !finished.status.success() {
        let status = String::from_utf8_lossy(&finished.stdout);
        for line in status.lines().filter(|line| line.starts_with("!\t")) {
            let summary = line.split('\t').nth(2).unwrap_or_default();
            match summary {
                "[rejected] (non-fast-forward)" | "[rejected] (fetch first)" => {
                    return Err(SyncError::PushRejected);
                }
                "[rejected] (stale info)" => return Err(SyncError::ReviewedRemoteMoved),
                _ if summary.starts_with("[remote rejected]") => {
                    // The server's own words, without Git's prefix.
                    let mut output = finished
                        .stderr
                        .lines()
                        .filter_map(|line| line.strip_prefix("remote:"))
                        .map(|line| line.strip_prefix(' ').unwrap_or(line))
                        .collect::<Vec<_>>()
                        .join("\n");
                    if output.trim().is_empty() {
                        output = summary
                            .trim_start_matches("[remote rejected]")
                            .trim_matches([' ', '(', ')'])
                            .to_owned();
                    }
                    return Err(SyncError::RemoteRejected {
                        output: shown_output(&output),
                    });
                }
                _ => {}
            }
        }
    }
    transfer_result(finished, "push this branch").map(|_| ())
}

/// The standard output of a transfer that worked, or what went wrong.
pub(super) fn transfer_result(
    finished: Finished,
    step: &'static str,
) -> Result<Vec<u8>, SyncError> {
    if finished.status.success() {
        return Ok(finished.stdout);
    }
    if let Some(error) = classify_local(&finished.stderr) {
        return Err(error);
    }
    let stderr = finished.stderr.to_ascii_lowercase();
    let says = |messages: &[&str]| messages.iter().any(|message| stderr.contains(message));
    if says(&["couldn't find remote ref"]) {
        return Err(SyncError::UpstreamGone);
    }
    if says(&["host key verification failed"]) {
        return Err(SyncError::HostKeyVerification);
    }
    let output = messages(&finished.stderr);
    if says(&[
        "authentication failed",
        "permission denied (publickey",
        "could not read username",
        "could not read password",
        "terminal prompts disabled",
        "http 401",
        "http 403",
        "returned error: 401",
        "returned error: 403",
        "repository not found",
    ]) {
        return Err(SyncError::Authentication { output });
    }
    if says(&[
        "could not resolve host",
        "failed to connect",
        "connection refused",
        "connection timed out",
        "connection reset",
        "could not read from remote repository",
        "unable to access",
        "does not appear to be a git repository",
        "not a git repository",
        "the remote end hung up",
        "early eof",
    ]) {
        return Err(SyncError::Transport { output });
    }
    Err(SyncError::GitFailed { step, output })
}

/// What Git, a hook or the server said, without Git's closing remarks.
fn messages(output: &str) -> String {
    let kept: Vec<_> = output
        .lines()
        .filter(|line| {
            !(line.starts_with("error: failed to push some refs to")
                || line.starts_with("hint: ")
                || line.starts_with("To ")
                || *line == "Done")
        })
        .collect();
    shown_output(&kept.join("\n"))
}
