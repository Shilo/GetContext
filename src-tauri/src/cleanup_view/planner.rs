//! Turn an inventory into display rows. Only the native plan holds evidence
//! for writes. Names, sizes, origins and client claims never authorize one.
use super::CleanupUpdate;
use super::actions::{Action, Entry, key};
use crate::catalog::{checkout_key, raw_path, shown_path};
use getcontext_core::cleanup::{
    Checkout, FilesystemIssue, ScanOutcome, compress,
    origin::{self, Origin},
    volume::{self, Capacity},
};
use getcontext_core::git::{Git, StatusEntry, cleanup_branches, cleanup_trees, parse_status};
use getcontext_core::repositories::{Repository, checkout_marker_matches};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, hash_map::RandomState};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Update {
    Scope {
        repositories: usize,
        drives: Vec<Capacity>,
    },
    Progress {
        phase: &'static str,
        count: usize,
    },
    Checkout {
        item: Box<Item>,
        builds: Vec<Item>,
    },
    Branches {
        items: Vec<Item>,
    },
    Issue {
        path: String,
        message: String,
    },
    Finished {
        outcome: ScanOutcome,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Repository,
    Worktree,
    Leftover,
    Build,
    Branch,
}

#[derive(Debug, Clone, Serialize)]
pub struct Item {
    pub id: String,
    pub kind: Kind,
    pub repository: String,
    pub path: String,
    pub branch: Option<String>,
    pub oid: Option<String>,
    pub base: Option<String>,
    pub bytes: Option<u64>,
    pub files: u64,
    pub partial: bool,
    pub quiet_secs: Option<u64>,
    pub updated_secs: Option<u64>,
    pub origin: Option<Origin>,
    pub caution: Option<String>,
    pub reason: String,
    pub eligible: bool,
    pub checkout_id: Option<String>,
    pub related: Vec<String>,
}

impl Item {
    pub(super) fn new(kind: Kind, path: &Path, repo: Option<&Repository>) -> Self {
        let root = repo.map(|repo| {
            repo.worktrees
                .iter()
                .find(|t| t.is_main)
                .map_or(repo.selected.root.as_path(), |t| t.path.as_path())
        });
        Self {
            id: key(),
            kind,
            path: shown_path(path),
            repository: root.map(shown_path).unwrap_or_default(),
            branch: None,
            oid: None,
            base: None,
            bytes: None,
            files: 0,
            partial: false,
            quiet_secs: None,
            updated_secs: None,
            origin: None,
            caution: None,
            eligible: false,
            reason: String::new(),
            related: vec![],
            checkout_id: repo.and_then(|repo| {
                repo.worktrees
                    .iter()
                    .find(|t| t.available() && t.path == path)
                    .map(|t| checkout_key(repo, t))
            }),
        }
    }
}

pub struct Planner<'a> {
    repos: &'a [Repository],
    git: Option<&'a Git>,
    home: Option<&'a Path>,
    owners: BTreeMap<PathBuf, Option<usize>>,
    checked: BTreeSet<usize>,
    protected: BTreeSet<PathBuf>,
    feedback: BTreeSet<String>,
    hidden: BTreeSet<usize>,
    origins: BTreeMap<u64, Vec<usize>>,
    branch_hosts: BTreeMap<(usize, String), Option<Origin>>,
    salt: RandomState,
    pub ready: Vec<Entry>,
}

impl<'a> Planner<'a> {
    pub fn new(
        repos: &'a [Repository],
        git: Option<&'a Git>,
        hidden: &[String],
        selected: [Option<String>; 2],
        feedback: BTreeSet<String>,
        home: Option<&'a Path>,
    ) -> Self {
        let mut protected = BTreeSet::new();
        let mut hidden_repos = BTreeSet::new();
        for (index, repo) in repos.iter().enumerate() {
            if hidden.contains(&raw_path(&repo.selected.common_dir)) {
                hidden_repos.insert(index);
            }
            for tree in &repo.worktrees {
                if selected
                    .iter()
                    .flatten()
                    .any(|id| id == &checkout_key(repo, tree))
                {
                    protected.insert(tree.path.clone());
                }
            }
        }
        Self {
            repos,
            git,
            home,
            owners: BTreeMap::new(),
            checked: BTreeSet::new(),
            protected,
            feedback,
            hidden: hidden_repos,
            origins: BTreeMap::new(),
            branch_hosts: BTreeMap::new(),
            salt: RandomState::new(),
            ready: vec![],
        }
    }

    pub fn scope(&self, home: Option<&Path>) -> Update {
        let mut seen = BTreeSet::new();
        let drives = self
            .repos
            .iter()
            .flat_map(|repo| repo.worktrees.iter().map(|tree| tree.path.as_path()))
            .chain(home)
            .filter(|path| seen.insert(shown_path(path).chars().next()))
            .filter_map(volume::capacity)
            .collect();
        Update::Scope {
            repositories: self.repos.len(),
            drives,
        }
    }

    pub fn observe(
        &mut self,
        event: CleanupUpdate,
        send: &impl Fn(Update) -> Result<(), String>,
    ) -> Result<(), String> {
        send(match event {
            CleanupUpdate::Registered { index, trees } => {
                self.checked.insert(index);
                for tree in trees {
                    self.owners
                        .entry(tree.path)
                        .and_modify(|owner| *owner = None)
                        .or_insert(Some(index));
                }
                if let Some(hash) = self.git.and_then(|git| {
                    git.cleanup_origin_key(&self.repos[index].selected.root, &self.salt)
                }) {
                    self.origins.entry(hash).or_default().push(index);
                }
                Update::Progress {
                    phase: "repositories",
                    count: index + 1,
                }
            }
            CleanupUpdate::CheckingFolders => Update::Progress {
                phase: "folders",
                count: 0,
            },
            CleanupUpdate::RootIssue { path, issue } => Update::Issue {
                path: shown_path(&path),
                message: issue_message(issue).into(),
            },
            CleanupUpdate::RegistrationIssue { path, message } => Update::Issue {
                path: shown_path(&path),
                message,
            },
            CleanupUpdate::Checkout(row) => self.checkout(*row),
        })
    }

    fn checkout(&mut self, row: Checkout) -> Update {
        let reg = row.registration.as_ref();
        let index = reg
            .and_then(|r| self.owners.get(&r.path))
            .copied()
            .flatten();
        let repo = index.map(|i| &self.repos[i]);
        let kind = match reg {
            None => Kind::Leftover,
            Some(r) if r.main || r.bare => Kind::Repository,
            _ => Kind::Worktree,
        };
        let mut item = Item::new(kind, &row.path, repo);
        item.branch = reg
            .and_then(|r| r.branch.as_deref()?.strip_prefix(b"refs/heads/"))
            .and_then(|b| std::str::from_utf8(b).ok())
            .map(str::to_owned);
        item.oid = reg.and_then(|r| r.head.clone());
        item.quiet_secs = row.quiet_for_secs;
        let admin = repo.and_then(|r| {
            let tree = r
                .worktrees
                .iter()
                .find(|tree| !tree.is_main && tree.available() && tree.path == row.path)?;
            let admin = tree.git_dir.as_deref()?;
            checkout_marker_matches(&row.path, admin, &r.selected.common_dir).then_some(admin)
        });
        if kind != Kind::Repository {
            item.bytes =
                (row.size.complete || row.size.files > 0).then_some(row.size.logical_bytes);
            item.files = row.size.files;
            item.partial = !row.size.complete;
            item.origin = self
                .home
                .and_then(|home| {
                    origin::registered_session(home, &row.path, item.branch.as_deref(), admin?)
                })
                .or_else(|| origin::identify(Some(&row.path), item.branch.as_deref()));
            if let (Some(i), Some(branch)) = (index, item.branch.as_ref()) {
                self.branch_hosts
                    .entry((i, branch.clone()))
                    .and_modify(|host| *host = None)
                    .or_insert_with(|| item.origin.clone());
            }
        }
        if kind == Kind::Repository
            && let Some(i) = index
            && let Some(group) = self
                .origins
                .values()
                .find(|ids| ids.len() > 1 && ids.contains(&i))
        {
            item.related = group
                .iter()
                .filter(|&&other| other != i)
                .map(|&other| shown_path(&self.repos[other].selected.root))
                .collect();
        }
        let blocked = match reg {
            None => Some(
                "No matching Git registration in this scan. Check the original project or agent before moving anything.",
            ),
            Some(r) if r.bare => Some("Bare repository. There is no working folder to remove."),
            Some(r) if r.main && !item.related.is_empty() => Some(
                "Other repositories use this origin. Each copy can contain different local work.",
            ),
            Some(r) if r.main => Some("Main project folder. Always kept."),
            Some(r) if r.locked => Some("Locked in Git. The lock stays in place."),
            Some(r) if r.prunable => {
                Some("Git still lists this missing folder. It could be on a disconnected drive.")
            }
            _ if index.is_none() => Some("The repository for this worktree could not be verified."),
            _ if admin.is_none() => Some(
                "The folder and its Git registration don’t match. Refresh the project before making changes.",
            ),
            _ if index.is_some_and(|i| self.hidden.contains(&i)) => {
                Some("This repository is hidden. Show it in Settings to review it.")
            }
            _ if self
                .protected
                .iter()
                .any(|p| p == &row.path || p.starts_with(&row.path)) =>
            {
                Some("Open in this app. Switch to another checkout before cleaning it up.")
            }
            _ if !row.size.complete => Some(
                row.size
                    .issues
                    .first()
                    .copied()
                    .map(issue_message)
                    .unwrap_or("Some files could not be checked."),
            ),
            _ if row.quiet_for_secs.is_none_or(|s| s < 86_400) => {
                Some("Files changed in the past 24 hours or their age is unknown.")
            }
            _ => None,
        };
        let mut builds = vec![];
        item.reason = blocked
            .unwrap_or("Git could not verify this worktree.")
            .into();
        if let (Some(git), Some(i), Some(r), Some(dir)) = (self.git, index, reg, admin)
            && item.origin.is_some()
            && !r.locked
            && !r.prunable
            && !self.hidden.contains(&i)
        {
            item.caution = match getcontext_core::cleanup::preflight::independent_index(dir) {
                Ok(()) => managed_caution(git, &row.path),
                Err(reason) => Some(reason.into()),
            };
        }
        if let (None, Some(git), Some(repo), Some(reg)) = (blocked, self.git, repo, reg) {
            let proof = if item
                .checkout_id
                .as_ref()
                .is_some_and(|id| self.feedback.contains(id))
            {
                Err(super::PENDING_FEEDBACK.to_owned())
            } else if item.origin.is_some() {
                Err(
                    "Review this checkout in the original tool. A session may still use it."
                        .to_owned(),
                )
            } else {
                cleanup_trees::inspect(git, &repo.selected.root, reg)
            };
            match proof {
                Ok(tree) => {
                    item.reason = tree.reason.clone();
                    item.base = tree.base.clone();
                    if tree.eligible {
                        item.eligible = true;
                        self.ready
                            .push(Entry::new(repo, &item, Some(reg), Action::Tree(tree)));
                    }
                }
                Err(err) => item.reason = err,
            }
        }
        for artifact in row.artifacts {
            let mut build = Item {
                id: key(),
                kind: Kind::Build,
                path: shown_path(&row.path.join(&artifact.directory)),
                bytes: Some(artifact.size.logical_bytes),
                files: artifact.size.files,
                partial: !artifact.size.complete,
                eligible: false,
                caution: None,
                reason: blocked.unwrap_or("Included in the worktree above.").into(),
                ..item.clone()
            };
            if let (None, false, Some(git), Some(repo), Some(reg)) =
                (blocked, item.eligible, self.git, repo, reg)
            {
                match compress::inspect(git, &row.path, &artifact.directory) {
                    Ok(plan) if !plan.belongs_to(repo, reg) => {
                        build.reason =
                            "The worktree's Git directory does not match this project. Scan again."
                                .into();
                    }
                    Ok(plan) => {
                        build.bytes = Some(plan.bytes);
                        build.files = plan.files as u64;
                        build.reason =
                            "Ignored build files. Windows can compress them in place.".into();
                        build.eligible = true;
                        self.ready.push(Entry::new(
                            repo,
                            &build,
                            Some(reg),
                            Action::Compress(plan),
                        ));
                    }
                    Err(err) => build.reason = err,
                }
            }
            builds.push(build);
        }
        Update::Checkout {
            item: Box::new(item),
            builds,
        }
    }

    pub fn branches(
        &mut self,
        cancelled: impl Fn() -> bool,
        skip: impl Fn() -> bool,
        send: &impl Fn(Update) -> Result<(), String>,
    ) -> ScanOutcome {
        let Some(git) = self.git else {
            return ScanOutcome::Complete;
        };
        let deadline = Instant::now() + Duration::from_secs(240);
        let interrupted = || cancelled() || skip() || Instant::now() >= deadline;
        // Only completed repositories contribute branch proofs. Finishing this
        // optional phase early never invalidates the complete disk inventory.
        let finish = || {
            if cancelled()
                || send(Update::Issue {
                    path: "Local branches".into(),
                    message: if skip() {
                        "Remaining branch checks were skipped. Only fully checked items are shown."
                    } else {
                        "The branch check reached its limit. Only fully checked items are shown."
                    }
                    .into(),
                })
                .is_err()
            {
                ScanOutcome::Cancelled
            } else {
                ScanOutcome::Complete
            }
        };
        let mut count = 0usize;
        for &index in &self.checked {
            if cancelled()
                || send(Update::Progress {
                    phase: "branches",
                    count: index + 1,
                })
                .is_err()
            {
                return ScanOutcome::Cancelled;
            }
            if interrupted() || count == 50_000 {
                return finish();
            }
            let repo = &self.repos[index];
            let root = &repo.selected.root;
            if repo.selected.bare {
                continue;
            }
            let result = cleanup_branches::inventory_while(git, root, 50_000 - count, interrupted);
            if interrupted() {
                return finish();
            }
            let rows = match result {
                Ok(rows) => rows,
                Err(message) => {
                    if send(Update::Issue {
                        path: shown_path(root),
                        message,
                    })
                    .is_err()
                    {
                        return ScanOutcome::Cancelled;
                    }
                    continue;
                }
            };
            count += rows.len();
            let mut items = Vec::with_capacity(rows.len());
            for branch in rows {
                let mut item = Item::new(Kind::Branch, root, Some(repo));
                item.branch = Some(branch.name.clone());
                item.oid = Some(branch.oid.clone());
                item.base = branch.base.clone();
                item.updated_secs = branch.updated_secs;
                item.origin = self
                    .branch_hosts
                    .remove(&(index, branch.name.clone()))
                    .flatten()
                    .or_else(|| origin::identify(None, Some(&branch.name)));
                item.checkout_id = None;
                if !branch.belongs_to(&repo.selected) {
                    item.reason = "The repository changed during the scan.".into();
                } else if self.hidden.contains(&index) {
                    item.reason =
                        "This repository is hidden. Show it in Settings to review it.".into();
                } else {
                    item.reason = branch.reason.clone();
                    if branch.eligible {
                        item.eligible = true;
                        self.ready
                            .push(Entry::new(repo, &item, None, Action::Branch(branch)));
                    }
                }
                items.push(item);
            }
            if send(Update::Branches { items }).is_err() {
                return ScanOutcome::Cancelled;
            }
        }
        ScanOutcome::Complete
    }
}

// Only display risk, never infer eligibility or activity from a clean status.
// Normal mode may group many files into one entry, so avoid a file count.
fn managed_caution(git: &Git, path: &Path) -> Option<String> {
    let args = [
        "status",
        "--porcelain=v2",
        "-z",
        "--branch",
        "--ignored=matching",
        "--untracked-files=normal",
        "--no-ahead-behind",
    ]
    .map(std::ffi::OsStr::new);
    let Some(status) = git
        .read(path, &args)
        .ok()
        .and_then(|bytes| parse_status(&bytes).ok())
    else {
        return Some("Git couldn’t check for local or ignored files.".into());
    };
    let ignored = status
        .entries
        .iter()
        .any(|e| matches!(e, StatusEntry::Ignored { .. }));
    let changes = status
        .entries
        .iter()
        .any(|e| !matches!(e, StatusEntry::Ignored { .. }));
    Some(
        match (changes, ignored) {
            (true, true) => "Review local changes and ignored files before closing the session.",
            (true, false) => "Review local changes before closing the session.",
            (false, true) => {
                "Ignored files may exist only here. Check them before closing the session."
            }
            (false, false) => return None,
        }
        .into(),
    )
}

fn issue_message(issue: FilesystemIssue) -> &'static str {
    match issue {
        FilesystemIssue::Missing => "The folder is missing or offline.",
        FilesystemIssue::ReparsePoint => {
            "A link or junction was skipped. Its target stays untouched."
        }
        FilesystemIssue::NestedRepository => "A nested Git repository needs a separate review.",
        FilesystemIssue::DepthLimit => "This folder exceeded the scan depth.",
        FilesystemIssue::ChangedDuringScan => "Files changed while scanning. Check again.",
        FilesystemIssue::TimestampUnavailable => "The last change time is unknown.",
        FilesystemIssue::Interrupted => "This check did not finish.",
        _ => "Some paths could not be inspected safely.",
    }
}
