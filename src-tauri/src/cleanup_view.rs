use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fs;
use std::io::ErrorKind;
use std::ops::ControlFlow;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use getcontext_core::cleanup::{
    self, Checkout, FilesystemIssue, Registration, ScanEvent, ScanLimits, ScanOutcome, ScanRequest,
    Tool, ToolRoot,
};
use getcontext_core::git::Git;
use getcontext_core::repositories::Repository;
use getcontext_core::store::Store;
use tauri::{AppHandle, Manager, ipc::Channel};

use crate::catalog::{self, Catalog};

pub mod actions;
mod planner;
use planner::{Planner, Update};

const REGISTRATION_BUDGET: Duration = Duration::from_secs(120);
const PENDING_FEEDBACK: &str =
    "This worktree has pending feedback. Review its notes or draft before removing it.";
const SCAN_LIMITS: ScanLimits = ScanLimits {
    max_entries: 2_500_000,
    max_depth: 64,
    max_duration: Duration::from_secs(300),
    quiet_period: Duration::from_secs(24 * 60 * 60),
};

#[derive(Default)]
struct Controls {
    cancelled: AtomicBool,
    skip_branches: AtomicBool,
}

static ACTIVE_SCAN: Mutex<Option<(u32, Arc<Controls>)>> = Mutex::new(None);

struct ScanSession(Arc<Controls>);

impl ScanSession {
    fn begin(id: u32) -> Result<Self, String> {
        let mut active = ACTIVE_SCAN.lock().map_err(|_| "Disk scan is unavailable")?;
        if active.is_some() {
            return Err("A disk scan is still running. Try again in a moment.".into());
        }
        let controls = Arc::new(Controls::default());
        *active = Some((id, Arc::clone(&controls)));
        Ok(Self(controls))
    }

    fn cancelled(&self) -> bool {
        self.0.cancelled.load(Ordering::Relaxed)
    }

    fn skip_branches(&self) -> bool {
        self.0.skip_branches.load(Ordering::Relaxed)
    }
}

impl Drop for ScanSession {
    fn drop(&mut self) {
        if let Ok(mut active) = ACTIVE_SCAN.lock() {
            *active = None;
        }
    }
}

enum CleanupUpdate {
    Registered {
        index: usize,
        trees: Vec<Registration>,
    },
    CheckingFolders,
    RegistrationIssue {
        path: PathBuf,
        message: String,
    },
    Checkout(Box<Checkout>),
    RootIssue {
        path: PathBuf,
        issue: FilesystemIssue,
    },
}

#[tauri::command]
pub async fn scan_cleanup(
    app: AppHandle,
    scan_id: u32,
    selected_checkout: Option<String>,
    match_sessions: Option<bool>,
    draft_checkouts: Option<Vec<String>>,
    on_update: Channel<Update>,
) -> Result<(), String> {
    let session = ScanSession::begin(scan_id)?;
    tauri::async_runtime::spawn_blocking(move || {
        let plans = app.state::<actions::Plans>();
        plans.reset()?;
        let (repos, hidden, selected, notes) = {
            let store = app.state::<Mutex<Store>>();
            let store = store.lock().map_err(|_| "App state is unavailable")?;
            let repos = catalog::watch_sources(&store)?
                .1
                .into_iter()
                .map(|source| source.inventory)
                .collect::<Vec<_>>();
            let selected = store
                .setting("selectedCheckout")
                .map_err(|e| e.to_string())?;
            let hidden = store.hidden_repositories().map_err(|e| e.to_string())?;
            let notes = store.checkouts_with_notes().map_err(|e| e.to_string())?;
            (repos, hidden, selected, notes)
        };
        let git = if repos.is_empty() {
            None
        } else {
            app.state::<Catalog>().git().ok()
        };
        let home = tool_home(&app)?;
        let mut planner = Planner::new(
            &repos,
            git.as_ref(),
            &hidden,
            [selected, selected_checkout.clone()],
            notes
                .into_iter()
                .chain(draft_checkouts.unwrap_or_default())
                .collect(),
            home.as_deref().filter(|_| match_sessions.unwrap_or(false)),
        );
        let send = |message| {
            on_update
                .send(message)
                .map_err(|_| "Scan closed".to_string())
        };
        send(planner.scope(home.as_deref()))?;
        let mut outcome = inventory(
            &repos,
            git.as_ref(),
            home.as_deref(),
            || session.cancelled(),
            |update| {
                if planner.observe(update, &send).is_ok() {
                    ControlFlow::Continue(())
                } else {
                    ControlFlow::Break(())
                }
            },
        );
        if outcome == ScanOutcome::Complete {
            outcome = planner.branches(|| session.cancelled(), || session.skip_branches(), &send);
        }
        if session.cancelled() {
            outcome = ScanOutcome::Cancelled;
        }
        if outcome == ScanOutcome::Complete {
            plans.publish(scan_id, planner.ready, selected_checkout)?;
            if session.cancelled() {
                plans.release(scan_id);
                outcome = ScanOutcome::Cancelled;
            }
        }
        drop(session);
        send(Update::Finished { outcome }).inspect_err(|_| plans.release(scan_id))
    })
    .await
    .map_err(|error| format!("Disk scan failed: {error}"))?
}

fn tool_home(app: &AppHandle) -> Result<Option<PathBuf>, String> {
    #[cfg(any(debug_assertions, feature = "fixture-profile"))]
    if std::env::var_os("IGC_TEST_APP_DATA").is_some() {
        let Some(path) = std::env::var_os("IGC_TEST_CLEANUP_HOME") else {
            return Ok(None);
        };
        let home = plain_directory(Path::new(&path))
            .map_err(|issue| format!("Invalid fixture tool home ({issue:?})"))?;
        let temp = std::env::temp_dir()
            .canonicalize()
            .map_err(|error| error.to_string())?;
        if home.file_name() != Some(OsStr::new("fake-home"))
            || !home.parent().is_some_and(|world| {
                world.parent() == Some(temp.as_path())
                    && world
                        .file_name()
                        .and_then(OsStr::to_str)
                        .is_some_and(|name| name.starts_with("igc-acceptance-"))
            })
        {
            return Err(
                "Fixture tool home must be fake-home inside an igc-acceptance temp world.".into(),
            );
        }
        return Ok(Some(home));
    }
    app.path()
        .home_dir()
        .map(Some)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn cancel_cleanup(
    scan_id: u32,
    skip_branches: Option<bool>,
    plans: tauri::State<'_, actions::Plans>,
) {
    let skip = skip_branches.unwrap_or(false);
    cancel_session(scan_id, skip);
    if !skip {
        plans.release(scan_id);
    }
}

fn cancel_session(scan_id: u32, skip: bool) {
    if let Ok(active) = ACTIVE_SCAN.lock()
        && let Some((id, controls)) = active.as_ref()
        && *id == scan_id
    {
        if skip {
            controls.skip_branches.store(true, Ordering::Relaxed);
        } else {
            controls.cancelled.store(true, Ordering::Relaxed);
        }
    }
}

fn inventory(
    repos: &[Repository],
    git: Option<&Git>,
    home: Option<&Path>,
    is_cancelled: impl Fn() -> bool,
    mut emit: impl FnMut(CleanupUpdate) -> ControlFlow<()>,
) -> ScanOutcome {
    let start = Instant::now();
    let mut registrations = Vec::new();
    for (index, repo) in repos.iter().enumerate() {
        if is_cancelled() {
            return ScanOutcome::Cancelled;
        }
        let result = if start.elapsed() >= REGISTRATION_BUDGET {
            Err("The Git registration check reached its time limit.".into())
        } else if let Some(git) = git {
            registrations_for(repo, |cwd, args| {
                if is_cancelled() || start.elapsed() >= REGISTRATION_BUDGET {
                    return Err("The Git registration check was interrupted.".into());
                }
                git.read(cwd, args).map_err(|error| error.to_string())
            })
        } else {
            Err("The local Git reader is unavailable.".into())
        };
        match result {
            Ok(trees) => {
                if emit(CleanupUpdate::Registered {
                    index,
                    trees: trees.clone(),
                })
                .is_break()
                {
                    return ScanOutcome::Cancelled;
                }
                registrations.extend(trees);
            }
            Err(message) => {
                if emit(CleanupUpdate::RegistrationIssue {
                    path: repo.selected.root.clone(),
                    message,
                })
                .is_break()
                {
                    return ScanOutcome::Cancelled;
                }
            }
        }
    }

    if emit(CleanupUpdate::CheckingFolders).is_break() {
        return ScanOutcome::Cancelled;
    }
    let roots = tool_roots(home, repos);
    let mut tool_roots = Vec::new();
    for root in roots {
        if is_cancelled() {
            return ScanOutcome::Cancelled;
        }
        match plain_directory(&root.path) {
            Ok(_) => tool_roots.push(root),
            Err(FilesystemIssue::Missing) => {}
            Err(issue) => {
                if emit(CleanupUpdate::RootIssue {
                    path: root.path,
                    issue,
                })
                .is_break()
                {
                    return ScanOutcome::Cancelled;
                }
            }
        }
    }

    cleanup::scan(
        ScanRequest {
            registrations: &registrations,
            tool_roots: &tool_roots,
            // The inventory always keeps main checkouts and performs no mutation.
            protected_paths: &[],
        },
        SCAN_LIMITS,
        is_cancelled,
        // The local reader cannot prove full index state, ignored contents or
        // agent inactivity. A guarded registration is useful evidence on its own.
        |_, _, _| None,
        |event| {
            emit(match event {
                ScanEvent::Checkout(checkout) => CleanupUpdate::Checkout(checkout),
                ScanEvent::RootIssue { path, issue } => CleanupUpdate::RootIssue { path, issue },
            })
        },
    )
}

fn registrations_for(
    repo: &Repository,
    mut read: impl FnMut(&Path, &[&OsStr]) -> Result<Vec<u8>, String>,
) -> Result<Vec<Registration>, String> {
    let selected = &repo.selected;
    let root = plain_directory(&selected.root)
        .map_err(|issue| format!("The catalog checkout path could not be verified ({issue:?})."))?;
    if root != selected.root {
        return Err("The catalog checkout path changed.".into());
    }
    if plain_directory(&selected.common_dir).ok().as_ref() != Some(&selected.common_dir) {
        return Err("The catalog Git directory could not be verified.".into());
    }
    if !selected.bare {
        let marker = fs::symlink_metadata(root.join(".git"))
            .map_err(|error| format!("The checkout's Git marker could not be read: {error}"))?;
        if is_reparse(&marker) || !(marker.is_dir() || marker.is_file()) {
            return Err("The checkout's Git marker is a link or an unexpected file type.".into());
        }
        if cleanup::preflight::checkout(&root)? != selected.common_dir {
            return Err("The Git directory changed. Scan the project again.".into());
        }
    } else {
        cleanup::preflight::registrations(&selected.common_dir)?;
    }
    let identity = read(
        &root,
        &[
            "rev-parse",
            "--is-bare-repository",
            "--is-inside-work-tree",
            "--show-cdup",
            "--path-format=absolute",
            "--git-common-dir",
        ]
        .map(OsStr::new),
    )?;
    let prefix = if selected.bare {
        "true\nfalse\n"
    } else {
        "false\ntrue\n\n"
    };
    let common = std::str::from_utf8(&identity)
        .ok()
        .and_then(|output| output.strip_prefix(prefix))
        .and_then(|path| path.strip_suffix('\n'))
        .and_then(|path| plain_directory(Path::new(path)).ok());
    if common.as_deref() != Some(selected.common_dir.as_path()) {
        return Err("Git did not confirm the exact catalog checkout and common directory.".into());
    }
    let raw = read(
        &root,
        &["worktree", "list", "--porcelain", "-z"].map(OsStr::new),
    )?;
    let mut trees = cleanup::parse_registrations(&raw).map_err(|error| error.to_string())?;
    if trees.iter().any(|tree| !cleanup::volume::local(&tree.path)) {
        return Err(
            "A checkout is outside the fixed local drives. The project was skipped.".into(),
        );
    }
    // For a separate Git directory Git can list the common directory as the
    // main checkout. Reuse the exact main root that the catalog already verified.
    if let Some(main) = trees.first_mut()
        && !selected.bare
        && repo
            .worktrees
            .iter()
            .any(|tree| tree.is_main && tree.path == root)
        && plain_directory(&main.path).ok() == common
    {
        main.path = root.clone();
    }
    if !trees.iter().any(|tree| {
        tree.bare == selected.bare
            && !tree.prunable
            && plain_directory(&tree.path).is_ok_and(|path| path == root)
    }) {
        return Err("Git no longer registers the catalog checkout.".into());
    }
    Ok(trees)
}

fn tool_roots(home: Option<&Path>, repos: &[Repository]) -> Vec<ToolRoot> {
    let mut paths = BTreeSet::new();
    let mut roots = Vec::new();
    let mut add = |path, tool| {
        if paths.insert(PathBuf::clone(&path)) {
            roots.push(ToolRoot { path, tool });
        }
    };
    if let Some(home) = home {
        for (name, tool) in [
            (".claude", Tool::Claude),
            (".codex", Tool::Codex),
            (".t3", Tool::T3),
            (".cursor", Tool::Cursor),
            (".grok", Tool::Grok),
        ] {
            add(home.join(name).join("worktrees"), tool);
        }
        add(home.join(".local/share/opencode/worktree"), Tool::OpenCode);
    }
    for repo in repos {
        for tree in &repo.worktrees {
            if !tree.bare && !tree.prunable {
                add(tree.path.join(".claude").join("worktrees"), Tool::Claude);
                add(tree.path.join(".t3-worktrees"), Tool::T3Local);
            }
        }
    }
    roots
}

// Do not make Git or a tool discovery root traverse a junction or symlink.
// This is a read preflight. A concurrent writer can still replace a path.
fn plain_directory(path: &Path) -> Result<PathBuf, FilesystemIssue> {
    if !cleanup::volume::local(path)
        || path.components().any(|component| match component {
            Component::ParentDir => true,
            #[cfg(windows)]
            Component::Prefix(prefix) => matches!(
                prefix.kind(),
                std::path::Prefix::DeviceNS(_) | std::path::Prefix::Verbatim(_)
            ),
            _ => false,
        })
    {
        return Err(FilesystemIssue::UnsafePath);
    }
    let mut current = PathBuf::new();
    for component in path.components() {
        current.push(component.as_os_str());
        if matches!(component, Component::Prefix(_)) {
            continue;
        }
        let metadata = fs::symlink_metadata(&current).map_err(directory_issue)?;
        if is_reparse(&metadata) {
            return Err(FilesystemIssue::ReparsePoint);
        }
        if !metadata.is_dir() {
            return Err(FilesystemIssue::UnexpectedType);
        }
    }
    fs::canonicalize(current).map_err(directory_issue)
}

fn is_reparse(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const REPARSE_POINT: u32 = 0x400;
        if metadata.file_attributes() & REPARSE_POINT != 0 {
            return true;
        }
    }
    metadata.is_symlink()
}

fn directory_issue(error: std::io::Error) -> FilesystemIssue {
    match error.kind() {
        ErrorKind::NotFound => FilesystemIssue::Missing,
        _ => FilesystemIssue::Inaccessible,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use getcontext_core::cleanup::{Reason, Tier};

    #[test]
    fn cancel_targets_only_the_active_scan() {
        let scan = ScanSession::begin(41).unwrap();
        assert!(ScanSession::begin(42).is_err());
        cancel_session(42, false);
        assert!(!scan.skip_branches());
        cancel_session(41, true);
        assert!(scan.skip_branches());
        assert!(!scan.cancelled());
        cancel_session(41, false);
        assert!(scan.cancelled());
        drop(scan);
        assert!(!ScanSession::begin(42).unwrap().cancelled());
    }

    #[test]
    #[ignore = "set IGC_CLEANUP_FIXTURE to the manifest from tests/fixtures/generate.mjs"]
    fn streams_real_fixture_inventory_without_mutation() {
        let manifest = std::env::var_os("IGC_CLEANUP_FIXTURE").expect("fixture manifest");
        let fixture: serde_json::Value =
            serde_json::from_slice(&fs::read(manifest).unwrap()).unwrap();
        let main = Path::new(fixture["repos"]["studio"].as_str().unwrap());
        let home = Path::new(fixture["fakeHome"].as_str().unwrap());
        let index = main.join(".git").join("index");
        let git = Git::detect().unwrap();
        let read = |cwd: &Path, args: &[&OsStr]| git.read(cwd, args);
        let repo = getcontext_core::repositories::inspect(main, read).unwrap();
        let original_index = fs::read(&index).unwrap();
        let worktree_args = ["worktree", "list", "--porcelain", "-z"].map(OsStr::new);
        let original_list = read(main, &worktree_args).unwrap();
        let mut updates = Vec::new();
        let outcome = inventory(
            &[repo],
            Some(&git),
            Some(home),
            || false,
            |update| {
                updates.push(update);
                ControlFlow::Continue(())
            },
        );

        assert_eq!(outcome, ScanOutcome::Complete);
        assert!(matches!(
            updates.get(1),
            Some(CleanupUpdate::CheckingFolders)
        ));
        assert!(
            !updates
                .iter()
                .any(|event| matches!(event, CleanupUpdate::RegistrationIssue { .. }))
        );
        let measured = |id: &str| {
            let path = Path::new(fixture["worktrees"][id]["path"].as_str().unwrap());
            let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
            updates
                .iter()
                .find_map(|event| match event {
                    CleanupUpdate::Checkout(row)
                        if row.path == canonical
                            || catalog::shown_path(&row.path) == catalog::shown_path(path) =>
                    {
                        Some(row.as_ref())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing fixture row {id}"))
        };
        assert_eq!(measured("locked").tier, Tier::Kept);
        assert!(
            measured("orphan")
                .reasons
                .contains(&Reason::UnmatchedToolFolder)
        );
        assert!(
            measured("stale")
                .reasons
                .contains(&Reason::PrunableRegistration)
        );
        assert!(
            measured("junction")
                .size
                .issues
                .contains(&FilesystemIssue::ReparsePoint)
        );
        assert_eq!(measured("detached").tool, Some(Tool::Codex));
        let rebuildable = measured("rebuildable");
        assert_eq!(rebuildable.tier, Tier::Review);
        assert!(rebuildable.size.logical_bytes > 0);
        let npm = rebuildable
            .artifacts
            .iter()
            .find(|item| item.directory == Path::new("node_modules"))
            .unwrap();
        assert!(!npm.eligible);
        let generated_bytes = fixture["cleanup"]["rebuildableBytes"].as_u64().unwrap();
        let generated_folders = fixture["cleanup"]["rebuildableDirs"]
            .as_array()
            .unwrap()
            .len();
        assert_eq!(
            npm.size.logical_bytes,
            generated_bytes / generated_folders as u64
        );
        assert!(npm.size.reclaimable_bytes.is_none());
        assert!(npm.reasons.contains(&Reason::BuildManifestUnverified));
        assert_eq!(read(main, &worktree_args).unwrap(), original_list);
        assert_eq!(fs::read(&index).unwrap(), original_index);
        let sentinel = Path::new(fixture["cleanup"]["preciousFile"].as_str().unwrap());
        assert_eq!(
            fs::read_to_string(sentinel).unwrap(),
            fixture["cleanup"]["preciousText"].as_str().unwrap()
        );
    }
}
