use super::{Git, Registration, TreeItem};
use crate::artifact_removal::FileIdentity;
use crate::cleanup::parse_registrations;
use crate::git::{TIMEOUT, background_command, run, run_bounded};
use evidence::{Inventory, Scan};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Instant, SystemTime};

mod disposition;
mod evidence;
mod ntfs;
#[cfg(test)]
mod tests;
type Result<T> = std::result::Result<T, String>;

const CHANGED: &str = "The folder or its history changed. Scan again before removing it.";
const PROTECTED: &str = "This folder is missing, locked, bare or the main folder.";
const BASE: &str = "Could not verify a separate local base branch.";
const BUSY: &str = "Git is busy or its state is uncertain. Check the repository first.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Proof {
    root: PathBuf,
    registration: Registration,
    common: FileIdentity,
    owner: FileIdentity,
    admin: PathBuf,
    base: String,
    tip: String,
    checkout: Inventory,
    metadata: Inventory,
}

fn command(git: &Git, cwd: &Path) -> Command {
    let mut cmd = background_command(git.executable(), cwd);
    cmd.args([
        "--no-replace-objects",
        "-c",
        "core.hooksPath=NUL",
        "-c",
        "core.untrackedCache=false",
        "-c",
        "status.showUntrackedFiles=all",
        "-c",
        "core.commitGraph=false",
    ]);
    cmd
}

fn registrations(git: &Git, root: &Path) -> Result<Vec<Registration>> {
    crate::cleanup::preflight::registrations(&root.join(".git"))?;
    let output = run(
        command(git, root).args(["worktree", "list", "--porcelain", "-z"]),
        "worktree list",
        Instant::now(),
    )
    .map_err(|_| CHANGED)?;
    if !output.status.success() || !output.stderr.is_empty() {
        return Err(CHANGED.into());
    }
    parse_registrations(&output.stdout).map_err(|_| CHANGED.into())
}

fn branch(reg: &Registration) -> Result<&str> {
    reg.branch
        .as_deref()
        .and_then(|b| std::str::from_utf8(b).ok())
        .filter(|b| b.starts_with("refs/heads/"))
        .ok_or_else(|| {
            "Keep detached worktrees until a local branch protects their history.".into()
        })
}

fn lifecycle(root: &Path, path: &Path, reference: &str) -> Result<()> {
    let lower = path.to_str().ok_or(CHANGED)?.to_ascii_lowercase();
    let reference = reference.to_ascii_lowercase();
    if let Some(origin) = crate::cleanup::origin::identify(Some(path), Some(&reference)) {
        return Err(format!(
            "Manage this folder in {}. Its session state is unknown.",
            origin.tool
        ));
    }
    if lower.split('\\').any(|part| {
        part.starts_with(".getcontext-")
            || matches!(
                part,
                ".claude"
                    | ".claude-worktrees"
                    | "claude"
                    | "claude-code"
                    | ".codex"
                    | ".codex-worktrees"
                    | ".t3"
                    | ".t3-worktrees"
                    | ".cursor"
                    | ".copilot"
                    | ".grok"
                    | ".opencode"
                    | "opencode"
            )
    }) {
        return Err("This may be a folder that another tool manages. Keep it in place.".into());
    }
    // Keep the permanent namespaces protected by branch cleanup as well.
    let namespace = reference
        .strip_prefix("refs/heads/")
        .ok_or(BASE)?
        .split('/')
        .next()
        .ok_or(BASE)?;
    if matches!(
        namespace,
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
    ) {
        return Err("Keep folders on permanent branches.".into());
    }
    if root.starts_with(path) || path.starts_with(root) {
        return Err("Keep overlapping folders together.".into());
    }
    Ok(())
}

fn base_ref(refs: &str) -> Result<(String, String)> {
    let mut base = None;
    let mut defaults = Vec::new();
    for line in refs.lines() {
        let (name, rest) = line.split_once(' ').ok_or(BASE)?;
        let (oid, target) = rest.split_once(' ').ok_or(BASE)?;
        if let Some(local) = name.strip_prefix("refs/heads/") {
            if matches!(
                local.to_ascii_lowercase().as_str(),
                "main" | "master" | "trunk"
            ) {
                if base.is_some()
                    || !target.is_empty()
                    || !matches!(local, "main" | "master" | "trunk")
                {
                    return Err(BASE.into());
                }
                base = Some((local.to_owned(), oid.to_owned()));
            }
        } else if let Some(prefix) = name.strip_suffix("/HEAD") {
            defaults.push(
                target
                    .strip_prefix(prefix)
                    .and_then(|s| s.strip_prefix('/'))
                    .ok_or(BASE)?,
            );
        }
    }
    base.filter(|(name, _)| defaults.iter().all(|other| *other == name))
        .ok_or_else(|| BASE.into())
}

fn absent(path: &Path) -> bool {
    matches!(fs::symlink_metadata(path),Err(e) if e.kind()==std::io::ErrorKind::NotFound)
}

fn pin_refs(common: &Path, reference: &str, base: &str, held: &mut Vec<File>) -> Result<()> {
    // Pin loose refs against concurrent reset, deletion and packing. A
    // packed-only ref would require a separate Git ref transaction.
    for name in [reference, base] {
        let path = common.join(name);
        ntfs::pin(path.parent().ok_or(CHANGED)?, held)?;
        held.push(
            ntfs::checked(&path, false)
                .map_err(|_| "A branch is packed or in use. Keep this folder.")?
                .0,
        );
    }
    Ok(())
}

fn idle(common: &Path, reference: &str, base: &str) -> Result<()> {
    for name in [
        "index.lock",
        "HEAD.lock",
        "config.lock",
        "packed-refs.lock",
        "MERGE_HEAD",
        "REBASE_HEAD",
        "CHERRY_PICK_HEAD",
        "REVERT_HEAD",
        "BISECT_START",
        "sequencer",
        "rebase-apply",
        "rebase-merge",
        "info/grafts",
        "objects/info/alternates",
        "shallow",
    ] {
        if !absent(&common.join(name)) {
            return Err(BUSY.into());
        }
    }
    for name in [reference, base] {
        if !absent(&common.join(format!("{name}.lock"))) {
            return Err(BUSY.into());
        }
    }
    Ok(())
}

impl Scan<'_> {
    fn prove(&mut self, root: &Path, reg: &Registration) -> Result<Proof> {
        if reg.main || reg.bare || reg.locked || reg.prunable {
            return Err(PROTECTED.into());
        }
        let reference = branch(reg)?;
        let head = reg.head.as_deref().ok_or(CHANGED)?;
        let root = ntfs::normalize(root)?;
        let path = ntfs::normalize(&reg.path)?;
        lifecycle(&root, &path, reference)?;
        let common = root.join(".git");
        let owner = ntfs::pin(&root, &mut self.held)?;
        let common_id = ntfs::pin(&common, &mut self.held)?;
        ntfs::pin(path.parent().ok_or(CHANGED)?, &mut self.held)?;
        let list = registrations(self.git, &root)?;
        if ntfs::normalize(&list[0].path)? != root
            || list[0].bare
            || list.iter().filter(|entry| *entry == reg).count() != 1
            || list.iter().any(|other| {
                other != reg
                    && !other.main
                    && (path.starts_with(&other.path) || other.path.starts_with(&path))
            })
        {
            return Err(CHANGED.into());
        }
        let _checkout = ntfs::checked(&path, true)?;
        let (pointer, stamp) = ntfs::checked(&path.join(".git"), false)?;
        if stamp.bytes > 4096 {
            return Err(CHANGED.into());
        }
        let mut bytes = Vec::new();
        use std::io::Read;
        (&pointer)
            .take(4097)
            .read_to_end(&mut bytes)
            .map_err(|_| CHANGED)?;
        let admin = evidence::pointer(
            bytes
                .strip_prefix(b"gitdir: ")
                .and_then(|s| s.strip_suffix(b"\n"))
                .ok_or(CHANGED)?,
        )?;
        self.held.push(pointer);
        if admin.parent() != Some(common.join("worktrees").as_path()) {
            return Err(CHANGED.into());
        }
        ntfs::pin(admin.parent().ok_or(CHANGED)?, &mut self.held)?;
        self.git
            .check_old_partial_clone(&root, self.started)
            .map_err(|_| BUSY)?;
        let refs = self.query(
            &root,
            &[
                "for-each-ref",
                "--format=%(refname) %(objectname) %(symref)",
                "refs/heads",
                "refs/remotes",
            ],
            None,
        )?;
        let refs = String::from_utf8(refs).map_err(|_| BASE)?;
        let resolve = |name: &str| {
            refs.lines().find_map(|line| {
                line.strip_prefix(name)?
                    .strip_prefix(' ')?
                    .strip_suffix(' ')
            })
        };
        if resolve(reference) != Some(head) {
            return Err(CHANGED.into());
        }
        let (base, tip) = base_ref(&refs)?;
        let full = format!("refs/heads/{base}");
        if reference == full
            || tip.len() != head.len()
            || !tip.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err(BASE.into());
        }
        idle(&common, reference, &full)?;
        pin_refs(&common, reference, &full, &mut self.held)?;
        let metadata = self.admin(&root, &admin, &path, reference, head)?;
        crate::cleanup::preflight::independent_index(&admin)?;
        self.query(&root, &["merge-base", "--is-ancestor", head, &tip], None)
            .map_err(|_| format!("Git could not prove that this branch is merged into {base}."))?;
        let checkout = self.checkout(&path, &admin, head)?;
        let status = self
            .git
            .read(
                &path,
                &[
                    "status".as_ref(),
                    "--porcelain=v2".as_ref(),
                    "-z".as_ref(),
                    "--ignored".as_ref(),
                    "--untracked-files=all".as_ref(),
                ],
            )
            .map_err(|_| BUSY)?;
        if !status.is_empty() {
            return Err("Git reports changes, untracked files or ignored data.".into());
        }
        idle(&common, reference, &full)?;
        if !registrations(self.git, &root)?.contains(reg)
            || self.query(&root, &["show-ref", "--verify", "--hash", &full], None)?
                != format!("{tip}\n").as_bytes()
        {
            return Err(CHANGED.into());
        }
        Ok(Proof {
            root,
            registration: reg.clone(),
            common: common_id,
            owner,
            admin,
            base,
            tip,
            checkout,
            metadata,
        })
    }
}

fn scan(git: &Git, now: SystemTime) -> Scan<'_> {
    Scan {
        git,
        now,
        held: Vec::new(),
        started: Instant::now(),
    }
}

pub(super) fn inspect_at(git: &Git, root: &Path, reg: &Registration, now: SystemTime) -> TreeItem {
    match scan(git, now).prove(root, reg) {
        Ok(proof) => TreeItem {
            eligible: true,
            reason: "Clean, merged and quiet for 24 hours. The branch stays.".into(),
            base: Some(proof.base.clone()),
            proof: Some(Box::new(proof)),
        },
        Err(reason) => TreeItem {
            eligible: false,
            reason,
            base: None,
            proof: None,
        },
    }
}

pub(super) fn remove_at(
    git: &Git,
    item: &TreeItem,
    now: SystemTime,
    mut observe: impl FnMut(disposition::Step),
) -> Result<()> {
    let proof = item
        .proof
        .as_deref()
        .filter(|_| item.eligible)
        .ok_or(CHANGED)?;
    let root = &proof.root;
    let original = ntfs::normalize(&proof.registration.path)?;
    let parent = original.parent().ok_or(CHANGED)?;
    let mut held = Vec::new();
    ntfs::pin(parent, &mut held)?;
    if ntfs::pin(&root.join(".git"), &mut held)? != proof.common {
        return Err(CHANGED.into());
    }
    pin_refs(
        &root.join(".git"),
        branch(&proof.registration)?,
        &format!("refs/heads/{}", proof.base),
        &mut held,
    )?;
    ntfs::pin(proof.admin.parent().ok_or(CHANGED)?, &mut held)?;
    if &scan(git, now).prove(root, &proof.registration)? != proof {
        return Err(CHANGED.into());
    }
    let mut count = 0;
    let result = disposition::remove(proof, &original, &mut count, &mut observe);
    if count == 0 && result.is_err() {
        return result;
    }
    let checkout_gone = absent(&original);
    let admin_gone = absent(&proof.admin);
    let unregistered =
        registrations(git, root).is_ok_and(|list| !list.iter().any(|r| r.path == original));
    if result.is_ok() && checkout_gone && admin_gone && unregistered {
        return Ok(());
    }
    Err(format!(
        "Removal incomplete after {count} deletion requests. Folder gone: {checkout_gone}. Metadata gone: {admin_gone}. Registration gone: {unregistered}. The branch was retained. Inspect {} and {} before retrying. {}",
        original.display(),
        proof.admin.display(),
        result.err().unwrap_or_else(|| CHANGED.into())
    ))
}
