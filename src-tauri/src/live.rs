use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use getcontext_core::store::Store;
use getcontext_core::watch::{
    CheckoutChange, CheckoutPaths, IgnoreFilter, Invalidation, ReconcileReason, RepositoryChange,
    WatchPlan, WatchService,
};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use super::catalog::{Catalog, RepoSource, checkout_key, shown_path, watch_sources};

type Live = Mutex<LiveState>;
/// How long a page treats a write as "still writing" (SETTLE_MS in next-step.ts).
const SETTLE: Duration = Duration::from_secs(45);

struct LiveState {
    service: Option<WatchService>,
    configured_roots: BTreeSet<i64>,
    ignored: Arc<IgnoreFilter>,
}

/// Changes kept back while the window is minimized. Agents can write for hours
/// with nobody looking, and every event makes the page read Git.
#[derive(Default)]
struct Held {
    hidden: bool,
    event: ChangeEvent,
    written: HashMap<String, Instant>,
}

impl Held {
    /// The event to send now, if the window can be seen.
    fn pass(&mut self, event: ChangeEvent, now: Instant) -> Option<ChangeEvent> {
        if !self.hidden {
            return Some(event);
        }
        self.written
            .extend(event.writing_ids.into_iter().map(|id| (id, now)));
        self.event.checkout_ids.extend(event.checkout_ids);
        self.event.root_ids.extend(event.root_ids);
        None
    }

    /// Everything that changed meanwhile, once the window is back.
    fn show(&mut self, now: Instant) -> ChangeEvent {
        self.hidden = false;
        let mut event = std::mem::take(&mut self.event);
        event.writing_ids = std::mem::take(&mut self.written)
            .into_iter()
            .filter(|(_, at)| now.duration_since(*at) < SETTLE)
            .map(|(id, _)| id)
            .collect();
        event
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct ChangeEvent {
    checkout_ids: BTreeSet<String>,
    root_ids: BTreeSet<i64>,
    /// Checkouts whose own files changed, not only their Git metadata. The
    /// page reads this as "still writing" for a short while.
    writing_ids: BTreeSet<String>,
}

pub fn start(app: &AppHandle) -> std::io::Result<()> {
    let (watch, updates) = WatchService::start(WatchPlan::default())?;
    let ignored = Arc::new(IgnoreFilter::default());
    app.manage(Mutex::new(Held::default()));
    app.manage(Live::new(LiveState {
        service: Some(watch),
        configured_roots: BTreeSet::new(),
        ignored: ignored.clone(),
    }));
    let consumer = app.clone();
    std::thread::Builder::new()
        .name("getcontext-notify".into())
        .spawn(move || {
            refresh_plan(&consumer);
            while let Ok(batch) = updates.recv() {
                let mut changes = batch.changes;
                keep_real_writes(&mut changes, &ignored, || {
                    consumer.state::<Catalog>().git().ok()
                });
                // A new plan asks for nothing by itself.
                changes.remove(&Invalidation::Reconcile(ReconcileReason::PlanChanged));
                if !changes.is_empty() {
                    dispatch(&consumer, changes);
                }
            }
        })?;
    Ok(())
}

pub fn stop(app: &AppHandle) {
    if let Some(state) = app.try_state::<Live>()
        && let Ok(mut watch) = state.lock()
    {
        watch.service.take();
    }
}

/// Pauses the periodic check and holds events back while the window is minimized.
pub fn set_visible(app: &AppHandle, visible: bool) {
    let Some(held) = app.try_state::<Mutex<Held>>() else {
        return;
    };
    let event = {
        let Ok(mut held) = held.lock() else { return };
        if held.hidden != visible {
            return;
        }
        held.hidden = !visible;
        visible.then(|| held.show(Instant::now()))
    };
    if let Some(event) = event {
        send(app, event);
    }
    if let Some(state) = app.try_state::<Live>() {
        // Installing a plan holds this lock for a while. Never block the window.
        let app = app.clone();
        match state.try_lock() {
            Ok(state) => set_checking(&state, visible),
            Err(_) => {
                std::thread::spawn(move || {
                    if let Ok(state) = app.state::<Live>().lock() {
                        let hidden = app
                            .state::<Mutex<Held>>()
                            .lock()
                            .is_ok_and(|held| held.hidden);
                        set_checking(&state, !hidden);
                    }
                });
            }
        }
    }
}

fn set_checking(state: &LiveState, on: bool) {
    if let Some(service) = &state.service {
        service.set_checking(on);
    }
}

/// Drops writes to files Git ignores. Asks Git only about paths it has not
/// judged yet, so a build that keeps writing soon costs nothing.
fn keep_real_writes(
    changes: &mut BTreeSet<Invalidation>,
    ignored: &IgnoreFilter,
    git: impl Fn() -> Option<getcontext_core::git::Git>,
) {
    for change in changes.iter() {
        match change {
            // Adding a file by force tracks it in spite of the rules.
            Invalidation::Checkout(path, CheckoutChange::Index | CheckoutChange::IgnoreRules) => {
                ignored.forget(path);
            }
            Invalidation::Repository(
                _,
                RepositoryChange::Config | RepositoryChange::IgnoreRules,
            ) => ignored.forget_all(),
            _ => {}
        }
    }
    changes.retain(|change| match change {
        Invalidation::Checkout(path, CheckoutChange::Worktree) => {
            ignored.settle(path, git().as_ref())
        }
        _ => true,
    });
}

pub fn refresh_plan(app: &AppHandle) {
    install_plan(app, None);
}

pub fn pause_checkout(
    app: &AppHandle,
    path: &Path,
    admin: &Path,
) -> Result<getcontext_core::watch::WatchPause, String> {
    let unavailable = "Couldn’t pause live updates for this worktree. Nothing was removed.";
    let state = app.try_state::<Live>().ok_or(unavailable)?;
    let live = state.lock().map_err(|_| unavailable)?;
    live.service
        .as_ref()
        .ok_or(unavailable)?
        .pause_checkout(path, admin)
        .map_err(|_| unavailable.into())
}

pub fn ensure_root_watched(app: &AppHandle, root_id: i64) {
    install_plan(app, Some(root_id));
}

fn install_plan(app: &AppHandle, new_root: Option<i64>) {
    let Some(state) = app.try_state::<Live>() else {
        return;
    };
    let Ok(mut state) = state.lock() else { return };
    if new_root.is_some_and(|id| state.configured_roots.contains(&id)) {
        return;
    }
    let Some(service) = &state.service else {
        return;
    };
    let Some((roots, repos)) = app
        .state::<Mutex<Store>>()
        .lock()
        .ok()
        .and_then(|store| watch_sources(&store).ok())
    else {
        return;
    };
    app.state::<Catalog>().cancel_removed_roots(&roots);
    let mut plan = WatchPlan::default().with_ignore(state.ignored.clone());
    for root in &roots {
        let path = Path::new(&root.path);
        if getcontext_core::discovery::canonical_folder(path).is_ok() {
            let _ = plan.add_root(path);
        }
    }
    for repo in repos {
        let common = &repo.inventory.selected.common_dir;
        for tree in repo.inventory.worktrees {
            if tree.bare || tree.prunable || tree.path == *common {
                continue;
            }
            let Some(admin) = tree.git_dir else { continue };
            if let Ok(paths) = CheckoutPaths::new(&tree.path, &admin, common)
                && paths.checkout() == tree.path
                && paths.git_dir() == admin
                && paths.common_dir() == common
            {
                plan.add_checkout(paths);
            }
        }
        for (owner, modules) in repo.declarations {
            for path in modules {
                plan.add_submodule(&owner, module_watch_path(path));
            }
        }
    }
    if service.replace_plan(plan).is_ok() {
        state.configured_roots = roots.into_iter().map(|root| root.id).collect();
    }
}

fn module_watch_path(path: PathBuf) -> PathBuf {
    // A declaration can predate creation, so resolve only the existing parent
    // prefix to match the spelling that the native watcher reports.
    for ancestor in path.ancestors() {
        if getcontext_core::discovery::canonical_folder(ancestor).is_ok()
            && let Ok(canonical) = ancestor.canonicalize()
            && let Ok(relative) = path.strip_prefix(ancestor)
        {
            return if relative.as_os_str().is_empty() {
                canonical
            } else {
                canonical.join(relative)
            };
        }
    }
    path
}

fn dispatch(app: &AppHandle, changes: BTreeSet<Invalidation>) {
    let Some((roots, repos)) = app
        .state::<Mutex<Store>>()
        .lock()
        .ok()
        .and_then(|store| watch_sources(&store).ok())
    else {
        return;
    };
    let roots: HashMap<_, _> = roots
        .into_iter()
        .map(|root| (shown_path(Path::new(&root.path)), root.id))
        .collect();
    let event = route_changes(&roots, &repos, changes);
    let event = match app.state::<Mutex<Held>>().lock() {
        Ok(mut held) => held.pass(event, Instant::now()),
        Err(_) => Some(event),
    };
    if let Some(event) = event {
        send(app, event);
    }
}

fn send(app: &AppHandle, event: ChangeEvent) {
    if !event.checkout_ids.is_empty() || !event.root_ids.is_empty() {
        let _ = app.emit_to("main", "git-invalidated", event);
    }
}

/// Checkouts that hold one of these checkouts as a submodule. Their status
/// names the commit the submodule is on.
fn owners_of(repos: &[RepoSource], trees: &BTreeSet<&Path>) -> BTreeSet<String> {
    repos
        .iter()
        .flat_map(|repo| {
            repo.declarations
                .iter()
                .filter(|(_, modules)| {
                    modules
                        .iter()
                        .any(|module| trees.contains(module.as_path()))
                })
                .flat_map(|(owner, _)| {
                    repo.inventory
                        .worktrees
                        .iter()
                        .filter(move |tree| tree.path == *owner)
                        .map(|tree| checkout_key(&repo.inventory, tree))
                })
        })
        .collect()
}

fn route_changes(
    roots: &HashMap<String, i64>,
    repos: &[RepoSource],
    changes: BTreeSet<Invalidation>,
) -> ChangeEvent {
    let mut event = ChangeEvent::default();
    for change in changes {
        match change {
            Invalidation::Checkout(path, kind) => {
                for repo in repos {
                    for tree in repo
                        .inventory
                        .worktrees
                        .iter()
                        .filter(|tree| tree.path == path)
                    {
                        if kind == CheckoutChange::Layout {
                            event.root_ids.extend(repo.root_ids.iter().copied());
                        }
                        let key = checkout_key(&repo.inventory, tree);
                        if kind == CheckoutChange::Worktree {
                            event.writing_ids.insert(key.clone());
                        }
                        event.checkout_ids.insert(key);
                    }
                }
                if kind == CheckoutChange::Head {
                    event
                        .checkout_ids
                        .extend(owners_of(repos, &BTreeSet::from([path.as_path()])));
                }
            }
            Invalidation::Repository(common, kind) => {
                if let Some(repo) = repos
                    .iter()
                    .find(|repo| repo.inventory.selected.common_dir == common)
                {
                    if kind == RepositoryChange::Worktrees {
                        event.root_ids.extend(repo.root_ids.iter().copied());
                    }
                    event.checkout_ids.extend(
                        repo.inventory
                            .worktrees
                            .iter()
                            .map(|tree| checkout_key(&repo.inventory, tree)),
                    );
                    if kind == RepositoryChange::Refs {
                        let trees = repo
                            .inventory
                            .worktrees
                            .iter()
                            .map(|tree| tree.path.as_path())
                            .collect();
                        event.checkout_ids.extend(owners_of(repos, &trees));
                    }
                }
            }
            Invalidation::Discovery(root) => {
                if let Some(id) = roots.get(&shown_path(&root)) {
                    event.root_ids.insert(*id);
                }
            }
            Invalidation::Reconcile(ReconcileReason::PlanChanged) => {}
            // Something was missed and nobody knows what.
            Invalidation::Reconcile(
                ReconcileReason::BackendRescan
                | ReconcileReason::BackendUnavailable
                | ReconcileReason::QueueOverflow,
            ) => {
                event.root_ids.extend(roots.values().copied());
                event.checkout_ids.extend(repos.iter().flat_map(|repo| {
                    repo.inventory
                        .worktrees
                        .iter()
                        .map(|tree| checkout_key(&repo.inventory, tree))
                }));
            }
        }
    }
    event
}

#[cfg(test)]
mod tests {
    use super::*;
    use getcontext_core::repositories::{CheckoutIdentity, Repository, Worktree};

    #[test]
    fn external_layout_and_shared_registrations_target_only_member_roots() {
        let checkout = PathBuf::from("external/checkout");
        let common = PathBuf::from("owned/repo/.git");
        let roots = HashMap::from([
            ("owned".into(), 1),
            ("owned/repo".into(), 2),
            ("other".into(), 3),
        ]);
        let repo = RepoSource {
            inventory: Repository {
                selected: CheckoutIdentity {
                    root: checkout.clone(),
                    common_dir: common.clone(),
                    bare: false,
                    git_dir: common.clone(),
                },
                worktrees: vec![Worktree {
                    path: checkout.clone(),
                    ..Worktree::default()
                }],
            },
            declarations: Default::default(),
            root_ids: BTreeSet::from([1, 2]),
            available: true,
        };
        let checkout_id = checkout_key(&repo.inventory, &repo.inventory.worktrees[0]);
        let repos = [repo];
        for change in [
            Invalidation::Checkout(checkout, CheckoutChange::Layout),
            Invalidation::Repository(common, RepositoryChange::Worktrees),
        ] {
            let event = route_changes(&roots, &repos, BTreeSet::from([change]));
            assert_eq!(event.root_ids, BTreeSet::from([1, 2]));
            assert_eq!(event.checkout_ids, BTreeSet::from([checkout_id.clone()]));
            assert!(event.writing_ids.is_empty());
        }
        let edited = route_changes(
            &roots,
            &repos,
            BTreeSet::from([Invalidation::Checkout(
                PathBuf::from("external/checkout"),
                CheckoutChange::Worktree,
            )]),
        );
        assert_eq!(edited.writing_ids, BTreeSet::from([checkout_id.clone()]));
        let committed = route_changes(
            &roots,
            &repos,
            BTreeSet::from([
                Invalidation::Checkout(PathBuf::from("external/checkout"), CheckoutChange::Index),
                Invalidation::Checkout(PathBuf::from("external/checkout"), CheckoutChange::Head),
            ]),
        );
        assert!(committed.writing_ids.is_empty());
        // A new plan asks for its added checkouts only, and never for a scan.
        let replaced = route_changes(
            &roots,
            &repos,
            BTreeSet::from([Invalidation::Reconcile(ReconcileReason::PlanChanged)]),
        );
        assert_eq!(replaced, ChangeEvent::default());
        for kind in [CheckoutChange::Registered, CheckoutChange::Unwatched] {
            let read = route_changes(
                &roots,
                &repos,
                BTreeSet::from([Invalidation::Checkout("external/checkout".into(), kind)]),
            );
            assert_eq!(read.checkout_ids, BTreeSet::from([checkout_id.clone()]));
            assert!(read.root_ids.is_empty() && read.writing_ids.is_empty());
        }
        let missed = route_changes(
            &roots,
            &repos,
            BTreeSet::from([Invalidation::Reconcile(ReconcileReason::QueueOverflow)]),
        );
        assert_eq!(missed.root_ids, BTreeSet::from([1, 2, 3]));
        assert_eq!(missed.checkout_ids, BTreeSet::from([checkout_id]));
    }

    #[test]
    fn a_minimized_window_gets_one_summary_when_it_returns() {
        let write = |id: &str| ChangeEvent {
            checkout_ids: BTreeSet::from([id.to_owned()]),
            writing_ids: BTreeSet::from([id.to_owned()]),
            root_ids: BTreeSet::from([1]),
        };
        let start = Instant::now();
        let mut held = Held::default();
        assert_eq!(held.pass(write("a"), start), Some(write("a")));
        held.hidden = true;
        assert_eq!(held.pass(write("old"), start), None);
        assert_eq!(held.pass(write("new"), start + SETTLE), None);
        let event = held.show(start + SETTLE + Duration::from_secs(1));
        assert_eq!(
            event.checkout_ids,
            BTreeSet::from(["new".to_owned(), "old".to_owned()])
        );
        assert_eq!(event.root_ids, BTreeSet::from([1]));
        // A write from an hour ago is not "still writing".
        assert_eq!(event.writing_ids, BTreeSet::from(["new".to_owned()]));
        assert_eq!(held.show(start + SETTLE), ChangeEvent::default());
        assert_eq!(held.pass(write("b"), start), Some(write("b")));
    }
}
