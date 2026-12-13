//! Native filesystem invalidations for discovery and Git reads. Consumers should
//! coalesce reads and prioritize the visible checkout when reconciling.

mod routing;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use notify::{Config, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};

use self::routing::route;

const QUIET: Duration = Duration::from_millis(300);
const MAX_WAIT: Duration = Duration::from_secs(2);
const INGRESS_CAPACITY: usize = 512;
const DEFAULT_RECONCILE: Duration = Duration::from_secs(30);

/// Paths resolved by discovery or Git. The checkout may live outside any discovery root.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CheckoutPaths {
    checkout: PathBuf,
    git_dir: PathBuf,
    common_dir: PathBuf,
}

impl CheckoutPaths {
    /// Canonicalizes and validates three existing local directories.
    pub fn new(checkout: &Path, git_dir: &Path, common_dir: &Path) -> io::Result<Self> {
        Ok(Self {
            checkout: canonical_dir(checkout)?,
            git_dir: canonical_dir(git_dir)?,
            common_dir: canonical_dir(common_dir)?,
        })
    }

    pub fn checkout(&self) -> &Path {
        &self.checkout
    }

    pub fn git_dir(&self) -> &Path {
        &self.git_dir
    }

    pub fn common_dir(&self) -> &Path {
        &self.common_dir
    }
}

type IgnorePolicy = dyn Fn(&Path, &Path) -> bool + Send + Sync;

/// The full set of discovery roots and checkouts currently known to the app.
#[derive(Clone, Default)]
pub struct WatchPlan {
    roots: BTreeSet<PathBuf>,
    checkouts: BTreeMap<PathBuf, CheckoutPaths>,
    git_dirs: BTreeMap<PathBuf, BTreeSet<PathBuf>>,
    common_dirs: BTreeSet<PathBuf>,
    submodules: BTreeMap<PathBuf, BTreeSet<PathBuf>>,
    ignore: Option<Arc<IgnorePolicy>>,
}

impl WatchPlan {
    pub fn add_root(&mut self, root: &Path) -> io::Result<PathBuf> {
        let root = canonical_dir(root)?;
        self.roots.insert(root.clone());
        Ok(root)
    }

    /// Registers a checkout, replacing any previous registration for its canonical path.
    pub fn add_checkout(&mut self, paths: CheckoutPaths) {
        self.checkouts.insert(paths.checkout.clone(), paths);
    }

    /// Register a declared module even when its working tree is not initialized.
    pub fn add_submodule(&mut self, checkout: &Path, module: PathBuf) {
        self.submodules
            .entry(module)
            .or_default()
            .insert(checkout.to_owned());
    }

    /// Removes the canonical path returned by `add_root`.
    pub fn remove_root(&mut self, root: &Path) -> bool {
        self.roots.remove(root)
    }

    /// Removes the canonical path returned by `CheckoutPaths::checkout`.
    pub fn remove_checkout(&mut self, checkout: &Path) -> bool {
        self.checkouts.remove(checkout).is_some()
    }

    /// Supply a cheap, cached policy taking the canonical checkout and a lexical path
    /// relative to it. The policy must handle deleted paths and preserve tracked files
    /// that match ignore rules. It runs on the batching worker, outside the native
    /// callback. Keep it free of blocking I/O and Git processes.
    ///
    /// By default the watcher excludes known agent worktree containers and handles
    /// `.git` separately. It does not interpret Git ignore rules or assume generated
    /// directory names are untracked in a checkout. Kernel notifications still arrive
    /// for suppressed paths.
    pub fn with_ignore(
        mut self,
        policy: impl Fn(&Path, &Path) -> bool + Send + Sync + 'static,
    ) -> Self {
        self.ignore = Some(Arc::new(policy));
        self
    }

    fn index(&mut self) {
        self.git_dirs.clear();
        self.common_dirs.clear();
        for paths in self.checkouts.values() {
            self.git_dirs
                .entry(paths.git_dir.clone())
                .or_default()
                .insert(paths.checkout.clone());
            self.common_dirs.insert(paths.common_dir.clone());
        }
    }

    fn same_registration(&self, other: &Self) -> bool {
        self.roots == other.roots
            && self.checkouts == other.checkouts
            && self.submodules == other.submodules
            && match (&self.ignore, &other.ignore) {
                (None, None) => true,
                (Some(left), Some(right)) => Arc::ptr_eq(left, right),
                _ => false,
            }
    }
}

fn canonical_dir(path: &Path) -> io::Result<PathBuf> {
    let path = path.canonicalize()?;
    if !path.metadata()?.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::NotADirectory,
            path.display().to_string(),
        ));
    }
    Ok(path)
}

/// Scope for a fresh read. A shared repository event is emitted once per common
/// Git directory. Consumers can prioritize the selected checkout when fanning out.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Invalidation {
    Discovery(PathBuf),
    Checkout(PathBuf, CheckoutChange),
    Repository(PathBuf, RepositoryChange),
    /// Reconcile all current discovery and checkout scopes from authoritative state.
    Reconcile(ReconcileReason),
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum CheckoutChange {
    Worktree,
    Layout,
    Head,
    Index,
    Operation,
    LocalRefs,
    IgnoreRules,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum RepositoryChange {
    Refs,
    Worktrees,
    Config,
    IgnoreRules,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum ReconcileReason {
    PlanChanged,
    BackendRescan,
    BackendUnavailable,
    QueueOverflow,
    Periodic,
}

#[derive(Debug)]
pub struct InvalidationBatch {
    pub changes: BTreeSet<Invalidation>,
}

/// Single-consumer stream. While the consumer is busy, the worker merges changes
/// by scope and kind, with at most one wake-up queued.
pub struct InvalidationStream {
    ready: Receiver<()>,
    pending: Arc<Mutex<BTreeSet<Invalidation>>>,
}

impl InvalidationStream {
    pub fn recv(&self) -> Result<InvalidationBatch, mpsc::RecvError> {
        self.ready.recv()?;
        Ok(self.take_batch())
    }

    pub fn recv_timeout(&self, timeout: Duration) -> Result<InvalidationBatch, RecvTimeoutError> {
        self.ready.recv_timeout(timeout)?;
        Ok(self.take_batch())
    }

    fn take_batch(&self) -> InvalidationBatch {
        InvalidationBatch {
            changes: std::mem::take(&mut *self.pending.lock().unwrap()),
        }
    }
}

#[derive(Debug)]
pub struct WatchClosed;

impl std::fmt::Display for WatchClosed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("filesystem watcher has closed")
    }
}

impl std::error::Error for WatchClosed {}

enum Message {
    Native(notify::Result<Event>),
    Replace(Box<WatchPlan>, SyncSender<()>),
    Pause([PathBuf; 2], SyncSender<()>),
    Resume([PathBuf; 2]),
    Wake,
}

/// Release only our own directory handles while an approved cleanup needs
/// exclusive access. Restore the live plan on every exit, including errors.
pub struct WatchPause {
    commands: SyncSender<Message>,
    paths: [PathBuf; 2],
}

impl Drop for WatchPause {
    fn drop(&mut self) {
        let _ = self
            .commands
            .send(Message::Resume(std::mem::take(&mut self.paths)));
    }
}

/// Owns the native backend and its batching thread. Dropping the service stops the
/// worker even if the stream is slow or disconnected.
pub struct WatchService {
    commands: SyncSender<Message>,
    stopping: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl WatchService {
    pub fn start(plan: WatchPlan) -> io::Result<(Self, InvalidationStream)> {
        Self::start_with_reconcile_interval(plan, DEFAULT_RECONCILE)
    }

    /// Periodic reconciliation covers silent loss and retries unavailable watches.
    /// A backend that fails to start still emits invalidations for polling.
    pub fn start_with_reconcile_interval(
        plan: WatchPlan,
        interval: Duration,
    ) -> io::Result<(Self, InvalidationStream)> {
        if interval.is_zero() || Instant::now().checked_add(interval).is_none() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid reconciliation interval",
            ));
        }
        let (commands, messages) = mpsc::sync_channel(INGRESS_CAPACITY);
        let (wake, ready) = mpsc::sync_channel(1);
        let pending = Arc::new(Mutex::new(BTreeSet::new()));
        let stopping = Arc::new(AtomicBool::new(false));
        let worker = {
            let ingress = Ingress {
                tx: commands.clone(),
                overflowed: Arc::default(),
            };
            let pending = pending.clone();
            let stopping = stopping.clone();
            thread::Builder::new()
                .name("igc-watch".into())
                .spawn(move || {
                    let mut worker = Worker {
                        ingress,
                        messages,
                        pending: Mailbox { wake, pending },
                        stopping,
                        plan: WatchPlan::default(),
                        debounce: Debouncer::default(),
                        backend: None,
                        watches: BTreeMap::new(),
                        paused: BTreeMap::new(),
                        interval,
                    };
                    worker.replace(plan);
                    worker.run();
                })?
        };
        Ok((
            Self {
                commands,
                stopping,
                worker: Some(worker),
            },
            InvalidationStream { ready, pending },
        ))
    }

    /// Applies a complete replacement on the worker before returning. When the
    /// registration changes, the stream receives a PlanChanged reconciliation
    /// covering any registration gap. Cloned plans share the same ignore policy.
    pub fn replace_plan(&self, plan: WatchPlan) -> Result<(), WatchClosed> {
        let (ack, applied) = mpsc::sync_channel(1);
        self.commands
            .send(Message::Replace(Box::new(plan), ack))
            .map_err(|_| WatchClosed)?;
        applied.recv().map_err(|_| WatchClosed)
    }

    pub fn pause_checkout(&self, checkout: &Path, admin: &Path) -> Result<WatchPause, WatchClosed> {
        let paths = [checkout.to_owned(), admin.to_owned()];
        let (ack, applied) = mpsc::sync_channel(1);
        self.commands
            .send(Message::Pause(paths.clone(), ack))
            .map_err(|_| WatchClosed)?;
        applied.recv().map_err(|_| WatchClosed)?;
        Ok(WatchPause {
            commands: self.commands.clone(),
            paths,
        })
    }

    pub fn shutdown(mut self) {
        self.stop();
    }

    fn stop(&mut self) {
        if let Some(worker) = self.worker.take() {
            self.stopping.store(true, Ordering::Release);
            let _ = self.commands.try_send(Message::Wake);
            let _ = worker.join();
        }
    }
}

impl Drop for WatchService {
    fn drop(&mut self) {
        self.stop();
    }
}

#[derive(Clone)]
struct Ingress {
    tx: SyncSender<Message>,
    overflowed: Arc<AtomicBool>,
}

impl Ingress {
    fn event(&self, event: notify::Result<Event>) {
        if event
            .as_ref()
            .is_ok_and(|event| !event.need_rescan() && matches!(event.kind, EventKind::Access(_)))
        {
            return;
        }
        if let Err(TrySendError::Full(_)) = self.tx.try_send(Message::Native(event)) {
            self.overflowed.store(true, Ordering::Release);
            // The worker may have drained the queue since try_send reported Full.
            let _ = self.tx.try_send(Message::Wake);
        }
    }
}

struct Mailbox {
    wake: SyncSender<()>,
    pending: Arc<Mutex<BTreeSet<Invalidation>>>,
}

impl Mailbox {
    fn publish(&self, changes: BTreeSet<Invalidation>) {
        let mut pending = self.pending.lock().unwrap();
        // An existing wake may already have been read, with the consumer waiting
        // on this mutex to take the batch. Only wake on the empty-to-nonempty edge.
        if pending.is_empty() {
            let _ = self.wake.try_send(());
        }
        pending.extend(changes);
    }
}

#[derive(Default)]
struct Debouncer {
    changes: BTreeSet<Invalidation>,
    first: Option<Instant>,
    last: Option<Instant>,
}

impl Debouncer {
    fn add(&mut self, now: Instant, changes: BTreeSet<Invalidation>) {
        if !changes.is_empty() {
            self.changes.extend(changes);
            self.first.get_or_insert(now);
            self.last = Some(now);
        }
    }

    fn deadline(&self) -> Option<Instant> {
        Some((self.first? + MAX_WAIT).min(self.last? + QUIET))
    }

    fn take(&mut self) -> BTreeSet<Invalidation> {
        std::mem::take(self).changes
    }
}

struct Worker {
    ingress: Ingress,
    messages: Receiver<Message>,
    pending: Mailbox,
    stopping: Arc<AtomicBool>,
    plan: WatchPlan,
    debounce: Debouncer,
    backend: Option<RecommendedWatcher>,
    watches: BTreeMap<PathBuf, DirectoryIdentity>,
    paused: BTreeMap<PathBuf, usize>,
    interval: Duration,
}

impl Worker {
    fn run(&mut self) {
        let mut next_reconcile = Instant::now() + self.interval;
        while !self.stopping.load(Ordering::Acquire) {
            let now = Instant::now();
            if self
                .debounce
                .deadline()
                .is_some_and(|deadline| now >= deadline)
            {
                self.pending.publish(self.debounce.take());
            }
            if self.ingress.overflowed.swap(false, Ordering::AcqRel) {
                self.reconcile(ReconcileReason::QueueOverflow);
            }
            if now >= next_reconcile {
                self.reconcile(ReconcileReason::Periodic);
                self.sync_watches();
                next_reconcile = Instant::now() + self.interval;
            }
            let deadline = self
                .debounce
                .deadline()
                .map_or(next_reconcile, |time| time.min(next_reconcile));
            match self
                .messages
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            {
                Ok(Message::Native(event)) => self.native(event),
                Ok(Message::Replace(plan, ack)) => {
                    if !self.plan.same_registration(&plan) {
                        self.replace(*plan);
                    }
                    let _ = ack.send(());
                }
                Ok(Message::Pause(paths, ack)) => {
                    for path in paths {
                        *self.paused.entry(path).or_default() += 1;
                    }
                    self.sync_watches();
                    let _ = ack.send(());
                }
                Ok(Message::Resume(paths)) => {
                    for path in paths {
                        if let Some(count) = self.paused.get_mut(&path) {
                            *count -= 1;
                            if *count == 0 {
                                self.paused.remove(&path);
                            }
                        }
                    }
                    self.sync_watches();
                    self.reconcile(ReconcileReason::PlanChanged);
                }
                Ok(Message::Wake) | Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        if let Some(backend) = self.backend.as_mut() {
            for path in self.watches.keys() {
                let _ = backend.unwatch(path);
            }
        }
    }

    fn native(&mut self, event: notify::Result<Event>) {
        match event {
            Ok(event) if event.need_rescan() || event.paths.is_empty() => {
                self.reconcile(ReconcileReason::BackendRescan);
            }
            Ok(event) => self.debounce.add(Instant::now(), route(&self.plan, &event)),
            Err(_) => self.reconcile(ReconcileReason::BackendUnavailable),
        }
    }

    fn reconcile(&mut self, reason: ReconcileReason) {
        let change = Invalidation::Reconcile(reason);
        if !self.debounce.changes.contains(&change) {
            self.debounce.add(Instant::now(), BTreeSet::from([change]));
        }
    }

    fn replace(&mut self, mut plan: WatchPlan) {
        plan.index();
        self.plan = plan;
        self.sync_watches();
        // Publish both previously routed changes and the registration gap.
        // The replacement may have been triggered by a concurrent scan that
        // has already passed the path associated with a pending invalidation.
        let mut changes = self.debounce.take();
        changes.insert(Invalidation::Reconcile(ReconcileReason::PlanChanged));
        self.pending.publish(changes);
    }

    fn sync_watches(&mut self) {
        if self.backend.is_none() {
            let ingress = self.ingress.clone();
            self.backend = RecommendedWatcher::new(
                move |event| ingress.event(event),
                Config::default().with_follow_symlinks(false),
            )
            .ok();
        }
        let Some(backend) = self.backend.as_mut() else {
            self.reconcile(ReconcileReason::BackendUnavailable);
            return;
        };
        let Ok(active) = backend.watched_paths() else {
            self.backend = None;
            self.watches.clear();
            self.reconcile(ReconcileReason::BackendUnavailable);
            return;
        };
        let active: BTreeSet<_> = active.into_iter().map(|watch| watch.path).collect();
        let targets: BTreeSet<_> = self
            .plan
            .roots
            .iter()
            .chain(self.plan.checkouts.keys())
            .chain(self.plan.git_dirs.keys())
            .chain(self.plan.common_dirs.iter())
            .collect();
        let mut next = BTreeMap::new();
        let mut unavailable = false;
        // BTreeSet sorts parents before descendants. Share a recursive watch when
        // possible. If a parent cannot be registered, still try its descendants.
        for path in targets {
            if self.stopping.load(Ordering::Acquire) {
                break;
            }
            if self.paused.contains_key(path) {
                continue;
            }
            if path
                .ancestors()
                .skip(1)
                .any(|parent| next.contains_key(parent))
            {
                continue;
            }
            let Ok(identity) = directory_identity(path) else {
                unavailable = true;
                continue;
            };
            let already_watching = active.contains(path);
            if already_watching && self.watches.get(path) == Some(&identity) {
                next.insert(path.clone(), identity);
                continue;
            }
            if already_watching {
                let _ = backend.unwatch(path);
            }
            if backend.watch(path, RecursiveMode::Recursive).is_ok() {
                next.insert(path.clone(), identity);
            } else {
                unavailable = true;
            }
        }
        for path in active {
            if !next.contains_key(&path) {
                let _ = backend.unwatch(&path);
            }
        }
        self.watches = next;
        if unavailable {
            self.reconcile(ReconcileReason::BackendUnavailable);
        }
    }
}

// On Windows creation time is a best-effort replacement check. Periodic
// reconciliation remains necessary for moves or replacements with the same stamp.
#[cfg(windows)]
type DirectoryIdentity = u64;
#[cfg(unix)]
type DirectoryIdentity = (u64, u64);
#[cfg(not(any(windows, unix)))]
type DirectoryIdentity = Option<std::time::SystemTime>;

fn directory_identity(path: &Path) -> io::Result<DirectoryIdentity> {
    if canonical_dir(path)? != path {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "watch directory moved or redirected",
        ));
    }
    let metadata = fs::metadata(path)?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        Ok(metadata.creation_time())
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Ok((metadata.dev(), metadata.ino()))
    }
    #[cfg(not(any(windows, unix)))]
    Ok(metadata.created().ok())
}

#[cfg(test)]
mod tests;
