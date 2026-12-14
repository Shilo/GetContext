//! IPC accepts opaque identifiers. A second, short-lived token seals the exact
//! ordered selection the native side returned for confirmation.
use super::{
    ScanSession,
    planner::{Item, Kind},
    registrations_for,
};
use crate::{
    catalog::{self, Catalog},
    review::blocking,
};
use getcontext_core::cleanup::{Registration, compress};
use getcontext_core::git::{
    Git,
    cleanup_branches::{self, BranchItem},
    cleanup_trees,
    sync::try_lock_repo_write,
};
use getcontext_core::repositories::{CheckoutIdentity, Repository};
use getcontext_core::store::Store;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, hash_map::RandomState};
use std::hash::BuildHasher;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager, State, ipc::Channel};

const EXPIRED: &str = "The selection expired. Scan again to review the current files.";
const LOG_ERROR: &str = "Could not update cleanup history. Check the project before trying again.";
const NOT_AVAILABLE: &str = "This project is no longer in the scan or its checkout changed.";

pub(super) fn key() -> String {
    format!(
        "{:016x}{:016x}",
        RandomState::new().hash_one(0),
        RandomState::new().hash_one(1)
    )
}

// Compression plans, the largest variant on Windows, are empty elsewhere.
#[cfg_attr(not(windows), allow(clippy::large_enum_variant))]
pub(super) enum Action {
    Tree(cleanup_trees::TreeItem),
    Compress(compress::Plan),
    Branch(BranchItem),
}
pub(super) struct Entry {
    item: Item,
    source: CheckoutIdentity,
    registration: Option<Registration>,
    action: Action,
}

impl Entry {
    pub(super) fn new(
        repo: &Repository,
        item: &Item,
        reg: Option<&Registration>,
        action: Action,
    ) -> Self {
        Self {
            item: item.clone(),
            source: repo.selected.clone(),
            registration: reg.cloned(),
            action,
        }
    }
}

struct Batch {
    scan_id: u32,
    scanned: Instant,
    checkout: Option<String>,
    candidates: HashMap<String, Entry>,
    review: Option<(String, Instant, Vec<String>)>,
}

#[derive(Default)]
pub struct Plans(Mutex<Option<Batch>>);

#[derive(Serialize)]
pub struct Review {
    token: String,
    items: Vec<Item>,
}

impl Plans {
    pub(super) fn reset(&self) -> Result<(), String> {
        *self.0.lock().map_err(|_| EXPIRED)? = None;
        Ok(())
    }
    // The pane owns the file inventories and any opt-in thread associations.
    // A delayed close from an earlier visit must not revoke a newer scan.
    pub(super) fn release(&self, scan_id: u32) {
        if let Ok(mut lock) = self.0.lock()
            && lock.as_ref().is_some_and(|batch| batch.scan_id == scan_id)
        {
            *lock = None;
        }
    }
    pub(super) fn publish(
        &self,
        scan_id: u32,
        entries: Vec<Entry>,
        checkout: Option<String>,
    ) -> Result<(), String> {
        let candidates = entries
            .into_iter()
            .filter(|e| e.item.eligible && !e.item.partial)
            .map(|e| (e.item.id.clone(), e))
            .collect();
        *self.0.lock().map_err(|_| EXPIRED)? = Some(Batch {
            scan_id,
            scanned: Instant::now(),
            checkout,
            candidates,
            review: None,
        });
        Ok(())
    }
    fn prepare(&self, mut ids: Vec<String>) -> Result<Review, String> {
        let mut lock = self.0.lock().map_err(|_| EXPIRED)?;
        let batch = lock.as_mut().ok_or(EXPIRED)?;
        batch.review = None;
        if ids.is_empty()
            || ids.len() > batch.candidates.len()
            || batch.scanned.elapsed() > Duration::from_secs(1800)
        {
            return Err(EXPIRED.into());
        }
        // Branch proofs include the registration set. Verify those branches
        // before a confirmed worktree removal changes the set.
        ids.sort_by_key(|id| match batch.candidates.get(id).map(|e| e.item.kind) {
            Some(Kind::Build) => 0,
            Some(Kind::Branch) => 1,
            _ => 2,
        });
        let mut seen = HashSet::new();
        let mut items = Vec::with_capacity(ids.len());
        for id in &ids {
            if !seen.insert(id) {
                return Err(EXPIRED.into());
            }
            items.push(batch.candidates.get(id).ok_or(EXPIRED)?.item.clone());
        }
        let token = key();
        batch.review = Some((token.clone(), Instant::now(), ids));
        Ok(Review { token, items })
    }
    fn dismiss(&self, token: &str) -> Result<(), String> {
        let mut lock = self.0.lock().map_err(|_| EXPIRED)?;
        if let Some(batch) = lock.as_mut()
            && batch.review.as_ref().is_some_and(|(id, _, _)| id == token)
        {
            batch.review = None;
        }
        Ok(())
    }
    fn take(&self, token: &str, checkout: Option<&str>) -> Result<Vec<Entry>, String> {
        let mut lock = self.0.lock().map_err(|_| EXPIRED)?;
        let batch = lock.as_mut().ok_or(EXPIRED)?;
        let (expected, at, ids) = batch.review.take().ok_or(EXPIRED)?;
        if expected != token
            || at.elapsed() > Duration::from_secs(600)
            || batch.scanned.elapsed() > Duration::from_secs(1800)
            || batch.checkout.as_deref() != checkout
        {
            return Err(EXPIRED.into());
        }
        let entries = ids
            .iter()
            .map(|id| {
                batch
                    .candidates
                    .remove(id)
                    .ok_or_else(|| EXPIRED.to_string())
            })
            .collect();
        *lock = None;
        entries
    }
}

#[tauri::command]
pub fn prepare_cleanup(plans: State<'_, Plans>, ids: Vec<String>) -> Result<Review, String> {
    plans.prepare(ids)
}

#[tauri::command]
pub fn dismiss_cleanup(plans: State<'_, Plans>, token: String) -> Result<(), String> {
    plans.dismiss(&token)
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Receipt {
    id: String,
    at: u64,
    kind: Kind,
    path: String,
    branch: Option<String>,
    oid: Option<String>,
    state: Outcome,
    #[serde(default)]
    detail: Option<String>,
}
#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Outcome {
    Unconfirmed,
    Partial,
    Completed,
    Stopped,
    Restored,
}

#[derive(Serialize, Deserialize)]
struct Record {
    receipt: Receipt,
    source: CheckoutIdentity,
    recovery: Option<BranchItem>,
}
impl Record {
    fn new(entry: &Entry) -> Self {
        let item = &entry.item;
        Self {
            receipt: Receipt {
                id: item.id.clone(),
                at: SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs(),
                kind: item.kind,
                path: item.path.clone(),
                branch: item.branch.clone(),
                oid: item.oid.clone(),
                state: Outcome::Unconfirmed,
                detail: None,
            },
            source: entry.source.clone(),
            recovery: match &entry.action {
                Action::Branch(b) => Some(b.clone()),
                _ => None,
            },
        }
    }
    fn save(&self, store: &Mutex<Store>) -> Result<(), String> {
        let data = serde_json::to_string(self).map_err(|_| LOG_ERROR)?;
        store
            .lock()
            .map_err(|_| LOG_ERROR)?
            .save_cleanup(&self.receipt.id, &data)
            .map_err(|_| LOG_ERROR.into())
    }
}

#[tauri::command]
pub async fn cleanup_history(app: AppHandle, offset: u32) -> Result<Vec<Receipt>, String> {
    blocking(move || {
        let store = app.state::<Mutex<Store>>();
        let rows = store
            .lock()
            .map_err(|_| LOG_ERROR)?
            .cleanup_history(offset)
            .map_err(|_| LOG_ERROR)?;
        rows.iter()
            .map(|s| {
                serde_json::from_str::<Record>(s)
                    .map(|r| r.receipt)
                    .map_err(|_| LOG_ERROR.into())
            })
            .collect()
    })
    .await
}

// Require the exact approved repository to remain visible and in scope.
// Never hold the app database lock during file or Git operations.
fn current(
    store: &Mutex<Store>,
    source: &CheckoutIdentity,
    reg: Option<&Registration>,
    live: Option<&str>,
) -> Result<Repository, String> {
    if !getcontext_core::cleanup::volume::local(&source.root)
        || !getcontext_core::cleanup::volume::local(&source.common_dir)
    {
        return Err(NOT_AVAILABLE.into());
    }
    let store = store.lock().map_err(|_| NOT_AVAILABLE)?;
    let common = catalog::raw_path(&source.common_dir);
    if store
        .hidden_repositories()
        .map_err(|_| NOT_AVAILABLE)?
        .contains(&common)
    {
        return Err(NOT_AVAILABLE.into());
    }
    let repo = store
        .cached_repository(&common)
        .map_err(|_| NOT_AVAILABLE)?
        .into_iter()
        .find(|r| r.available)
        .and_then(|r| serde_json::from_str::<Repository>(&r.latest_inventory).ok())
        .filter(|repo| &repo.selected == source)
        .ok_or(NOT_AVAILABLE)?;
    if let Some(reg) = reg {
        let saved = store
            .setting("selectedCheckout")
            .map_err(|_| NOT_AVAILABLE)?;
        drop(store);
        let path = super::plain_directory(&reg.path).map_err(|_| NOT_AVAILABLE)?;
        if [live, saved.as_deref()].into_iter().flatten().any(|id| {
            // Also protect another project's active checkout nested inside this one.
            serde_json::from_str::<(String, String, Option<String>)>(id).is_ok_and(
                |(_, open, _)| std::path::Path::new(&open).starts_with(catalog::shown_path(&path)),
            )
        }) {
            return Err("This checkout is open in the app. Scan again after switching.".into());
        }
    }
    Ok(repo)
}

fn execute(
    app: &AppHandle,
    git: &Git,
    store: &Mutex<Store>,
    entry: &Entry,
    live: Option<&str>,
    session: &ScanSession,
    failure: &mut Outcome,
) -> Result<String, String> {
    let repo = current(store, &entry.source, entry.registration.as_ref(), live)?;
    let _writer = match entry.action {
        Action::Branch(_) => None, // The branch transaction takes its own repository lock.
        _ => Some(
            try_lock_repo_write(&entry.source.common_dir)
                .map_err(|_| "Another Git action is in progress.")?,
        ),
    };
    if let Some(reg) = &entry.registration {
        let list = registrations_for(&repo, |cwd, args| {
            git.read(cwd, args).map_err(|e| e.to_string())
        })?;
        if !list.contains(reg) || reg.main || reg.locked || reg.bare || reg.prunable {
            return Err(NOT_AVAILABLE.into());
        }
    }
    if session.cancelled() {
        return Err("Stopped before changing this item.".into());
    }
    match &entry.action {
        Action::Tree(plan) => {
            let reg = entry.registration.as_ref().ok_or(NOT_AVAILABLE)?;
            let path = super::plain_directory(&reg.path).map_err(|_| NOT_AVAILABLE)?;
            let tree = repo
                .worktrees
                .iter()
                .find(|t| t.available() && !t.is_main && t.path == path)
                .ok_or(NOT_AVAILABLE)?;
            let admin = tree.git_dir.as_deref().ok_or(NOT_AVAILABLE)?;
            let id = catalog::checkout_key(&repo, tree);
            if entry.item.checkout_id.as_ref() != Some(&id) {
                return Err(NOT_AVAILABLE.into());
            }
            // The review editor unmounts during cleanup. Draft IDs are frozen
            // for this scan, but saved notes can change before confirmation.
            if store
                .lock()
                .map_err(|_| NOT_AVAILABLE)?
                .note_count(&id)
                .map_err(|_| NOT_AVAILABLE)?
                > 0
            {
                return Err(super::PENDING_FEEDBACK.into());
            }
            let _pause = crate::live::pause_checkout(app, &path, admin)?;
            cleanup_trees::remove(git, plan).map(|_| "Worktree removed. Branch kept.".into())
        }
        Action::Compress(plan)
            if entry
                .registration
                .as_ref()
                .is_some_and(|reg| plan.belongs_to(&repo, reg)) =>
        {
            compress::apply(git, plan)
        }
        Action::Branch(plan) if plan.belongs_to(&repo.selected) => {
            cleanup_branches::remove(git, plan)
                .map_err(|err| {
                    if err.partial {
                        *failure = Outcome::Partial;
                    } else if err.unconfirmed {
                        *failure = Outcome::Unconfirmed;
                    }
                    err.message
                })
                .map(|_| "Local branch removed. Commit ID saved in cleanup history.".into())
        }
        _ => Err(NOT_AVAILABLE.into()),
    }
}

#[derive(Clone, Serialize)]
pub struct ResultRow {
    id: String,
    ok: bool,
    message: String,
}

#[tauri::command]
pub async fn apply_cleanup(
    app: AppHandle,
    scan_id: u32,
    token: String,
    selected_checkout: Option<String>,
    on_result: Channel<ResultRow>,
) -> Result<Vec<ResultRow>, String> {
    let session = ScanSession::begin(scan_id)?;
    let entries = app
        .state::<Plans>()
        .take(&token, selected_checkout.as_deref())?;
    blocking(move || {
        let store = app.state::<Mutex<Store>>();
        let git = app.state::<Catalog>().git().map_err(|e| e.to_string())?;
        let mut results = Vec::new();
        for entry in entries {
            if session.cancelled() {
                break;
            }
            let mut record = Record::new(&entry);
            let result = record.save(&store).and_then(|()| {
                let mut failure = Outcome::Stopped;
                let result = execute(
                    &app,
                    &git,
                    &store,
                    &entry,
                    selected_checkout.as_deref(),
                    &session,
                    &mut failure,
                );
                record.receipt.state = if result.is_ok() {
                    Outcome::Completed
                } else {
                    failure
                };
                // Keep measured compression and partial-removal diagnostics.
                // Never persist origin, session IDs, or raw Git diagnostics.
                record.receipt.detail = match &entry.action {
                    Action::Compress(_) => result.as_ref().ok().cloned().or_else(|| {
                        result
                            .as_ref()
                            .err()
                            .filter(|e| e.starts_with("Compression stopped."))
                            .cloned()
                    }),
                    Action::Tree(_) => result
                        .as_ref()
                        .err()
                        .filter(|e| e.starts_with("Removal incomplete"))
                        .cloned(),
                    Action::Branch(_) if failure == Outcome::Partial => {
                        result.as_ref().err().cloned()
                    }
                    Action::Branch(_) => None,
                };
                if let Err(error) = record.save(&store) {
                    return Err(format!(
                        "{} {error}",
                        result.unwrap_or_else(|message| message)
                    ));
                }
                result
            });
            let ok = result.is_ok();
            let row = ResultRow {
                id: entry.item.id,
                ok,
                message: result.unwrap_or_else(|message| message),
            };
            let delivered = on_result.send(row.clone()).is_ok();
            results.push(row);
            if !delivered || !ok {
                break;
            }
        }
        Ok(results)
    })
    .await
}

#[tauri::command]
pub async fn restore_cleanup_branch(app: AppHandle, id: String) -> Result<(), String> {
    let _session = ScanSession::begin(0)?;
    app.state::<Plans>().reset()?;
    blocking(move || {
        let _session = _session;
        let store = app.state::<Mutex<Store>>();
        let data = store
            .lock()
            .map_err(|_| LOG_ERROR)?
            .cleanup_entry(&id)
            .map_err(|_| LOG_ERROR)?;
        let mut record = serde_json::from_str::<Record>(&data).map_err(|_| LOG_ERROR)?;
        let receipt = &record.receipt;
        let branch = record.recovery.as_ref().ok_or(NOT_AVAILABLE)?;
        if receipt.id != id
            || !branch.belongs_to(&record.source)
            || receipt.kind != Kind::Branch
            || !matches!(receipt.state, Outcome::Completed | Outcome::Unconfirmed)
            || receipt.branch.as_ref() != Some(&branch.name)
            || receipt.oid.as_ref() != Some(&branch.oid)
            || receipt.path != catalog::shown_path(&record.source.root)
        {
            return Err(NOT_AVAILABLE.into());
        }
        current(&store, &record.source, None, None)?;
        let git = app.state::<Catalog>().git().map_err(|e| e.to_string())?;
        cleanup_branches::restore(&git, branch)?;
        record.receipt.state = Outcome::Restored;
        record.save(&store)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    // The selection protocol needs opaque entries only. This inert proof
    // rejects at the main-checkout guard before reading any working folder.
    fn entry(id: &str, kind: Kind) -> Entry {
        let root = Path::new("fixture");
        let reg = Registration {
            path: root.into(),
            head: None,
            branch: None,
            main: true,
            bare: false,
            locked: false,
            prunable: false,
        };
        let proof = cleanup_trees::inspect(&Git::detect().unwrap(), root, &reg).unwrap();
        assert!(!proof.eligible);
        let mut item = Item::new(kind, root, None);
        item.id = id.into();
        item.eligible = true;
        Entry {
            item,
            source: CheckoutIdentity {
                root: root.into(),
                git_dir: root.into(),
                common_dir: root.into(),
                bare: false,
            },
            registration: Some(reg),
            action: Action::Tree(proof),
        }
    }

    #[test]
    fn refuses_incomplete_unknown_duplicate_and_empty_selections() {
        let plans = Plans::default();
        let mut partial = entry("partial", Kind::Worktree);
        partial.item.partial = true;
        let mut protected = entry("protected", Kind::Worktree);
        protected.item.eligible = false;
        plans
            .publish(
                1,
                vec![
                    partial,
                    protected,
                    entry("one", Kind::Worktree),
                    entry("two", Kind::Worktree),
                ],
                None,
            )
            .unwrap();
        assert!(plans.prepare(vec![]).is_err());
        for id in ["partial", "protected", "missing", "one"] {
            assert!(plans.prepare(vec!["one".into(), id.into()]).is_err());
        }
    }

    #[test]
    fn confirmations_bind_exact_order_active_target_and_single_use() {
        let plans = Plans::default();
        plans
            .publish(
                2,
                vec![
                    entry("t", Kind::Worktree),
                    entry("b", Kind::Branch),
                    entry("f", Kind::Build),
                ],
                Some("open".into()),
            )
            .unwrap();
        let all = || {
            plans
                .prepare(vec!["t".into(), "b".into(), "f".into()])
                .unwrap()
        };
        let first = all();
        plans.dismiss(&first.token).unwrap();
        assert!(plans.take(&first.token, Some("open")).is_err());
        assert!(plans.take(&all().token, Some("elsewhere")).is_err());
        let last = all();
        // A late dismissal of a past dialog cannot revoke a new selection.
        plans.dismiss(&first.token).unwrap();
        let entries = plans.take(&last.token, Some("open")).unwrap();
        let ids = |items: &[Item]| items.iter().map(|i| i.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(&last.items), ["f", "b", "t"]);
        assert_eq!(
            ids(&entries.into_iter().map(|e| e.item).collect::<Vec<_>>()),
            ids(&last.items)
        );
        assert!(plans.take(&last.token, Some("open")).is_err());
    }

    #[test]
    fn leaving_the_page_discards_only_its_own_inventory_and_review() {
        let plans = Plans::default();
        plans
            .publish(42, vec![entry("one", Kind::Worktree)], None)
            .unwrap();
        plans.release(41);
        let review = plans.prepare(vec!["one".into()]).unwrap();
        plans.release(42);
        assert!(plans.0.lock().unwrap().is_none());
        assert!(plans.take(&review.token, None).is_err());
        assert!(plans.prepare(vec!["one".into()]).is_err());
    }

    #[test]
    fn old_scans_and_expired_reviews_cannot_be_applied() {
        let plans = Plans::default();
        let prepare = || plans.prepare(vec!["one".into()]);
        plans
            .publish(3, vec![entry("one", Kind::Worktree)], None)
            .unwrap();
        let review = prepare().unwrap();
        plans
            .0
            .lock()
            .unwrap()
            .as_mut()
            .unwrap()
            .review
            .as_mut()
            .unwrap()
            .1 -= Duration::from_secs(601);
        assert!(plans.take(&review.token, None).is_err());
        let review = prepare().unwrap();
        plans.0.lock().unwrap().as_mut().unwrap().scanned -= Duration::from_secs(1801);
        assert!(plans.take(&review.token, None).is_err());
        assert!(prepare().is_err());
        plans.reset().unwrap();
        assert!(prepare().is_err());
    }
}
