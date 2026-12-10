use std::collections::{VecDeque, hash_map::RandomState};
use std::hash::BuildHasher;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{LazyLock, Mutex};

use igc_core::git::sync::{SyncAction, SyncCredentials, SyncError, SyncTarget};
use serde::Deserialize;
use tauri::AppHandle;

use super::catalog::{for_checkout, shown_path};
use super::review::blocking;

const MAX_SYNC_REVIEWS: usize = 128;
static SYNC_REVIEWS: LazyLock<Mutex<VecDeque<ReviewedSyncTarget>>> = LazyLock::new(Mutex::default);

struct ReviewedSyncTarget {
    checkout_id: String,
    token: String,
    target: SyncTarget,
}

#[tauri::command]
pub async fn review_sync_target(
    app: AppHandle,
    checkout_id: String,
    expected_head: String,
    expected_branch: String,
    expected_upstream: String,
) -> Result<String, String> {
    blocking(move || {
        for_checkout(&app, &checkout_id, |git, checkout| {
            let target = git.sync_target(&checkout.root).map_err(sync_error)?;
            let branch = target.branch.strip_prefix(b"refs/heads/");
            let upstream = target
                .upstream
                .as_ref()
                .and_then(|upstream| upstream.tracking_ref.strip_prefix(b"refs/remotes/"));
            if target.head != expected_head
                || branch != Some(expected_branch.as_bytes())
                || upstream != Some(expected_upstream.as_bytes())
            {
                return Err(
                    "The checkout or its upstream changed. Refresh the review and try again."
                        .into(),
                );
            }
            if target.common_dir != checkout.common_dir {
                return Err("This checkout now belongs to a different repository.".into());
            }
            let mut reviews = SYNC_REVIEWS
                .lock()
                .map_err(|_| "Sync review is unavailable.")?;
            let reviewed = reviews
                .iter()
                .position(|review| review.checkout_id == checkout_id && review.target == target)
                .and_then(|index| reviews.remove(index))
                .unwrap_or_else(|| ReviewedSyncTarget {
                    checkout_id: checkout_id.clone(),
                    token: format!(
                        "{:016x}{:016x}",
                        RandomState::new().hash_one(0),
                        RandomState::new().hash_one(1),
                    ),
                    target,
                });
            let token = reviewed.token.clone();
            if reviews.len() >= MAX_SYNC_REVIEWS {
                reviews.pop_front();
            }
            reviews.push_back(reviewed);
            Ok(token)
        })
    })
    .await
}

#[tauri::command]
pub async fn sync_checkout(
    app: AppHandle,
    checkout_id: String,
    action: SyncAction,
    reviewed_target: String,
) -> Result<(), String> {
    blocking(move || {
        let target = SYNC_REVIEWS
            .lock()
            .map_err(|_| "Sync review is unavailable.")?
            .iter()
            .find(|review| review.checkout_id == checkout_id && review.token == reviewed_target)
            .map(|review| review.target.clone())
            .ok_or("The sync review expired. Refresh the review and try again.")?;
        for_checkout(&app, &checkout_id, |git, checkout| {
            if target.common_dir != checkout.common_dir || target.root != checkout.root {
                return Err("This checkout changed. Refresh the review and try again.".into());
            }
            git.sync(&target, action, &SyncCredentials::default())
                .map_err(sync_error)
        })
    })
    .await
}

pub(super) fn sync_error(error: SyncError) -> String {
    match error {
        SyncError::NoUpstream | SyncError::UpstreamGone => {
            "This branch needs a current upstream to sync.".into()
        }
        SyncError::Locked | SyncError::AppWriteInProgress => {
            "Another tool is using Git here. Try again when it finishes.".into()
        }
        SyncError::Diverged => {
            "Local and remote commits diverged. Review them before reconciling the branch.".into()
        }
        SyncError::LocalChanges => {
            "Local changes would be overwritten. Review or commit them before pulling.".into()
        }
        SyncError::PushRejected => "The remote has changed. Pull before pushing.".into(),
        SyncError::PathTooLong => "Git hit a Windows path length limit in this checkout.".into(),
        SyncError::Authentication | SyncError::HostKeyVerification => {
            "Git could not authenticate with the remote. Check your credentials and try again."
                .into()
        }
        SyncError::OperationInProgress { operation } => {
            format!("Finish the {operation} before syncing.")
        }
        SyncError::CheckoutChanged => {
            "The checkout changed. Refresh the review and try again.".into()
        }
        _ => format!("Git sync could not finish ({error})."),
    }
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HandoffTool {
    Explorer,
    Terminal,
    VsCode,
    Cursor,
    T3Code,
}

#[tauri::command]
pub async fn open_checkout(
    app: AppHandle,
    checkout_id: String,
    tool: HandoffTool,
) -> Result<(), String> {
    blocking(move || for_checkout(&app, &checkout_id, |_, checkout| open(&checkout.root, tool)))
        .await
}

#[cfg(windows)]
fn open(path: &Path, tool: HandoffTool) -> Result<(), String> {
    #[cfg(windows)]
    use std::os::windows::process::CommandExt;

    let local = env_directory("LOCALAPPDATA");
    let system = env_directory("SystemRoot");
    let installed = env_directory("ProgramFiles");
    let executable = match tool {
        HandoffTool::Explorer => program(&system, "explorer.exe"),
        HandoffTool::Terminal => program(&local, "Microsoft/WindowsApps/wt.exe")
            .or_else(|| program(&system, "System32/cmd.exe")),
        HandoffTool::VsCode => program(&local, "Programs/Microsoft VS Code/Code.exe")
            .or_else(|| program(&installed, "Microsoft VS Code/Code.exe")),
        HandoffTool::Cursor => program(&local, "Programs/cursor/Cursor.exe")
            .or_else(|| program(&installed, "Cursor/Cursor.exe")),
        HandoffTool::T3Code => {
            return Err(
                "Exact checkout routing is unavailable. Use Copy checkout path in Open in.".into(),
            );
        }
    }
    .ok_or("This tool could not be found in its standard Windows locations.")?;
    let mut command = Command::new(&executable);
    let shown = shown_path(path);
    match tool {
        HandoffTool::Terminal if executable.file_name().is_some_and(|name| name == "cmd.exe") => {
            command
                .current_dir(path)
                .arg("/D")
                .creation_flags(0x0000_0010); // CREATE_NEW_CONSOLE
        }
        HandoffTool::Terminal => {
            command.args(["-d", &shown]);
        }
        HandoffTool::Explorer => {
            command.arg(shown);
        }
        HandoffTool::VsCode | HandoffTool::Cursor => {
            command.args(["--new-window", "--", &shown]);
        }
        HandoffTool::T3Code => unreachable!(),
    }
    command
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("Could not open the checkout: {error}"))
}

#[cfg(windows)]
fn env_directory(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
}

#[cfg(windows)]
fn program(root: &Option<PathBuf>, relative: &str) -> Option<PathBuf> {
    let path = root.as_ref()?.join(relative);
    path.is_file().then_some(path)
}

#[cfg(not(windows))]
fn open(_path: &Path, _tool: HandoffTool) -> Result<(), String> {
    Err("Desktop hand-off is available on Windows.".into())
}
