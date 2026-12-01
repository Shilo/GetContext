use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use igc_core::store::Store;
use igc_core::watch::{
    CheckoutChange, CheckoutPaths, Invalidation, ReconcileReason, RepositoryChange, WatchPlan,
    WatchService,
};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use super::catalog::{raw_path, watch_sources};

pub type Live = Mutex<Option<WatchService>>;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ChangeEvent {
    checkout_ids: BTreeSet<String>,
    root_ids: BTreeSet<i64>,
}

pub fn start(app: &AppHandle) -> std::io::Result<()> {
    let (watch, updates) = WatchService::start(WatchPlan::default())?;
    app.manage(Live::new(Some(watch)));
    let consumer = app.clone();
    std::thread::Builder::new()
        .name("igc-notify".into())
        .spawn(move || {
            refresh_plan(&consumer);
            while let Ok(batch) = updates.recv() {
                dispatch(&consumer, batch.changes);
            }
        })?;
    Ok(())
}

pub fn stop(app: &AppHandle) {
    if let Some(state) = app.try_state::<Live>()
        && let Ok(mut watch) = state.lock()
    {
        watch.take();
    }
}

pub fn refresh_plan(app: &AppHandle) {
    let Some(state) = app.try_state::<Live>() else {
        return;
    };
    let Ok(service) = state.lock() else { return };
    let Some(service) = &*service else { return };
    let Some((roots, repos)) = app
        .state::<Mutex<Store>>()
        .lock()
        .ok()
        .and_then(|store| watch_sources(&store).ok())
    else {
        return;
    };
    let mut plan = WatchPlan::default();
    for root in roots {
        let _ = plan.add_root(Path::new(&root.path));
    }
    for repo in repos {
        let common = &repo.selected.common_dir;
        for tree in repo
            .worktrees
            .into_iter()
            .filter(|tree| !tree.bare && !tree.prunable)
        {
            let Some(admin) = git_admin(&tree.path, common) else {
                continue;
            };
            if let Ok(paths) = CheckoutPaths::new(&tree.path, &admin, common) {
                plan.add_checkout(paths);
            }
        }
    }
    let _ = service.replace_plan(plan);
}

fn git_admin(checkout: &Path, common: &Path) -> Option<PathBuf> {
    igc_core::discovery::canonical_folder(checkout).ok()?;
    let git = checkout.join(".git");
    let meta = fs::symlink_metadata(&git).ok()?;
    if is_link(&meta) {
        return None;
    }
    if meta.is_dir() {
        return (git.canonicalize().ok()? == common).then_some(git);
    }
    const MAX: u64 = 128 * 1024;
    if !meta.is_file() || meta.len() > MAX {
        return None;
    }
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(0x0020_0000); // FILE_FLAG_OPEN_REPARSE_POINT
    }
    let file = options.open(&git).ok()?;
    if is_link(&file.metadata().ok()?) {
        return None;
    }
    let mut pointer = String::new();
    file.take(MAX + 1).read_to_string(&mut pointer).ok()?;
    if pointer.len() as u64 > MAX {
        return None;
    }
    let path = pointer
        .strip_prefix("gitdir: ")?
        .trim_end_matches(['\r', '\n']);
    if path.is_empty() || path.contains(['\n', '\r', '\0']) {
        return None;
    }
    let dir = checkout.join(path).canonicalize().ok()?;
    (dir == common || dir.parent() == Some(common.join("worktrees").as_path())).then_some(dir)
}

#[cfg(windows)]
fn is_link(metadata: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    metadata.file_attributes() & 0x400 != 0 // FILE_ATTRIBUTE_REPARSE_POINT
}

#[cfg(not(windows))]
fn is_link(metadata: &fs::Metadata) -> bool {
    metadata.is_symlink()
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
        .filter_map(|root| {
            let path = PathBuf::from(&root.path);
            Some((path.canonicalize().unwrap_or(path), root.id))
        })
        .collect();
    let mut event = ChangeEvent {
        checkout_ids: BTreeSet::new(),
        root_ids: BTreeSet::new(),
    };
    for change in changes {
        match change {
            Invalidation::Checkout(path, kind) => {
                if kind == CheckoutChange::Layout {
                    // Agent worktrees can live outside all selected roots.
                    event.root_ids.extend(roots.values().copied());
                }
                event.checkout_ids.insert(raw_path(&path));
            }
            Invalidation::Repository(common, kind) => {
                if kind == RepositoryChange::Worktrees {
                    event.root_ids.extend(roots.values().copied());
                }
                if let Some(repo) = repos.iter().find(|repo| repo.selected.common_dir == common) {
                    event
                        .checkout_ids
                        .extend(repo.worktrees.iter().map(|tree| raw_path(&tree.path)));
                }
            }
            Invalidation::Discovery(root) => {
                if let Some(id) = roots.get(&root) {
                    event.root_ids.insert(*id);
                } else {
                    event.root_ids.extend(roots.values().copied());
                }
            }
            Invalidation::Reconcile(reason) => {
                if matches!(
                    reason,
                    ReconcileReason::QueueOverflow
                        | ReconcileReason::BackendRescan
                        | ReconcileReason::BackendUnavailable
                ) {
                    event.root_ids.extend(roots.values().copied());
                }
                event.checkout_ids.extend(
                    repos
                        .iter()
                        .flat_map(|repo| repo.worktrees.iter())
                        .map(|tree| raw_path(&tree.path)),
                );
            }
        }
    }
    if !event.checkout_ids.is_empty() || !event.root_ids.is_empty() {
        let _ = app.emit_to("main", "git-invalidated", event);
    }
}
