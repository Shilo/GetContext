//! The one-page Review: everything a piece of work changed against its base
//! branch, grouped as Uncommitted and then each commit, newest first. Recent
//! work counts the same files, so the two always agree. Nothing here writes
//! to a repository.

use std::collections::{HashMap, HashSet};
use std::io::ErrorKind;
use std::path::Path;
use std::sync::Mutex;
use std::time::UNIX_EPOCH;

use getcontext_core::git::{
    ChangeCode, Git, LocalDiff, LocalFile, ReviewChangeKind, ReviewCommit, ReviewIdentity, Status,
    StatusEntry, WorkBase, is_generated,
};
use getcontext_core::repositories::CheckoutIdentity;
use getcontext_core::store::{ReviewState, Store};
use serde::Serialize;
use tauri::{AppHandle, Manager};

use super::catalog::{CheckoutStatus, describe_status, for_checkout, raw_path};
use super::review::{
    binary_response, blocking, digest_hex, path_digest, path_marked, review_baseline, state_of,
    string_error,
};

/// Marked files whose version could not be read with the others and takes a
/// patch of its own.
const COMPARED_ALONE: usize = 40;

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewPage {
    pub head: Option<String>,
    /// The base branch, or None when the page lists the recent commits of the
    /// base branch itself.
    pub base: Option<String>,
    /// What uncommitted files are compared with. None is the empty tree.
    pub before: Option<String>,
    pub sections: Vec<PageSection>,
    /// Folders in this checkout that are repositories or worktrees of their
    /// own. Their files belong to them, so commits leave them out too.
    pub nested_repositories: Vec<Vec<u8>>,
    /// Files to read: not generated and not reviewed. Recent work shows this.
    pub to_review: usize,
    pub truncated: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum PageSection {
    Uncommitted {
        files: Vec<PageFile>,
    },
    Commit {
        commit: ReviewCommit,
        files: Vec<PageFile>,
    },
    /// Files from commits that are not listed: merges, or past the limit.
    Earlier {
        files: Vec<PageFile>,
    },
}

impl PageSection {
    pub fn files(&self) -> &[PageFile] {
        match self {
            Self::Uncommitted { files } | Self::Commit { files, .. } | Self::Earlier { files } => {
                files
            }
        }
    }

    pub fn into_files(self) -> Vec<PageFile> {
        match self {
            Self::Uncommitted { files } | Self::Commit { files, .. } | Self::Earlier { files } => {
                files
            }
        }
    }

    fn files_mut(&mut self) -> &mut Vec<PageFile> {
        match self {
            Self::Uncommitted { files } | Self::Commit { files, .. } | Self::Earlier { files } => {
                files
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PageSource {
    /// `before` against the worktree.
    Base,
    Untracked,
    /// `before` against HEAD.
    Committed,
    Conflict,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PageFile {
    pub path: Vec<u8>,
    pub old_path: Option<Vec<u8>>,
    pub status: &'static str,
    pub source: PageSource,
    /// Known without a read for committed files. Uncommitted files get it
    /// from their patch.
    pub identity: Option<ReviewIdentity>,
    pub state: ReviewState,
    pub generated: bool,
    /// Counted as reviewed because its commit is older than the review baseline.
    pub before_baseline: bool,
    /// For a file changed since it was reviewed: the reviewed version, when
    /// Git still has it, so the page can show only what is new.
    pub reviewed_blob: Option<String>,
    /// The size and write time of an uncommitted file, so a second edit to a
    /// file Git already lists as changed can be told from no edit at all.
    /// None when that is unknown.
    pub stamp: Option<String>,
}

impl PageFile {
    pub fn to_review(&self) -> bool {
        !self.generated && self.state != ReviewState::Seen
    }
}

/// Resolve the checkout once. The action and the reader share one Git status.
#[tauri::command]
pub async fn review_snapshot(
    app: AppHandle,
    checkout_id: String,
) -> Result<(CheckoutStatus, ReviewPage), String> {
    blocking(move || {
        let store = app.state::<Mutex<Store>>();
        let baseline = {
            let guard = store.lock().map_err(|_| "Review state is unavailable")?;
            review_baseline(&guard)?
        };
        for_checkout(&app, &checkout_id, |git, checkout| {
            let (status, remote) = git
                .status_with_remote(&checkout.root)
                .map_err(string_error)?;
            let page = build_page(git, checkout, &store, baseline, &status)?;
            Ok((describe_status(&checkout.git_dir, status, remote), page))
        })
    })
    .await
}

#[tauri::command]
pub async fn review_page(app: AppHandle, checkout_id: String) -> Result<ReviewPage, String> {
    blocking(move || {
        let baseline = {
            let store = app.state::<Mutex<Store>>();
            let store = store.lock().map_err(|_| "Review state is unavailable")?;
            review_baseline(&store)?
        };
        for_checkout(&app, &checkout_id, |git, checkout| {
            let status = git.status(&checkout.root).map_err(string_error)?;
            build_page(
                git,
                checkout,
                &app.state::<Mutex<Store>>(),
                baseline,
                &status,
            )
        })
    })
    .await
}

/// Reads a blob by its object ID, for the reviewed side of "Show only what is new".
#[tauri::command]
pub async fn review_blob(
    app: AppHandle,
    checkout_id: String,
    object: String,
) -> Result<tauri::ipc::Response, String> {
    blocking(move || {
        for_checkout(&app, &checkout_id, |git, checkout| {
            let file = git
                .read_review_blob(&checkout.root, &object)
                .map_err(string_error)?;
            binary_response(&file.metadata, file.bytes)
        })
    })
    .await
}

/// Git lists every new file by itself. It ends only on a slash where another
/// repository starts.
pub(super) fn is_nested_repository(entry: &StatusEntry) -> bool {
    matches!(entry, StatusEntry::Untracked { .. }) && entry.path().ends_with(b"/")
}

/// Git lists a file twice that was taken out of the index and is still on
/// disk: as deleted, and then as new. The first of the two stands for both.
pub(super) fn listed_once(status: &Status) -> impl Iterator<Item = &StatusEntry> {
    let mut listed = HashSet::new();
    status
        .entries
        .iter()
        .filter(move |entry| listed.insert(entry.path()))
}

/// A folder (a submodule) has no stamp: what changed inside does not show on it.
pub(super) fn stamp(root: &Path, path: &[u8]) -> Option<String> {
    let path = std::str::from_utf8(path).ok()?;
    match std::fs::symlink_metadata(root.join(path)) {
        Ok(found) if !found.is_dir() => {
            let written = found.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
            Some(format!("{}@{}", found.len(), written.as_nanos()))
        }
        Err(error) if error.kind() == ErrorKind::NotFound => Some("gone".into()),
        _ => None,
    }
}

/// The stamp a mark keeps. Checkouts share a repository's marks, so it names
/// the folder too.
pub(super) fn disk_stamp(root: &Path, stamp: &str) -> String {
    let folder = digest_hex(raw_path(root).as_bytes());
    format!("{}:{stamp}", &folder[..16])
}

pub(super) fn local_file(file: &PageFile) -> LocalFile<'_> {
    LocalFile {
        path: &file.path,
        old_path: file.old_path.as_deref(),
        untracked: file.source == PageSource::Untracked,
    }
}

/// The version of an uncommitted file from a patch of its own.
pub(super) fn identity_alone(
    git: &Git,
    root: &Path,
    before: Option<&str>,
    file: &LocalFile<'_>,
) -> Option<ReviewIdentity> {
    let patch = if file.untracked {
        git.local_patch(root, LocalDiff::Untracked, file.path, None)
    } else {
        git.base_patch(root, before, file.path, file.old_path)
    };
    patch.ok()?.metadata.review_identity
}

/// Compares the marked files that are not as they were on disk with their
/// marks. An unmarked file needs no Git read.
fn compare_marked(
    git: &Git,
    root: &Path,
    before: Option<&str>,
    files: &mut [PageFile],
    marked: &[usize],
    state: impl Fn(&ReviewIdentity) -> Result<ReviewState, String>,
) -> Result<(), String> {
    let locals: Vec<LocalFile> = marked.iter().map(|at| local_file(&files[*at])).collect();
    let mut identities = git
        .local_identities(root, before, &locals)
        .unwrap_or_else(|_| vec![None; marked.len()]);
    let alone = identities.iter_mut().enumerate();
    let alone = alone.filter(|(_, identity)| identity.is_none());
    for (index, identity) in alone.take(COMPARED_ALONE) {
        *identity = identity_alone(git, root, before, &locals[index]);
    }
    for (at, identity) in marked.iter().zip(identities) {
        // A marked path whose version could not be compared has changed as
        // far as the page can tell.
        files[*at].state = match identity {
            Some(identity) => state(&identity)?,
            None => ReviewState::ChangedSinceSeen,
        };
    }
    Ok(())
}

pub(super) fn build_page(
    git: &Git,
    checkout: &CheckoutIdentity,
    store: &Mutex<Store>,
    baseline: i64,
    status: &Status,
) -> Result<ReviewPage, String> {
    let root = &checkout.root;
    let repo = raw_path(&checkout.common_dir);
    let WorkBase {
        head,
        base,
        before,
        commits,
        truncated,
    } = git.work_base(root, baseline).map_err(string_error)?;

    let lock = || {
        store
            .lock()
            .map_err(|_| "Review state is unavailable".to_owned())
    };

    // Uncommitted, in status order.
    let mut uncommitted = Vec::new();
    let mut nested_repositories = Vec::new();
    let mut marked = Vec::new();
    for entry in listed_once(status) {
        if is_nested_repository(entry) {
            nested_repositories.push(entry.path().to_vec());
            continue;
        }
        let (source, status_name, old_path) = match entry {
            StatusEntry::Ignored { .. } => continue,
            StatusEntry::Untracked { .. } => (PageSource::Untracked, "added", None),
            StatusEntry::Unmerged { .. } => (PageSource::Conflict, "conflict", None),
            StatusEntry::Ordinary { change } => {
                let name = if [change.index, change.worktree].contains(&ChangeCode::Deleted) {
                    "deleted"
                } else if change.index == ChangeCode::Added {
                    "added"
                } else {
                    "modified"
                };
                (PageSource::Base, name, None)
            }
            StatusEntry::RenamedOrCopied { change, rename } => (
                PageSource::Base,
                if change.worktree == ChangeCode::Deleted {
                    "deleted"
                } else {
                    "renamed"
                },
                Some(rename.source.clone()),
            ),
        };
        let path = entry.path().to_vec();
        let stamp = stamp(root, &path);
        let state = {
            let store = lock()?;
            let on_disk = stamp.as_ref().map(|stamp| disk_stamp(root, stamp));
            if !path_marked(&store, &repo, &path)? {
                ReviewState::Unseen
            } else if source == PageSource::Conflict {
                ReviewState::ChangedSinceSeen
            } else if let Some(on_disk) = on_disk
                && store
                    .seen_stamp(&repo, &path_digest(&path), &on_disk)
                    .map_err(string_error)?
            {
                ReviewState::Seen
            } else {
                marked.push(uncommitted.len());
                ReviewState::ChangedSinceSeen
            }
        };
        uncommitted.push(PageFile {
            generated: is_generated(&path),
            stamp,
            path,
            old_path,
            status: status_name,
            source,
            // The page asks for the patch to mark an uncommitted file, so the
            // mark is always made on the version the reader saw.
            identity: None,
            state,
            before_baseline: false,
            reviewed_blob: None,
        });
    }
    compare_marked(
        git,
        root,
        before.as_deref(),
        &mut uncommitted,
        &marked,
        |identity| state_of(&*lock()?, &repo, identity),
    )?;
    let loose: HashSet<Vec<u8>> = uncommitted.iter().map(|file| file.path.clone()).collect();
    let loose_sources: HashSet<Vec<u8>> = uncommitted
        .iter()
        .filter_map(|file| file.old_path.clone())
        .collect();

    // Committed: one diff from `before` to HEAD, each file under the newest
    // commit that touched it.
    let mut sections = Vec::new();
    if !uncommitted.is_empty() {
        sections.push(PageSection::Uncommitted { files: uncommitted });
    }
    if let Some(head) = &head
        && before.as_deref() != Some(head.as_str())
    {
        let range = getcontext_core::git::ReviewRange {
            before: before.clone(),
            after: head.clone(),
        };
        let changes = git.range_files(root, &range).map_err(string_error)?;
        let oids: Vec<String> = commits.iter().map(|commit| commit.oid.clone()).collect();
        let mut owner = HashMap::<Vec<u8>, usize>::new();
        for (oid, paths) in git.commit_paths(root, &oids).map_err(string_error)? {
            let Some(index) = commits.iter().position(|commit| commit.oid == oid) else {
                continue;
            };
            for path in paths {
                // Newest first, so the first claim stands.
                owner.entry(path).or_insert(index);
            }
        }
        let mut grouped: Vec<Vec<PageFile>> = vec![Vec::new(); commits.len()];
        let mut earlier = Vec::new();
        for change in changes {
            if loose.contains(&change.path) || loose_sources.contains(&change.path) {
                continue;
            }
            let identity = change.review_identity();
            let commit = owner.get(&change.path).copied();
            // Merge-only changes and the tail beyond the commit limit can
            // lack an owner. Unknown age cannot justify skipping review.
            let old = commit.is_some_and(|index| commits[index].authored_at < baseline);
            let mut state = match &identity {
                Some(identity) => state_of(&*lock()?, &repo, identity)?,
                None => ReviewState::Unseen,
            };
            let before_baseline = old && state == ReviewState::Unseen && base.is_some();
            if before_baseline {
                state = ReviewState::Seen;
            }
            let file = PageFile {
                generated: is_generated(&change.path),
                status: match change.kind {
                    ReviewChangeKind::Added => "added",
                    ReviewChangeKind::Deleted => "deleted",
                    ReviewChangeKind::Renamed => "renamed",
                    ReviewChangeKind::Copied => "copied",
                    ReviewChangeKind::Unmerged => "conflict",
                    ReviewChangeKind::Modified | ReviewChangeKind::TypeChanged => "modified",
                },
                path: change.path,
                old_path: change.old_path,
                source: PageSource::Committed,
                identity,
                state,
                before_baseline,
                reviewed_blob: None,
                stamp: None,
            };
            match commit {
                Some(index) => grouped[index].push(file),
                None => earlier.push(file),
            }
        }
        for (commit, files) in commits.into_iter().zip(grouped) {
            if !files.is_empty() {
                sections.push(PageSection::Commit { commit, files });
            }
        }
        if !earlier.is_empty() {
            sections.push(PageSection::Earlier { files: earlier });
        }
    }

    // A changed file can show only what is new when Git still holds the
    // version that was reviewed. The app never writes it there.
    let mut wanted = Vec::new();
    {
        let store = lock()?;
        for (index, section) in sections.iter().enumerate() {
            for (position, file) in section.files().iter().enumerate() {
                if file.state == ReviewState::ChangedSinceSeen
                    && let Some(blob) = store
                        .reviewed_blob(&repo, &path_digest(&file.path))
                        .map_err(string_error)?
                {
                    wanted.push((index, position, blob));
                }
            }
        }
    }
    let objects: Vec<String> = wanted.iter().map(|(_, _, blob)| blob.clone()).collect();
    let present = git.objects_exist(root, &objects).unwrap_or_default();
    for ((index, position, blob), present) in wanted.into_iter().zip(present) {
        if present {
            sections[index].files_mut()[position].reviewed_blob = Some(blob);
        }
    }

    let to_review = sections
        .iter()
        .flat_map(PageSection::files)
        .filter(|file| file.to_review())
        .count();
    Ok(ReviewPage {
        head,
        base,
        before,
        sections,
        nested_repositories,
        to_review,
        truncated,
    })
}
