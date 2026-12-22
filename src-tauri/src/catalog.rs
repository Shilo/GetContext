use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, btree_map::Entry};
use std::ffi::OsStr;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, mpsc};
use std::time::{Duration, Instant};

use getcontext_core::cleanup::volume;
use getcontext_core::discovery::{
    self, CandidateKind, DiscoveryEvent, DiscoveryIssue, ScanLimits, ScanOutcome,
};
use getcontext_core::git::turns::reading;
use getcontext_core::git::write::Operation;
use getcontext_core::git::{BranchHead, BranchOid, ChangeCode, Git, GitError, Status, StatusEntry};
use getcontext_core::repositories::{
    self, AgentTool, Repository as Inventory, RepositoryError, ToolSignatures,
};
use getcontext_core::store::{CachedRepository, Store};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State, ipc::Channel};

use super::shell::UntrustedFolder;

const SCAN_WORKERS: usize = 6;
const CANCEL_CHECK: Duration = Duration::from_millis(20);
/// Every read asks for Git. Without one, look again only this often.
const GIT_RETRY: Duration = Duration::from_secs(10);
/// A network folder answers directory reads many times slower.
const REMOTE_LIMITS: ScanLimits = ScanLimits {
    max_depth: 8,
    max_entries: 25_000,
};

pub struct Catalog {
    git: Mutex<GitState>,
    untrusted: Mutex<BTreeMap<i64, BTreeSet<UntrustedFolder>>>,
    scanning: Mutex<HashMap<i64, Arc<AtomicBool>>>,
    background_slots: Slots,
    foreground_slots: Slots,
}

#[derive(Default)]
enum GitState {
    #[default]
    Unknown,
    Found(Git),
    Failed(GitError, Instant),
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
    /// On a network share or in WSL: read at intervals and slower.
    network: bool,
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
    Candidate {
        path: String,
    },
    Repository {
        repository: Repository,
    },
    Warning {
        path: String,
        message: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        code: Option<WarningCode>,
    },
}

/// Warnings the interface can act on.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum WarningCode {
    /// Git refuses the folder because of who owns it. See `untrusted_folders`.
    Ownership,
    /// The folder is too large or too deep to scan to the end.
    Limit,
}

#[derive(Serialize)]
pub struct ScanResult {
    complete: bool,
    count: usize,
}

/// Why Git could not read a folder during a scan.
enum ReadFailure {
    Untrusted { directory: String },
    Other(String),
}

impl std::fmt::Display for ReadFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Untrusted { .. } => f.write_str(
                "Another Windows user owns this folder, so Git won’t read it until you trust it.",
            ),
            Self::Other(message) => f.write_str(message),
        }
    }
}

impl From<&str> for ReadFailure {
    fn from(message: &str) -> Self {
        Self::Other(message.to_owned())
    }
}

impl From<GitError> for ReadFailure {
    fn from(error: GitError) -> Self {
        match error.safe_directory() {
            Some(directory) => Self::Untrusted { directory },
            None => Self::Other(error.to_string()),
        }
    }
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
    /// A merge, rebase or similar that waits to be finished or aborted.
    operation: Option<Operation>,
    /// Another tool holds `index.lock` at this moment.
    locked: bool,
    /// The branch follows a remote branch that no longer exists.
    upstream_gone: bool,
    /// A push must first give this branch a remote branch of its own name.
    publish: bool,
    stash_count: u64,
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
            git: Mutex::default(),
            untrusted: Mutex::default(),
            scanning: Mutex::new(HashMap::new()),
            background_slots: Slots::new(SCAN_WORKERS),
            foreground_slots: Slots::new(2),
        }
    }
}

impl Catalog {
    pub fn git(&self) -> Result<Git, GitError> {
        let mut state = self.git.lock().expect("Git detector mutex");
        match &*state {
            // An update can move Git while the app runs.
            GitState::Found(git) if git.executable().is_file() => return Ok(git.clone()),
            GitState::Failed(error, at) if at.elapsed() < GIT_RETRY => return Err(error.clone()),
            _ => {}
        }
        let found = Git::detect();
        *state = match &found {
            Ok(git) => GitState::Found(git.clone()),
            Err(error) => GitState::Failed(error.clone(), Instant::now()),
        };
        found
    }

    /// Looks again now, for a user who just installed Git.
    pub fn retry_git(&self) -> Result<Git, GitError> {
        {
            let mut state = self.git.lock().expect("Git detector mutex");
            if matches!(*state, GitState::Failed(..)) {
                *state = GitState::Unknown;
            }
        }
        self.git()
    }

    pub fn untrusted(&self) -> Vec<UntrustedFolder> {
        let folders: BTreeSet<_> = self
            .untrusted
            .lock()
            .expect("Untrusted folders mutex")
            .values()
            .flatten()
            .cloned()
            .collect();
        folders.into_iter().collect()
    }

    pub fn trusted(&self, directory: &str) {
        for folders in self
            .untrusted
            .lock()
            .expect("Untrusted folders mutex")
            .values_mut()
        {
            folders.retain(|folder| folder.directory != directory);
        }
    }

    fn scan(&self, root_id: i64, cancel: Arc<AtomicBool>) -> Result<ScanGuard<'_>, String> {
        let mut active = self
            .scanning
            .lock()
            .map_err(|_| "Discovery is unavailable")?;
        if active.contains_key(&root_id) {
            return Err("A scan is already running for this folder".into());
        }
        active.insert(root_id, cancel);
        Ok(ScanGuard {
            active: &self.scanning,
            root_id,
        })
    }

    pub fn cancel_removed_roots(&self, roots: &[getcontext_core::store::Root]) {
        if let Ok(mut untrusted) = self.untrusted.lock() {
            untrusted.retain(|id, _| roots.iter().any(|root| root.id == *id));
        }
        if let Ok(active) = self.scanning.lock() {
            for (id, cancel) in active.iter() {
                if !roots.iter().any(|root| root.id == *id) {
                    cancel.store(true, Relaxed);
                }
            }
        }
    }
}

struct ScanGuard<'a> {
    active: &'a Mutex<HashMap<i64, Arc<AtomicBool>>>,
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

    fn take_for_scan(&self, cancel: &AtomicBool) -> Option<Slot<'_>> {
        let mut count = self.available.lock().expect("Git scheduler mutex");
        while *count == 0 && !cancel.load(Relaxed) {
            (count, _) = self
                .released
                .wait_timeout(count, CANCEL_CHECK)
                .expect("Git scheduler mutex");
        }
        if cancel.load(Relaxed) {
            return None;
        }
        *count -= 1;
        Some(Slot(self))
    }
}

struct Slot<'a>(&'a Slots);

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        *self.0.available.lock().expect("Git scheduler mutex") += 1;
        self.0.released.notify_all();
    }
}

#[derive(Default, Deserialize, Serialize)]
struct RootObservation {
    #[serde(default, skip_serializing)]
    selected: Option<LegacyDiscoveryLocation>,
    #[serde(default)]
    locations: BTreeSet<PathBuf>,
    #[serde(default)]
    declarations: BTreeMap<PathBuf, BTreeSet<PathBuf>>,
}

#[derive(Deserialize)]
struct LegacyDiscoveryLocation {
    root: PathBuf,
}

impl RootObservation {
    fn load(metadata: &str) -> Result<Self, String> {
        let mut cached: Self = serde_json::from_str(metadata).map_err(|e| e.to_string())?;
        if cached.locations.is_empty()
            && let Some(selected) = cached.selected.take()
        {
            cached.locations.insert(selected.root);
        }
        Ok(cached)
    }

    fn serialize(&self) -> Result<String, String> {
        serde_json::to_string(self).map_err(|e| e.to_string())
    }
}

pub struct RepoSource {
    pub inventory: Inventory,
    pub root_ids: BTreeSet<i64>,
    pub available: bool,
    pub declarations: BTreeMap<PathBuf, BTreeSet<PathBuf>>,
}

fn merge_sources(rows: Vec<CachedRepository>) -> Result<BTreeMap<String, RepoSource>, String> {
    let mut sources = BTreeMap::<String, RepoSource>::new();
    for CachedRepository {
        root_id,
        common_dir,
        metadata,
        available,
        latest_inventory,
    } in rows
    {
        // Available memberships arrive newest first. The inventory is shared
        // across roots and survives removal of the newest observation's root.
        let source = match sources.entry(common_dir) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => entry.insert(RepoSource {
                inventory: serde_json::from_str(&latest_inventory).map_err(|e| e.to_string())?,
                root_ids: BTreeSet::new(),
                declarations: BTreeMap::new(),
                available,
            }),
        };
        if available {
            for (owner, modules) in RootObservation::load(&metadata)?.declarations {
                source.declarations.entry(owner).or_insert(modules);
            }
        }
        source.root_ids.insert(root_id);
    }
    Ok(sources)
}

fn cached_sources(store: &Store) -> Result<BTreeMap<String, RepoSource>, String> {
    merge_sources(store.cached_repositories().map_err(|e| e.to_string())?)
}

// Async keeps a busy database from freezing the window.
#[tauri::command]
pub async fn list_repositories(store: State<'_, Mutex<Store>>) -> Result<Vec<Repository>, String> {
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
                source.root_ids.into_iter().collect(),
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
pub async fn set_repository_hidden(
    store: State<'_, Mutex<Store>>,
    repository_id: String,
    hidden: bool,
) -> Result<(), String> {
    let store = store.lock().map_err(|_| "App state is unavailable")?;
    if !cached_sources(&store)?.contains_key(&repository_id) {
        return Err("The repository is no longer in your saved folders.".into());
    }
    store
        .set_repository_hidden(&repository_id, hidden)
        .map_err(|error| error.to_string())
}

#[cfg(windows)]
pub fn register_clone(
    app: &AppHandle,
    git: &Git,
    path: &Path,
) -> Result<(getcontext_core::store::Root, Repository), String> {
    let inventory = repositories::inspect(path, |cwd, args| git.read(cwd, args))
        .map_err(|error| error.to_string())?;
    let path = discovery::canonical_folder(path).map_err(|error| error.to_string())?;
    let key = raw_path(&inventory.selected.common_dir);
    let metadata = serde_json::to_string(&inventory).map_err(|error| error.to_string())?;
    let observation = RootObservation {
        locations: BTreeSet::from([inventory.selected.root.clone()]),
        ..RootObservation::default()
    };
    let store = app.state::<Mutex<Store>>();
    let mut store = store.lock().map_err(|_| "App state is unavailable")?;
    let root = store
        .register_clone(&path, &key, &metadata, &observation.serialize()?)
        .map_err(|error| error.to_string())?;
    let sources = merge_sources(store.cached_repository(&key).map_err(|e| e.to_string())?)?;
    let root_ids = sources[&key].root_ids.iter().copied().collect();
    Ok((root, card(&inventory, root_ids, true, false)))
}

struct CancelScan(Arc<AtomicBool>);

impl Drop for CancelScan {
    fn drop(&mut self) {
        self.0.store(true, Relaxed);
    }
}

#[tauri::command]
pub async fn scan_root(
    app: AppHandle,
    root_id: i64,
    updates: Channel<ScanUpdate>,
    cleanup: Option<bool>,
) -> Result<ScanResult, String> {
    let cancel = CancelScan(Arc::default());
    let worker_cancel = cancel.0.clone();
    tauri::async_runtime::spawn_blocking(move || {
        run_scan(
            &app,
            root_id,
            &updates,
            worker_cancel,
            cleanup.unwrap_or(false),
        )
    })
    .await
    .map_err(|error| error.to_string())?
}

fn run_scan(
    app: &AppHandle,
    root_id: i64,
    updates: &Channel<ScanUpdate>,
    cancel: Arc<AtomicBool>,
    cleanup: bool,
) -> Result<ScanResult, String> {
    let catalog = app.state::<Catalog>();
    let _guard = catalog.scan(root_id, cancel.clone())?;
    let store = app.state::<Mutex<Store>>();
    let root = store
        .lock()
        .map_err(|_| "App state is unavailable")?
        .roots()
        .map_err(|e| e.to_string())?
        .into_iter()
        .find(|root| root.id == root_id)
        .ok_or("The folder was removed from the client")?;
    if cleanup && !volume::local(Path::new(&root.path)) {
        return Err("Free up space only checks fixed local drives.".into());
    }
    // Arm a newly added root before traversing it. The catalog can stream its
    // first checkout while discovery is still working through other folders.
    super::live::ensure_root_watched(app, root_id);
    let git = catalog.git().map_err(|e| e.to_string())?;
    let scan = Scan {
        root_id,
        cleanup,
        store: &store,
        updates,
        cancel: &cancel,
        unresolved: Mutex::default(),
        untrusted: Mutex::default(),
        seen: Mutex::default(),
        error: Mutex::default(),
    };
    let (tx, rx) = mpsc::sync_channel::<String>(SCAN_WORKERS * 2);
    let rx = Mutex::new(rx);
    let outcome = std::thread::scope(|scope| {
        for _ in 0..SCAN_WORKERS {
            let scan = &scan;
            let rx = &rx;
            let catalog = &catalog;
            let git = &git;
            scope.spawn(move || {
                while !scan.cancelled() {
                    let message = rx.lock().expect("Discovery queue mutex").recv();
                    let Ok(path) = message else { break };
                    let Some(_slot) = catalog.background_slots.take_for_scan(scan.cancel) else {
                        break;
                    };
                    if let Err(error) = scan.inspect(Path::new(&path), git) {
                        scan.error.lock().unwrap().get_or_insert(error);
                        scan.cancel.store(true, Relaxed);
                    }
                }
            });
        }
        let limits = if root.checkout_only {
            ScanLimits {
                max_depth: 0,
                max_entries: 1,
            }
        } else if volume::remote(Path::new(&root.path)) {
            REMOTE_LIMITS
        } else {
            ScanLimits::default()
        };
        let outcome = discovery::scan_with_limits(
            &[Path::new(&root.path)],
            limits,
            || scan.cancelled(),
            |event| match event {
                DiscoveryEvent::Candidate { path, .. } => {
                    scan.send(ScanUpdate::Candidate { path: path.clone() })?;
                    queue_candidate(&tx, path, scan.cancel)
                }
                DiscoveryEvent::Issue { path, issue } => scan.discovery_issue(&path, issue),
            },
        );
        drop(tx);
        if root.checkout_only && outcome == ScanOutcome::DepthLimitReached {
            return ScanOutcome::Complete;
        }
        if let Some(message) = limit_message(outcome, limits) {
            let _ = scan.send(ScanUpdate::Warning {
                path: shown_path(Path::new(&root.path)),
                message,
                code: Some(WarningCode::Limit),
            });
        }
        outcome
    });

    if !cancel.load(Relaxed)
        && let Ok(mut untrusted) = catalog.untrusted.lock()
    {
        untrusted.insert(root_id, std::mem::take(&mut scan.untrusted.lock().unwrap()));
    }
    let result = scan.finish(outcome);
    super::live::refresh_plan(app);
    result
}

fn limit_message(outcome: ScanOutcome, limits: ScanLimits) -> Option<String> {
    let reached = match outcome {
        ScanOutcome::EntryLimitReached => format!(
            "The scan stopped after {} files and folders",
            limits.max_entries
        ),
        ScanOutcome::DepthLimitReached => format!(
            "Folders more than {} levels down were not searched",
            limits.max_depth
        ),
        ScanOutcome::Complete | ScanOutcome::Cancelled => return None,
    };
    Some(format!(
        "{reached}. If a repository is missing, add the folder that holds it instead of this one."
    ))
}

fn queue_candidate(
    tx: &mpsc::SyncSender<String>,
    mut path: String,
    cancel: &AtomicBool,
) -> ControlFlow<()> {
    while !cancel.load(Relaxed) {
        match tx.try_send(path) {
            Ok(()) => return ControlFlow::Continue(()),
            Err(mpsc::TrySendError::Full(pending)) => {
                path = pending;
                std::thread::sleep(CANCEL_CHECK);
            }
            Err(mpsc::TrySendError::Disconnected(_)) => break,
        }
    }
    ControlFlow::Break(())
}

struct Scan<'a> {
    root_id: i64,
    cleanup: bool,
    store: &'a Mutex<Store>,
    updates: &'a Channel<ScanUpdate>,
    cancel: &'a AtomicBool,
    unresolved: Mutex<BTreeSet<PathBuf>>,
    untrusted: Mutex<BTreeSet<UntrustedFolder>>,
    seen: Mutex<BTreeMap<String, BTreeSet<PathBuf>>>,
    error: Mutex<Option<String>>,
}

impl Scan<'_> {
    fn cancelled(&self) -> bool {
        self.cancel.load(Relaxed)
    }

    fn send(&self, update: ScanUpdate) -> ControlFlow<()> {
        if !self.cancelled() && self.updates.send(update).is_ok() {
            ControlFlow::Continue(())
        } else {
            self.cancel.store(true, Relaxed);
            ControlFlow::Break(())
        }
    }

    fn warn(&self, path: &Path, unresolved: bool, message: String) -> ControlFlow<()> {
        self.warn_with(path, unresolved, message, None)
    }

    fn warn_with(
        &self,
        path: &Path,
        unresolved: bool,
        message: String,
        code: Option<WarningCode>,
    ) -> ControlFlow<()> {
        if unresolved {
            self.unresolved.lock().unwrap().insert(scope_path(path));
        }
        self.send(ScanUpdate::Warning {
            path: shown_path(path),
            message,
            code,
        })
    }

    /// Keeps every folder that waits for trust, not only the first warning.
    fn refused(&self, path: &Path, error: &RepositoryError<ReadFailure>) -> Option<WarningCode> {
        let RepositoryError::Git(ReadFailure::Untrusted { directory }) = error else {
            return None;
        };
        self.untrusted.lock().unwrap().insert(UntrustedFolder {
            path: shown_path(path),
            directory: directory.clone(),
        });
        Some(WarningCode::Ownership)
    }

    fn discovery_issue(&self, path: &Path, issue: DiscoveryIssue) -> ControlFlow<()> {
        self.warn(path, !confirmed_absence(path, issue), issue.to_string())
    }

    fn inspect(&self, path: &Path, git: &Git) -> Result<(), String> {
        let read = |cwd: &Path, args: &[&OsStr]| {
            if self.cancelled() {
                return Err("Discovery was cancelled".into());
            }
            // A cleanup rescan also refreshes the catalog. Apply the local
            // registration gate before Git inspects each discovery candidate.
            if self.cleanup && args.first() == Some(&OsStr::new("rev-parse")) {
                use getcontext_core::cleanup::preflight;
                match std::fs::symlink_metadata(cwd.join(".git")) {
                    Ok(_) => {
                        preflight::checkout(cwd)?;
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                        preflight::registrations(cwd)?
                    }
                    Err(_) => return Err(preflight::REGISTRATION.into()),
                }
            }
            git.read(cwd, args).map_err(ReadFailure::from)
        };
        let inventory = match repositories::inspect(path, read) {
            Ok(repo) => repo,
            Err(error) => {
                let unresolved = !discovery::canonical_folder(path)
                    .is_err_and(|issue| confirmed_absence(path, issue));
                let code = self.refused(path, &error);
                let _ = self.warn_with(path, unresolved, error.to_string(), code);
                return Ok(());
            }
        };
        let owner = inventory.selected.root.clone();
        let declarations = match repositories::read_submodules(&inventory.selected, read) {
            Ok(modules) => Some(
                modules
                    .into_iter()
                    .map(|module| owner.join(module.path))
                    .collect(),
            ),
            Err(error) => {
                let _ = self.warn(
                    &owner,
                    true,
                    format!("Cannot read submodule declarations: {error}"),
                );
                None
            }
        };
        self.observe(inventory, declarations.as_ref())?;
        for path in declarations.into_iter().flatten() {
            if self.cancelled() {
                break;
            }
            let Some(candidate) = self.submodule_candidate(&path) else {
                continue;
            };
            match repositories::inspect(Path::new(&candidate), read) {
                Ok(module) => self.observe(module, None)?,
                Err(error) => {
                    let code = self.refused(&path, &error);
                    let message = format!("Cannot inspect submodule: {error}");
                    let _ = self.warn_with(&path, true, message, code);
                }
            }
        }
        Ok(())
    }

    fn submodule_candidate(&self, path: &Path) -> Option<String> {
        let mut candidate = None;
        // Check just the declared directory using the same marker and
        // reparse-point rules as the ordinary discovery pass.
        discovery::scan_with_limits(
            &[path],
            ScanLimits {
                max_depth: 0,
                max_entries: 1,
            },
            || self.cancelled(),
            |event| match event {
                DiscoveryEvent::Candidate {
                    path,
                    kind: CandidateKind::GitFile | CandidateKind::GitDirectory,
                } => {
                    candidate = Some(path);
                    ControlFlow::Continue(())
                }
                DiscoveryEvent::Issue { issue, .. } if !confirmed_absence(path, issue) => {
                    self.warn(path, true, format!("Cannot check submodule. {issue}"))
                }
                _ => ControlFlow::Continue(()),
            },
        );
        candidate
    }

    fn observe(
        &self,
        inventory: Inventory,
        declarations: Option<&BTreeSet<PathBuf>>,
    ) -> Result<(), String> {
        if self.cancelled() || !inventory.worktrees.iter().any(|tree| !tree.bare) {
            return Ok(());
        }
        let mut store = self.store.lock().map_err(|_| "App state is unavailable")?;
        if self.cancelled() {
            return Ok(());
        }
        let key = raw_path(&inventory.selected.common_dir);
        let location = inventory.selected.root.clone();
        let is_new = self
            .seen
            .lock()
            .unwrap()
            .entry(key.clone())
            .or_default()
            .insert(scope_path(&location));
        if !is_new {
            return Ok(());
        }

        // Serialize cache updates and their stream sends across overlapping scans.
        let repository = cache_observation(&mut store, self.root_id, inventory, declarations)?;
        let _ = self.send(ScanUpdate::Repository { repository });
        Ok(())
    }

    fn finish(self, outcome: ScanOutcome) -> Result<ScanResult, String> {
        let seen = self.seen.into_inner().unwrap();
        let mut unresolved = self.unresolved.into_inner().unwrap();
        let complete = outcome == ScanOutcome::Complete && !self.cancel.load(Relaxed);
        // A folder that is too large never completes. Its known repositories
        // are still checked, one by one, so a deleted one is noticed.
        let limited = matches!(
            outcome,
            ScanOutcome::EntryLimitReached | ScanOutcome::DepthLimitReached
        ) && !self.cancel.load(Relaxed);
        if let Some(error) = self.error.into_inner().unwrap() {
            return Err(error);
        }
        if limited {
            let known = known_locations(self.store, self.root_id)?;
            unresolved.extend(
                known
                    .into_iter()
                    .filter(|path| discovery::holds_repository(path) != Some(false)),
            );
        }
        if complete || limited {
            let mut store = self.store.lock().map_err(|_| "App state is unavailable")?;
            if !self.cancel.load(Relaxed) {
                reconcile_root(&mut store, self.root_id, &seen, &unresolved)?;
            }
        }
        Ok(ScanResult {
            complete: complete && unresolved.is_empty() && !self.cancel.load(Relaxed),
            count: seen.len(),
        })
    }
}

fn known_locations(store: &Mutex<Store>, root_id: i64) -> Result<Vec<PathBuf>, String> {
    let rows = store
        .lock()
        .map_err(|_| "App state is unavailable")?
        .cached_root(root_id)
        .map_err(|e| e.to_string())?;
    let mut paths = Vec::new();
    for row in rows.iter().filter(|row| row.available) {
        let observation = RootObservation::load(&row.metadata)?;
        paths.extend(observation.locations.iter().map(|path| scope_path(path)));
    }
    Ok(paths)
}

fn cache_observation(
    store: &mut Store,
    root_id: i64,
    mut inventory: Inventory,
    declarations: Option<&BTreeSet<PathBuf>>,
) -> Result<Repository, String> {
    let key = raw_path(&inventory.selected.common_dir);
    let previous = store.cached_repository(&key).map_err(|e| e.to_string())?;
    // When Git lists a separate administrative directory as the main checkout,
    // retain a previously confirmed location with freshly checked availability.
    let common_dir = &inventory.selected.common_dir;
    let unresolved_main = inventory.worktrees.first().is_some_and(|tree| {
        !tree.available() && !tree.bare && scope_path(&tree.path) == scope_path(common_dir)
    });
    if unresolved_main && let Some(row) = previous.first() {
        let last: Inventory =
            serde_json::from_str(&row.latest_inventory).map_err(|e| e.to_string())?;
        if let Some(main) = last.worktrees.first().filter(|tree| {
            tree.is_main && !tree.bare && scope_path(&tree.path) != scope_path(common_dir)
        }) {
            inventory.worktrees[0].present =
                repositories::checkout_marker_matches(&main.path, common_dir, common_dir);
            inventory.worktrees[0].path = main.path.clone();
        }
    }
    let location = inventory.selected.root.clone();
    let mut cached = previous
        .iter()
        .find(|row| row.root_id == root_id)
        .map(|row| RootObservation::load(&row.metadata))
        .transpose()?
        .unwrap_or_default();
    cached.locations.insert(location.clone());
    if let Some(declarations) = declarations {
        cached.declarations.insert(location, declarations.clone());
    }
    let metadata = serde_json::to_string(&inventory).map_err(|e| e.to_string())?;
    store
        .cache_repository(root_id, &key, &metadata, &cached.serialize()?)
        .map_err(|e| e.to_string())?;

    let mut sources = merge_sources(store.cached_repository(&key).map_err(|e| e.to_string())?)?;
    let source = sources
        .remove(&key)
        .ok_or("The repository disappeared from the cache")?;
    let hidden = store
        .is_repository_hidden(&key)
        .map_err(|e| e.to_string())?;
    Ok(card(
        &source.inventory,
        source.root_ids.into_iter().collect(),
        source.available,
        hidden,
    ))
}

fn reconcile_root(
    store: &mut Store,
    root_id: i64,
    seen: &BTreeMap<String, BTreeSet<PathBuf>>,
    unresolved: &BTreeSet<PathBuf>,
) -> Result<(), String> {
    let mut entries = Vec::new();
    for row in store.cached_root(root_id).map_err(|e| e.to_string())? {
        if !row.available {
            continue;
        }
        let mut cached = RootObservation::load(&row.metadata)?;
        let was_present = cached.locations.len();
        cached.locations.retain(|path| {
            let path = scope_path(path);
            seen.get(&row.common_dir)
                .is_some_and(|locations| locations.contains(&path))
                || path
                    .ancestors()
                    .any(|ancestor| unresolved.contains(ancestor))
        });
        if cached.locations.is_empty() {
            entries.push((row.common_dir, None));
        } else if cached.locations.len() != was_present {
            cached
                .declarations
                .retain(|path, _| cached.locations.contains(path));
            entries.push((row.common_dir, Some(cached.serialize()?)));
        }
    }
    store
        .reconcile_repositories(root_id, &entries)
        .map_err(|e| e.to_string())
}

fn scope_path(path: &Path) -> PathBuf {
    PathBuf::from(shown_path(path))
}

fn confirmed_absence(path: &Path, issue: DiscoveryIssue) -> bool {
    issue == DiscoveryIssue::NotDirectory
        || (issue == DiscoveryIssue::Missing
            && path
                .ancestors()
                .filter(|ancestor| ancestor.has_root())
                .last()
                .is_some_and(|anchor| anchor.is_dir()))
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

/// For a read somebody is waiting for. It holds one of a few slots, so nothing
/// that waits for a network, a hook or a person belongs in `action`.
pub fn for_checkout<T>(
    app: &AppHandle,
    checkout_id: &str,
    action: impl FnOnce(&Git, &repositories::CheckoutIdentity) -> Result<T, String>,
) -> Result<T, String> {
    let catalog = app.state::<Catalog>();
    read_checkout(app, checkout_id, &catalog.foreground_slots, action)
}

/// Finding the checkout and reading it each take a slot. Waiting for a write
/// in the same repository takes none, so other repositories keep loading.
fn read_checkout<T>(
    app: &AppHandle,
    checkout_id: &str,
    slots: &Slots,
    action: impl FnOnce(&Git, &repositories::CheckoutIdentity) -> Result<T, String>,
) -> Result<T, String> {
    let (git, checkout) = find_checkout(app, checkout_id, slots)?;
    let _turn = reading(&checkout.common_dir, || slots.take());
    action(&git, &checkout)
}

fn find_checkout(
    app: &AppHandle,
    checkout_id: &str,
    slots: &Slots,
) -> Result<(Git, repositories::CheckoutIdentity), String> {
    let _slot = slots.take();
    with_checkout(app, checkout_id, |git, checkout| {
        Ok((git.clone(), checkout.clone()))
    })
}

/// For a write the user clicked. Finding the checkout takes a read slot, the
/// write itself takes none: a slow push, hook or signing prompt then never
/// keeps a review from loading. The repository write guard orders the writes.
pub fn for_checkout_write<T>(
    app: &AppHandle,
    checkout_id: &str,
    action: impl FnOnce(&Git, &repositories::CheckoutIdentity) -> Result<T, String>,
) -> Result<T, String> {
    let catalog = app.state::<Catalog>();
    let (git, checkout) = find_checkout(app, checkout_id, &catalog.foreground_slots)?;
    action(&git, &checkout)
}

/// For reads nobody is waiting on. They share the discovery scan's slots, so
/// the checkout on screen keeps its own.
pub fn for_background_checkout<T>(
    app: &AppHandle,
    checkout_id: &str,
    action: impl FnOnce(&Git, &repositories::CheckoutIdentity) -> Result<T, String>,
) -> Result<T, String> {
    let catalog = app.state::<Catalog>();
    read_checkout(app, checkout_id, &catalog.background_slots, action)
}

fn with_checkout<T>(
    app: &AppHandle,
    checkout_id: &str,
    action: impl FnOnce(&Git, &repositories::CheckoutIdentity) -> Result<T, String>,
) -> Result<T, String> {
    let (common, _, _): (String, String, Option<String>) = serde_json::from_str(checkout_id)
        .map_err(|_| "Refresh the repository list and choose this folder again.")?;
    let catalog = app.state::<Catalog>();
    let store = app.state::<Mutex<Store>>();
    let (source, tree) = {
        let store = store.lock().map_err(|_| "App state is unavailable")?;
        let unavailable =
            "This folder is unavailable. Refresh the repository list and choose it again.";
        let mut sources = merge_sources(
            store
                .cached_repository(&common)
                .map_err(|e| e.to_string())?,
        )?;
        let source = sources
            .remove(&common)
            .filter(|source| source.available)
            .ok_or(unavailable)?;
        let tree = source
            .inventory
            .worktrees
            .iter()
            .find(|tree| tree.available() && checkout_key(&source.inventory, tree) == checkout_id)
            .ok_or(unavailable)?
            .path
            .clone();
        (source, tree)
    };
    let git = catalog.git().map_err(|e| e.to_string())?;
    let checkout = source
        .inventory
        .resolve_checkout(&tree, |cwd, args| git.read(cwd, args))
        .map_err(|e| e.to_string())?;
    action(&git, &checkout)
}

fn read_status(app: &AppHandle, checkout_id: &str) -> Result<CheckoutStatus, String> {
    for_checkout(app, checkout_id, |git, checkout| {
        let (status, has_remote) = git
            .status_with_remote(&checkout.root)
            .map_err(|error| error.to_string())?;
        Ok(describe_status(&checkout.git_dir, status, has_remote))
    })
}

pub(super) fn describe_status(git_dir: &Path, status: Status, has_remote: bool) -> CheckoutStatus {
    let branch = status.branch.head.and_then(|head| match head {
        BranchHead::Named(name) => Some(shown_git_path(&name)),
        BranchHead::Detached => None,
    });
    let head = status.branch.oid.and_then(|oid| match oid {
        BranchOid::Commit(value) => Some(value),
        BranchOid::Initial => None,
    });
    let upstream = status.branch.upstream.map(|bytes| shown_git_path(&bytes));
    // Git leaves the counts out when the upstream ref does not exist, and also
    // while the branch itself has no commit.
    let upstream_gone =
        upstream.is_some() && head.is_some() && status.branch.ahead_behind.is_none();
    let followed = upstream
        .as_deref()
        .and_then(|upstream| upstream.split_once('/'))
        .map(|(_remote, name)| name);
    let publish = has_remote
        && head.is_some()
        && branch.is_some()
        && (upstream_gone || followed != branch.as_deref());
    let [ahead, behind] = status.branch.ahead_behind.unwrap_or_default();
    CheckoutStatus {
        branch,
        head,
        upstream,
        ahead,
        behind,
        has_remote,
        // An unreadable Git folder is not a safe place to write either.
        operation: Operation::detect(git_dir).unwrap_or(Some(Operation::Other)),
        locked: git_dir.join("index.lock").exists(),
        upstream_gone,
        publish,
        stash_count: status.stash_count.unwrap_or_default(),
        files: status.entries.into_iter().filter_map(file_change).collect(),
    }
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
        // A repository inside this one. Git lists the folder, not its files.
        StatusEntry::Untracked { path } if path.ends_with(b"/") => return None,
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
        .find(|tree| {
            tree.is_main
                && (tree.bare
                    || scope_path(&tree.path) != scope_path(&inventory.selected.common_dir))
        })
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
                id: checkout_key(inventory, tree),
                path: shown_path(&tree.path),
                branch: tree.branch.clone(),
                head: tree.head.clone(),
                main: tree.is_main,
                locked: tree.locked,
                available: available && tree.available(),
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
        network: volume::remote(path) || volume::remote(&inventory.selected.common_dir),
        checkouts,
    }
}

pub fn checkout_key(inventory: &Inventory, tree: &repositories::Worktree) -> String {
    serde_json::to_string(&(
        raw_path(&inventory.selected.common_dir),
        shown_path(&tree.path),
        tree.git_dir.as_deref().map(raw_path),
    ))
    .expect("Checkout identity strings serialize")
}

pub fn watch_sources(
    store: &Store,
) -> Result<(Vec<getcontext_core::store::Root>, Vec<RepoSource>), String> {
    let roots = store.roots().map_err(|e| e.to_string())?;
    let repos = cached_sources(store)?
        .into_values()
        .filter(|repo| repo.available)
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct TestStore(PathBuf);

    impl TestStore {
        fn new() -> Self {
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            Self(std::env::temp_dir().join(format!(
                "getcontext-catalog-{}-{stamp}.db",
                std::process::id()
            )))
        }

        fn open(&self) -> Store {
            Store::open(&self.0).unwrap()
        }
    }

    impl Drop for TestStore {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    fn inventory(path: &str, branch: &str) -> Inventory {
        let root = PathBuf::from(path);
        let git_dir = root.join(".git");
        Inventory {
            selected: repositories::CheckoutIdentity {
                root: root.clone(),
                common_dir: git_dir.clone(),
                git_dir: git_dir.clone(),
                bare: false,
            },
            worktrees: vec![repositories::Worktree {
                path: root,
                branch: Some(branch.to_owned()),
                is_main: true,
                git_dir: Some(git_dir),
                present: true,
                ..repositories::Worktree::default()
            }],
        }
    }

    fn described(git_dir: &Path, porcelain: &str) -> serde_json::Value {
        let status =
            getcontext_core::git::parse_status(porcelain.replace('\n', "\0").as_bytes()).unwrap();
        serde_json::to_value(describe_status(git_dir, status, true)).unwrap()
    }

    #[test]
    fn status_says_when_a_push_must_publish() {
        let git_dir = Path::new("no such folder");
        let oid = format!("# branch.oid {}\n", "a".repeat(40));
        let publish = |rest: &str| {
            let status = described(git_dir, &format!("{oid}{rest}"));
            (status["publish"].clone(), status["upstreamGone"].clone())
        };
        for (rest, expected) in [
            ("# branch.head feat\n", (true, false)),
            ("# branch.head (detached)\n", (false, false)),
            (
                "# branch.head feat\n# branch.upstream origin/feat\n# branch.ab +1 -2\n",
                (false, false),
            ),
            (
                "# branch.head t3/feat\n# branch.upstream origin/t3/feat\n# branch.ab +0 -0\n",
                (false, false),
            ),
            (
                "# branch.head feat\n# branch.upstream origin/main\n# branch.ab +1 -0\n",
                (true, false),
            ),
            // A local branch as upstream.
            (
                "# branch.head feat\n# branch.upstream main\n# branch.ab +1 -0\n",
                (true, false),
            ),
            (
                "# branch.head feat\n# branch.upstream origin/feat\n",
                (true, true),
            ),
        ] {
            assert_eq!(
                publish(rest),
                (expected.0.into(), expected.1.into()),
                "{rest}"
            );
        }
        let unborn = described(
            git_dir,
            "# branch.oid (initial)\n# branch.head main\n# branch.upstream origin/main\n",
        );
        assert_eq!(unborn["publish"], false);
        assert_eq!(unborn["upstreamGone"], false);
    }

    #[test]
    fn status_separates_a_lock_from_an_operation_and_skips_nested_repositories() {
        let git_dir =
            std::env::temp_dir().join(format!("getcontext-status-{}", std::process::id()));
        std::fs::create_dir_all(&git_dir).unwrap();
        std::fs::write(git_dir.join("index.lock"), "").unwrap();
        let porcelain = "# stash 3\n? .claude/worktrees/x/\n? new.txt\n";
        let locked = described(&git_dir, porcelain);
        std::fs::write(git_dir.join("CHERRY_PICK_HEAD"), "").unwrap();
        let picking = described(&git_dir, porcelain);
        std::fs::remove_dir_all(&git_dir).unwrap();
        assert_eq!(locked["locked"], true);
        assert_eq!(locked["operation"], serde_json::Value::Null);
        assert_eq!(locked["stashCount"], 3);
        assert_eq!(locked["files"].as_array().unwrap().len(), 1);
        assert_eq!(locked["files"][0]["path"], "new.txt");
        assert_eq!(picking["operation"], "cherryPick");
    }

    #[test]
    fn overlapping_stream_and_list_use_newest_inventory_and_both_roots() {
        let db = TestStore::new();
        let mut store = db.open();
        let outer = store.add_root("projects").unwrap().id;
        let inner = store.add_root("projects/selected").unwrap().id;
        let old = inventory("projects/selected/repo", "old");
        let new = inventory("projects/selected/repo", "new");
        let key = raw_path(&old.selected.common_dir);
        let initial = cache_observation(&mut store, outer, old, None).unwrap();
        assert_eq!(initial.root_ids, [outer]);

        let streamed = cache_observation(&mut store, inner, new, None).unwrap();
        assert_eq!(streamed.root_ids, [outer, inner]);
        assert_eq!(streamed.checkouts[0].branch.as_deref(), Some("new"));

        let seen = BTreeMap::from([(
            key.clone(),
            BTreeSet::from([PathBuf::from("projects/selected/repo")]),
        )]);
        reconcile_root(&mut store, outer, &seen, &BTreeSet::new()).unwrap();
        drop(store);

        let source = cached_sources(&db.open()).unwrap().remove(&key).unwrap();
        let listed = card(
            &source.inventory,
            source.root_ids.into_iter().collect(),
            source.available,
            false,
        );
        assert_eq!(
            serde_json::to_value(listed).unwrap(),
            serde_json::to_value(streamed).unwrap()
        );
    }

    #[test]
    fn unresolved_submodule_scope_does_not_hide_it_or_protect_a_missing_sibling() {
        let db = TestStore::new();
        let mut store = db.open();
        let root_id = store.add_root("projects").unwrap().id;
        let module = inventory("projects/repo/deps/module", "main");
        let missing = inventory("projects/deleted", "main");
        let module_key = raw_path(&module.selected.common_dir);
        let missing_key = raw_path(&missing.selected.common_dir);
        cache_observation(&mut store, root_id, module, None).unwrap();
        cache_observation(&mut store, root_id, missing, None).unwrap();

        reconcile_root(
            &mut store,
            root_id,
            &BTreeMap::new(),
            &BTreeSet::from([PathBuf::from("projects/repo")]),
        )
        .unwrap();
        let sources = cached_sources(&store).unwrap();
        assert!(sources[&module_key].available);
        assert!(!sources[&missing_key].available);

        reconcile_root(&mut store, root_id, &BTreeMap::new(), &BTreeSet::new()).unwrap();
        assert!(!cached_sources(&store).unwrap()[&module_key].available);
    }

    /// Without this a repository deleted from a very large folder stayed listed
    /// as available for good, because no scan of the folder ever completed.
    #[test]
    fn a_scan_that_hits_a_limit_still_notices_deleted_repositories() {
        let db = TestStore::new();
        let folder = db.0.with_extension("folder");
        std::fs::create_dir_all(folder.join("kept/.git")).unwrap();
        let mut store = db.open();
        let root_id = store.add_root("projects").unwrap().id;
        let kept = inventory(folder.join("kept").to_str().unwrap(), "main");
        let deleted = inventory(folder.join("deleted").to_str().unwrap(), "main");
        let keys = [&kept, &deleted].map(|repo| raw_path(&repo.selected.common_dir));
        cache_observation(&mut store, root_id, kept, None).unwrap();
        cache_observation(&mut store, root_id, deleted, None).unwrap();
        let store = Mutex::new(store);
        let updates = Channel::new(|_| Ok(()));
        let cancel = AtomicBool::default();
        let scan = |cancel| Scan {
            root_id,
            cleanup: false,
            store: &store,
            updates: &updates,
            cancel,
            unresolved: Mutex::default(),
            untrusted: Mutex::default(),
            seen: Mutex::default(),
            error: Mutex::default(),
        };
        let available =
            |key: &String| cached_sources(&store.lock().unwrap()).unwrap()[key].available;

        let cancelled = AtomicBool::new(true);
        let result = scan(&cancelled).finish(ScanOutcome::EntryLimitReached);
        assert!(!result.unwrap().complete);
        assert!(
            keys.iter().all(available),
            "a cancelled scan proves nothing"
        );
        let result = scan(&cancel).finish(ScanOutcome::EntryLimitReached);
        assert!(!result.unwrap().complete);
        assert!(available(&keys[0]) && !available(&keys[1]));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_refused_folder_keeps_git_s_own_trust_value() {
        let error = GitError::DubiousOwnership {
            cwd: PathBuf::from("repo"),
            stderr: "fatal: detected dubious ownership in repository at 'C:/repo'\n\n\tgit config --global --add safe.directory C:/repo".into(),
        };
        let failure = ReadFailure::from(error);
        assert!(matches!(&failure, ReadFailure::Untrusted { directory } if directory == "C:/repo"));
        assert!(!failure.to_string().contains("safe.directory"));
    }

    #[test]
    fn failed_worker_send_cancels_a_full_candidate_queue() {
        let db = TestStore::new();
        let store = Mutex::new(db.open());
        let updates = Channel::new(|_| Err(std::io::Error::other("channel closed").into()));
        let cancel = AtomicBool::default();
        let scan = Scan {
            root_id: 1,
            cleanup: false,
            store: &store,
            updates: &updates,
            cancel: &cancel,
            unresolved: Mutex::default(),
            untrusted: Mutex::default(),
            seen: Mutex::default(),
            error: Mutex::default(),
        };
        let (tx, rx) = mpsc::sync_channel(1);
        tx.send("queued".to_owned()).unwrap();

        std::thread::scope(|scope| {
            let queued = scope.spawn(|| queue_candidate(&tx, "blocked".into(), &cancel));
            assert!(
                scan.warn(Path::new("repo"), true, "failed read".into())
                    .is_break()
            );
            assert!(queued.join().unwrap().is_break());
        });
        assert_eq!(rx.try_recv().unwrap(), "queued");
        assert!(!scan.finish(ScanOutcome::Complete).unwrap().complete);
    }
}
