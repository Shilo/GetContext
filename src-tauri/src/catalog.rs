use std::collections::{BTreeMap, HashSet};
use std::ffi::OsStr;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, mpsc};

use igc_core::discovery::{self, DiscoveryEvent, ScanOutcome};
use igc_core::git::{BranchHead, BranchOid, ChangeCode, Git, GitError, StatusEntry};
use igc_core::repositories::{self, AgentTool, Repository as Inventory, ToolSignatures};
use igc_core::store::{CachedRepository, Store};
use serde::Serialize;
use tauri::{AppHandle, Manager, State, ipc::Channel};

const SCAN_WORKERS: usize = 6;

pub struct Catalog {
    git: Mutex<Option<Git>>,
    scanning: Mutex<HashSet<i64>>,
    background_slots: Slots,
    foreground_slots: Slots,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Repository {
    id: String,
    name: String,
    path: String,
    root_ids: Vec<i64>,
    available: bool,
    hidden: bool,
    checkouts: Vec<Checkout>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Checkout {
    id: String,
    path: String,
    branch: Option<String>,
    head: Option<String>,
    main: bool,
    locked: bool,
    available: bool,
    tool: Option<&'static str>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum ScanUpdate {
    Candidate { path: String },
    Repository { repository: Repository },
    Warning { path: String, message: String },
}

#[derive(Serialize)]
pub struct ScanResult {
    complete: bool,
    count: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckoutStatus {
    branch: Option<String>,
    head: Option<String>,
    upstream: Option<String>,
    ahead: u64,
    behind: u64,
    has_remote: bool,
    operation: Option<&'static str>,
    files: Vec<FileChange>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct FileChange {
    path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    previous_path: Option<String>,
    index: &'static str,
    worktree: &'static str,
    kind: &'static str,
}

impl Default for Catalog {
    fn default() -> Self {
        Self {
            git: Mutex::new(None),
            scanning: Mutex::new(HashSet::new()),
            background_slots: Slots::new(SCAN_WORKERS),
            foreground_slots: Slots::new(2),
        }
    }
}

impl Catalog {
    pub fn git(&self) -> Result<Git, GitError> {
        let mut cached = self.git.lock().expect("Git detector mutex");
        if let Some(git) = &*cached {
            return Ok(git.clone());
        }
        let git = Git::detect()?;
        *cached = Some(git.clone());
        Ok(git)
    }

    fn scan(&self, root_id: i64) -> Result<ScanGuard<'_>, String> {
        let mut active = self
            .scanning
            .lock()
            .map_err(|_| "Discovery is unavailable")?;
        if !active.insert(root_id) {
            return Err("A scan is already running for this folder".into());
        }
        Ok(ScanGuard {
            active: &self.scanning,
            root_id,
        })
    }
}

struct ScanGuard<'a> {
    active: &'a Mutex<HashSet<i64>>,
    root_id: i64,
}

impl Drop for ScanGuard<'_> {
    fn drop(&mut self) {
        if let Ok(mut active) = self.active.lock() {
            active.remove(&self.root_id);
        }
    }
}

struct Slots {
    available: Mutex<usize>,
    released: Condvar,
}

impl Slots {
    fn new(count: usize) -> Self {
        Self {
            available: Mutex::new(count),
            released: Condvar::new(),
        }
    }

    fn take(&self) -> Slot<'_> {
        let count = self.available.lock().expect("Git scheduler mutex");
        let mut count = self
            .released
            .wait_while(count, |value| *value == 0)
            .expect("Git scheduler mutex");
        *count -= 1;
        Slot(self)
    }
}

struct Slot<'a>(&'a Slots);

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        *self.0.available.lock().expect("Git scheduler mutex") += 1;
        self.0.released.notify_one();
    }
}

struct RepoSource {
    inventory: Inventory,
    root_ids: Vec<i64>,
    available: bool,
}

fn cached_sources(store: &Store) -> Result<BTreeMap<String, RepoSource>, String> {
    let mut sources = BTreeMap::<String, RepoSource>::new();
    for CachedRepository {
        root_id,
        common_dir,
        metadata,
        available,
    } in store.cached_repositories().map_err(|e| e.to_string())?
    {
        let inventory: Inventory = serde_json::from_str(&metadata).map_err(|e| e.to_string())?;
        let source = sources.entry(common_dir).or_insert_with(|| RepoSource {
            inventory: inventory.clone(),
            root_ids: Vec::new(),
            available,
        });
        if !source.available && available {
            source.inventory = inventory;
            source.available = true;
        }
        source.root_ids.push(root_id);
    }
    Ok(sources)
}

#[tauri::command]
pub fn list_repositories(store: State<'_, Mutex<Store>>) -> Result<Vec<Repository>, String> {
    let store = store.lock().map_err(|_| "App state is unavailable")?;
    let hidden: HashSet<_> = store
        .hidden_repositories()
        .map_err(|e| e.to_string())?
        .into_iter()
        .collect();
    let mut repos: Vec<_> = cached_sources(&store)?
        .into_iter()
        .map(|(key, source)| {
            card(
                &source.inventory,
                source.root_ids,
                source.available,
                hidden.contains(&key),
            )
        })
        .collect();
    repos.sort_by(|left, right| {
        left.name
            .to_lowercase()
            .cmp(&right.name.to_lowercase())
            .then(left.id.cmp(&right.id))
    });
    Ok(repos)
}

#[tauri::command]
pub async fn scan_root(
    app: AppHandle,
    root_id: i64,
    updates: Channel<ScanUpdate>,
) -> Result<ScanResult, String> {
    tauri::async_runtime::spawn_blocking(move || run_scan(&app, root_id, &updates))
        .await
        .map_err(|error| error.to_string())?
}

fn run_scan(
    app: &AppHandle,
    root_id: i64,
    updates: &Channel<ScanUpdate>,
) -> Result<ScanResult, String> {
    let catalog = app.state::<Catalog>();
    let _scan = catalog.scan(root_id)?;
    let store = app.state::<Mutex<Store>>();
    let (root, hidden) = {
        let store = store.lock().map_err(|_| "App state is unavailable")?;
        let root = store
            .roots()
            .map_err(|e| e.to_string())?
            .into_iter()
            .find(|root| root.id == root_id)
            .ok_or("The folder was removed from the client")?;
        let hidden: HashSet<_> = store
            .hidden_repositories()
            .map_err(|e| e.to_string())?
            .into_iter()
            .collect();
        (root, hidden)
    };
    let git = catalog.git().map_err(|e| e.to_string())?;
    let entries = Mutex::new(BTreeMap::new());
    let had_errors = std::sync::atomic::AtomicBool::new(false);
    use std::sync::atomic::Ordering::Relaxed;

    let (tx, rx) = mpsc::sync_channel::<String>(SCAN_WORKERS * 2);
    let rx = Mutex::new(rx);
    let outcome = std::thread::scope(|scope| {
        for _ in 0..SCAN_WORKERS {
            scope.spawn(|| {
                loop {
                    let message = rx.lock().expect("Discovery queue mutex").recv();
                    let Ok(path) = message else { break };
                    let _slot = catalog.background_slots.take();
                    let repo =
                        repositories::inspect(Path::new(&path), |cwd, args| git.read(cwd, args));
                    let inventory = match repo {
                        Ok(repo) => repo,
                        Err(error) => {
                            had_errors.store(true, Relaxed);
                            let _ = updates.send(ScanUpdate::Warning {
                                path,
                                message: error.to_string(),
                            });
                            continue;
                        }
                    };
                    let modules =
                        repositories::read_submodules(&inventory.selected, |cwd, args| {
                            git.read(cwd, args)
                        });
                    let submodules = match modules {
                        Ok(modules) => modules,
                        Err(error) => {
                            let _ = updates.send(ScanUpdate::Warning {
                                path: path.clone(),
                                message: error.to_string(),
                            });
                            Vec::new()
                        }
                    };
                    save_candidate(
                        &store,
                        &entries,
                        &hidden,
                        root_id,
                        inventory.clone(),
                        updates,
                    );
                    for submodule in submodules {
                        let path = inventory.selected.root.join(submodule.path);
                        if !path.join(".git").exists()
                            || discovery::canonical_folder(&path).is_err()
                        {
                            continue;
                        }
                        if let Ok(module) =
                            repositories::inspect(&path, |cwd, args| git.read(cwd, args))
                        {
                            save_candidate(&store, &entries, &hidden, root_id, module, updates);
                        }
                    }
                }
            });
        }
        let outcome = discovery::scan(Path::new(&root.path), |event| match event {
            DiscoveryEvent::Candidate { path, .. } => {
                if updates
                    .send(ScanUpdate::Candidate { path: path.clone() })
                    .is_err()
                    || tx.send(path).is_err()
                {
                    ControlFlow::Break(())
                } else {
                    ControlFlow::Continue(())
                }
            }
            DiscoveryEvent::Issue { path, issue } => {
                had_errors.store(true, Relaxed);
                let update = ScanUpdate::Warning {
                    path: shown_path(&path),
                    message: format!("{issue:?}"),
                };
                if updates.send(update).is_err() {
                    ControlFlow::Break(())
                } else {
                    ControlFlow::Continue(())
                }
            }
        });
        drop(tx);
        outcome
    });

    let entries: Vec<_> = entries
        .into_inner()
        .map_err(|_| "Discovery results are unavailable")?
        .into_iter()
        .collect();
    let complete = outcome == ScanOutcome::Complete && !had_errors.load(Relaxed);
    store
        .lock()
        .map_err(|_| "App state is unavailable")?
        .apply_scan(root_id, &entries, complete)
        .map_err(|e| e.to_string())?;
    super::live::refresh_plan(app);
    Ok(ScanResult {
        complete,
        count: entries.len(),
    })
}

fn save_candidate(
    store: &Mutex<Store>,
    entries: &Mutex<BTreeMap<String, String>>,
    hidden: &HashSet<String>,
    root_id: i64,
    inventory: Inventory,
    updates: &Channel<ScanUpdate>,
) {
    if !inventory.worktrees.iter().any(|tree| !tree.bare) {
        return;
    }
    let key = raw_path(&inventory.selected.common_dir);
    let mut entries = entries.lock().expect("Discovery results mutex");
    if entries.contains_key(&key) {
        return;
    }
    let metadata = serde_json::to_string(&inventory).expect("Canonical paths are Unicode");
    entries.insert(key.clone(), metadata.clone());
    drop(entries);

    let saved = store.lock().ok().is_some_and(|mut store| {
        store
            .apply_scan(root_id, &[(key.clone(), metadata)], false)
            .is_ok()
    });
    if saved {
        let repository = card(&inventory, vec![root_id], true, hidden.contains(&key));
        let _ = updates.send(ScanUpdate::Repository { repository });
    }
}

#[tauri::command]
pub async fn checkout_status(
    app: AppHandle,
    checkout_id: String,
) -> Result<CheckoutStatus, String> {
    tauri::async_runtime::spawn_blocking(move || read_status(&app, &checkout_id))
        .await
        .map_err(|error| error.to_string())?
}

pub fn for_checkout<T>(
    app: &AppHandle,
    checkout_id: &str,
    action: impl FnOnce(&Git, &repositories::CheckoutIdentity) -> Result<T, String>,
) -> Result<T, String> {
    let store = app.state::<Mutex<Store>>();
    let (source, tree) = {
        let store = store.lock().map_err(|_| "App state is unavailable")?;
        let source = cached_sources(&store)?
            .into_values()
            .find(|source| {
                source.available
                    && source
                        .inventory
                        .worktrees
                        .iter()
                        .any(|tree| raw_path(&tree.path) == checkout_id)
            })
            .ok_or(
                "This checkout is unavailable. Refresh the repository list and choose it again.",
            )?;
        let tree = source
            .inventory
            .worktrees
            .iter()
            .find(|tree| raw_path(&tree.path) == checkout_id)
            .expect("checkout found")
            .path
            .clone();
        (source, tree)
    };
    let catalog = app.state::<Catalog>();
    let _slot = catalog.foreground_slots.take();
    let git = catalog.git().map_err(|e| e.to_string())?;
    let checkout = source
        .inventory
        .resolve_checkout(&tree, |cwd, args| git.read(cwd, args))
        .map_err(|e| e.to_string())?;
    action(&git, &checkout)
}

fn read_status(app: &AppHandle, checkout_id: &str) -> Result<CheckoutStatus, String> {
    for_checkout(app, checkout_id, |git, checkout| {
        let status = git
            .status(&checkout.root)
            .map_err(|error| error.to_string())?;
        let git_dir = absolute_git_dir(git, &checkout.root)?;
        let upstream = status.branch.upstream.map(|bytes| shown_git_path(&bytes));
        let [ahead, behind] = status.branch.ahead_behind.unwrap_or_default();
        let has_remote = upstream.is_some()
            || git
                .read(&checkout.root, &[OsStr::new("remote")])
                .map(|bytes| !bytes.is_empty())
                .unwrap_or(false);
        Ok(CheckoutStatus {
            branch: status.branch.head.and_then(|head| match head {
                BranchHead::Named(name) => Some(shown_git_path(&name)),
                BranchHead::Detached => None,
            }),
            head: status.branch.oid.and_then(|oid| match oid {
                BranchOid::Commit(value) => Some(value),
                BranchOid::Initial => None,
            }),
            upstream,
            ahead,
            behind,
            has_remote,
            operation: operation(&git_dir),
            files: status.entries.into_iter().filter_map(file_change).collect(),
        })
    })
}

pub fn absolute_git_dir(git: &Git, checkout: &Path) -> Result<PathBuf, String> {
    let output = git
        .read(
            checkout,
            &[OsStr::new("rev-parse"), OsStr::new("--absolute-git-dir")],
        )
        .map_err(|e| e.to_string())?;
    let path = std::str::from_utf8(&output)
        .map_err(|e| e.to_string())?
        .strip_suffix('\n')
        .ok_or("Missing Git directory")?;
    Ok(PathBuf::from(path))
}

fn operation(git_dir: &Path) -> Option<&'static str> {
    [
        ("rebase-merge", "Rebase in progress"),
        ("rebase-apply", "Rebase or patch application in progress"),
        ("MERGE_HEAD", "Merge in progress"),
        ("CHERRY_PICK_HEAD", "Cherry-pick in progress"),
        ("REVERT_HEAD", "Revert in progress"),
        ("BISECT_START", "Bisect in progress"),
        ("sequencer", "Git operation in progress"),
        ("index.lock", "Another tool is using Git here"),
    ]
    .into_iter()
    .find_map(|(marker, description)| git_dir.join(marker).exists().then_some(description))
}

fn file_change(entry: StatusEntry) -> Option<FileChange> {
    let (path, previous_path, index, worktree, kind) = match entry {
        StatusEntry::Ordinary { change } => (
            change.path,
            None,
            code(change.index),
            code(change.worktree),
            "ordinary",
        ),
        StatusEntry::RenamedOrCopied { change, rename } => (
            change.path,
            Some(shown_git_path(&rename.source)),
            code(change.index),
            code(change.worktree),
            "rename",
        ),
        StatusEntry::Unmerged { conflict } => (
            conflict.path,
            None,
            code(conflict.index),
            code(conflict.worktree),
            "conflict",
        ),
        StatusEntry::Untracked { path } => (path, None, "", "?", "untracked"),
        StatusEntry::Ignored { .. } => return None,
    };
    Some(FileChange {
        path: shown_git_path(&path),
        previous_path,
        index,
        worktree,
        kind,
    })
}

fn code(code: ChangeCode) -> &'static str {
    match code {
        ChangeCode::Unchanged => "",
        ChangeCode::Modified => "M",
        ChangeCode::TypeChanged => "T",
        ChangeCode::Added => "A",
        ChangeCode::Deleted => "D",
        ChangeCode::Renamed => "R",
        ChangeCode::Copied => "C",
        ChangeCode::Unmerged => "U",
    }
}

fn card(inventory: &Inventory, root_ids: Vec<i64>, available: bool, hidden: bool) -> Repository {
    let path = inventory
        .worktrees
        .iter()
        .find(|tree| tree.is_main)
        .map_or(&inventory.selected.root, |tree| &tree.path);
    let pattern = ToolSignatures::default();
    let checkouts = inventory
        .worktrees
        .iter()
        .filter(|tree| !tree.bare)
        .map(|tree| {
            let tool = pattern.label(tree).map(|tool| match tool {
                AgentTool::Claude => "claude",
                AgentTool::Codex => "codex",
                AgentTool::T3Code => "t3",
                AgentTool::Cursor => "cursor",
                AgentTool::Copilot => "copilot",
            });
            Checkout {
                id: raw_path(&tree.path),
                path: shown_path(&tree.path),
                branch: tree.branch.clone(),
                head: tree.head.clone(),
                main: tree.is_main,
                locked: tree.locked,
                available: available && !tree.prunable,
                tool,
            }
        })
        .collect();
    let name = path
        .file_name()
        .and_then(OsStr::to_str)
        .unwrap_or("Repository")
        .to_owned();
    Repository {
        id: raw_path(&inventory.selected.common_dir),
        name,
        path: shown_path(path),
        root_ids,
        available,
        hidden,
        checkouts,
    }
}

pub fn watch_sources(
    store: &Store,
) -> Result<(Vec<igc_core::store::Root>, Vec<Inventory>), String> {
    let roots = store.roots().map_err(|e| e.to_string())?;
    let repos = cached_sources(store)?
        .into_values()
        .filter(|repo| repo.available)
        .map(|repo| repo.inventory)
        .collect();
    Ok((roots, repos))
}

pub fn raw_path(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

pub fn shown_path(path: &Path) -> String {
    let path = raw_path(path);
    if let Some(unc) = path.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{unc}");
    }
    if let Some(ordinary) = path.strip_prefix(r"\\?\")
        && ordinary.as_bytes().get(1) == Some(&b':')
    {
        return ordinary.into();
    }
    path
}

fn shown_git_path(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}
