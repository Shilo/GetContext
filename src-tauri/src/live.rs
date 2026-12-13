use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use getcontext_core::store::Store;
use getcontext_core::watch::{
    CheckoutChange, CheckoutPaths, Invalidation, ReconcileReason, RepositoryChange, WatchPlan,
    WatchService,
};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use super::catalog::{Catalog, RepoSource, checkout_key, shown_path, watch_sources};

type Live = Mutex<LiveState>;
const TOPOLOGY_FALLBACK: Duration = Duration::from_secs(90);

struct LiveState {
    service: Option<WatchService>,
    configured_roots: BTreeSet<i64>,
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
    app.manage(Live::new(LiveState {
        service: Some(watch),
        configured_roots: BTreeSet::new(),
    }));
    let consumer = app.clone();
    std::thread::Builder::new()
        .name("igc-notify".into())
        .spawn(move || {
            refresh_plan(&consumer);
            let mut topology_due = Instant::now() + TOPOLOGY_FALLBACK;
            while let Ok(batch) = updates.recv() {
                let now = Instant::now();
                // The slower topology pass also covers roots with no native
                // watch. Ordinary plan changes never schedule another scan.
                let fallback = now >= topology_due
                    && batch
                        .changes
                        .contains(&Invalidation::Reconcile(ReconcileReason::Periodic));
                if fallback {
                    topology_due = now + TOPOLOGY_FALLBACK;
                }
                dispatch(&consumer, batch.changes, fallback);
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
    let mut plan = WatchPlan::default();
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

fn dispatch(app: &AppHandle, changes: BTreeSet<Invalidation>, topology_fallback: bool) {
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
    let fallback_roots = if topology_fallback {
        app.state::<Catalog>().idle_roots(roots.values().copied())
    } else {
        BTreeSet::new()
    };
    let event = route_changes(&roots, &repos, changes, fallback_roots);
    if !event.checkout_ids.is_empty() || !event.root_ids.is_empty() {
        let _ = app.emit_to("main", "git-invalidated", event);
    }
}

fn route_changes(
    roots: &HashMap<String, i64>,
    repos: &[RepoSource],
    changes: BTreeSet<Invalidation>,
    fallback_roots: BTreeSet<i64>,
) -> ChangeEvent {
    let mut event = ChangeEvent {
        root_ids: fallback_roots,
        ..ChangeEvent::default()
    };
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
                }
            }
            Invalidation::Discovery(root) => {
                if let Some(id) = roots.get(&shown_path(&root)) {
                    event.root_ids.insert(*id);
                }
            }
            Invalidation::Reconcile(reason) => {
                if matches!(
                    reason,
                    ReconcileReason::BackendRescan
                        | ReconcileReason::BackendUnavailable
                        | ReconcileReason::QueueOverflow
                ) {
                    event.root_ids.extend(roots.values().copied());
                }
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
            let event = route_changes(&roots, &repos, BTreeSet::from([change]), BTreeSet::new());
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
            BTreeSet::new(),
        );
        assert_eq!(edited.writing_ids, BTreeSet::from([checkout_id.clone()]));
        let committed = route_changes(
            &roots,
            &repos,
            BTreeSet::from([
                Invalidation::Checkout(PathBuf::from("external/checkout"), CheckoutChange::Index),
                Invalidation::Checkout(PathBuf::from("external/checkout"), CheckoutChange::Head),
            ]),
            BTreeSet::new(),
        );
        assert!(committed.writing_ids.is_empty());
        let replaced = route_changes(
            &roots,
            &repos,
            BTreeSet::from([Invalidation::Reconcile(ReconcileReason::PlanChanged)]),
            BTreeSet::new(),
        );
        assert!(replaced.root_ids.is_empty());
        let periodic = route_changes(
            &roots,
            &repos,
            BTreeSet::from([Invalidation::Reconcile(ReconcileReason::Periodic)]),
            BTreeSet::from([3]),
        );
        assert_eq!(periodic.root_ids, BTreeSet::from([3]));
    }
}
