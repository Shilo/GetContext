use igc_core::git::{
    HistoryPage, LocalDiff, PatchMetadata, ReviewChange, ReviewIdentity, ReviewRange, ReviewRefs,
    ReviewTree,
};
use igc_core::store::{BlobReview, ReviewState, Store};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{
    AppHandle, Manager,
    ipc::{Channel, Response},
};

use super::catalog::for_checkout;

#[tauri::command]
pub async fn history(
    app: AppHandle,
    checkout_id: String,
    revision: Option<String>,
    offset: Option<usize>,
) -> Result<HistoryPage, String> {
    blocking(move || {
        for_checkout(&app, &checkout_id, |git, checkout| {
            git.history(
                &checkout.root,
                revision.as_deref().unwrap_or("HEAD").as_bytes(),
                offset.unwrap_or_default(),
                100,
            )
            .map_err(string_error)
        })
    })
    .await
}

#[tauri::command]
pub async fn review_refs(app: AppHandle, checkout_id: String) -> Result<ReviewRefs, String> {
    blocking(move || {
        for_checkout(&app, &checkout_id, |git, checkout| {
            git.review_refs(&checkout.root).map_err(string_error)
        })
    })
    .await
}

#[derive(Serialize)]
pub struct RangeFiles {
    range: ReviewRange,
    files: Vec<ReviewChange>,
    viewed_paths: Vec<Vec<u8>>,
}

#[tauri::command]
pub async fn range_files(
    app: AppHandle,
    checkout_id: String,
    revision: String,
    base: Option<Vec<u8>>,
) -> Result<RangeFiles, String> {
    blocking(move || {
        for_checkout(&app, &checkout_id, |git, checkout| {
            let range = match base {
                Some(base) => git.branch_range(&checkout.root, &base, revision.as_bytes()),
                None => git.commit_range(&checkout.root, revision.as_bytes()),
            }
            .map_err(string_error)?;
            let files = git
                .range_files(&checkout.root, &range)
                .map_err(string_error)?;
            let repo = super::catalog::raw_path(&checkout.common_dir);
            let store = app.state::<Mutex<Store>>();
            let store = store.lock().map_err(|_| "Review state is unavailable")?;
            let mut viewed_paths = Vec::new();
            for file in &files {
                if let Some(identity) = file.review_identity()
                    && get_state(&store, &repo, &identity)? == ReviewState::Seen
                {
                    viewed_paths.push(file.path.clone());
                }
            }
            Ok(RangeFiles {
                range,
                files,
                viewed_paths,
            })
        })
    })
    .await
}

#[tauri::command]
pub async fn review_tree(
    app: AppHandle,
    checkout_id: String,
    revision: Vec<u8>,
    directory: Vec<u8>,
) -> Result<ReviewTree, String> {
    blocking(move || {
        for_checkout(&app, &checkout_id, |git, checkout| {
            git.review_tree(&checkout.root, &revision, &directory)
                .map_err(string_error)
        })
    })
    .await
}

#[tauri::command]
pub async fn review_file(
    app: AppHandle,
    checkout_id: String,
    revision: Option<Vec<u8>>,
    path: Vec<u8>,
) -> Result<Response, String> {
    blocking(move || {
        for_checkout(&app, &checkout_id, |git, checkout| {
            let result = match revision {
                Some(revision) => git.read_commit_file(&checkout.root, &revision, &path),
                None => git.read_worktree_file(&checkout.root, &path),
            }
            .map_err(string_error)?;
            binary_response(&result.metadata, result.bytes)
        })
    })
    .await
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PatchScope {
    Local { source: LocalDiff },
    Range { range: ReviewRange },
}

#[tauri::command]
pub async fn review_patch(
    app: AppHandle,
    checkout_id: String,
    scope: PatchScope,
    path: Vec<u8>,
    old_path: Option<Vec<u8>>,
) -> Result<Response, String> {
    blocking(move || {
        for_checkout(&app, &checkout_id, |git, checkout| {
            let result = match scope {
                PatchScope::Local { source } => {
                    git.local_patch(&checkout.root, source, &path, old_path.as_deref())
                }
                PatchScope::Range { range } => {
                    git.range_patch(&checkout.root, &range, &path, old_path.as_deref())
                }
            }
            .map_err(string_error)?;
            #[derive(Serialize)]
            struct ReviewedPatch {
                #[serde(flatten)]
                patch: PatchMetadata,
                review_state: Option<ReviewState>,
            }
            let review_state = if let Some(identity) = &result.metadata.review_identity {
                let repo = super::catalog::raw_path(&checkout.common_dir);
                let store = app.state::<Mutex<Store>>();
                let store = store.lock().map_err(|_| "Review state is unavailable")?;
                Some(get_state(&store, &repo, identity)?)
            } else {
                None
            };
            binary_response(
                &ReviewedPatch {
                    patch: result.metadata,
                    review_state,
                },
                result.bytes,
            )
        })
    })
    .await
}

#[tauri::command]
pub async fn set_viewed(
    app: AppHandle,
    checkout_id: String,
    identity: ReviewIdentity,
    viewed: bool,
) -> Result<ReviewState, String> {
    blocking(move || {
        for_checkout(&app, &checkout_id, |_, checkout| {
            let (path, key) = seen_key(&identity)?;
            let blob = BlobReview {
                path: &path,
                oid: &key,
            };
            let repo = super::catalog::raw_path(&checkout.common_dir);
            let store = app.state::<Mutex<Store>>();
            let mut store = store.lock().map_err(|_| "Review state is unavailable")?;
            if viewed {
                store.mark_seen(&repo, &[blob]).map_err(string_error)?;
            } else {
                store.mark_unseen(&repo, &blob).map_err(string_error)?;
            }
            get_state(&store, &repo, &identity)
        })
    })
    .await
}

fn get_state(store: &Store, repo: &str, identity: &ReviewIdentity) -> Result<ReviewState, String> {
    let (path, key) = seen_key(identity)?;
    store
        .review_state(
            repo,
            &BlobReview {
                path: &path,
                oid: &key,
            },
        )
        .map_err(string_error)
}

fn seen_key(identity: &ReviewIdentity) -> Result<(String, String), String> {
    if identity.path.is_empty()
        || identity.path.len() > 32_768
        || identity.path.contains(&0)
        || identity
            .old_path
            .as_ref()
            .is_some_and(|path| path.len() > 32_768 || path.contains(&0))
    {
        return Err("The review identity has an invalid path.".into());
    }
    for side in [&identity.before, &identity.after].into_iter().flatten() {
        if !matches!(side.oid.len(), 40 | 64)
            || !side.oid.bytes().all(|byte| byte.is_ascii_hexdigit())
        {
            return Err("The review identity has an invalid Git object ID.".into());
        }
    }
    let serialized = serde_json::to_vec(&identity).map_err(string_error)?;
    Ok((digest_hex(&identity.path), digest_hex(&serialized)))
}

fn digest_hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut encoded = String::with_capacity(64);
    for byte in Sha256::digest(bytes) {
        write!(&mut encoded, "{byte:02x}").expect("writing to a String cannot fail");
    }
    encoded
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum ActivityItem {
    Changes {
        #[serde(rename = "checkoutId")]
        checkout_id: String,
        count: usize,
    },
    Commit {
        #[serde(rename = "checkoutId")]
        checkout_id: String,
        oid: String,
        subject: String,
    },
}

#[tauri::command]
pub async fn review_activity(
    app: AppHandle,
    checkout_ids: Vec<String>,
    updates: Channel<ActivityItem>,
) -> Result<bool, String> {
    blocking(move || {
        let store = app.state::<Mutex<Store>>();
        let baseline = {
            let store = store.lock().map_err(|_| "Review state is unavailable")?;
            if let Some(value) = store.setting("reviewBaseline").map_err(string_error)? {
                value.parse::<i64>().map_err(string_error)?
            } else {
                let now = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_err(string_error)?
                    .as_secs();
                let cutoff = now.saturating_sub(24 * 60 * 60) as i64;
                store
                    .set_setting("reviewBaseline", &cutoff.to_string())
                    .map_err(string_error)?;
                cutoff
            }
        };
        let started = Instant::now();
        let mut visited = HashSet::new();
        let mut emitted_commits = HashSet::new();
        let mut complete = checkout_ids.len() <= 250;
        for checkout_id in checkout_ids.into_iter().take(250) {
            if started.elapsed() >= Duration::from_secs(20) {
                return Ok(false);
            }
            if !visited.insert(checkout_id.clone()) {
                continue;
            }
            let processed = for_checkout(&app, &checkout_id, |git, checkout| {
                let status = git.status(&checkout.root).map_err(string_error)?;
                if !status.entries.is_empty()
                    && updates
                        .send(ActivityItem::Changes {
                            checkout_id: checkout_id.clone(),
                            count: status.entries.len(),
                        })
                        .is_err()
                {
                    return Ok(false);
                }
                let history = git
                    .history(&checkout.root, b"HEAD", 0, 8)
                    .map_err(string_error)?;
                let repo = super::catalog::raw_path(&checkout.common_dir);
                for commit in history
                    .commits
                    .into_iter()
                    .filter(|item| item.authored_at >= baseline)
                {
                    if started.elapsed() >= Duration::from_secs(20) {
                        return Ok(false);
                    }
                    if !emitted_commits.insert((repo.clone(), commit.oid.clone())) {
                        continue;
                    }
                    let range = git
                        .commit_range(&checkout.root, commit.oid.as_bytes())
                        .map_err(string_error)?;
                    let files = git
                        .range_files(&checkout.root, &range)
                        .map_err(string_error)?;
                    let unseen = {
                        let store = store.lock().map_err(|_| "Review state is unavailable")?;
                        let mut unseen = false;
                        for file in files {
                            if let Some(identity) = file.review_identity()
                                && get_state(&store, &repo, &identity)? == ReviewState::Seen
                            {
                                continue;
                            }
                            unseen = true;
                            break;
                        }
                        unseen
                    };
                    if unseen
                        && updates
                            .send(ActivityItem::Commit {
                                checkout_id: checkout_id.clone(),
                                oid: commit.oid,
                                subject: commit.subject,
                            })
                            .is_err()
                    {
                        return Ok(false);
                    }
                }
                Ok(true)
            });
            match processed {
                Ok(true) => (),
                Ok(false) => return Ok(false),
                Err(_) => complete = false,
            }
        }
        Ok(complete)
    })
    .await
}

// Prefix metadata with its byte count so the payload can travel as a raw IPC
// response without base64, a large JSON array, or a second Git read.
pub(super) fn binary_response(
    metadata: &impl Serialize,
    bytes: Vec<u8>,
) -> Result<Response, String> {
    let metadata = serde_json::to_vec(metadata).map_err(string_error)?;
    let size = u32::try_from(metadata.len()).map_err(string_error)?;
    let mut response = Vec::with_capacity(4 + metadata.len() + bytes.len());
    response.extend_from_slice(&size.to_le_bytes());
    response.extend_from_slice(&metadata);
    response.extend(bytes);
    Ok(Response::new(response))
}

pub(super) async fn blocking<T: Send + 'static>(
    operation: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(operation)
        .await
        .map_err(string_error)?
}

pub(super) fn string_error(error: impl std::fmt::Display) -> String {
    error.to_string()
}
