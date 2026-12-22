//! List, switch, create, check out, rename and delete branches, each on a click.
//!
//! Git decides whether local changes can travel along: `git switch` refuses
//! before it touches anything. Its one silent loss, overwriting ignored files,
//! is turned off. No action here gives a branch an upstream with another name.

use super::review::BASE_NAMES;
use super::write::{
    CheckoutState, CheckoutWrite, HeadState, WriteError, canonicalize, git_line, git_lines,
    object_id,
};
use super::{Git, Status, StatusEntry, parse_status};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt;
use std::fs;
use std::path::Path;
use std::thread;
use std::time::Instant;

/// The newest branches kept of each kind.
const BRANCH_LIMIT: usize = 1000;
const UNMERGED_LIMIT: usize = 20;
/// Longest text passed to Git as arguments. Windows allows 32 KB in total.
pub(super) const ARGUMENT_LIMIT: usize = 16_000;
const HEADS: &str = "refs/heads/";
const REMOTES: &str = "refs/remotes/";

/// What the user was looking at when they clicked. `branch` is the short name;
/// it is null on a detached HEAD, and `head` is null before the first commit.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Seen {
    pub head: Option<String>,
    pub branch: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchList {
    pub current: Option<String>,
    pub base: Option<String>,
    /// Newest commit first.
    pub local: Vec<LocalBranch>,
    pub remote: Vec<RemoteBranch>,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalBranch {
    pub name: String,
    pub oid: String,
    pub subject: String,
    /// Seconds since the Unix epoch.
    pub committed_at: i64,
    /// As Git shows it: `origin/main`.
    pub upstream: Option<String>,
    pub upstream_gone: bool,
    pub ahead: u64,
    pub behind: u64,
    /// The app's identity of the checkout at `checkout_path`. The core leaves
    /// it and `main` for the app to fill in.
    pub checkout_id: Option<String>,
    /// The folder that has this branch checked out.
    pub checkout_path: Option<String>,
    /// That folder is the repository's main one, not a linked worktree.
    pub main: bool,
}

/// A branch that exists on a remote only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteBranch {
    pub name: String,
    pub remote: String,
    pub oid: String,
    pub subject: String,
    pub committed_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CommitLine {
    pub oid: String,
    pub subject: String,
}

/// Everything needed to bring a deleted branch back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeletedBranch {
    pub name: String,
    pub oid: String,
    /// Its `branch.<name>.*` settings, such as the upstream.
    pub settings: Vec<(String, String)>,
}

/// Why a branch action did not happen. `Display` is the finished sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BranchError {
    Write(WriteError),
    /// Git would have to overwrite these uncommitted files. Setting them aside
    /// clears the way.
    Blocked {
        files: Vec<String>,
    },
    /// These commits would be on no branch and no remote anymore.
    Unmerged {
        name: String,
        commits: Vec<CommitLine>,
        more: bool,
    },
    Refused(String),
}

impl fmt::Display for BranchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Write(error) => error.fmt(f),
            Self::Blocked { files } => write!(
                f,
                "{} would be overwritten, so nothing changed. Commit your changes or set them aside first.",
                counted(files)
            ),
            Self::Unmerged { name, .. } => write!(
                f,
                "{name} has commits that are on no other branch and on no remote. Deleting it removes the last name they have."
            ),
            Self::Refused(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for BranchError {}

impl From<WriteError> for BranchError {
    fn from(error: WriteError) -> Self {
        Self::Write(error)
    }
}

type Result<T> = std::result::Result<T, BranchError>;

fn refused<T>(message: impl Into<String>) -> Result<T> {
    Err(BranchError::Refused(message.into()))
}

/// "a.txt", or "a.txt and 3 more files".
pub(super) fn counted(files: &[String]) -> String {
    match files {
        [] => "Some files".into(),
        [only] => only.clone(),
        [first, _] => format!("{first} and 1 more file"),
        [first, rest @ ..] => format!("{first} and {} more files", rest.len()),
    }
}

fn joined<T>(handle: thread::ScopedJoinHandle<T>) -> T {
    handle.join().expect("Git reader panicked")
}

/// The zero-separated fields of a line, if it has exactly as many.
fn fields<const N: usize>(line: &[u8]) -> Option<[String; N]> {
    let fields: Vec<String> = line.split(|byte| *byte == 0).map(lossy).collect();
    fields.try_into().ok()
}

struct Place {
    oid: String,
    checkout: Option<String>,
    /// `checkout` is a bare repository, where HEAD names the branch but no files
    /// belong to it.
    bare: bool,
}

impl Git {
    /// The checkout's state, if it is still what the user was looking at.
    pub fn seen_state(
        &self,
        cwd: &Path,
        seen: &Seen,
    ) -> std::result::Result<CheckoutState, WriteError> {
        let state = self.checkout_state(cwd)?;
        let branch = state
            .head
            .branch()
            .map(|name| lossy(name.strip_prefix(HEADS.as_bytes()).unwrap_or(name)));
        if state.head.oid() != seen.head.as_deref() || branch != seen.branch {
            return Err(WriteError::CheckoutChanged);
        }
        Ok(state)
    }

    /// Local branches and the remote branches without a local one of the same
    /// name. Ahead and behind compare each branch with its own upstream only.
    pub fn branches(&self, cwd: &Path) -> std::result::Result<BranchList, WriteError> {
        let started = Instant::now();
        let refs = |format: &str, names: &[&str]| {
            let format = format!("--format=%(refname)%00{format}");
            let args = ["for-each-ref", "--sort=-committerdate", &format];
            self.write_query(cwd, args.iter().chain(names), started)
                .map(Option::unwrap_or_default)
        };
        const COMMIT: &str = "%(objectname)%00%(contents:subject)%00%(committerdate:unix)";
        let (heads, tracking, remotes) = thread::scope(|scope| {
            let tracking =
                scope.spawn(|| refs(&format!("{COMMIT}%00%(symref)"), &["refs/remotes"]));
            let remotes = scope.spawn(|| self.write_query(cwd, ["remote"], started));
            let heads = refs(
                &format!("{COMMIT}%00%(worktreepath)%00%(HEAD)%00%(upstream)"),
                &["refs/heads"],
            );
            (heads, joined(tracking), joined(remotes))
        });
        let (heads, tracking) = (heads?, tracking?);
        let tips: HashMap<&[u8], &[u8]> = git_lines(&heads)
            .chain(git_lines(&tracking))
            .filter_map(|line| {
                let mut fields = line.split(|byte| *byte == 0);
                Some((fields.next()?, fields.next()?))
            })
            .collect();
        let mut list = BranchList {
            current: None,
            base: None,
            local: Vec::new(),
            remote: Vec::new(),
            truncated: false,
        };
        let mut apart = Vec::new();
        let mut bare = HashMap::new();
        for line in git_lines(&heads) {
            let Some([full, oid, subject, date, checkout, head, upstream]) = fields(line) else {
                continue;
            };
            let name = full.strip_prefix(HEADS).unwrap_or(&full).to_owned();
            if head == "*" {
                list.current = Some(name.clone());
            }
            let is_bare = !checkout.is_empty()
                && *bare
                    .entry(checkout.clone())
                    .or_insert_with(|| self.bare_place(&checkout));
            let known = |name: &str| name.starts_with(HEADS) || name.starts_with(REMOTES);
            let tip = tips.get(upstream.as_bytes());
            let upstream_gone = tip.is_none() && known(&upstream);
            if !upstream.is_empty() && !upstream_gone && tip != Some(&oid.as_bytes()) {
                apart.push((list.local.len(), full));
            }
            list.local.push(LocalBranch {
                name,
                oid,
                subject,
                committed_at: date.parse().unwrap_or_default(),
                upstream: (!upstream.is_empty()).then(|| {
                    upstream
                        .strip_prefix(REMOTES)
                        .or_else(|| upstream.strip_prefix(HEADS))
                        .unwrap_or(&upstream)
                        .to_owned()
                }),
                upstream_gone,
                ahead: 0,
                behind: 0,
                checkout_id: None,
                checkout_path: (!checkout.is_empty() && !is_bare).then(|| folder(&checkout)),
                main: false,
            });
        }
        // Counting takes Git far longer than everything above, so it is done
        // only for the branches whose tip differs from their upstream's.
        let names: Vec<&str> = apart.iter().map(|(_, name)| name.as_str()).collect();
        let counted = if names.is_empty() {
            Vec::new()
        } else if names.iter().map(|name| name.len() + 3).sum::<usize>() < ARGUMENT_LIMIT {
            refs("%(upstream:track,nobracket)", &names)?
        } else {
            refs("%(upstream:track,nobracket)", &["refs/heads"])?
        };
        let places: HashMap<&str, usize> = apart
            .iter()
            .map(|(index, name)| (name.as_str(), *index))
            .collect();
        for line in git_lines(&counted) {
            let Some([name, track]) = fields(line) else {
                continue;
            };
            let Some(index) = places.get(name.as_str()) else {
                continue;
            };
            let count = |word| {
                track
                    .split(", ")
                    .find_map(|part| part.strip_prefix(word)?.trim().parse().ok())
                    .unwrap_or(0)
            };
            let branch = &mut list.local[*index];
            branch.ahead = count("ahead ");
            branch.behind = count("behind ");
            branch.upstream_gone = track == "gone";
        }
        let mut default = None;
        let mut remote_refs = Vec::new();
        for line in git_lines(&tracking) {
            let Some([name, oid, subject, date, symref]) = fields(line) else {
                continue;
            };
            let name = name.strip_prefix(REMOTES).unwrap_or(&name).to_owned();
            if name == "origin/HEAD" {
                default = symref
                    .strip_prefix("refs/remotes/origin/")
                    .map(str::to_owned);
            }
            if symref.is_empty() {
                remote_refs.push((name, oid, subject, date.parse().unwrap_or_default()));
            }
        }
        if list.current.is_none() {
            // A branch without commits has no ref to list yet.
            list.current = self
                .write_query(cwd, ["symbolic-ref", "-q", "--short", "HEAD"], started)?
                .map(|name| lossy(git_line(&name)));
        }
        let local: HashSet<&str> = list
            .local
            .iter()
            .map(|branch| branch.name.as_str())
            .collect();
        let on_origin: HashSet<&str> = remote_refs
            .iter()
            .filter_map(|(name, ..)| name.strip_prefix("origin/"))
            .collect();
        list.base = default
            .into_iter()
            .chain(BASE_NAMES.map(str::to_owned))
            .find(|name| local.contains(name.as_str()) || on_origin.contains(name.as_str()));
        if !remote_refs.is_empty() {
            let mut remotes: Vec<String> = git_lines(&remotes?.unwrap_or_default())
                .map(lossy)
                .collect();
            // A remote's name may contain a slash: the longest match is it.
            remotes.sort_by_key(|name| std::cmp::Reverse(name.len()));
            let found = remote_refs
                .into_iter()
                .filter_map(|(full, oid, subject, committed_at)| {
                    let remote = remotes.iter().find(|remote| {
                        full.strip_prefix(remote.as_str())
                            .is_some_and(|rest| rest.starts_with('/'))
                    })?;
                    let name = full[remote.len() + 1..].to_owned();
                    (!local.contains(name.as_str())).then(|| RemoteBranch {
                        name,
                        remote: remote.clone(),
                        oid,
                        subject,
                        committed_at,
                    })
                })
                .collect();
            list.remote = found;
        }
        list.truncated = list.local.len() > BRANCH_LIMIT || list.remote.len() > BRANCH_LIMIT;
        // Whatever is left out, the branch in use and the base stay.
        let (current, base) = (list.current.clone(), list.base.clone());
        let mut index = 0;
        list.local.retain(|branch| {
            index += 1;
            index <= BRANCH_LIMIT
                || Some(&branch.name) == current.as_ref()
                || Some(&branch.name) == base.as_ref()
        });
        list.remote.truncate(BRANCH_LIMIT);
        Ok(list)
    }

    /// Switches to an existing local branch. Uncommitted files travel along.
    pub fn switch_branch(&self, expected: &CheckoutState, name: &str) -> Result<()> {
        let mut write = self.begin_write(expected, None)?;
        if expected.head.branch() == Some(full(name).as_bytes()) {
            return Ok(());
        }
        let place = self.place(&write, name)?.ok_or_else(|| missing(name))?;
        if let Some(path) = place.checkout
            && !place.bare
        {
            return refused(elsewhere(name, &path));
        }
        self.switch(&mut write, &["--no-guess", name], name, &place.oid)
    }

    /// Creates a branch at `start`, or at HEAD. With `switch_to`, the checkout
    /// moves onto it, from a detached HEAD or an unborn branch as well.
    pub fn create_branch(
        &self,
        expected: &CheckoutState,
        name: &str,
        start: Option<&str>,
        switch_to: bool,
    ) -> Result<()> {
        let mut write = self.begin_write(expected, None)?;
        require_name(&write, name, None)?;
        let start = start.map(|oid| commit(&write, oid)).transpose()?;
        let head = expected.head.oid();
        if switch_to {
            let mut args = vec!["--no-track", "--create", name];
            args.extend(start.as_deref());
            let target = start.as_deref().or(head).unwrap_or_default().to_owned();
            self.switch(&mut write, &args, name, &target)?;
        } else {
            let start = start.as_deref().or(head).ok_or(WriteError::UnbornBranch)?;
            write
                .run(["branch", "--no-track", "--", name, start])?
                .checked("create the branch")?;
        }
        // A branch of this name that was deleted earlier may have left its
        // upstream in the settings.
        if write
            .query(["config", "--get", &format!("branch.{name}.merge")])?
            .is_some()
        {
            write
                .run(["branch", "--unset-upstream", name])?
                .checked("disconnect the new branch from an old upstream")?;
        }
        Ok(())
    }

    /// Creates the local branch for a remote one and switches to it. Both have
    /// the same name, so a later push goes where the user expects.
    pub fn check_out_remote_branch(
        &self,
        expected: &CheckoutState,
        remote: &str,
        name: &str,
    ) -> Result<()> {
        let mut write = self.begin_write(expected, None)?;
        require_name(&write, name, None)?;
        let tracking = format!("{REMOTES}{remote}/{name}");
        let target = write
            .query([
                "rev-parse",
                "--verify",
                "-q",
                "--end-of-options",
                &format!("{tracking}^{{commit}}"),
            ])?
            .map(|oid| object_id(git_line(&oid)))
            .transpose()?;
        let Some(target) = target else {
            return refused(format!(
                "{remote}/{name} no longer exists here. Fetch and try again."
            ));
        };
        self.switch(
            &mut write,
            &["--create", name, "--track", &tracking],
            name,
            &target,
        )
    }

    /// Renames the current branch or one that no folder has checked out. Its
    /// upstream and other settings move along.
    pub fn rename_branch(
        &self,
        expected: &CheckoutState,
        name: &str,
        new_name: &str,
    ) -> Result<()> {
        let write = self.begin_write(expected, None)?;
        let current = expected.head.branch() == Some(full(name).as_bytes());
        match self.place(&write, name)? {
            Some(Place {
                checkout: Some(path),
                bare: false,
                ..
            }) if !current => return refused(elsewhere(name, &path)),
            None if !current => return Err(missing(name)),
            _ => {}
        }
        if name == new_name {
            return Ok(());
        }
        require_name(&write, new_name, Some(name))?;
        // On a file system without case, Git finds the branch itself under its
        // new spelling and needs to be told. The check above saw no other.
        let action = if name.to_lowercase() == new_name.to_lowercase() {
            "-M"
        } else {
            "-m"
        };
        write
            .run(["branch", action, "--", name, new_name])?
            .checked("rename the branch")?;
        Ok(())
    }

    /// Deletes a branch that no folder has checked out, if it is still at
    /// `expected_oid`. The result can bring it back.
    pub fn delete_branch(
        &self,
        cwd: &Path,
        name: &str,
        expected_oid: &str,
        even_if_unmerged: bool,
    ) -> Result<DeletedBranch> {
        let state = self.checkout_state(cwd)?;
        let write = self.begin_write(&state, None)?;
        if state.head.branch() == Some(full(name).as_bytes()) {
            return refused(format!(
                "{name} is the branch you are on. Switch to another one before you delete it."
            ));
        }
        let place = self.place(&write, name)?.ok_or_else(|| missing(name))?;
        if let Some(path) = place.checkout {
            return refused(elsewhere(name, &path));
        }
        if place.oid != expected_oid {
            return Err(moved(name));
        }
        if !even_if_unmerged {
            let (commits, more) = only_on(&write, name, &place.oid)?;
            if !commits.is_empty() {
                return Err(BranchError::Unmerged {
                    name: name.to_owned(),
                    commits,
                    more,
                });
            }
        }
        let settings = settings(&write, name)?;
        // Git looks at every worktree itself here, also at ones that rebase
        // this branch, but takes no expected commit. It reports what it
        // removed, so a commit made in between is noticed and put back.
        let output = write
            .run(["branch", "-D", "--", name])?
            .checked("delete the branch")?;
        let removed = lossy(&output.stdout);
        let removed = removed
            .rsplit_once("(was ")
            .and_then(|(_, rest)| rest.split_once(')'))
            .map_or("", |(oid, _)| oid);
        if removed.is_empty() || !expected_oid.starts_with(removed) {
            let latest = commit_at(&write, removed)?;
            restore(&write, name, &latest, &settings)?;
            return Err(moved(name));
        }
        Ok(DeletedBranch {
            name: name.to_owned(),
            oid: expected_oid.to_owned(),
            settings,
        })
    }

    /// Creates the branch again. It never moves one that exists.
    pub fn restore_branch(&self, cwd: &Path, branch: &DeletedBranch) -> Result<()> {
        let state = self.checkout_state(cwd)?;
        let write = self.begin_write(&state, None)?;
        require_name(&write, &branch.name, None)?;
        let oid = commit(&write, &branch.oid)?;
        restore(&write, &branch.name, &oid, &branch.settings)
    }

    /// Runs `git switch`. `target` is the commit it goes to, empty on an unborn
    /// branch.
    fn switch(
        &self,
        write: &mut CheckoutWrite,
        args: &[&str],
        name: &str,
        target: &str,
    ) -> Result<()> {
        if args.last().is_some_and(|name| name.starts_with('-')) {
            // A repository from elsewhere can hold such a name.
            return refused(format!(
                "Git would read the name {name} as an option. Rename the branch in a terminal first."
            ));
        }
        let before = write.state().head.clone();
        if let Some(head) = before.oid()
            && !target.is_empty()
        {
            let changed = self.changed(write.state(), head, target)?;
            self.paths_fit(write.state(), &changed.added)?;
        }
        // `git switch` overwrites ignored files, such as a local .env that the
        // other branch tracks, unless it is told not to.
        let output = write.run(
            [
                "-c",
                "submodule.recurse=false",
                "switch",
                "--no-overwrite-ignore",
            ]
            .into_iter()
            .chain(args.iter().copied()),
        )?;
        let kept: Vec<String> = output
            .output
            .lines()
            .filter_map(|line| line.split_once("unable to unlink old '"))
            .filter_map(|(_, rest)| rest.rsplit_once('\''))
            .map(|(path, _)| path.to_owned())
            .collect();
        let failure = output.checked("switch branches").err();
        // A failing post-checkout hook sets the exit code of a finished switch.
        let head = &write.refresh()?.head;
        if head.branch() == Some(full(name).as_bytes()) {
            if kept.is_empty() {
                return Ok(());
            }
            return refused(format!(
                "You are on {name} now, but another program has {} open, so the old content stayed and shows up as a change. Close that program, then discard the change.",
                counted(&kept)
            ));
        }
        match failure {
            Some(WriteError::LocalChanges) => Err(in_the_way(write, &before, target)?),
            Some(error) => Err(error.into()),
            None => Err(WriteError::CheckoutChanged.into()),
        }
    }

    fn place(&self, write: &CheckoutWrite, name: &str) -> Result<Option<Place>> {
        let full = full(name);
        let output = write
            .query([
                "for-each-ref",
                "--format=%(refname)%00%(objectname)%00%(worktreepath)",
                &full,
            ])?
            .unwrap_or_default();
        // The pattern also matches the branches below `name/`.
        for line in git_lines(&output) {
            let fields: Vec<_> = line.split(|byte| *byte == 0).collect();
            if let [found, oid, path] = fields.as_slice()
                && *found == full.as_bytes()
            {
                return Ok(Some(Place {
                    oid: object_id(oid)?,
                    checkout: (!path.is_empty()).then(|| folder(&lossy(path))),
                    bare: !path.is_empty() && self.bare_place(&lossy(path)),
                }));
            }
        }
        Ok(None)
    }

    /// Why a new branch cannot have this name, or None when it can.
    pub fn check_branch_name(&self, cwd: &Path, name: &str) -> Result<Option<String>> {
        let query = |args: &[&str]| self.write_query(cwd, args, Instant::now());
        name_problem(&query, name, None)
    }
}

type Query<'a> = &'a dyn Fn(&[&str]) -> std::result::Result<Option<Vec<u8>>, WriteError>;

fn name_problem(query: Query, name: &str, renamed: Option<&str>) -> Result<Option<String>> {
    if name.is_empty() {
        return Ok(Some("Enter a name for the branch.".into()));
    }
    let invalid = || {
        Ok(Some(format!(
            "Git does not allow the name \"{name}\". Use letters, digits, dots, dashes and slashes, without spaces."
        )))
    };
    if name.starts_with('-')
        || matches!(name, "HEAD" | "@")
        || name.contains(char::is_control)
        || query(&["check-ref-format", &full(name)])?.is_none()
    {
        return invalid();
    }
    // Branches are files. Windows has names that no file can have.
    if cfg!(windows)
        && name.split('/').any(|part| {
            let stem = part.split('.').next().unwrap_or_default().to_uppercase();
            part.ends_with('.')
                || part.contains(['"', '<', '>', '|'])
                || part.encode_utf16().count() > 200
                || reserved(&stem)
        })
    {
        return Ok(Some(format!(
            "Windows cannot store a branch named \"{name}\". Choose another name."
        )));
    }
    let known = query(&["for-each-ref", "--format=%(refname)", "refs/heads"])?.unwrap_or_default();
    let same = |left: &str, right: &str| {
        if cfg!(any(windows, target_os = "macos")) {
            left.to_lowercase() == right.to_lowercase()
        } else {
            left == right
        }
    };
    for other in git_lines(&known).map(lossy) {
        let Some(other) = other.strip_prefix(HEADS) else {
            continue;
        };
        if Some(other) == renamed {
            continue;
        }
        if same(other, name) {
            return Ok(Some(if other == name {
                format!("A branch named {other} already exists.")
            } else {
                format!("A branch named {other} already exists, and it differs only in case.")
            }));
        }
        let (ours, theirs): (Vec<_>, Vec<_>) =
            (name.split('/').collect(), other.split('/').collect());
        for (index, (ours_part, theirs_part)) in ours.iter().zip(&theirs).enumerate() {
            if !same(ours_part, theirs_part) {
                break;
            }
            if index + 1 == ours.len() || index + 1 == theirs.len() {
                return Ok(Some(format!(
                    "Git cannot have both {other} and {name}, because one name continues the other."
                )));
            }
            // Loose refs share one folder, so Git would change the spelling.
            if ours_part != theirs_part {
                return Ok(Some(format!(
                    "{other} already spells this folder \"{theirs_part}\". Use the same capital letters."
                )));
            }
        }
    }
    Ok(None)
}

/// Device names that Windows reserves in every folder. `stem` is upper case,
/// without an extension.
pub(super) fn reserved(stem: &str) -> bool {
    let stem = stem.trim_end();
    matches!(stem, "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        || stem
            .strip_prefix("COM")
            .or_else(|| stem.strip_prefix("LPT"))
            .is_some_and(|number| {
                matches!(
                    number,
                    "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            })
}

fn require_name(write: &CheckoutWrite, name: &str, renamed: Option<&str>) -> Result<()> {
    match name_problem(&|args| write.query(args), name, renamed)? {
        Some(problem) => Err(BranchError::Refused(problem)),
        None => Ok(()),
    }
}

/// Git refused to overwrite something. Finds out what, because Git's own list
/// is cut off and does not tell ignored files apart.
fn in_the_way(write: &CheckoutWrite, before: &HeadState, target: &str) -> Result<BranchError> {
    let changed = match before.oid() {
        Some(head) => write.query([
            "diff-tree",
            "-r",
            "-z",
            "--name-only",
            "--no-renames",
            head,
            target,
        ])?,
        None => write.query(["ls-tree", "-r", "-z", "--name-only", target])?,
    };
    let changed = names(&changed.unwrap_or_default());
    let root = &write.state().root;
    let mut dirty = BTreeSet::new();
    for entry in user_status(write)?.entries {
        if let StatusEntry::RenamedOrCopied { rename, .. } = &entry {
            dirty.insert(lossy(&rename.source));
        }
        dirty.insert(lossy(entry.path()));
    }
    let files = overlap(&dirty, &changed);
    if !files.is_empty() {
        return Ok(BranchError::Blocked { files });
    }
    let present: Vec<String> = changed
        .into_iter()
        .filter(|path| fs::symlink_metadata(root.join(path)).is_ok())
        .collect();
    let ignored = write.run_with_input(
        ["check-ignore", "-z", "--stdin"],
        Some(nul_list(present.iter())),
    )?;
    let ignored: Vec<String> = names(&ignored.stdout).into_iter().collect();
    if ignored.is_empty() {
        return Ok(WriteError::LocalChanges.into());
    }
    Ok(BranchError::Refused(format!(
        "The other branch has its own version of {}, which Git ignores here. Nothing changed. Move or rename your copy first, then try again.",
        counted(&ignored)
    )))
}

/// The status as Git itself sees it. The app's own background status runs no
/// filters, so right after a checkout it can take a clean Git LFS file for a
/// changed one. An action the user clicked may run them.
pub(super) fn user_status(write: &CheckoutWrite) -> std::result::Result<Status, WriteError> {
    const STEP: &str = "read the changes in this folder";
    let output = write
        .run([
            "status",
            "--porcelain=v2",
            "-z",
            "--untracked-files=all",
            "--ignore-submodules=dirty",
        ])?
        .checked(STEP)?;
    parse_status(&output.stdout).map_err(|_| WriteError::GitFailed {
        step: STEP,
        output: String::new(),
    })
}

/// The paths of `mine` that are also in `theirs`, or that hold or are held by
/// one of them, as a file `a` and `a/b` do.
pub(super) fn overlap(mine: &BTreeSet<String>, theirs: &BTreeSet<String>) -> Vec<String> {
    let parents = |path: &str, set: &BTreeSet<String>| {
        path.match_indices('/')
            .any(|(at, _)| set.contains(&path[..at]))
    };
    mine.iter()
        .filter(|path| {
            let path = path.trim_end_matches('/');
            theirs.contains(path)
                || parents(path, theirs)
                || theirs
                    .range(format!("{path}/")..)
                    .next()
                    .is_some_and(|other| other.starts_with(&format!("{path}/")))
        })
        .cloned()
        .collect()
}

/// Paths as Git reads them with `-z` or `--pathspec-file-nul`.
pub(super) fn nul_list(paths: impl Iterator<Item = impl AsRef<str>>) -> Vec<u8> {
    paths.fold(Vec::new(), |mut list, path| {
        list.extend_from_slice(path.as_ref().as_bytes());
        list.push(0);
        list
    })
}

pub(super) fn names(output: &[u8]) -> BTreeSet<String> {
    output
        .split(|byte| *byte == 0)
        .filter(|name| !name.is_empty())
        .map(lossy)
        .collect()
}

/// The commits that only `name` has among all branches and remote branches.
fn only_on(write: &CheckoutWrite, name: &str, oid: &str) -> Result<(Vec<CommitLine>, bool)> {
    let output = write
        .query([
            "log",
            "--no-show-signature",
            "-z",
            "--format=%H%x00%s",
            &format!("--max-count={}", UNMERGED_LIMIT + 1),
            oid,
            "--not",
            &format!("--exclude={name}"),
            "--branches",
            "--remotes",
            "--",
        ])?
        .unwrap_or_default();
    let fields: Vec<_> = output.split(|byte| *byte == 0).collect();
    let mut commits: Vec<_> = fields
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| CommitLine {
            oid: lossy(pair[0]),
            subject: lossy(pair[1]),
        })
        .collect();
    let more = commits.len() > UNMERGED_LIMIT;
    commits.truncate(UNMERGED_LIMIT);
    Ok((commits, more))
}

fn settings(write: &CheckoutWrite, name: &str) -> Result<Vec<(String, String)>> {
    let output = write
        .query(["config", "--local", "-z", "--get-regexp", r"^branch\."])?
        .unwrap_or_default();
    let prefix = format!("branch.{name}.");
    Ok(output
        .split(|byte| *byte == 0)
        .map(lossy)
        .filter_map(|record| {
            let (key, value) = record.split_once('\n')?;
            let setting = key.strip_prefix(&prefix)?;
            (!setting.contains('.')).then(|| (key.to_owned(), value.to_owned()))
        })
        .collect())
}

fn restore(
    write: &CheckoutWrite,
    name: &str,
    oid: &str,
    settings: &[(String, String)],
) -> Result<()> {
    write
        .run(["branch", "--no-track", "--", name, oid])?
        .checked("restore the branch")?;
    for (key, value) in settings {
        write
            .run(["config", "--local", "--add", key, value])?
            .checked("restore the branch's settings")?;
    }
    Ok(())
}

/// Accepts a full commit ID of this repository only.
fn commit(write: &CheckoutWrite, oid: &str) -> Result<String> {
    let valid = matches!(oid.len(), 40 | 64) && oid.bytes().all(|byte| byte.is_ascii_hexdigit());
    if !valid {
        return refused("This commit is not in the repository anymore. Refresh and try again.");
    }
    commit_at(write, oid)
}

fn commit_at(write: &CheckoutWrite, revision: &str) -> Result<String> {
    let found = write
        .query([
            "rev-parse",
            "--verify",
            "-q",
            "--end-of-options",
            &format!("{revision}^{{commit}}"),
        ])
        .ok()
        .flatten();
    match found {
        Some(oid) => Ok(object_id(git_line(&oid))?),
        None => refused("This commit is not in the repository anymore. Refresh and try again."),
    }
}

fn full(name: &str) -> String {
    format!("{HEADS}{name}")
}

fn missing(name: &str) -> BranchError {
    BranchError::Refused(format!(
        "There is no branch named {name} anymore. Refresh the list and try again."
    ))
}

fn moved(name: &str) -> BranchError {
    BranchError::Refused(format!(
        "{name} got new commits since you looked, so it was not deleted. Refresh the list and try again."
    ))
}

fn elsewhere(name: &str, path: &str) -> String {
    if Path::new(path).exists() {
        format!("{name} is checked out in {path}. Work on it there, or switch that folder first.")
    } else {
        format!(
            "{name} is still registered to a worktree folder that is gone: {path}. Clean up that worktree first."
        )
    }
}

/// A path from Git as Windows shows it.
pub(super) fn folder(path: &str) -> String {
    let known = canonicalize(Path::new(path)).ok();
    match known.as_deref() {
        Some(path) => super::write::shown_path(path),
        None if cfg!(windows) => path.replace('/', "\\"),
        None => path.to_owned(),
    }
}

pub(super) fn lossy(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}
