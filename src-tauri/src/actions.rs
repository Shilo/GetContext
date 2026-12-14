use std::collections::{VecDeque, hash_map::RandomState};
use std::hash::BuildHasher;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{LazyLock, Mutex};

use getcontext_core::git::sync::{SyncAction, SyncCredentials, SyncError, SyncTarget};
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
        HandoffTool::T3Code => return open_t3(&local, path),
        HandoffTool::Codex => return open_codex(&local, &system, path),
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
        HandoffTool::T3Code | HandoffTool::Codex => unreachable!(),
    }
    command
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("Could not open the checkout: {error}"))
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
#[cfg_attr(all(unix, not(target_os = "macos")), allow(dead_code))]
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

/// Opens the folder on macOS through Launch Services: `open` finds an app
/// by bundle ID wherever it is installed and fails when it is missing.
#[cfg(target_os = "macos")]
fn open(path: &Path, tool: HandoffTool) -> Result<(), String> {
    const OPEN: &str = "/usr/bin/open";
    let shown = shown_path(path);
    let (args, missing): (Vec<&str>, &str) = match tool {
        HandoffTool::Explorer => (vec![&shown], "Finder could not open the checkout."),
        HandoffTool::Terminal => (
            vec!["-a", "Terminal", &shown],
            "Terminal could not be found.",
        ),
        HandoffTool::VsCode => (
            vec!["-b", "com.microsoft.VSCode", &shown],
            "Visual Studio Code is not installed.",
        ),
        HandoffTool::Cursor => (
            vec!["-b", "com.todesktop.230313mzl4w4u92", &shown],
            "Cursor is not installed.",
        ),
        HandoffTool::T3Code => return open_t3(path),
        HandoffTool::Codex => {
            let link = codex_link(&shown);
            return finish(
                Command::new(OPEN).arg(link),
                "The Codex app is not installed.",
            );
        }
    };
    finish(Command::new(OPEN).args(args), missing)
}

/// Opens the folder on Linux: the file manager through `xdg-open`, the
/// desktop's own terminal, and editors where their packages put them.
#[cfg(all(unix, not(target_os = "macos")))]
fn open(path: &Path, tool: HandoffTool) -> Result<(), String> {
    let shown = shown_path(path);
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let found = |candidates: &[PathBuf]| candidates.iter().find(|path| path.is_file()).cloned();
    let at_home = |relative: &str| home.as_ref().map(|home| home.join(relative));
    match tool {
        HandoffTool::Explorer => {
            let opener = found(&[PathBuf::from("/usr/bin/xdg-open")])
                .ok_or("xdg-open could not be found. Install xdg-utils.")?;
            spawn(Command::new(opener).arg(&shown))
        }
        HandoffTool::Terminal => {
            let (terminal, flag) = terminal().ok_or("No terminal could be found.")?;
            let mut command = Command::new(terminal);
            command.current_dir(path);
            match flag {
                TerminalFlag::Equals(flag) => {
                    command.arg(format!("{flag}={shown}"));
                }
                TerminalFlag::Separate(flag) => {
                    command.args([flag, &shown]);
                }
                TerminalFlag::WorkingFolder => {}
            }
            spawn(&mut command)
        }
        HandoffTool::VsCode | HandoffTool::Cursor => {
            let candidates: Vec<PathBuf> = if matches!(tool, HandoffTool::VsCode) {
                ["/usr/bin/code", "/usr/local/bin/code", "/snap/bin/code"]
                    .map(PathBuf::from)
                    .into_iter()
                    .chain(at_home(
                        ".local/share/flatpak/exports/bin/com.visualstudio.code",
                    ))
                    .chain([PathBuf::from(
                        "/var/lib/flatpak/exports/bin/com.visualstudio.code",
                    )])
                    .collect()
            } else {
                [
                    "/usr/bin/cursor",
                    "/usr/local/bin/cursor",
                    "/opt/cursor/cursor",
                ]
                .map(PathBuf::from)
                .into_iter()
                .chain(at_home(".local/bin/cursor"))
                .collect()
            };
            let editor = found(&candidates).ok_or(if matches!(tool, HandoffTool::VsCode) {
                "Visual Studio Code could not be found in its standard locations."
            } else {
                "Cursor could not be found in its standard locations."
            })?;
            spawn(Command::new(editor).args(["--new-window", "--", &shown]))
        }
        HandoffTool::T3Code => open_t3(path),
        HandoffTool::Codex => Err("The Codex app isn't available on Linux.".into()),
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
enum TerminalFlag {
    /// `--working-directory=<folder>`
    Equals(&'static str),
    /// `--workdir <folder>`
    Separate(&'static str),
    /// No option: the terminal starts in its own working folder.
    WorkingFolder,
}

/// The desktop's own terminal first, then any other common one.
#[cfg(all(unix, not(target_os = "macos")))]
fn terminal() -> Option<(PathBuf, TerminalFlag)> {
    use TerminalFlag::*;
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let kde = [("konsole", Separate("--workdir"))];
    let xfce = [("xfce4-terminal", Equals("--working-directory"))];
    let gnome = [
        ("ptyxis", Equals("--working-directory")),
        ("kgx", Equals("--working-directory")),
        ("gnome-terminal", Equals("--working-directory")),
    ];
    let mut order: Vec<(&str, TerminalFlag)> = Vec::new();
    if desktop.contains("KDE") {
        order.extend(kde);
    } else if desktop.contains("XFCE") {
        order.extend(xfce);
    }
    order.extend(gnome);
    order.extend([("konsole", Separate("--workdir"))]);
    order.extend([("xfce4-terminal", Equals("--working-directory"))]);
    order.extend([
        ("x-terminal-emulator", WorkingFolder),
        ("xterm", WorkingFolder),
    ]);
    order.into_iter().find_map(|(name, flag)| {
        ["/usr/bin", "/usr/local/bin"]
            .iter()
            .map(|dir| Path::new(dir).join(name))
            .find(|path| path.is_file())
            .map(|path| (path, flag))
    })
}

/// T3 Code's own `t3 app <folder>`, which asks the running app to open (or
/// reuse) the project at that folder. On macOS without the `t3` command,
/// the app's executable runs its server bundle in Node mode, as the command
/// does on Windows.
#[cfg(unix)]
fn open_t3(path: &Path) -> Result<(), String> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let launcher = home.as_ref().map(|home| home.join(".t3/bin/t3"));
    let mut command = if let Some(launcher) = launcher.filter(|path| path.is_file()) {
        Command::new(launcher)
    } else {
        t3_bundle(home.as_deref())?
    };
    let output = command
        .args(["app", &shown_path(path)])
        .output()
        .map_err(|error| format!("Could not start T3 Code: {error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err("T3 Code needs to be open first".into())
    }
}

#[cfg(target_os = "macos")]
fn t3_bundle(home: Option<&Path>) -> Result<Command, String> {
    let folders = [
        Some(PathBuf::from("/Applications")),
        home.map(|home| home.join("Applications")),
    ];
    let names = ["T3 Code (Nightly)", "T3 Code (Beta)", "T3 Code"];
    let (bundle, name) = folders
        .iter()
        .flatten()
        .flat_map(|folder| {
            names
                .iter()
                .map(move |name| (folder.join(format!("{name}.app")), *name))
        })
        .find(|(bundle, _)| bundle.is_dir())
        .ok_or("T3 Code could not be found in Applications.")?;
    let mut command = Command::new(bundle.join("Contents/MacOS").join(name));
    command
        .arg(bundle.join("Contents/Resources/server.asar/apps/server/dist/bin.mjs"))
        .env("ELECTRON_RUN_AS_NODE", "1")
        .env("T3CODE_DESKTOP_CLI_LAUNCHER", "1");
    Ok(command)
}

#[cfg(all(unix, not(target_os = "macos")))]
fn t3_bundle(_: Option<&Path>) -> Result<Command, String> {
    Err("T3 Code’s t3 command could not be found in ~/.t3/bin.".into())
}

/// Start a program that returns at once, and report its failure.
#[cfg(target_os = "macos")]
fn finish(command: &mut Command, missing: &str) -> Result<(), String> {
    let output = command
        .output()
        .map_err(|error| format!("Could not open the checkout: {error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(missing.into())
    }
}

/// Start a program that keeps running, and reap it when it exits.
#[cfg(all(unix, not(target_os = "macos")))]
fn spawn(command: &mut Command) -> Result<(), String> {
    let mut child = command
        .spawn()
        .map_err(|error| format!("Could not open the checkout: {error}"))?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::codex_link;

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
