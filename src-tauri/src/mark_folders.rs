//! Marks whole folders reviewed: one, or everything in To review. The list
//! has read them already, so what it counted is kept here, and a click marks
//! exactly that without waiting for Git. The versions Git knows the files by
//! follow in the background, so the marks still hold after a commit.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

use getcontext_core::git::{Git, LocalFile, ReviewIdentity};
use getcontext_core::repositories::CheckoutIdentity;
use getcontext_core::store::{SeenMark, Store};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, ipc::Channel};

use super::catalog::{Catalog, for_background_checkout, for_checkout, raw_path};
use super::diagnostics;
use super::page::{PageFile, PageSource, disk_stamp, identity_alone, local_file, stamp};
use super::review::{
    blocking, digest_hex, now_millis, path_digest, review_baseline, seen_key, string_error,
};
use super::work::{WorkSummary, by_repository, each_folder, read_folder};

/// The reader asked for this and waits for it.
const TIME_LIMIT: Duration = Duration::from_secs(600);
const NAMED_AT_ONCE: usize = 4;
/// A folder with more files to review than this is read again when it is marked.
const KEPT_FILES: usize = 5000;

/// A folder as the list read it: what it says, and the files it counted.
#[derive(Clone)]
pub(super) struct Listed {
    pub checkout: CheckoutIdentity,
    /// What uncommitted files are compared with.
    pub before: Option<String>,
    /// To review: not generated and not reviewed.
    pub files: Vec<PageFile>,
    pub summary: WorkSummary,
}

/// The latest reading of each folder with something to review.
#[derive(Default)]
pub(super) struct ListedFolders(Mutex<HashMap<String, Listed>>);

impl ListedFolders {
    pub fn keep(&self, listed: Listed) {
        let mut kept = self.0.lock().expect("Listed folders");
        let id = listed.summary.checkout_id.clone();
        if (1..=KEPT_FILES).contains(&listed.files.len()) {
            kept.insert(id, listed);
        } else {
            kept.remove(&id);
        }
    }

    /// The reading the reader saw. A newer one may count files they were not told about.
    fn take(&self, folder: &ShownFolder) -> Option<Listed> {
        let mut kept = self.0.lock().expect("Listed folders");
        kept.get(&folder.checkout_id)
            .is_some_and(|listed| listed.summary.read_at == folder.read_at)
            .then(|| kept.remove(&folder.checkout_id))?
    }
}

/// A folder as the list showed it when the reader marked it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShownFolder {
    pub checkout_id: String,
    pub head: Option<String>,
    /// When its files were read, in milliseconds.
    pub read_at: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MarkedFolders {
    /// For `undo_reviewed`.
    batch: i64,
    files: usize,
}

/// Files that are marked as they are on disk, until Git has named them.
pub(super) struct Unnamed {
    checkout_id: String,
    checkout: CheckoutIdentity,
    before: Option<String>,
    files: Vec<PageFile>,
}

/// Marks every file to review in these folders, and streams each folder's
/// summary once it is done.
#[tauri::command]
pub async fn mark_reviewed(
    app: AppHandle,
    folders: Vec<ShownFolder>,
    updates: Channel<WorkSummary>,
) -> Result<MarkedFolders, String> {
    let batch = now_millis();
    let handle = app.clone();
    let (marked, unnamed) = blocking(move || {
        let store = app.state::<Mutex<Store>>();
        let kept = app.state::<ListedFolders>();
        let done = Mutex::new((0, Vec::new()));
        let mark = |mut listed: Listed, read_at: Option<i64>| {
            let git = || app.state::<Catalog>().git().map_err(string_error);
            let (files, unnamed) = mark(git, &store, &mut listed, batch, read_at)?;
            let mut done = done.lock().expect("Marked folders");
            done.0 += files;
            done.1.extend(unnamed);
            Ok::<_, String>(listed.summary)
        };
        let mut unread = Vec::new();
        for folder in &folders {
            match kept.take(folder) {
                Some(listed) => drop(updates.send(mark(listed, None)?)),
                None => unread.push(folder.checkout_id.clone()),
            }
        }
        // What the reader saw is gone, as after an Undo: look at these again.
        let baseline = {
            let store = store.lock().map_err(|_| "Review state is unavailable")?;
            review_baseline(&store)?
        };
        let (repositories, _) = by_repository(unread);
        each_folder(repositories, &updates, TIME_LIMIT, |id| {
            let folder = folders.iter().find(|folder| folder.checkout_id == id);
            let folder = folder.ok_or("This folder was not chosen.")?;
            for_checkout(&app, id, |git, checkout| {
                let listed = read_folder(git, checkout, id, &store, baseline)?;
                if listed.summary.head == folder.head {
                    mark(listed, Some(folder.read_at))
                } else {
                    // The new commit's files were never listed.
                    Ok(listed.summary)
                }
            })
        });
        Ok(done.into_inner().expect("Marked folders"))
    })
    .await?;
    if !unnamed.is_empty() {
        tauri::async_runtime::spawn_blocking(move || name_marks(&handle, unnamed, batch));
    }
    Ok(MarkedFolders {
        batch,
        files: marked,
    })
}

/// Takes back what one `mark_reviewed` marked, and nothing else.
#[tauri::command]
pub async fn undo_reviewed(app: AppHandle, batch: i64) -> Result<(), String> {
    blocking(move || {
        let store = app.state::<Mutex<Store>>();
        let store = store.lock().map_err(|_| "Review state is unavailable")?;
        store.undo_marks(batch).map(|_| ()).map_err(string_error)
    })
    .await
}

fn uncommitted(file: &PageFile) -> bool {
    matches!(file.source, PageSource::Base | PageSource::Untracked)
}

/// Marks what was listed. Returns how many files that was, and the ones that
/// still need a name from Git. A file that was written since then stays to
/// review, and so does a conflict. `read_at` is when the list was read, if
/// these files were read after it. `batch` names the marks for their Undo.
pub(super) fn mark(
    git: impl Fn() -> Result<Git, String>,
    store: &Mutex<Store>,
    listed: &mut Listed,
    batch: i64,
    read_at: Option<i64>,
) -> Result<(usize, Option<Unnamed>), String> {
    let root = &listed.checkout.root;
    let later = |stamp: &str| read_at.is_some_and(|time| written_after(stamp, time));
    let mut marks = Vec::new();
    let mut unnamed = Vec::new();
    let mut left = Vec::new();
    for file in std::mem::take(&mut listed.files) {
        match (&file.identity, &file.stamp) {
            (Some(identity), _) if file.source == PageSource::Committed => {
                marks.push(mark_of(identity, None)?);
            }
            (_, Some(listed_as))
                if uncommitted(&file)
                    && stamp(root, &file.path) == file.stamp
                    && !later(listed_as) =>
            {
                marks.push(mark_on_disk(root, &file.path, listed_as));
                unnamed.push(file);
            }
            // A submodule, or a name that is not text.
            (_, None) if uncommitted(&file) => {
                let git = git()?;
                match identity_alone(&git, root, listed.before.as_deref(), &local_file(&file)) {
                    Some(identity) => marks.push(mark_of(&identity, None)?),
                    None => left.push(file),
                }
            }
            _ => left.push(file),
        }
    }
    store
        .lock()
        .map_err(|_| "Review state is unavailable")?
        .mark_all_seen(&raw_path(&listed.checkout.common_dir), &marks, batch)
        .map_err(string_error)?;
    listed.files = left;
    listed.summary.count(&listed.files);
    let unnamed = (!unnamed.is_empty()).then(|| Unnamed {
        checkout_id: listed.summary.checkout_id.clone(),
        checkout: listed.checkout.clone(),
        before: listed.before.clone(),
        files: unnamed,
    });
    Ok((marks.len(), unnamed))
}

/// Gives the marks of uncommitted files their versions, a few folders at a
/// time. Without one, a mark holds until the file is written or committed.
fn name_marks(app: &AppHandle, folders: Vec<Unnamed>, batch: i64) {
    let queue = Mutex::new(folders.into_iter());
    std::thread::scope(|scope| {
        for _ in 0..NAMED_AT_ONCE {
            scope.spawn(|| {
                loop {
                    let next = queue.lock().expect("Unnamed marks").next();
                    let Some(folder) = next else { break };
                    let store = app.state::<Mutex<Store>>();
                    // A folder that fails keeps marks that hold until its files are written.
                    let named = for_background_checkout(app, &folder.checkout_id, |git, now| {
                        if *now == folder.checkout {
                            name_folder(git, &store, &folder, batch)
                        } else {
                            Ok(())
                        }
                    });
                    if let Err(error) = named {
                        diagnostics::note("review marks", &error);
                    }
                }
            });
        }
    });
}

pub(super) fn name_folder(
    git: &Git,
    store: &Mutex<Store>,
    folder: &Unnamed,
    batch: i64,
) -> Result<(), String> {
    let root = &folder.checkout.root;
    let files: Vec<LocalFile> = folder.files.iter().map(local_file).collect();
    let identities = git
        .local_identities(root, folder.before.as_deref(), &files)
        .map_err(string_error)?;
    let mut named = Vec::new();
    for (file, identity) in folder.files.iter().zip(identities) {
        // Written again since it was marked, so this is another version.
        let same = stamp(root, &file.path) == file.stamp;
        if let (true, Some(identity), Some(stamp)) = (same, identity, &file.stamp) {
            let on_disk = mark_on_disk(root, &file.path, stamp);
            named.push((mark_of(&identity, on_disk.stamp)?, on_disk.oid));
        }
    }
    store
        .lock()
        .map_err(|_| "Review state is unavailable")?
        .name_marks(&raw_path(&folder.checkout.common_dir), &named, batch)
        .map_err(string_error)
}

/// A mark for the file as it is on disk, before Git was asked for its version.
fn mark_on_disk(root: &Path, path: &[u8], stamp: &str) -> SeenMark {
    let on_disk = disk_stamp(root, stamp);
    SeenMark {
        path: path_digest(path),
        oid: digest_hex(on_disk.as_bytes()),
        reviewed: None,
        stamp: Some(on_disk),
    }
}

fn mark_of(identity: &ReviewIdentity, stamp: Option<String>) -> Result<SeenMark, String> {
    let (path, oid) = seen_key(identity)?;
    Ok(SeenMark {
        path,
        oid,
        reviewed: identity.after.as_ref().map(|side| side.oid.clone()),
        stamp,
    })
}

/// Written after `time`, in milliseconds. A write time in the future says
/// nothing about when the file was written.
fn written_after(stamp: &str, time: i64) -> bool {
    let written = stamp
        .rsplit_once('@')
        .and_then(|(_, nanos)| nanos.parse::<i128>().ok());
    written.is_some_and(|nanos| {
        let millis = nanos / 1_000_000;
        millis > i128::from(time) && millis <= i128::from(now_millis())
    })
}
