//! Commands about the app and this PC rather than about one checkout's work:
//! the Git installation, folder ownership, missing repositories, stale locks,
//! diagnostics and links.

use std::path::Path;
use std::process::Command;
use std::sync::Mutex;
use std::time::SystemTime;

use getcontext_core::discovery;
use getcontext_core::git::{self, Git, GitError};
use getcontext_core::store::Store;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use super::catalog::{Catalog, for_checkout, shown_path};
use super::review::{blocking, string_error};
use super::{diagnostics, live};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
enum GitProblem {
    Missing,
    TooOld,
    /// Found, but it does not run or answer like Git.
    Broken,
}

impl GitProblem {
    fn name(self) -> &'static str {
        match self {
            Self::Missing => "not found",
            Self::TooOld => "too old",
            Self::Broken => "found, but it does not run",
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitReport {
    version: Option<String>,
    path: Option<String>,
    problem: Option<GitProblem>,
    minimum: String,
}

impl GitReport {
    fn new(found: Result<Git, GitError>) -> Self {
        let mut report = Self {
            version: None,
            path: None,
            problem: None,
            minimum: git::MINIMUM.to_string(),
        };
        match found {
            Ok(git) => {
                report.version = Some(git.version().to_string());
                report.path = Some(shown_path(git.executable()));
            }
            Err(GitError::NotFound) => report.problem = Some(GitProblem::Missing),
            Err(GitError::UnsupportedVersion {
                executable,
                version,
            }) => {
                report.problem = Some(GitProblem::TooOld);
                report.version = Some(version.to_string());
                report.path = Some(shown_path(&executable));
            }
            Err(error) => {
                report.problem = Some(GitProblem::Broken);
                if let GitError::InvalidVersion { executable, .. } = &error {
                    report.path = Some(shown_path(executable));
                }
                diagnostics::note("git", &error.to_string());
            }
        }
        report
    }
}

/// Looks for Git again after a failure, so installing it needs no restart.
#[tauri::command]
pub async fn git_status(app: AppHandle) -> Result<GitReport, String> {
    blocking(move || {
        let report = GitReport::new(app.state::<Catalog>().retry_git());
        diagnostics::note(
            "git",
            &format!(
                "{} {} at {}",
                report.problem.map_or("ready", GitProblem::name),
                report.version.as_deref().unwrap_or("none"),
                report.path.as_deref().unwrap_or("nowhere")
            ),
        );
        Ok(report)
    })
    .await
}

/// A folder that Git refuses to read because another Windows user owns it.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UntrustedFolder {
    pub path: String,
    /// The value for `safe.directory`, spelled the way Git asked for it.
    pub directory: String,
}

#[tauri::command]
pub async fn untrusted_folders(app: AppHandle) -> Result<Vec<UntrustedFolder>, String> {
    Ok(app.state::<Catalog>().untrusted())
}

/// Adds the one exact entry the user confirmed to their global Git settings.
#[tauri::command]
pub async fn trust_folder(app: AppHandle, directory: String) -> Result<(), String> {
    blocking(move || {
        let catalog = app.state::<Catalog>();
        if !catalog
            .untrusted()
            .iter()
            .any(|folder| folder.directory == directory)
        {
            return Err("This folder is no longer waiting for trust. Scan it again.".into());
        }
        catalog
            .git()
            .and_then(|git| git.trust_directory(&directory))
            .map_err(|error| {
                diagnostics::note("trust", &error.to_string());
                "Git couldn’t save the setting. Copy the command and run it in a terminal instead."
                    .to_owned()
            })?;
        catalog.trusted(&directory);
        Ok(())
    })
    .await
}

/// Drops a missing repository and what was kept for it. Returns the folder
/// entries that went with it.
#[tauri::command]
pub async fn forget_repository(app: AppHandle, repository_id: String) -> Result<Vec<i64>, String> {
    blocking(move || {
        let removed = {
            let store = app.state::<Mutex<Store>>();
            let mut store = store.lock().map_err(|_| "App state is unavailable")?;
            forget(&mut store, &repository_id)?
        };
        live::refresh_plan(&app);
        Ok(removed)
    })
    .await
}

fn forget(store: &mut Store, repository_id: &str) -> Result<Vec<i64>, String> {
    let rows = store
        .cached_repository(repository_id)
        .map_err(string_error)?;
    if rows.is_empty() {
        return Err("This repository is no longer in your list.".into());
    }
    if discovery::holds_repository(Path::new(repository_id)) == Some(true) {
        return Err(
            "This repository is still on disk. Hide it, or remove its folder from the list.".into(),
        );
    }
    // A scan that never finished can still list it as available.
    for row in rows.iter().filter(|row| row.available) {
        store
            .reconcile_repositories(row.root_id, &[(repository_id.to_owned(), None)])
            .map_err(string_error)?;
    }
    let before = store.roots().map_err(string_error)?;
    store
        .forget_missing_repository(repository_id)
        .map_err(string_error)?;
    let after = store.roots().map_err(string_error)?;
    Ok(before
        .into_iter()
        .filter(|root| !after.contains(root))
        .map(|root| root.id)
        .collect())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexLock {
    path: String,
    /// Seconds since the lock was written. A crashed tool leaves an old one.
    age: u64,
}

/// The lock that keeps Git from writing in this checkout, if there is one.
/// The app never deletes it.
#[tauri::command]
pub async fn index_lock(app: AppHandle, checkout_id: String) -> Result<Option<IndexLock>, String> {
    blocking(move || {
        for_checkout(&app, &checkout_id, |_, checkout| {
            read_lock(&checkout.git_dir)
        })
    })
    .await
}

fn read_lock(git_dir: &Path) -> Result<Option<IndexLock>, String> {
    let path = git_dir.join("index.lock");
    match std::fs::symlink_metadata(&path) {
        Ok(file) => Ok(Some(IndexLock {
            path: shown_path(&path),
            age: file
                .modified()
                .ok()
                .and_then(|time| SystemTime::now().duration_since(time).ok())
                .map_or(0, |age| age.as_secs()),
        })),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("Cannot check {}: {error}", shown_path(&path))),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    version: &'static str,
    commit: Option<&'static str>,
}

#[tauri::command]
pub async fn app_info() -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION"),
        commit: diagnostics::commit(),
    }
}

/// The text of "Copy diagnostics": what a bug report needs, and no contents.
#[tauri::command]
pub async fn diagnostics_text(app: AppHandle) -> Result<String, String> {
    blocking(move || {
        let git = GitReport::new(app.state::<Catalog>().git());
        let (roots, repositories, checkouts) = {
            let store = app.state::<Mutex<Store>>();
            let store = store.lock().map_err(|_| "App state is unavailable")?;
            let (roots, repositories) = super::catalog::watch_sources(&store)?;
            let checkouts: usize = repositories
                .iter()
                .map(|repository| repository.inventory.worktrees.len())
                .sum();
            (roots.len(), repositories.len(), checkouts)
        };
        let git = match (git.problem, git.version, git.path) {
            (None, Some(version), Some(path)) => format!("{version} at {path}"),
            (problem, version, _) => format!(
                "{} {}",
                version.unwrap_or_default(),
                problem.unwrap_or(GitProblem::Missing).name()
            ),
        };
        Ok([
            diagnostics::version(),
            format!("Windows: {}", windows_version()),
            format!(
                "WebView2: {}",
                tauri::webview_version().unwrap_or_else(|_| "unknown".into())
            ),
            format!("Git: {}", diagnostics::redact(&git)),
            format!("Folders: {roots}, repositories: {repositories}, checkouts: {checkouts}"),
            format!("Git processes since start: {}", git::started_processes()),
            String::new(),
            diagnostics::recent(),
        ]
        .join("\n"))
    })
    .await
}

#[cfg(windows)]
fn windows_version() -> String {
    use std::os::windows::process::CommandExt;
    // `ver` reports the real build, which the compatibility APIs hide.
    Command::new("cmd.exe")
        .args(["/D", "/C", "ver"])
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .output()
        .ok()
        .and_then(|output| {
            let text = String::from_utf8_lossy(&output.stdout).into_owned();
            let numbers = text.split(['[', ']']).nth(1)?;
            Some(numbers.rsplit(' ').next()?.to_owned())
        })
        .unwrap_or_else(|| "unknown".into())
}

#[cfg(not(windows))]
fn windows_version() -> String {
    std::env::consts::OS.into()
}

/// Records where an unexpected interface error happened, without its message,
/// which could quote a file.
#[tauri::command]
pub async fn report_ui_error(kind: String, place: String) {
    diagnostics::note("interface", &format!("{kind} at {place}"));
}

/// The fixed places the app can open. Nothing from a repository gets here.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AppLink {
    Repository,
    Releases,
    GitDownload,
    License,
    Notices,
    RustNotices,
    Logs,
}

#[tauri::command]
pub async fn open_app_link(app: AppHandle, link: AppLink) -> Result<(), String> {
    blocking(move || {
        let file = |name: &str| {
            let path = app.path().resource_dir().map_err(string_error)?.join(name);
            if path.is_file() {
                Ok(shown_path(&path))
            } else {
                Err(format!("{name} is missing from this installation."))
            }
        };
        let target = match link {
            AppLink::Repository => "https://github.com/Shilo/GetContext".into(),
            AppLink::Releases => "https://github.com/Shilo/GetContext/releases".into(),
            AppLink::GitDownload => "https://git-scm.com/downloads/win".into(),
            AppLink::License => file("LICENSE.txt")?,
            AppLink::Notices => file("THIRD-PARTY-NOTICES.txt")?,
            AppLink::RustNotices => file("THIRD-PARTY-NOTICES-RUST.txt")?,
            AppLink::Logs => shown_path(diagnostics::folder().ok_or("There is no log folder.")?),
        };
        open_with_windows(&target)
    })
    .await
}

/// Opens a trusted, fixed target with its default program.
#[cfg(windows)]
pub fn open_with_windows(target: &str) -> Result<(), String> {
    let explorer = std::env::var_os("SystemRoot")
        .map(|root| Path::new(&root).join("explorer.exe"))
        .filter(|path| path.is_file())
        .ok_or("Windows Explorer could not be found.")?;
    Command::new(explorer)
        .arg(target)
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("Could not open {target}: {error}"))
}

#[cfg(not(windows))]
pub fn open_with_windows(_target: &str) -> Result<(), String> {
    Err("Opening links is available on Windows.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use getcontext_core::git::GitVersion;

    #[test]
    fn a_git_problem_has_a_code_and_the_facts() {
        let report = GitReport::new(Err(GitError::UnsupportedVersion {
            executable: r"\\?\C:\Git\git.exe".into(),
            version: GitVersion {
                major: 2,
                minor: 39,
            },
        }));
        let json = serde_json::to_value(&report).unwrap();
        assert_eq!(json["problem"], "tooOld");
        assert_eq!(json["version"], "2.39");
        assert_eq!(json["path"], r"C:\Git\git.exe");
        assert_eq!(json["minimum"], "2.47");
        assert_eq!(
            GitReport::new(Err(GitError::NotFound)).problem,
            Some(GitProblem::Missing)
        );
        let found = GitReport::new(Git::detect());
        assert_eq!(found.problem, None);
        assert!(found.path.is_some());
    }

    #[test]
    fn only_a_repository_that_is_gone_can_be_forgotten() {
        let folder = std::env::temp_dir().join(format!(
            "igc-forget-{}-{}",
            std::process::id(),
            diagnostics::stamp()
        ));
        let common = folder.join("clone").join(".git");
        std::fs::create_dir_all(common.join("objects")).unwrap();
        std::fs::create_dir_all(common.join("refs")).unwrap();
        std::fs::write(common.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        let common = common.canonicalize().unwrap();
        let key = super::super::catalog::raw_path(&common);
        let mut store = Store::open(&folder.join("state.db")).unwrap();
        let root = store
            .register_clone("clone", &key, "inventory", "scopes")
            .unwrap();

        assert!(
            forget(&mut store, &key)
                .unwrap_err()
                .contains("still on disk")
        );
        std::fs::remove_dir_all(folder.join("clone")).unwrap();
        assert_eq!(forget(&mut store, &key).unwrap(), [root.id]);
        assert!(forget(&mut store, &key).is_err());

        drop(store);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_leftover_lock_is_named_and_dated() {
        let folder = std::env::temp_dir().join(format!(
            "igc-lock-{}-{}",
            std::process::id(),
            diagnostics::stamp()
        ));
        std::fs::create_dir(&folder).unwrap();
        assert!(read_lock(&folder).unwrap().is_none());
        let file = std::fs::File::create(folder.join("index.lock")).unwrap();
        file.set_modified(SystemTime::now() - std::time::Duration::from_secs(7_200))
            .unwrap();
        drop(file);
        let lock = read_lock(&folder).unwrap().unwrap();
        assert!(lock.path.ends_with("index.lock"));
        assert!((7_200..7_260).contains(&lock.age));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
