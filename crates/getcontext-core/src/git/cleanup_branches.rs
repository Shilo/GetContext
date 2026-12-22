//! Local branch cleanup. Only a direct, idle ref whose entire recorded history
//! is reachable from one local primary branch can leave the checkout.
use super::{Git, background_command, run_bounded, sync::try_lock_repo_write};
use crate::repositories::{self, CheckoutIdentity, Repository};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{Read, Write};
use std::path::Path;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const CHANGED: &str = "The branch or checkout changed. Scan again.";
const UNKNOWN: &str = "Git could not verify the local branch history.";
const BUSY: &str = "A checkout is unavailable or a Git operation is in progress.";
const CONFIG: &str = "This branch has Git settings or another Git reference depends on it.";
const LOCK: &str = "Git is using this branch. Try again later.";
const LOG_REMAINS: &str = "Git removed the branch name but its reflog remains. Keep the log. Review the project before recreating the branch at the saved commit.";
const REF_REMAINS: &str = "The branch still exists but its reflog is missing. Keep the branch and check its history before retrying.";
const NOT_CONFIRMED: &str =
    "Git could not confirm the branch name and its reflog. Check the project before trying again.";
const LOG_LIMIT: u64 = 4 * 1024 * 1024;
const INTERRUPTED: &str = "The local branch check was interrupted.";
const DAY: u64 = 24 * 60 * 60;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct BranchItem {
    pub name: String,
    pub oid: String,
    pub base: Option<String>,
    pub eligible: bool,
    pub reason: String,
    pub updated_secs: Option<u64>,
    proof: Proof,
}

impl BranchItem {
    pub fn belongs_to(&self, checkout: &CheckoutIdentity) -> bool {
        &self.proof.checkout == checkout
    }
}

// Persist only names, paths, hashes and timestamps. Never save reflog text.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
struct Proof {
    checkout: CheckoutIdentity,
    repository_id: (u64, [u8; 16]),
    registrations: u64,
    base_oid: Option<String>,
    log_hash: Option<u64>,
}

struct Local {
    name: String,
    oid: String,
    committed: Option<u64>,
    direct: bool,
}

struct Snapshot {
    repo: Repository,
    branches: Vec<Local>,
    base: Option<usize>,
    configured: HashSet<String>,
    switches: HashMap<String, u64>,
    blocked: Option<&'static str>,
}

fn valid_oid(oid: &str) -> bool {
    matches!(oid.len(), 40 | 64)
        && oid
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        && oid.bytes().any(|b| b != b'0')
}

fn protected(name: &str) -> bool {
    matches!(
        name.split('/')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str(),
        "main"
            | "master"
            | "trunk"
            | "dev"
            | "develop"
            | "development"
            | "devel"
            | "release"
            | "releases"
            | "archive"
            | "gh-pages"
            | "head"
            | "prod"
            | "production"
            | "staging"
            | "stable"
            | "default"
            | "backup"
    )
}

// Narrower than check-ref-format. These names also become relative paths on
// Windows and single fields in the update-ref protocol (including on restore).
fn safe_name(name: &str) -> bool {
    name.len() <= 512
        && !name.starts_with('-')
        && !name.contains("..")
        && name.split('/').all(|part| {
            !part.is_empty()
                && !part.starts_with('.')
                && !part.ends_with('.')
                && !part.to_ascii_lowercase().ends_with(".lock")
                && part
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
                && !matches!(
                    part.split('.')
                        .next()
                        .unwrap_or("")
                        .to_ascii_uppercase()
                        .as_bytes(),
                    b"CON"
                        | b"PRN"
                        | b"AUX"
                        | b"NUL"
                        | [b'C', b'O', b'M', b'0'..=b'9']
                        | [b'L', b'P', b'T', b'0'..=b'9']
                )
        })
}

// Keep the common directory open through publication. Paths alone allow a
// replacement repository at the old location to inherit the original proof.
fn repository(dir: &Path) -> Result<(fs::File, (u64, [u8; 16])), &'static str> {
    #[cfg(windows)]
    {
        use crate::artifact_removal::{identity, verify_type};
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::*;
        let file = fs::File::options()
            .read(true)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(dir)
            .map_err(|_| BUSY)?;
        verify_type(&file, true).map_err(|_| BUSY)?;
        let id = identity(&file).map_err(|_| BUSY)?;
        Ok((file, (id.volume_serial, id.file_id)))
    }
    #[cfg(not(windows))]
    {
        use std::os::unix::fs::MetadataExt;
        let file = fs::File::open(dir).map_err(|_| BUSY)?;
        let info = file.metadata().map_err(|_| BUSY)?;
        Ok((file, (info.dev(), u128::from(info.ino()).to_be_bytes())))
    }
}

fn command(git: &Git, root: &Path) -> std::process::Command {
    let mut cmd = background_command(git.executable(), root);
    cmd.args([
        "--no-replace-objects",
        "-c",
        "core.commitGraph=false",
        "-c",
        "core.hooksPath=/dev/null",
        "-c",
        "hook.reference-transaction.enabled=false",
    ]);
    cmd
}

// Private, fixed queries only. Ref names from the repository never become
// revision expressions. A warning (e.g. an omitted broken ref) fails closed.
fn query(git: &Git, root: &Path, args: &[&str], input: Option<Vec<u8>>) -> Result<String, String> {
    let output = run_bounded(
        command(git, root).args(args),
        args[0],
        Instant::now(),
        super::DEFAULT_READ_LIMIT,
        input,
    )
    .map_err(|_| UNKNOWN)?;
    let absent = args[0] == "config" && output.status.code() == Some(1) && output.stdout.is_empty();
    if !output.stderr.is_empty() || !(output.status.success() || absent) {
        return Err(UNKNOWN.into());
    }
    String::from_utf8(output.stdout).map_err(|_| UNKNOWN.into())
}

fn exists(path: &Path) -> Result<bool, &'static str> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => {
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                if metadata.file_attributes() & 0x400 != 0 {
                    return Err(BUSY);
                }
            }
            if metadata.is_symlink() {
                return Err(BUSY);
            }
            Ok(true)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(_) => Err(BUSY),
    }
}

#[cfg(windows)]
fn check_entry(path: &Path, directory: bool, deleting: bool) -> Result<(), &'static str> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::*;
    let mut options = fs::File::options();
    options
        .read(true)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT);
    if deleting {
        // Only on confirmed writes. Check sharing and permissions without
        // setting any disposition or changing the permissions on the file.
        options.access_mode(FILE_READ_ATTRIBUTES | FILE_READ_DATA | DELETE);
    }
    let file = options.open(path).map_err(|_| LOCK)?;
    if file.metadata().map_err(|_| BUSY)?.permissions().readonly() {
        return Err(BUSY);
    }
    crate::artifact_removal::verify_git_entry(&file, directory).map_err(|_| BUSY)
}

fn regular_path(root: &Path, relative: &str) -> Result<bool, &'static str> {
    let mut path = root.to_owned();
    let mut parts = relative.split('/').peekable();
    while let Some(part) = parts.next() {
        path.push(part);
        if !exists(&path)? {
            return Ok(false);
        }
        #[cfg(windows)]
        if parts.peek().is_some() {
            // The files backend prunes empty subfolders of both namespaces.
            // Check these even for a packed ref or a missing loose file.
            if ["refs/heads", "logs/refs/heads"].iter().any(|base| {
                path.strip_prefix(root.join(base))
                    .is_ok_and(|suffix| !suffix.as_os_str().is_empty())
            }) {
                check_entry(&path, true, false)?;
            }
        }
    }
    if !path.is_file() {
        return Err(BUSY);
    }
    #[cfg(windows)]
    check_entry(&path, false, false)?;
    Ok(true)
}

fn read_log(dir: &Path, relative: &str) -> Result<String, &'static str> {
    if !regular_path(dir, relative)? {
        return Err(UNKNOWN);
    }
    let mut log = String::new();
    fs::File::open(dir.join(relative))
        .map_err(|_| UNKNOWN)?
        .take(LOG_LIMIT + 1)
        .read_to_string(&mut log)
        .map_err(|_| UNKNOWN)?;
    if log.len() > LOG_LIMIT as usize || !log.ends_with('\n') {
        return Err(UNKNOWN);
    }
    Ok(log)
}

fn log_entry(line: &str) -> Result<(&str, &str, u64, &str), &'static str> {
    let (header, message) = line.split_once('\t').unwrap_or((line, ""));
    let (old, rest) = header.split_once(' ').ok_or(UNKNOWN)?;
    let (new, author) = rest.split_once(' ').ok_or(UNKNOWN)?;
    let date = author
        .rsplit(' ')
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or(UNKNOWN)?;
    Ok((old, new, date, message))
}

fn idle(
    repo: &Repository,
    switches: &mut HashMap<String, u64>,
    prepared: bool,
    interrupted: &dyn Fn() -> bool,
) -> Result<(), &'static str> {
    let common = &repo.selected.common_dir;
    regular_path(common, "packed-refs")?;
    let admins = common.join("worktrees");
    let mut count = 1;
    if exists(&admins)? {
        for entry in fs::read_dir(admins).map_err(|_| BUSY)? {
            let path = entry.map_err(|_| BUSY)?.path();
            if !exists(&path)?
                || !repo
                    .worktrees
                    .iter()
                    .any(|w| w.git_dir.as_ref() == Some(&path))
            {
                return Err(BUSY);
            }
            count += 1;
        }
    }
    if count != repo.worktrees.len() {
        return Err(BUSY);
    }
    for tree in &repo.worktrees {
        if interrupted() {
            return Err(INTERRUPTED);
        }
        if !tree.available() || tree.locked {
            return Err(BUSY);
        }
        let dir = tree.git_dir.as_ref().ok_or(BUSY)?;
        // for-each-ref sees only the selected checkout's private namespaces.
        // In the files backend, an entry in any sibling can be an alias for
        // a branch. Require these directories to be absent or verifiably empty.
        let refs = dir.join("refs");
        if exists(&refs)? {
            for name in ["worktree", "bisect", "rewritten"] {
                let path = refs.join(name);
                if exists(&path)? && fs::read_dir(path).map_err(|_| BUSY)?.next().is_some() {
                    return Err(BUSY);
                }
            }
        }
        for marker in [
            "locked",
            "index.lock",
            "HEAD.lock",
            "ORIG_HEAD.lock",
            "config.worktree.lock",
            "packed-refs.lock",
            "config.lock",
            "shallow.lock",
            "shallow",
            "info/grafts",
            "MERGE_HEAD",
            "REBASE_HEAD",
            "CHERRY_PICK_HEAD",
            "REVERT_HEAD",
            "BISECT_START",
            "BISECT_LOG",
            "rebase-merge",
            "rebase-apply",
            "sequencer",
            "MERGE_AUTOSTASH",
        ] {
            // Git's prepared update of the primary ref can hold both locks.
            if prepared && dir == common && matches!(marker, "HEAD.lock" | "packed-refs.lock") {
                continue;
            }
            if exists(&dir.join(marker))? {
                return Err(BUSY);
            }
        }
        let head = tree.head.as_deref().filter(|s| valid_oid(s)).ok_or(BUSY)?;
        let expected = match &tree.branch {
            Some(name) => format!("ref: refs/heads/{name}"),
            None if tree.detached => head.to_owned(),
            _ => return Err(BUSY),
        };
        if read_log(dir, "HEAD")?.trim_end() != expected {
            return Err(BUSY);
        }
        for line in read_log(dir, "logs/HEAD")?.lines() {
            let (_, _, time, msg) = log_entry(line)?;
            if let Some(change) = msg.strip_prefix("checkout: moving from ") {
                let (from, to) = change.split_once(" to ").ok_or(UNKNOWN)?;
                for name in [from, to] {
                    let slot = switches
                        .entry(name.trim_start_matches("refs/heads/").to_ascii_lowercase())
                        .or_default();
                    *slot = (*slot).max(time);
                }
            }
        }
    }
    Ok(())
}

fn snapshot(git: &Git, root: &Path, interrupted: &dyn Fn() -> bool) -> Result<Snapshot, String> {
    if interrupted() {
        return Err(INTERRUPTED.into());
    }
    let common = crate::cleanup::preflight::checkout(root)?;
    git.check_old_partial_clone(root, Instant::now())
        .map_err(|_| UNKNOWN)?;
    let repo = repositories::inspect(root, |cwd, args| {
        if interrupted() {
            return Err(INTERRUPTED);
        }
        git.read(cwd, args).map_err(|_| BUSY)
    })
    .map_err(|_| BUSY)?;
    if repo.selected.common_dir != common {
        return Err(CHANGED.into());
    }
    let mut branches = Vec::new();
    let mut configured = HashSet::new();
    let mut defaults = HashSet::new();
    let mut switches = HashMap::new();
    let mut blocked = idle(&repo, &mut switches, false, interrupted).err();
    if interrupted() {
        return Err(INTERRUPTED.into());
    }
    let refs = query(
        git,
        root,
        &[
            "for-each-ref",
            "--format=%(refname)%09%(objectname)%09%(symref)%09%(committerdate:unix)%09%(objecttype)",
            // A tag or a custom ref may also be an alias for a local branch.
            "refs/",
        ],
        None,
    )?;
    for line in refs.lines() {
        if interrupted() {
            return Err(INTERRUPTED.into());
        }
        let fields: Vec<_> = line.split('\t').collect();
        let [reference, oid, target, timestamp, kind] = fields[..] else {
            return Err(UNKNOWN.into());
        };
        if !valid_oid(oid) {
            return Err(UNKNOWN.into());
        }
        if let Some(name) = target.strip_prefix("refs/heads/") {
            configured.insert(name.to_ascii_lowercase());
        }
        if let Some(name) = reference.strip_prefix("refs/heads/") {
            branches.push(Local {
                name: name.to_owned(),
                oid: oid.to_owned(),
                committed: timestamp.parse().ok(),
                direct: target.is_empty() && kind == "commit",
            });
        } else if reference.starts_with("refs/remotes/")
            && let Some(remote) = reference.strip_suffix("/HEAD")
        {
            defaults.insert(
                target
                    .strip_prefix(&format!("{remote}/"))
                    .unwrap_or("")
                    .to_owned(),
            );
        }
    }
    let mut primaries = branches.iter().enumerate().filter(|(_, b)| {
        matches!(
            b.name.to_ascii_lowercase().as_str(),
            "main" | "master" | "trunk"
        )
    });
    let base = primaries
        .next()
        .filter(|(_, b)| {
            b.direct
                && matches!(b.name.as_str(), "main" | "master" | "trunk")
                && defaults.iter().all(|d| d == &b.name)
                && primaries.next().is_none()
        })
        .map(|(i, _)| i);
    let keys = git
        .config_names(
            root,
            Instant::now(),
            r"^branch\..*\.|^extensions\.(refstorage|worktreeconfig)$|^includeif\.onbranch:",
        )
        .map_err(|_| UNKNOWN)?;
    for key in std::str::from_utf8(&keys)
        .map_err(|_| UNKNOWN)?
        .split_terminator('\0')
    {
        if let Some((branch, _)) = key.strip_prefix("branch.").and_then(|s| s.rsplit_once('.')) {
            configured.insert(branch.to_ascii_lowercase());
        } else {
            blocked = Some("This repository uses settings that need manual review.");
        }
    }
    if interrupted() {
        return Err(INTERRUPTED.into());
    }
    let dependencies = query(
        git,
        root,
        &[
            "config",
            "--includes",
            "--null",
            "--get-regexp",
            r"^branch\..*\.merge$",
        ],
        None,
    )?;
    for pair in dependencies.split_terminator('\0') {
        let (_, value) = pair.split_once('\n').ok_or(UNKNOWN)?;
        if let Some(name) = value.strip_prefix("refs/heads/") {
            configured.insert(name.to_ascii_lowercase());
        }
    }
    for tree in &repo.worktrees {
        if let Some(name) = &tree.branch
            && !branches
                .iter()
                .any(|b| b.direct && b.name == *name && Some(&b.oid) == tree.head.as_ref())
        {
            blocked = Some(BUSY);
        }
    }
    Ok(Snapshot {
        repo,
        branches,
        base,
        configured,
        switches,
        blocked,
    })
}

impl Snapshot {
    fn check(&self, name: &str) -> Result<(), &'static str> {
        if !safe_name(name) || protected(name) {
            return Err("This branch name is protected.");
        }
        if self.repo.worktrees.iter().any(|w| {
            w.branch
                .as_deref()
                .is_some_and(|n| n.eq_ignore_ascii_case(name))
        }) {
            return Err("Checked out in a worktree.");
        }
        if let Some(reason) = self.blocked {
            return Err(reason);
        }
        if self.configured.contains(&name.to_ascii_lowercase()) {
            return Err(CONFIG);
        }
        let common = &self.repo.selected.common_dir;
        let base = self
            .base
            .ok_or("Could not identify one local primary branch.")?;
        for branch in [name, &self.branches[base].name] {
            for prefix in ["refs/heads", "logs/refs/heads"] {
                if regular_path(common, &format!("{prefix}/{branch}.lock"))? {
                    return Err(LOCK);
                }
                regular_path(common, &format!("{prefix}/{branch}"))?;
            }
        }
        Ok(())
    }

    fn prove(
        &self,
        git: &Git,
        branch: &Local,
        item: &mut BranchItem,
        merged: &HashSet<String>,
        interrupted: &dyn Fn() -> bool,
    ) -> Result<(), &'static str> {
        self.check(&branch.name)?;
        if !branch.direct {
            return Err("This is not a direct local branch.");
        }
        let mut latest = branch.committed.ok_or(UNKNOWN)?;
        let base_oid = item.proof.base_oid.as_deref().ok_or(UNKNOWN)?;
        if !merged.contains(&branch.oid) {
            return Err("The local primary branch does not contain this tip.");
        }
        let log = read_log(
            &self.repo.selected.common_dir,
            &format!("logs/refs/heads/{}", branch.name),
        )?;
        let mut prior = HashSet::new();
        let mut previous = None;
        for line in log.lines() {
            if interrupted() {
                return Err(INTERRUPTED);
            }
            let (old, new, date, _) = log_entry(line)?;
            if old.len() != branch.oid.len()
                || new.len() != old.len()
                || !valid_oid(new)
                || previous.is_some_and(|p| p != old)
            {
                return Err(UNKNOWN);
            }
            if !old.bytes().all(|b| b == b'0') && !merged.contains(old) {
                if !valid_oid(old) {
                    return Err(UNKNOWN);
                }
                prior.insert(old);
            }
            previous = Some(new);
            latest = latest.max(date);
        }
        if previous != Some(branch.oid.as_str()) {
            return Err(UNKNOWN);
        }
        latest = latest.max(
            self.switches
                .get(&branch.name.to_ascii_lowercase())
                .copied()
                .unwrap_or_default(),
        );
        item.updated_secs = Some(latest);
        if SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| UNKNOWN)?
            .as_secs()
            .saturating_sub(latest)
            < DAY
        {
            return Err("Used in the last 24 hours.");
        }
        // update-ref deletes the branch log. Even a reset or amended-away
        // commit retained only there must be proved reachable before removal.
        if !prior.is_empty() {
            if interrupted() {
                return Err(INTERRUPTED);
            }
            let mut revisions = format!("^{base_oid}\n");
            let start = revisions.len();
            for oid in prior {
                revisions.push_str(oid);
                revisions.push('\n');
            }
            if !super::cleanup_commits(
                &mut command(git, &self.repo.selected.root),
                Instant::now(),
                &revisions.as_bytes()[start..],
            ) {
                return Err(UNKNOWN);
            }
            if interrupted() {
                return Err(INTERRUPTED);
            }
            if !query(
                git,
                &self.repo.selected.root,
                &["rev-list", "--max-count=1", "--stdin"],
                Some(revisions.into_bytes()),
            )
            .map_err(|_| UNKNOWN)?
            .is_empty()
            {
                return Err("An earlier branch tip is outside the primary branch.");
            }
        }
        item.proof.log_hash = Some(fingerprint(&log));
        Ok(())
    }
}

fn fingerprint<T: std::hash::Hash>(value: T) -> u64 {
    use std::hash::{DefaultHasher, Hasher};
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

pub fn inventory(git: &Git, root: &Path) -> Result<Vec<BranchItem>, String> {
    inventory_while(git, root, usize::MAX, || false)
}

/// One shared deadline for the entire pass, including the potentially
/// expensive reachability queries for previous tips of individual branches.
pub fn inventory_while(
    git: &Git,
    root: &Path,
    remaining: usize,
    interrupted: impl Fn() -> bool,
) -> Result<Vec<BranchItem>, String> {
    let state = snapshot(git, root, &interrupted)?;
    if state.branches.len() > remaining {
        return Err(
            "The remaining branch limit is too small for this project. Its branches were skipped."
                .into(),
        );
    }
    items(git, &state, None, &interrupted)
}

fn items(
    git: &Git,
    state: &Snapshot,
    only: Option<&str>,
    interrupted: &dyn Fn() -> bool,
) -> Result<Vec<BranchItem>, String> {
    if interrupted() {
        return Err(INTERRUPTED.into());
    }
    let (_, repository_id) = repository(&state.repo.selected.common_dir)?;
    let registrations = fingerprint(
        state
            .repo
            .worktrees
            .iter()
            .map(|w| (&w.path, &w.git_dir, &w.head, &w.branch))
            .collect::<Vec<_>>(),
    );
    let base = state.base.map(|i| &state.branches[i]);
    let mut merged = HashSet::new();
    if let Some(base) = base
        && state.blocked.is_none()
    {
        let rows = query(
            git,
            &state.repo.selected.root,
            &[
                "for-each-ref",
                &format!("--merged={}", base.oid),
                "--format=%(objectname)",
                "refs/heads/",
            ],
            None,
        )?;
        merged.extend(rows.lines().map(str::to_owned));
    }
    let mut names = HashSet::new();
    let mut collisions = HashSet::new();
    for b in &state.branches {
        if !names.insert(b.name.to_lowercase()) {
            collisions.insert(b.name.to_lowercase());
        }
    }
    state
        .branches
        .iter()
        .filter(|branch| only.is_none_or(|name| branch.name == name))
        .map(|branch| {
            if interrupted() {
                return Err(INTERRUPTED.into());
            }
            let mut item = BranchItem {
                name: branch.name.clone(),
                oid: branch.oid.clone(),
                base: base.map(|b| b.name.clone()),
                eligible: false,
                reason: String::new(),
                updated_secs: branch.committed,
                proof: Proof {
                    checkout: state.repo.selected.clone(),
                    repository_id,
                    registrations,
                    base_oid: base.map(|b| b.oid.clone()),
                    log_hash: None,
                },
            };
            item.reason = if collisions.contains(&branch.name.to_lowercase()) {
                "Multiple branches use this name.".into()
            } else {
                match state.prove(git, branch, &mut item, &merged, interrupted) {
                    Err(reason) => reason.into(),
                    Ok(()) => {
                        item.eligible = true;
                        format!(
                            "Merged into {}. No checkout uses this branch.",
                            item.base.as_deref().unwrap()
                        )
                    }
                }
            };
            if interrupted() {
                return Err(INTERRUPTED.into());
            }
            Ok(item)
        })
        .collect()
}

#[derive(Debug)]
pub struct RemovalError {
    pub message: String,
    pub unconfirmed: bool,
    pub partial: bool,
}

pub fn remove(git: &Git, item: &BranchItem) -> Result<(), RemovalError> {
    let mut sent = false;
    mutate(git, item, false, &mut sent).map_err(|message| RemovalError {
        partial: matches!(message.as_str(), LOG_REMAINS | REF_REMAINS),
        message,
        // Never offer to recreate a branch on a rejected precondition.
        // A commit request without an acknowledgement may have succeeded.
        unconfirmed: sent,
    })
}

pub fn restore(git: &Git, item: &BranchItem) -> Result<(), String> {
    mutate(git, item, true, &mut false)
}

fn mutate(git: &Git, item: &BranchItem, restoring: bool, sent: &mut bool) -> Result<(), String> {
    let checkout = &item.proof.checkout;
    let root = &checkout.root;
    let base = item.base.as_deref().ok_or(CHANGED)?;
    let base_oid = item.proof.base_oid.as_deref().ok_or(CHANGED)?;
    if !item.eligible
        || item.proof.log_hash.is_none()
        || !root.is_absolute()
        || checkout.bare
        || !checkout.common_dir.is_absolute()
        || !checkout.git_dir.is_absolute()
        || !valid_oid(&item.oid)
        || !valid_oid(base_oid)
        || base_oid.len() != item.oid.len()
        || !safe_name(&item.name)
        || protected(&item.name)
        || !matches!(base, "main" | "master" | "trunk")
    {
        return Err(CHANGED.into());
    }
    let _write = try_lock_repo_write(&checkout.common_dir).map_err(|_| LOCK)?;
    let (_pin, id) = repository(&checkout.common_dir)?;
    if id != item.proof.repository_id {
        return Err(CHANGED.into());
    }
    let state = snapshot(git, root, &|| false)?;
    if &state.repo.selected != checkout {
        return Err(CHANGED.into());
    }
    state.check(&item.name)?;
    let current_base = &state.branches[state.base.ok_or(CHANGED)?];
    if current_base.name != base
        || current_base.oid.len() != item.oid.len()
        || (!restoring && current_base.oid != base_oid)
    {
        return Err(CHANGED.into());
    }
    // Pin the existing worktrees' HEADs through the transaction on Windows.
    // update-ref alone would happily remove the branch of a linked checkout.
    let mut pins = Vec::new();
    let mut pin = |path| -> Result<(), &'static str> {
        let mut options = fs::OpenOptions::new();
        options.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.share_mode(windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ);
        }
        pins.push(options.open(path).map_err(|_| BUSY)?);
        Ok(())
    };
    pin(checkout.common_dir.join("config"))?;
    for tree in &state.repo.worktrees {
        pin(tree.git_dir.as_ref().ok_or(BUSY)?.join("HEAD"))?;
    }
    let fresh = snapshot(git, root, &|| false)?;
    if fresh.repo != state.repo {
        return Err(CHANGED.into());
    }
    fresh.check(&item.name)?;
    let reference = format!("refs/heads/{}", item.name);
    let action = if restoring {
        if fresh
            .branches
            .iter()
            .any(|b| b.name.eq_ignore_ascii_case(&item.name))
            || regular_path(&checkout.common_dir, &reference)?
            || regular_path(&checkout.common_dir, &format!("logs/{reference}"))?
        {
            return Err("The branch name is already in use.".into());
        }
        if query(git, root, &["cat-file", "-t", &item.oid], None)?.trim_end() != "commit"
            || !query(
                git,
                root,
                &[
                    "rev-list",
                    "--max-count=1",
                    &item.oid,
                    &format!("^{}", current_base.oid),
                    "--",
                ],
                None,
            )?
            .is_empty()
        {
            return Err("The saved commit is no longer available on the primary branch.".into());
        }
        format!("create {reference} {}", item.oid)
    } else {
        if !items(git, &fresh, Some(&item.name), &|| false)?.contains(item) {
            return Err(CHANGED.into());
        }
        format!("delete {reference} {}", item.oid)
    };
    let input = format!(
        "start\nverify refs/heads/{base} {}\n{action}\nprepare\n",
        current_base.oid
    );
    let common = &checkout.common_dir;
    let mut cmd = command(git, common);
    cmd.args(["--git-dir=.", "update-ref", "--no-deref", "--stdin"]);
    if restoring {
        cmd.args(["--create-reflog", "-m", "Restore local branch"]);
    }
    let result = transaction(&mut cmd, &input, sent, || {
        let mut switches = HashMap::new();
        idle(&state.repo, &mut switches, true, &|| false)?;
        if switches != state.switches {
            return Err(CHANGED);
        }
        // An OID comparison alone misses a same-tip symbolic substitution
        // and an away-and-back update that added a unique reflog entry.
        for (path, oid) in [
            (&format!("refs/heads/{base}"), &current_base.oid),
            (&reference, &item.oid),
        ] {
            if regular_path(common, path)? && read_log(common, path)?.trim_end() != oid {
                return Err(CHANGED);
            }
        }
        let log = format!("logs/{reference}");
        if restoring {
            if regular_path(common, &log)? {
                return Err(CHANGED);
            }
        } else if Some(fingerprint(read_log(common, &log)?)) != item.proof.log_hash {
            return Err(CHANGED);
        }
        #[cfg(windows)]
        if !restoring {
            // Git can unlink the log before replacing packed-refs. Catch
            // incompatible sharing modes on all three before sending commit.
            for path in [reference.as_str(), log.as_str(), "packed-refs"] {
                if regular_path(common, path)? {
                    check_entry(&common.join(path), false, true)?;
                }
            }
        }
        Ok(())
    });
    if *sent {
        // A successful Git commit acknowledgement can accompany a failed
        // reflog unlink. Check the actual ref (loose or packed) and log while
        // still holding the writer guard, even after a warning or timeout.
        verify_result(git, item, &reference, restoring)?;
    }
    result.map_err(str::to_owned)
}

fn verify_result(
    git: &Git,
    item: &BranchItem,
    reference: &str,
    restoring: bool,
) -> Result<(), &'static str> {
    let common = &item.proof.checkout.common_dir;
    let refs = query(
        git,
        common,
        &[
            "for-each-ref",
            "--format=%(refname) %(objectname) %(symref)",
            reference,
        ],
        None,
    )
    .map_err(|_| NOT_CONFIRMED)?;
    let log = format!("logs/{reference}");
    if restoring {
        if refs != format!("{reference} {} \n", item.oid)
            || read_log(common, &log)?
                .lines()
                .last()
                .and_then(|line| log_entry(line).ok())
                .map(|(_, new, _, _)| new)
                != Some(&item.oid)
        {
            return Err(NOT_CONFIRMED);
        }
        return Ok(());
    }
    let present = !refs.is_empty() || exists(&common.join(reference))?;
    let logged = exists(&common.join(&log))?;
    match (present, logged) {
        (false, false) => Ok(()),
        (false, true) => Err(LOG_REMAINS),
        (true, false) => Err(REF_REMAINS),
        (true, true) => Err(NOT_CONFIRMED),
    }
}

// The commit runner permits hooks. Cleanup instead needs the same single-
// process containment as a read, with an explicit pause after prepare.
fn transaction(
    cmd: &mut std::process::Command,
    input: &str,
    sent: &mut bool,
    check: impl FnOnce() -> Result<(), &'static str>,
) -> Result<(), &'static str> {
    use std::io::{BufRead, BufReader};
    use std::process::Stdio;
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration;
    const FAILED: &str = "Git could not confirm the branch change. Scan again.";
    let mut process = super::isolation::spawn(cmd, Stdio::piped(), false).map_err(|_| FAILED)?;
    let child = &mut process.child;
    let started = Instant::now();
    let stderr =
        super::pipe_reader(child.stderr.take().ok_or(FAILED)?, 65536).map_err(|_| FAILED)?;
    let result = (|| {
        let mut stdin = child.stdin.take().ok_or(FAILED)?;
        let stdout = child.stdout.take().ok_or(FAILED)?;
        let (send, recv) = mpsc::sync_channel(3);
        thread::Builder::new()
            .spawn(move || {
                for line in BufReader::new(stdout.take(256))
                    .lines()
                    .map_while(Result::ok)
                {
                    if send.send(line).is_err() {
                        break;
                    }
                }
            })
            .map_err(|_| FAILED)?;
        let expect = |reply: &str| {
            let left = super::TIMEOUT.saturating_sub(started.elapsed());
            if recv.recv_timeout(left).as_deref() == Ok(reply) {
                Ok(())
            } else {
                Err(FAILED)
            }
        };
        stdin.write_all(input.as_bytes()).map_err(|_| FAILED)?;
        expect("start: ok")?;
        expect("prepare: ok")?;
        check()?;
        if started.elapsed() >= super::TIMEOUT {
            return Err(FAILED);
        }
        *sent = true;
        stdin.write_all(b"commit\n").map_err(|_| FAILED)?;
        expect("commit: ok")
    })();
    // EOF before commit asks Git to abort and release its own locks.
    let end = Instant::now() + Duration::from_secs(2);
    while Instant::now() < end {
        if let Ok(Some(status)) = child.try_wait() {
            let quiet = stderr
                .join()
                .is_ok_and(|result| result.is_ok_and(|bytes| bytes.is_empty()));
            return result.and(if status.success() && quiet {
                Ok(())
            } else {
                Err(FAILED)
            });
        }
        thread::sleep(Duration::from_millis(5));
    }
    let _ = process.finish();
    Err(FAILED)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    struct Fixture {
        git: Git,
        dir: PathBuf,
        root: PathBuf,
    }

    impl Fixture {
        fn new() -> Self {
            let dir = tempfile::Builder::new()
                .prefix("branch-test-")
                .tempdir()
                .unwrap()
                .keep();
            let root = dir.join("checkout");
            fs::create_dir(&root).unwrap();
            let f = Self {
                git: Git::detect().unwrap(),
                dir,
                root,
            };
            f.run(&["init", "--template=", "-b", "main"]);
            f.run(&["commit", "--allow-empty", "-m", "first"]);
            f.run(&["branch", "topic"]);
            f.run(&["commit", "--allow-empty", "-m", "second"]);
            f
        }

        fn run(&self, args: &[&str]) -> String {
            self.at(&self.root, args, true)
        }

        fn at(&self, cwd: &Path, args: &[&str], old: bool) -> String {
            let mut cmd = command(&self.git, cwd);
            cmd.env("GIT_CONFIG_GLOBAL", self.dir.join("empty"))
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .args([
                    "-c",
                    "user.name=Fixture",
                    "-c",
                    "user.email=fixture@example.invalid",
                ]);
            if old {
                cmd.env("GIT_AUTHOR_DATE", "2002-01-01T00:00:00+0000")
                    .env("GIT_COMMITTER_DATE", "2002-01-01T00:00:00+0000");
            }
            cmd.args(args);
            // Only fixture setup needs child processes (worktree add).
            let output = super::super::run_unlimited(
                &mut cmd,
                "branch fixture",
                None,
                &std::sync::atomic::AtomicBool::new(false),
                super::super::Afterwards::EndTree,
            )
            .unwrap()
            .checked("branch fixture", cwd)
            .unwrap();
            String::from_utf8(output).unwrap().trim_end().to_owned()
        }

        fn topic(&self) -> BranchItem {
            inventory(&self.git, &self.root)
                .unwrap()
                .into_iter()
                .find(|b| b.name == "topic")
                .unwrap()
        }

        fn approved(&self) -> BranchItem {
            let item = self.topic();
            assert!(item.eligible, "{item:?}");
            item
        }

        fn clean(&self, path: &Path) -> bool {
            self.at(
                path,
                &[
                    "status",
                    "--porcelain",
                    "--ignored",
                    "--untracked-files=all",
                ],
                true,
            )
            .is_empty()
                && self.at(path, &["stash", "list"], true).is_empty()
                && self
                    .at(path, &["fsck", "--no-reflogs", "--unreachable"], true)
                    .is_empty()
        }

        fn finish(self) {
            let linked = self.dir.join("linked");
            if linked.exists() {
                assert!(self.clean(&linked));
                self.run(&["worktree", "remove", "../linked"]);
            }
            assert!(self.clean(&self.root));
            fs::remove_dir_all(self.dir).unwrap();
        }
    }

    #[test]
    fn possible_copies_need_one_identical_network_origin_and_matching_project_identity() {
        let a = Fixture::new();
        let b = Fixture::new();
        let salt = std::collections::hash_map::RandomState::new();
        let key = |f: &Fixture| f.git.cleanup_origin_key(&f.root, &salt);
        let one = "https://example.invalid/shop.git";
        let two = "https://example.invalid/other.git";
        assert_eq!(key(&a), None);
        a.run(&["config", "remote.origin.url", one]);
        b.run(&["config", "remote.origin.url", one]);
        assert!(key(&a).is_some());
        assert_eq!(key(&a), key(&b));
        assert!(!a.approved().belongs_to(&b.approved().proof.checkout));
        b.run(&["config", "remote.origin.url", two]);
        assert_ne!(key(&a), key(&b));
        b.run(&["config", "--add", "remote.origin.url", one]);
        assert_eq!(key(&b), None);
        a.run(&["config", "remote.origin.url", "../local"]);
        assert_eq!(key(&a), None);
        b.finish();
        a.finish();
    }

    #[test]
    fn prepared_transaction_aborts_without_losing_the_ref_or_log() {
        let f = Fixture::new();
        let item = f.approved();
        let mut cmd = command(&f.git, &f.root);
        cmd.args(["update-ref", "--no-deref", "--stdin"]);
        let input = format!(
            "start\nverify refs/heads/main {}\ndelete refs/heads/topic {}\nprepare\n",
            item.proof.base_oid.as_deref().unwrap(),
            item.oid
        );
        let mut sent = false;
        let err = transaction(&mut cmd, &input, &mut sent, || {
            assert!(f.root.join(".git/refs/heads/topic.lock").exists());
            assert!(f.root.join(".git/refs/heads/main.lock").exists());
            Err(CHANGED)
        });
        assert_eq!(err, Err(CHANGED));
        assert!(!sent);
        assert_eq!(f.approved(), item);
        f.finish();
    }

    #[test]
    fn interrupted_proof_never_publishes_half_a_repository() {
        let f = Fixture::new();
        let state = snapshot(&f.git, &f.root, &|| false).unwrap();
        let checks = std::cell::Cell::new(0);
        let result = items(&f.git, &state, None, &|| {
            checks.set(checks.get() + 1);
            checks.get() >= 4
        });
        assert_eq!(result.unwrap_err(), INTERRUPTED);
        assert!(inventory_while(&f.git, &f.root, 1, || false).is_err());
        assert!(inventory_while(&f.git, &f.root, 2, || false).is_ok());
        f.finish();
    }

    #[test]
    #[cfg(windows)]
    fn hard_linked_and_read_only_refs_and_parent_log_streams_are_kept() {
        let f = Fixture::new();
        let item = f.approved();
        let path = f.root.join(".git/refs/heads/topic");
        let mirror = f.dir.join("other-link");
        fs::hard_link(&path, &mirror).unwrap();
        assert!(!f.topic().eligible);
        assert!(remove(&f.git, &item).is_err());
        assert_eq!(fs::read(&path).unwrap(), fs::read(&mirror).unwrap());
        fs::remove_file(mirror).unwrap();
        let original = path.metadata().unwrap().permissions();
        let mut locked = original.clone();
        locked.set_readonly(true);
        fs::set_permissions(&path, locked).unwrap();
        let result = remove(&f.git, &item);
        let retained = path.metadata().unwrap().permissions().readonly();
        fs::set_permissions(&path, original).unwrap();
        assert!(result.is_err() && retained);
        f.run(&["branch", "feature/topic"]);
        let stream = f.root.join(".git/logs/refs/heads/feature:fixture");
        fs::write(&stream, "log stream").unwrap();
        assert!(
            !inventory(&f.git, &f.root)
                .unwrap()
                .iter()
                .find(|b| b.name == "feature/topic")
                .unwrap()
                .eligible
        );
        assert_eq!(fs::read(stream).unwrap(), b"log stream");
        f.finish();
    }

    #[test]
    #[cfg(windows)]
    fn late_log_lock_is_a_partial_change_even_when_git_acknowledges_commit() {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;
        let f = Fixture::new();
        let item = f.approved();
        let log = f.root.join(".git/logs/refs/heads/topic");
        let saved = fs::read(&log).unwrap();
        let mut cmd = command(&f.git, &f.root);
        cmd.args(["update-ref", "--no-deref", "--stdin"]);
        let mut sent = false;
        let mut pin = None;
        let input = format!("start\ndelete refs/heads/topic {}\nprepare\n", item.oid);
        let outcome = transaction(&mut cmd, &input, &mut sent, || {
            pin = Some(
                fs::File::options()
                    .read(true)
                    .share_mode(FILE_SHARE_READ)
                    .open(&log)
                    .unwrap(),
            );
            Ok(())
        });
        drop(pin);
        assert!(sent && outcome.is_err());
        let actual = verify_result(&f.git, &item, "refs/heads/topic", false);
        // A version that refuses the deletion altogether is also safe.
        if !f.root.join(".git/refs/heads/topic").exists() {
            assert_eq!(actual, Err(LOG_REMAINS));
        } else {
            assert!(actual.is_err());
        }
        assert!(restore(&f.git, &item).is_err());
        assert_eq!(fs::read(log).unwrap(), saved);
        f.finish();
    }

    #[test]
    #[cfg(windows)]
    fn locked_reflog_never_returns_a_successful_removal() {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;
        let f = Fixture::new();
        let item = f.approved();
        let log = f.root.join(".git/logs/refs/heads/topic");
        let before = fs::read(&log).unwrap();
        let pin = fs::File::options()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(&log)
            .unwrap();
        let result = remove(&f.git, &item);
        drop(pin);
        let exists = f.root.join(".git/refs/heads/topic").exists();
        let preserved = fs::read(&log).is_ok_and(|bytes| bytes == before);
        f.finish();
        assert!(
            result.is_err() && exists && preserved,
            "{result:?}, ref present {exists}, log retained {preserved}"
        );
    }

    #[test]
    #[cfg(windows)]
    fn stream_on_a_topic_parent_prevents_git_pruning_that_folder() {
        let f = Fixture::new();
        f.run(&["branch", "feature/done"]);
        let approved = inventory(&f.git, &f.root)
            .unwrap()
            .into_iter()
            .find(|b| b.name == "feature/done")
            .unwrap();
        assert!(approved.eligible);
        let stream = f.root.join(".git/refs/heads/feature:fixture");
        fs::write(&stream, "directory stream").unwrap();
        let result = remove(&f.git, &approved);
        let preserved = fs::read(&stream).is_ok_and(|b| b == b"directory stream");
        let exists = f.root.join(".git/refs/heads/feature/done").exists();
        f.finish();
        assert!(
            result.is_err() && exists && preserved,
            "{result:?}, ref present {exists}, stream preserved {preserved}"
        );
    }

    #[test]
    #[cfg(windows)]
    fn locked_packed_refs_keep_the_branch_log_intact() {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;
        let f = Fixture::new();
        f.run(&["pack-refs", "--all"]);
        let item = f.approved();
        let log = f.root.join(".git/logs/refs/heads/topic");
        let before = fs::read(&log).unwrap();
        let pin = fs::File::options()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(f.root.join(".git/packed-refs"))
            .unwrap();
        let result = remove(&f.git, &item);
        drop(pin);
        let retained = f.run(&["branch", "--list", "topic"]).trim() == "topic";
        let preserved = fs::read(&log).is_ok_and(|bytes| bytes == before);
        f.finish();
        assert!(
            result.as_ref().is_err_and(|e| !e.unconfirmed && !e.partial) && retained && preserved,
            "{result:?}, ref retained {retained}, log retained {preserved}"
        );
    }

    #[test]
    fn sibling_private_symbolic_ref_keeps_topic_even_after_confirmation() {
        let f = Fixture::new();
        f.run(&["worktree", "add", "--detach", "../linked", "main"]);
        let item = f.approved();
        let linked = f.dir.join("linked");
        f.at(
            &linked,
            &["symbolic-ref", "refs/worktree/current", "refs/heads/topic"],
            true,
        );
        let eligible = f.topic().eligible;
        let result = remove(&f.git, &item);
        f.at(
            &linked,
            &["symbolic-ref", "--delete", "refs/worktree/current"],
            true,
        );
        f.finish();
        assert!(
            !eligible && result.is_err(),
            "eligible {eligible}, {result:?}"
        );
    }

    #[cfg(windows)]
    #[test]
    fn mixed_case_registration_matches_only_the_same_admin() {
        let f = Fixture::new();
        f.at(
            &f.dir,
            &[
                "-C",
                "CHECKOUT",
                "worktree",
                "add",
                "--detach",
                "../linked",
                "main",
            ],
            true,
        );
        let common = f.root.join(".git");
        let marker = f.dir.join("linked/.git");
        let original = fs::read_to_string(&marker).unwrap();
        let registered = crate::cleanup::preflight::registrations(&common);
        let upper = original.replace("checkout/", "CHECKOUT/");
        fs::write(&marker, &upper).unwrap();
        let alternate = crate::cleanup::preflight::registrations(&common);
        fs::write(&marker, original).unwrap();
        f.finish();
        assert!(upper.contains("CHECKOUT/"));
        assert_eq!(registered, Ok(()));
        assert_eq!(alternate, Ok(()));
    }

    #[test]
    fn custom_symbolic_refs_protect_their_target_after_confirmation() {
        let f = Fixture::new();
        let item = f.approved();
        f.run(&["symbolic-ref", "refs/custom/current", "refs/heads/topic"]);
        let eligible = f.topic().eligible;
        let result = remove(&f.git, &item);
        f.run(&["symbolic-ref", "--delete", "refs/custom/current"]);
        f.finish();
        assert!(
            !eligible && result.is_err(),
            "eligible {eligible}, {result:?}"
        );
    }

    #[test]
    fn noncommit_in_the_branch_log_is_never_treated_as_merged() {
        let f = Fixture::new();
        let path = f.root.join(".git/logs/refs/heads/topic");
        let log = fs::read_to_string(&path).unwrap();
        let tree = f.run(&["rev-parse", "HEAD^{tree}"]);
        fs::write(&path, format!("{}{}", tree, &log[tree.len()..])).unwrap();
        let eligible = f.topic().eligible;
        fs::write(&path, log).unwrap();
        f.finish();
        assert!(!eligible);
    }

    #[test]
    fn replacement_identity_and_packed_refs() {
        let f = Fixture::new();
        f.run(&["pack-refs", "--all"]);
        let item = f.approved();
        let mut foreign = item.clone();
        foreign.proof.repository_id.1[0] ^= 1;
        assert!(remove(&f.git, &foreign).is_err());
        remove(&f.git, &item).unwrap();
        assert!(restore(&f.git, &foreign).is_err());
        restore(&f.git, &item).unwrap();
        assert_eq!(f.run(&["rev-parse", "topic"]), item.oid);
        f.finish();
    }

    #[test]
    fn conflicting_defaults_tracking_and_symbolic_dependencies_are_kept() {
        let f = Fixture::new();
        f.run(&["branch", "--track", "dependent", "topic"]);
        assert_eq!(f.topic().reason, CONFIG);
        f.run(&["branch", "--unset-upstream", "dependent"]);
        let item = f.approved();
        f.run(&["symbolic-ref", "refs/heads/alias", "refs/heads/topic"]);
        assert!(remove(&f.git, &item).is_err());
        f.run(&["update-ref", "refs/remotes/origin/other", "HEAD"]);
        f.run(&[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/other",
        ]);
        assert!(f.topic().base.is_none());
        f.finish();
    }

    #[test]
    fn remove_restore_after_restart_and_never_overwrite() {
        let f = Fixture::new();
        let item = f.approved();
        let saved = serde_json::to_string(&item).unwrap();
        assert!(!saved.contains("fixture@example.invalid"));
        let config = f.root.join(".git/config");
        let before = fs::read(&config).unwrap();
        let main = f.run(&["rev-parse", "HEAD"]);
        remove(&f.git, &item).unwrap();
        assert_eq!(
            f.run(&["for-each-ref", "--format=%(refname)", "refs/heads/"]),
            "refs/heads/main"
        );
        let recovered = serde_json::from_str(&saved).unwrap();
        restore(&f.git, &recovered).unwrap();
        assert_eq!(f.run(&["rev-parse", "topic"]), item.oid);
        assert!(!f.topic().eligible);
        f.run(&["update-ref", "refs/heads/topic", &main]);
        assert!(restore(&f.git, &recovered).is_err());
        assert_eq!(f.run(&["rev-parse", "topic"]), main);
        assert_eq!(fs::read(config).unwrap(), before);
        f.finish();
    }

    #[test]
    fn changed_base_tip_and_reflog_expire_confirmation() {
        let f = Fixture::new();
        let item = f.approved();
        f.run(&["commit", "--allow-empty", "-m", "third"]);
        assert!(remove(&f.git, &item).is_err());
        let current = f.approved();
        f.run(&["update-ref", "refs/heads/topic", "HEAD"]);
        assert!(remove(&f.git, &current).is_err());
        f.run(&["update-ref", "refs/heads/topic", &item.oid]);
        assert!(remove(&f.git, &current).is_err());
        assert_eq!(f.approved().oid, item.oid);
        f.finish();
    }

    #[test]
    fn protects_settings_names_and_ambiguous_primary() {
        let f = Fixture::new();
        let item = f.approved();
        for name in [
            "archive/saved",
            "release/1",
            "devel",
            "production",
            "dev",
            "gh-pages",
        ] {
            f.run(&["branch", name]);
        }
        f.run(&["config", "branch.topic.description", "Retain this"]);
        let items = inventory(&f.git, &f.root).unwrap();
        assert_eq!(items.len(), 8);
        assert!(items.iter().all(|b| !b.eligible));
        assert!(remove(&f.git, &item).is_err());
        f.run(&["branch", "master"]);
        assert!(f.topic().base.is_none());
        f.finish();
    }

    #[test]
    fn linked_checkout_and_operation_markers_block_removal() {
        let f = Fixture::new();
        let item = f.approved();
        f.run(&["worktree", "add", "../linked", "topic"]);
        assert!(!f.topic().eligible);
        assert!(remove(&f.git, &item).is_err());
        f.at(&f.dir.join("linked"), &["switch", "--detach"], true);
        let now = f.approved();
        for name in [
            "worktrees/linked/MERGE_HEAD",
            "index.lock",
            "refs/heads/topic.lock",
            "packed-refs.lock",
        ] {
            let marker = f.root.join(".git").join(name);
            fs::write(&marker, b"fixture").unwrap();
            assert!(remove(&f.git, &now).is_err());
            assert_eq!(fs::read(&marker).unwrap(), b"fixture");
            fs::remove_file(marker).unwrap();
        }
        assert_eq!(f.run(&["rev-parse", "topic"]), item.oid);
        f.finish();
    }

    #[test]
    fn recent_creation_and_checkout_protect_old_commits() {
        let f = Fixture::new();
        let item = f.approved();
        f.at(&f.root, &["branch", "new", "HEAD^"], false);
        f.at(&f.root, &["switch", "topic"], false);
        f.at(&f.root, &["switch", "main"], false);
        assert!(
            inventory(&f.git, &f.root)
                .unwrap()
                .iter()
                .all(|b| !b.eligible)
        );
        assert!(remove(&f.git, &item).is_err());
        f.finish();
    }

    #[test]
    fn protects_discarded_tips_and_unmerged_commits() {
        let f = Fixture::new();
        f.run(&["switch", "topic"]);
        f.run(&["commit", "--allow-empty", "-m", "unique"]);
        f.run(&["branch", "archive/backup"]);
        f.run(&["switch", "main"]);
        assert!(!f.topic().eligible);
        f.run(&["update-ref", "refs/heads/topic", "main"]);
        let item = f.topic();
        assert!(!item.eligible);
        assert!(item.reason.contains("earlier"), "{item:?}");
        f.finish();
    }

    #[test]
    fn rejects_untrusted_restore_fields_and_disables_hooks() {
        let f = Fixture::new();
        let item = f.approved();
        f.run(&["config", "hook.fixture.event", "reference-transaction"]);
        f.run(&["config", "hook.fixture.command", "exit 1"]);
        let hooks = f.root.join(".git/hooks");
        fs::create_dir_all(&hooks).unwrap();
        fs::write(hooks.join("reference-transaction"), "#!/bin/sh\nexit 1\n").unwrap();
        remove(&f.git, &item).unwrap();
        for name in [
            "main",
            "../main",
            "topic.lock",
            "refs:stream",
            "a\\b",
            "x\ndelete refs/heads/main",
            "con",
            "--help",
            "",
        ] {
            let mut bad = item.clone();
            bad.name = name.into();
            assert!(restore(&f.git, &bad).is_err(), "{name}");
        }
        let mut bad = item.clone();
        bad.oid = "HEAD".into();
        assert!(restore(&f.git, &bad).is_err());
        f.run(&["config", "branch.topic.remote", "origin"]);
        assert!(restore(&f.git, &item).is_err());
        f.finish();
    }
}
