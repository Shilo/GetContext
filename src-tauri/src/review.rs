use getcontext_core::git::{
    HistoryPage, LocalDiff, PatchMetadata, ReviewChange, ReviewIdentity, ReviewRange, ReviewRefs,
    ReviewTree,
};
use getcontext_core::secrets::looks_secret;
use getcontext_core::store::{BlobReview, ReviewState, Store};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager, ipc::Response};

use super::catalog::for_checkout;
use super::page::{disk_stamp, stamp};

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
                    && state_of(&store, &repo, &identity)? == ReviewState::Seen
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
    Local {
        source: LocalDiff,
    },
    Range {
        range: ReviewRange,
    },
    /// A commit, or None for the empty tree, against the worktree.
    Base {
        before: Option<String>,
    },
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
                PatchScope::Base { before } => git.base_patch(
                    &checkout.root,
                    before.as_deref(),
                    &path,
                    old_path.as_deref(),
                ),
            }
            .map_err(string_error)?;
            #[derive(Serialize)]
            struct ReviewedPatch {
                #[serde(flatten)]
                patch: PatchMetadata,
                review_state: Option<ReviewState>,
                /// Its name says it holds secrets: never sent to a reviewer.
                withheld: bool,
            }
            let review_state = if let Some(identity) = &result.metadata.review_identity {
                let repo = super::catalog::raw_path(&checkout.common_dir);
                let store = app.state::<Mutex<Store>>();
                let store = store.lock().map_err(|_| "Review state is unavailable")?;
                Some(state_of(&store, &repo, identity)?)
            } else {
                None
            };
            binary_response(
                &ReviewedPatch {
                    patch: result.metadata,
                    review_state,
                    withheld: looks_secret(&path) || old_path.as_deref().is_some_and(looks_secret),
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
                // Remember the blob that was read, so a later version can be
                // compared with it while Git still has it.
                let reviewed = identity.after.as_ref().map(|side| side.oid.as_str());
                store
                    .mark_seen_at(&repo, &blob, reviewed, now_millis())
                    .map_err(string_error)?;
            } else {
                // The file can also be marked as it is on disk, with its folder.
                let on_disk = stamp(&checkout.root, &identity.path)
                    .map(|stamp| disk_stamp(&checkout.root, &stamp));
                store
                    .mark_unseen(&repo, &blob, on_disk.as_deref())
                    .map_err(string_error)?;
            }
            state_of(&store, &repo, &identity)
        })
    })
    .await
}

/// Whether any version of this path was ever marked in the repository.
pub(super) fn path_marked(store: &Store, repo: &str, path: &[u8]) -> Result<bool, String> {
    let blob = BlobReview {
        path: &digest_hex(path),
        oid: "",
    };
    Ok(store.review_state(repo, &blob).map_err(string_error)? != ReviewState::Unseen)
}

pub(super) fn state_of(
    store: &Store,
    repo: &str,
    identity: &ReviewIdentity,
) -> Result<ReviewState, String> {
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

pub(super) fn seen_key(identity: &ReviewIdentity) -> Result<(String, String), String> {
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

/// The key a path's marks are stored under.
pub(super) fn path_digest(path: &[u8]) -> String {
    digest_hex(path)
}

pub(super) fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as i64)
}

pub(super) fn digest_hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut encoded = String::with_capacity(64);
    for byte in Sha256::digest(bytes) {
        write!(&mut encoded, "{byte:02x}").expect("writing to a String cannot fail");
    }
    encoded
}

/// Commits older than this count as reviewed. The first read sets it to a day
/// before, so a new install does not open on years of unread history.
pub(super) fn review_baseline(store: &Store) -> Result<i64, String> {
    if let Some(value) = store.setting("reviewBaseline").map_err(string_error)? {
        return value.parse::<i64>().map_err(string_error);
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(string_error)?
        .as_secs();
    let cutoff = now.saturating_sub(24 * 60 * 60) as i64;
    store
        .set_setting("reviewBaseline", &cutoff.to_string())
        .map_err(string_error)?;
    Ok(cutoff)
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
