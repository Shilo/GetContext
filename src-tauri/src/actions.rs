use std::collections::{HashMap, VecDeque, hash_map::RandomState};
use std::hash::BuildHasher;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, LazyLock, Mutex, MutexGuard};

use getcontext_core::git::sync::{
    ReplacedCommits, SyncAction, SyncError, SyncProgress, SyncTarget, Transfer,
};
use serde::Deserialize;
use tauri::{AppHandle, ipc::Channel};

use super::catalog::{for_checkout, for_checkout_write, shown_path};
use super::review::blocking;

const MAX_SYNC_REVIEWS: usize = 128;
static SYNC_REVIEWS: LazyLock<Mutex<VecDeque<ReviewedSyncTarget>>> = LazyLock::new(Mutex::default);
/// The remote commit whose loss was last listed for each checkout. A force
/// push goes ahead only for that one.
static REPLACED_REVIEWS: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Mutex::default);
static RUNNING: LazyLock<Mutex<HashMap<String, Arc<Running>>>> = LazyLock::new(Mutex::default);

/// A sync under way in one checkout.
#[derive(Default)]
struct Running {
    cancel: AtomicBool,
    finished: Mutex<bool>,
    ended: Condvar,
}

struct RunningGuard<'a>(&'a str, Arc<Running>);

impl Drop for RunningGuard<'_> {
    fn drop(&mut self) {
        lock(&RUNNING).remove(self.0);
        *lock(&self.1.finished) = true;
        self.1.ended.notify_all();
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|error| error.into_inner())
}

/// Runs a transfer that `cancel_sync` can stop.
pub(super) fn with_transfer<T>(
    checkout_id: &str,
    progress: Option<&Channel<SyncProgress>>,
    action: impl FnOnce(&Transfer) -> Result<T, String>,
) -> Result<T, String> {
    let running = Arc::new(Running::default());
    {
        let mut all = lock(&RUNNING);
        if all.contains_key(checkout_id) {
            return Err(SyncError::SyncInProgress.to_string());
        }
        all.insert(checkout_id.to_owned(), running.clone());
    }
    let guard = RunningGuard(checkout_id, running);
    let report = |step: SyncProgress| {
        if let Some(progress) = progress {
            // The page may be gone. The sync goes on without it.
            let _ = progress.send(step);
        }
    };
    action(&Transfer {
        cancel: Some(&guard.1.cancel),
        progress: Some(&report),
        ..Transfer::default()
    })
}

/// Stops the checkout's transfer and returns when it has ended. A step that
/// already changes local files or refs runs to its end.
#[tauri::command]
pub async fn cancel_sync(checkout_id: String) -> Result<(), String> {
    blocking(move || {
        cancel_transfer(&checkout_id);
        Ok(())
    })
    .await
}

fn cancel_transfer(checkout_id: &str) {
    let Some(running) = lock(&RUNNING).get(checkout_id).cloned() else {
        return;
    };
    running.cancel.store(true, Ordering::Release);
    let finished = lock(&running.finished);
    let _finished = running
        .ended
        .wait_while(finished, |finished| !*finished)
        .unwrap_or_else(|error| error.into_inner());
}

#[tauri::command]
pub async fn fetch_checkout(
    app: AppHandle,
    checkout_id: String,
    progress: Channel<SyncProgress>,
) -> Result<(), String> {
    blocking(move || {
        for_checkout_write(&app, &checkout_id, |git, checkout| {
            with_transfer(&checkout_id, Some(&progress), |transfer| {
                git.fetch(&checkout.root, transfer).map_err(sync_error)
            })
        })
    })
    .await
}

/// What a force push would drop from the remote. Reading it is what allows
/// `sync_checkout` to force-push over exactly this state.
#[tauri::command]
pub async fn replaced_commits(
    app: AppHandle,
    checkout_id: String,
) -> Result<ReplacedCommits, String> {
    blocking(move || {
        let replaced = for_checkout(&app, &checkout_id, |git, checkout| {
            let target = git.sync_target(&checkout.root).map_err(sync_error)?;
            git.replaced_commits(&target).map_err(sync_error)
        })?;
        lock(&REPLACED_REVIEWS).insert(checkout_id, replaced.oid.clone());
        Ok(replaced)
    })
    .await
}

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
                    "This folder or its remote branch changed since you looked. Refresh the review and try again."
                        .into(),
                );
            }
            if target.common_dir != checkout.common_dir {
                return Err("This folder now belongs to a different repository.".into());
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
    progress: Channel<SyncProgress>,
) -> Result<(), String> {
    blocking(move || {
        let target = SYNC_REVIEWS
            .lock()
            .map_err(|_| "Sync review is unavailable.")?
            .iter()
            .find(|review| review.checkout_id == checkout_id && review.token == reviewed_target)
            .map(|review| review.target.clone())
            .ok_or("The sync review expired. Refresh the review and try again.")?;
        if action == SyncAction::ForcePush {
            let remote = target
                .upstream
                .as_ref()
                .and_then(|upstream| upstream.oid.as_ref());
            if remote != lock(&REPLACED_REVIEWS).get(&checkout_id) {
                return Err(sync_error(SyncError::ReviewedRemoteMoved));
            }
        }
        for_checkout_write(&app, &checkout_id, |git, checkout| {
            if target.common_dir != checkout.common_dir || target.root != checkout.root {
                return Err(
                    "This folder changed since you looked. Refresh the review and try again."
                        .into(),
                );
            }
            with_transfer(&checkout_id, Some(&progress), |transfer| {
                git.sync(&target, action, transfer).map_err(sync_error)
            })
        })
    })
    .await
}

/// The finished sentence for the user. The prefix tells the UI to offer the
/// ways out of a push that met other commits.
pub(super) fn sync_error(error: SyncError) -> String {
    match error {
        SyncError::PushRejected => format!("diverged: {error}"),
        other => other.to_string(),
    }
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HandoffTool {
    Explorer,
    Terminal,
    VsCode,
    Cursor,
    /// T3 Code's own `t3 app <folder>`, which asks the running app to open
    /// (or reuse) the project at that folder and start a new thread.
    T3Code,
    /// The Codex desktop app's `codex://threads/new?path=<folder>` link.
    Codex,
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

/// Where a tool is installed. T3 Code and Codex have launchers of their own.
#[cfg(windows)]
pub(super) fn handoff_program(tool: HandoffTool) -> Option<PathBuf> {
    let local = env_directory("LOCALAPPDATA");
    let system = env_directory("SystemRoot");
    let installed = env_directory("ProgramFiles");
    match tool {
        HandoffTool::Explorer => program(&system, "explorer.exe"),
        HandoffTool::Terminal => program(&local, "Microsoft/WindowsApps/wt.exe")
            .or_else(|| program(&system, "System32/cmd.exe")),
        HandoffTool::VsCode => program(&local, "Programs/Microsoft VS Code/Code.exe")
            .or_else(|| program(&installed, "Microsoft VS Code/Code.exe")),
        HandoffTool::Cursor => program(&local, "Programs/cursor/Cursor.exe")
            .or_else(|| program(&installed, "Cursor/Cursor.exe")),
        HandoffTool::T3Code | HandoffTool::Codex => None,
    }
}

/// Explorer splits an unquoted argument at a comma and opens the first part:
/// for `run.bat,x.txt` it would run `run.bat`. A Windows path has no quotes.
#[cfg_attr(not(windows), allow(dead_code))]
pub(super) fn explorer_argument(path: &str) -> String {
    format!("\"{path}\"")
}

/// Windows Terminal starts a new command at every semicolon, also inside
/// quotes, unless a backslash stands before it. A folder name can have one.
#[cfg_attr(not(windows), allow(dead_code))]
fn terminal_folder(path: &str) -> String {
    path.replace(';', r"\;")
}

#[cfg(windows)]
fn open(path: &Path, tool: HandoffTool) -> Result<(), String> {
    #[cfg(windows)]
    use std::os::windows::process::CommandExt;

    match tool {
        HandoffTool::T3Code => return open_t3(&env_directory("LOCALAPPDATA"), path),
        HandoffTool::Codex => {
            return open_codex(
                &env_directory("LOCALAPPDATA"),
                &env_directory("SystemRoot"),
                path,
            );
        }
        _ => {}
    }
    let executable = handoff_program(tool)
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
            command.args(["-d", &terminal_folder(&shown)]);
        }
        HandoffTool::Explorer => {
            command.raw_arg(explorer_argument(&shown));
        }
        HandoffTool::VsCode | HandoffTool::Cursor => {
            command.args(["--new-window", "--", &shown]);
        }
        HandoffTool::T3Code | HandoffTool::Codex => unreachable!(),
    }
    command
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("Could not open the folder: {error}"))
}

/// Runs T3 Code's bundled CLI the way its own `~/.t3/bin/t3.cmd` does, but
/// as an argument vector with no shell: the app's executable in Node mode,
/// its server bundle, then `app <folder>`. Verified 2026-12-10 against T3
/// Code Nightly: the running app opened the project at exactly that folder.
#[cfg(windows)]
fn open_t3(local: &Option<PathBuf>, path: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;

    let install = local
        .as_ref()
        .map(|local| local.join("Programs/t3code"))
        .ok_or("T3 Code could not be found in its standard Windows location.")?;
    let executable = ["T3 Code (Nightly).exe", "T3 Code.exe"]
        .iter()
        .map(|name| install.join(name))
        .find(|path| path.is_file())
        .ok_or("T3 Code could not be found in its standard Windows location.")?;
    let server = install.join("resources/server.asar/apps/server/dist/bin.mjs");
    let mut command = Command::new(&executable);
    command
        .arg(&server)
        .args(["app", &shown_path(path)])
        .env("ELECTRON_RUN_AS_NODE", "1")
        .env("T3CODE_DESKTOP_CLI_LAUNCHER", "1")
        .creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let output = command
        .output()
        .map_err(|error| format!("Could not start T3 Code: {error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err("T3 Code needs to be open first".into())
    }
}

/// Opens the Codex desktop app at the folder through its documented link.
/// Verified 2026-12-10 against Codex 26.1201: it opened at exactly that
/// folder and asked whether to trust it.
#[cfg(windows)]
fn open_codex(
    local: &Option<PathBuf>,
    system: &Option<PathBuf>,
    path: &Path,
) -> Result<(), String> {
    let installed = local.as_ref().is_some_and(|local| {
        local
            .join("Microsoft/WindowsApps/OpenAI.Codex_2p2nqsd0c76g0")
            .is_dir()
    });
    if !installed {
        return Err("The Codex app is not installed.".into());
    }
    let explorer = program(system, "explorer.exe").ok_or("Windows Explorer could not be found.")?;
    Command::new(explorer)
        .arg(codex_link(&shown_path(path)))
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("Could not open Codex: {error}"))
}

/// `codex://threads/new?path=` with every byte outside the unreserved set
/// percent-encoded, so no folder name can add a parameter (such as a prompt).
#[cfg_attr(not(windows), allow(dead_code))]
fn codex_link(folder: &str) -> String {
    let mut link = String::from("codex://threads/new?path=");
    for byte in folder.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            link.push(byte as char);
        } else {
            link.push_str(&format!("%{byte:02X}"));
        }
    }
    link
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn stopping_waits_for_the_transfer_and_frees_the_checkout() {
        cancel_transfer("idle");
        let (started, wait) = std::sync::mpsc::channel();
        std::thread::scope(|scope| {
            let sync = scope.spawn(move || {
                with_transfer("busy", None, |transfer| {
                    started.send(()).unwrap();
                    let begun = Instant::now();
                    while !transfer.cancel.unwrap().load(Ordering::Acquire) {
                        assert!(begun.elapsed() < Duration::from_secs(10));
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    std::thread::sleep(Duration::from_millis(50));
                    Ok(Instant::now())
                })
            });
            wait.recv().unwrap();
            assert!(with_transfer("busy", None, |_| Ok(())).is_err());
            cancel_transfer("busy");
            let stopped = Instant::now();
            assert!(sync.join().unwrap().unwrap() <= stopped);
        });
        assert_eq!(with_transfer("busy", None, |_| Ok(1)), Ok(1));
    }

    #[test]
    fn only_a_push_that_met_other_commits_carries_the_prefix() {
        assert!(sync_error(SyncError::PushRejected).starts_with("diverged: This branch"));
        assert!(!sync_error(SyncError::Diverged).contains("diverged:"));
    }

    #[test]
    fn a_folder_name_cannot_start_another_program() {
        assert_eq!(
            explorer_argument(r"C:\work\run.bat,x.txt"),
            r#""C:\work\run.bat,x.txt""#
        );
        assert_eq!(terminal_folder(r"C:\work\a; calc"), r"C:\work\a\; calc");
        assert_eq!(terminal_folder(r"C:\work\shop"), r"C:\work\shop");
    }

    #[test]
    fn the_codex_link_carries_only_the_folder() {
        assert_eq!(
            codex_link(r"C:\Agents\web app"),
            "codex://threads/new?path=C%3A%5CAgents%5Cweb%20app"
        );
        // A folder name cannot smuggle in a prompt or another parameter.
        let link = codex_link(r"C:\x&prompt=run#y?z");
        assert_eq!(link.matches('&').count(), 0);
        assert!(!link.contains('#') && link.matches('?').count() == 1);
        assert!(codex_link("C:\\ü").ends_with("%C3%BC"));
    }
}
