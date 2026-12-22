//! Turns a folder into a repository, and connects one to its first remote.

use super::branches::reserved;
use super::runner::run_local;
use super::text::shown_output;
use super::write::{CheckoutState, WriteError, git_line, shown_path, user_command};
use super::{Git, GitError, os_string};
use crate::discovery::chosen_folder;
use serde::Serialize;
use std::env;
use std::ffi::OsStr;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Windows gives a process no longer working folder, and `.git` needs room.
const PATH_LIMIT: usize = 240;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FolderKind {
    /// The folder is the top folder of a repository or worktree.
    pub repository: bool,
    pub empty: bool,
    /// The repository that has this folder somewhere below its top folder.
    pub inside: Option<String>,
    /// Why no repository can be created here. Null when one can.
    pub problem: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetupError {
    Write(WriteError),
    /// A finished sentence.
    Refused(String),
}

impl fmt::Display for SetupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Write(error) => error.fmt(f),
            Self::Refused(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for SetupError {}

impl From<WriteError> for SetupError {
    fn from(error: WriteError) -> Self {
        Self::Write(error)
    }
}

type Result<T> = std::result::Result<T, SetupError>;

fn refused<T>(message: impl Into<String>) -> Result<T> {
    Err(SetupError::Refused(message.into()))
}

impl Git {
    /// What a folder the user picked is, for adding it or creating a
    /// repository in it. Nothing is changed.
    pub fn folder_kind(&self, folder: &Path) -> Result<FolderKind> {
        let folder = real_folder(folder)?;
        let empty = fs::read_dir(&folder)
            .map_err(|_| unreadable())?
            .next()
            .is_none();
        let mut kind = FolderKind {
            repository: false,
            empty,
            inside: None,
            problem: None,
        };
        match self.enclosing(&folder) {
            Ok(Some(top)) if top == folder => kind.repository = true,
            Ok(Some(top)) => kind.inside = Some(shown_path(&top)),
            Ok(None) => {}
            Err(error) => kind.problem = Some(error.to_string()),
        }
        if kind.problem.is_none() {
            kind.problem = self
                .check_folder(&folder)
                .err()
                .map(|error| error.to_string());
        }
        Ok(kind)
    }

    /// Creates a repository in a folder, or in a new folder `name` inside it.
    /// Files that are there already stay as they are and show up as new.
    /// Returns the repository's folder.
    pub fn create_repository(&self, folder: &Path, name: Option<&str>) -> Result<PathBuf> {
        let parent = real_folder(folder)?;
        let Some(name) = name else {
            self.check_folder(&parent)?;
            self.init(&parent)?;
            return Ok(parent);
        };
        if let Some(problem) = folder_name_problem(name) {
            return refused(problem);
        }
        if let Some(top) = self.enclosing(&parent)? {
            return refused(within(&parent, &top));
        }
        let folder = parent.join(name);
        // The new folder does not exist yet, so only its place is checked.
        check_place(&folder)?;
        match fs::create_dir(&folder) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                return refused(format!(
                    "{} already exists. Choose that folder itself, or another name.",
                    shown_path(&folder)
                ));
            }
            Err(_) => {
                return refused(format!(
                    "The folder {} could not be created. Check that you may write there.",
                    shown_path(&folder)
                ));
            }
        }
        self.init(&folder).inspect_err(|_| {
            // Only the empty folder from above. Anything in it stays.
            let _ = fs::remove_dir(&folder);
        })?;
        Ok(folder)
    }

    fn init(&self, folder: &Path) -> Result<()> {
        let started = Instant::now();
        let chosen = self
            .write_query(folder, ["config", "--get", "init.defaultBranch"], started)?
            .is_some_and(|name| !git_line(&name).is_empty());
        let mut command = user_command(&self.executable, folder);
        command.arg("init");
        if !chosen {
            command.arg("--initial-branch=main");
        }
        let finished = run_local(&mut command, None, &mut |_| {})?;
        if !finished.status.success() {
            return Err(WriteError::GitFailed {
                step: "create a repository in this folder",
                output: shown_output(&finished.output),
            }
            .into());
        }
        match self.enclosing(folder)? {
            Some(top) if top == folder => Ok(()),
            _ => refused(
                "Git created a repository, but not in this folder. Check Git's settings in a terminal.",
            ),
        }
    }

    fn check_folder(&self, folder: &Path) -> Result<()> {
        if let Some(top) = self.enclosing(folder)? {
            return refused(within(folder, &top));
        }
        check_place(folder)
    }

    /// The top folder of the repository that `folder` is in, or the Git folder
    /// itself when it is in one.
    fn enclosing(&self, folder: &Path) -> Result<Option<PathBuf>> {
        let read = |option: &str| self.read(folder, &[OsStr::new("rev-parse"), OsStr::new(option)]);
        let git_dir = match read("--absolute-git-dir") {
            Ok(path) => path,
            Err(GitError::DubiousOwnership { .. }) => {
                return refused(
                    "This folder belongs to a repository of another account, which Git does not trust.",
                );
            }
            Err(error) => {
                // Git's reasons differ, but nothing may be created over it.
                let there = fs::symlink_metadata(folder.join(".git"));
                if !there.is_err_and(|error| error.kind() == io::ErrorKind::NotFound) {
                    return refused(
                        "This folder has a .git entry that Git cannot read. Repair or remove that repository first.",
                    );
                }
                return match error {
                    GitError::NotRepository { .. } => Ok(None),
                    error => Err(super::write::read_error(error).into()),
                };
            }
        };
        // A bare repository and the inside of a .git folder have no top folder.
        let top = read("--show-toplevel").unwrap_or(git_dir);
        let top = os_string(git_line(&top)).ok_or_else(unreadable)?;
        real_folder(Path::new(&top)).map(Some)
    }

    /// Adds the remote `origin` for a repository that was just created for
    /// this one. It never changes an existing remote.
    pub fn add_origin(&self, expected: &CheckoutState, url: &str) -> Result<()> {
        let write = self.begin_write(expected, None)?;
        if self.has_remotes(&expected.root)? {
            return refused("This repository already has a remote.");
        }
        write
            .run(["remote", "add", "--", "origin", url])?
            .checked("add the remote")?;
        Ok(())
    }

    /// Only in the repository's own settings. Global ones can hold options for
    /// a remote of any name, such as `remote.origin.prune`.
    pub fn has_remotes(&self, cwd: &Path) -> Result<bool> {
        Ok(self
            .write_query(
                cwd,
                ["config", "--local", "--get-regexp", r"^remote\..+\."],
                Instant::now(),
            )?
            .is_some())
    }

    /// The address Git uses for `origin`, as it is configured.
    pub fn origin_url(&self, cwd: &Path) -> Result<Option<String>> {
        Ok(self
            .write_query(
                cwd,
                ["config", "--get", "remote.origin.url"],
                Instant::now(),
            )?
            .map(|url| super::branches::lossy(git_line(&url))))
    }
}

fn unreadable() -> SetupError {
    SetupError::Refused(
        "This folder could not be read. Check that you may open it and that its drive is connected."
            .into(),
    )
}

fn real_folder(folder: &Path) -> Result<PathBuf> {
    if !folder.is_absolute() {
        return refused("Choose a folder first.");
    }
    chosen_folder(folder)
        .map(PathBuf::from)
        .map_err(|issue| SetupError::Refused(issue.to_string()))
}

fn within(folder: &Path, top: &Path) -> String {
    if folder == top {
        "This folder already is a repository. Add it instead of creating one.".into()
    } else {
        format!(
            "This folder is inside the repository {}. Choose a folder outside it.",
            shown_path(top)
        )
    }
}

/// Folders where a repository would take in far more than one project.
fn check_place(folder: &Path) -> Result<()> {
    let variable = |name: &str| {
        env::var_os(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    let home = variable(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
    let system: Vec<PathBuf> = if cfg!(windows) {
        [
            "SystemRoot",
            "ProgramFiles",
            "ProgramFiles(x86)",
            "ProgramW6432",
            "ProgramData",
        ]
        .into_iter()
        .filter_map(variable)
        .collect()
    } else {
        [
            "/bin",
            "/boot",
            "/dev",
            "/etc",
            "/lib",
            "/proc",
            "/sbin",
            "/sys",
            "/usr",
            "/System",
            "/Library",
            "/Applications",
        ]
        .map(PathBuf::from)
        .into()
    };
    match place_problem(folder, home.as_deref(), &system) {
        Some(problem) => refused(problem),
        None => Ok(()),
    }
}

fn place_problem(folder: &Path, home: Option<&Path>, system: &[PathBuf]) -> Option<String> {
    // Windows and macOS find a folder under any letter case.
    let plain = |path: &Path| {
        let mut path = shown_path(path);
        if cfg!(windows) {
            path = path.replace('/', "\\");
        }
        if cfg!(any(windows, target_os = "macos")) {
            path = path.to_lowercase();
        }
        PathBuf::from(path)
    };
    let folder = plain(folder);
    if folder.parent().is_none() {
        return Some("This is a whole drive. Choose or create a folder for the project.".into());
    }
    if system.iter().any(|root| folder.starts_with(plain(root))) {
        return Some("This folder belongs to the system. Choose a folder of your own.".into());
    }
    if let Some(home) = home.map(plain) {
        let app_data = home.join("appdata");
        if home.starts_with(&folder)
            || (home.parent().is_some() && folder.parent() == home.parent())
            || [
                app_data.clone(),
                app_data.join("local"),
                app_data.join("locallow"),
                app_data.join("roaming"),
            ]
            .contains(&folder)
        {
            return Some(
                "This is a user's whole folder. Choose or create a folder for the project.".into(),
            );
        }
    }
    if cfg!(windows) && folder.as_os_str().len() > PATH_LIMIT {
        return Some(
            "The path of this folder is too long for Git on Windows. Choose a shorter one.".into(),
        );
    }
    None
}

/// Why a new folder cannot have this name.
fn folder_name_problem(name: &str) -> Option<String> {
    if name.trim().is_empty() {
        return Some("Enter a name for the folder.".into());
    }
    let stem = name.split('.').next().unwrap_or_default().to_uppercase();
    let bad = name != name.trim()
        || name.ends_with('.')
        || name.encode_utf16().count() > 100
        || name.eq_ignore_ascii_case(".git")
        || reserved(&stem)
        || name
            .chars()
            .any(|ch| ch.is_control() || "<>:\"/\\|?*".contains(ch));
    bad.then(|| format!("\"{name}\" cannot be a folder's name. Choose another one."))
}

/// Why GitHub would refuse or change this repository name. It replaces other
/// characters by dashes without asking.
pub fn repository_name_problem(name: &str) -> Option<&'static str> {
    if name.is_empty() {
        return Some("Enter a name for the repository.");
    }
    if name.len() > 100 {
        return Some("The name is too long. GitHub allows 100 characters.");
    }
    if !name
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
    {
        return Some("Use only letters without accents, digits, dashes, dots and underscores.");
    }
    let lower = name.to_ascii_lowercase();
    if matches!(name, "." | "..") || lower.ends_with(".git") || lower.ends_with(".wiki") {
        return Some("GitHub does not allow this name. Choose another one.");
    }
    None
}

/// A name GitHub allows, made from a folder's name.
pub fn suggested_repository_name(folder: &str) -> String {
    let mut name = String::new();
    for ch in folder.trim().chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.') {
            name.push(ch);
        } else if !name.ends_with('-') {
            name.push('-');
        }
    }
    name.truncate(100);
    let name = name.trim_matches('-');
    if repository_name_problem(name).is_some() {
        "repository".into()
    } else {
        name.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn whole_drives_homes_and_system_folders_are_no_place_for_a_repository() {
        let home = Path::new(r"C:\Users\Me");
        let system = [PathBuf::from(r"C:\Windows"), r"C:\Program Files".into()];
        let problem = |folder: &str| place_problem(Path::new(folder), Some(home), &system);
        for refused in [
            r"C:\",
            r"D:\",
            r"\\server\share\",
            r"C:\Users",
            r"c:\users\me",
            r"C:\Users\Other",
            r"C:\Users\Me\AppData\Roaming",
            r"C:\WINDOWS\System32",
            r"C:\Program Files\Tool",
        ] {
            assert!(problem(refused).is_some(), "{refused}");
        }
        for allowed in [
            r"C:\Users\Me\project",
            r"C:\Users\Me\AppData\Local\Temp\x",
            r"C:\Windows tools",
            r"D:\work",
            r"\\server\share\work",
        ] {
            assert_eq!(problem(allowed), None, "{allowed}");
        }
        assert!(problem(&format!(r"D:\{}", "x".repeat(250))).is_some());
    }

    #[test]
    fn names_are_checked_and_suggested() {
        for bad in ["", " ", "a/b", "nul", "COM1.txt", "a.", " a", ".git", "a:b"] {
            assert!(folder_name_problem(bad).is_some(), "{bad}");
        }
        assert_eq!(folder_name_problem("Mein Projekt ü"), None);
        for bad in ["", ".", "..", "a b", "ü", "a/b", "x.git", "x.wiki", "-r x"] {
            assert!(repository_name_problem(bad).is_some(), "{bad}");
        }
        assert_eq!(repository_name_problem("My_tool.v2-x"), None);
        for (folder, name) in [
            ("My tool", "My-tool"),
            ("  a (copy) ", "a-copy"),
            ("übung", "bung"),
            ("日本", "repository"),
            ("site.git", "repository"),
        ] {
            assert_eq!(suggested_repository_name(folder), name);
        }
    }
}
