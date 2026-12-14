//! What every CLI adapter shares: the deadline and cancellation budget, local
//! path checks, an empty working folder outside any Git repository, and the
//! small environment a CLI starts with.

use super::ManualFallback::{self, *};
use std::env;
use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;
use tempfile::TempDir;

/// The variable naming the user's home folder.
#[cfg(windows)]
pub(super) const HOME: &str = "USERPROFILE";
#[cfg(unix)]
pub(super) const HOME: &str = "HOME";

pub(super) struct Budget<'a> {
    pub deadline: Instant,
    pub cancelled: &'a AtomicBool,
}

impl Budget<'_> {
    pub fn check(&self) -> Result<(), ManualFallback> {
        if self.cancelled.load(Ordering::Acquire) {
            return Err(Cancelled);
        }
        if Instant::now() >= self.deadline {
            return Err(TimedOut);
        }
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct CliOutput {
    pub success: bool,
    pub stdout: Vec<u8>,
    /// Kept for CLIs that report status there (`codex login status`).
    pub stderr: Vec<u8>,
}

/// An absolute path on a fixed local drive, resolved.
#[cfg(windows)]
pub(super) fn local_canonical(path: &Path) -> io::Result<PathBuf> {
    use std::path::{Component, Prefix};
    use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
    use windows_sys::Win32::System::WindowsProgramming::DRIVE_FIXED;

    if !path.is_absolute() {
        return Err(io::Error::from(io::ErrorKind::InvalidInput));
    }
    let canonical = path.canonicalize()?;
    let Some(Component::Prefix(prefix)) = canonical.components().next() else {
        return Err(io::Error::from(io::ErrorKind::InvalidInput));
    };
    let Prefix::VerbatimDisk(drive) = prefix.kind() else {
        return Err(io::Error::from(io::ErrorKind::InvalidInput));
    };
    let root = [u16::from(drive), u16::from(b':'), u16::from(b'\\'), 0];
    if unsafe { GetDriveTypeW(root.as_ptr()) } != DRIVE_FIXED {
        return Err(io::Error::from(io::ErrorKind::InvalidInput));
    }
    Ok(canonical)
}

/// An absolute path on a local file system (not a network share), resolved.
#[cfg(unix)]
pub(super) fn local_canonical(path: &Path) -> io::Result<PathBuf> {
    if !path.is_absolute() {
        return Err(io::Error::from(io::ErrorKind::InvalidInput));
    }
    let canonical = path.canonicalize()?;
    if !crate::cleanup::volume::local(&canonical) {
        return Err(io::Error::from(io::ErrorKind::InvalidInput));
    }
    Ok(canonical)
}

pub(super) fn absent(path: &Path) -> bool {
    matches!(path.symlink_metadata(), Err(error) if error.kind() == io::ErrorKind::NotFound)
}

/// Whether no folder from `path` up is a Git repository, as Git itself
/// decides: a `.git` file (a worktree or submodule link), or a `.git` folder
/// or bare folder holding `HEAD` and `objects`. An empty or broken `.git`
/// folder, which Git ignores, does not count.
pub(super) fn outside_git(path: &Path) -> bool {
    let repository = |dir: &Path| dir.join("HEAD").is_file() && dir.join("objects").is_dir();
    path.ancestors().filter(|dir| dir.has_root()).all(|dir| {
        let dot_git = dir.join(".git");
        let link = dot_git.symlink_metadata().is_ok_and(|meta| !meta.is_dir());
        !link && !repository(&dot_git) && !repository(dir)
    })
}

pub(super) fn required_directory(key: &str) -> Result<PathBuf, ManualFallback> {
    env::var_os(key)
        .and_then(|path| local_canonical(Path::new(&path)).ok())
        .filter(|path| path.is_dir())
        .ok_or(IsolationUnverified)
}

/// The user's home folder.
pub(super) fn home() -> Result<PathBuf, ManualFallback> {
    required_directory(HOME)
}

/// Where the user's own settings live: `XDG_CONFIG_HOME` when it is set on
/// macOS and Linux, `~/.config` otherwise.
pub(super) fn config_home() -> Result<PathBuf, ManualFallback> {
    #[cfg(unix)]
    if let Some(folder) =
        env::var_os("XDG_CONFIG_HOME").filter(|path| Path::new(path).is_absolute())
    {
        return Ok(PathBuf::from(folder));
    }
    Ok(home()?.join(".config"))
}

/// The profile folders a CLI needs to find its own sign-in, and nothing
/// else from the app's environment: no inherited keys, proxies or tokens.
/// The home folder comes first.
pub(super) fn base_env() -> Result<Vec<(&'static str, OsString)>, ManualFallback> {
    let mut env = Vec::new();
    #[cfg(windows)]
    for key in [HOME, "SystemRoot", "LOCALAPPDATA", "APPDATA"] {
        env.push((key, required_directory(key)?.into_os_string()));
    }
    #[cfg(unix)]
    {
        env.push((HOME, home()?.into_os_string()));
        // Who the user is, their language, where their settings and sign-ins
        // live, and the session bus a keyring answers on.
        for key in [
            "USER",
            "LOGNAME",
            "LANG",
            "LC_ALL",
            "LC_CTYPE",
            "XDG_CONFIG_HOME",
            "XDG_DATA_HOME",
            "XDG_STATE_HOME",
            "XDG_CACHE_HOME",
            "XDG_RUNTIME_DIR",
            "DBUS_SESSION_BUS_ADDRESS",
        ] {
            if let Some(value) = env::var_os(key) {
                env.push((key, value));
            }
        }
    }
    Ok(env)
}

/// Start a CLI with only `env`, the system's own program folders on `PATH`,
/// and its temp folder pointing at `scratch`.
pub(super) fn isolated(
    launcher: &Path,
    env: &[(&'static str, OsString)],
    cwd: &Path,
    scratch: &Path,
) -> Command {
    let mut command = Command::new(launcher);
    command
        .current_dir(cwd)
        .env_clear()
        .envs(env.iter().map(|(key, value)| (*key, value)));
    #[cfg(windows)]
    {
        let root = env.iter().find(|(key, _)| *key == "SystemRoot");
        let system = root.map_or_else(PathBuf::new, |(_, root)| Path::new(root).join("System32"));
        command
            .env("PATH", &system)
            .env("TEMP", scratch)
            .env("TMP", scratch);
    }
    #[cfg(unix)]
    command.env("PATH", "/usr/bin:/bin").env("TMPDIR", scratch);
    command
}

/// An empty working folder and a separate scratch folder, both in the
/// system's temp folder, outside the checkout and outside any Git
/// repository. Dropping it removes both.
pub(super) struct Sandbox {
    pub cwd: TempDir,
    pub scratch: TempDir,
}

impl Sandbox {
    pub fn new(checkout: Option<&Path>, prefix: &str) -> Result<Self, ManualFallback> {
        let temp = local_canonical(&env::temp_dir()).map_err(|_| IsolationUnverified)?;
        if checkout.is_some_and(|checkout| temp.starts_with(checkout)) || !outside_git(&temp) {
            return Err(IsolationUnverified);
        }
        let folder = |suffix: &str| {
            tempfile::Builder::new()
                .prefix(&format!("{prefix}{suffix}"))
                .tempdir_in(&temp)
                .map_err(|_| IsolationUnverified)
        };
        Ok(Self {
            cwd: folder("cwd-")?,
            scratch: folder("temp-")?,
        })
    }

    /// The working folder must still be empty before each run.
    pub fn check_empty(&self) -> Result<(), ManualFallback> {
        if std::fs::read_dir(self.cwd.path()).is_ok_and(|mut entries| entries.next().is_none()) {
            Ok(())
        } else {
            Err(IsolationUnverified)
        }
    }
}

/// A native executable at `relative` (with `/` separators) under `base`, on
/// a fixed local drive, and not inside the checkout.
pub(super) fn native_exe(
    base: &Path,
    relative: &str,
    checkout: Option<&Path>,
) -> Result<PathBuf, ManualFallback> {
    // One part at a time: a resolved Windows path takes no `/` separators.
    let path = relative
        .split('/')
        .fold(base.to_path_buf(), |path, part| path.join(part));
    let exe = local_canonical(&path).map_err(|error| match error.kind() {
        io::ErrorKind::NotFound => LauncherMissing,
        _ => UnverifiedLauncher,
    })?;
    if !exe.starts_with(base)
        || checkout.is_some_and(|checkout| exe.starts_with(checkout))
        || !executable(&exe)
    {
        return Err(UnverifiedLauncher);
    }
    Ok(exe)
}

/// A program file: an `.exe` on Windows, a file the user may run elsewhere.
pub(super) fn executable(path: &Path) -> bool {
    #[cfg(windows)]
    {
        path.extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
            && path.is_file()
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        path.metadata()
            .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
    }
}

/// `major.minor.patch` from the first token that parses as one.
pub(super) fn version(text: &[u8]) -> Option<(u32, u32, u32)> {
    let text = std::str::from_utf8(text).ok()?;
    text.split(|ch: char| ch.is_whitespace() || ch == 'v')
        .find_map(|token| {
            let parts: Vec<u32> = token
                .split('.')
                .map(str::parse)
                .collect::<Result<_, _>>()
                .ok()?;
            match parts[..] {
                [major, minor, patch] => Some((major, minor, patch)),
                _ => None,
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_versions_from_cli_banners() {
        assert_eq!(version(b"codex-cli 0.176.0\n"), Some((0, 176, 0)));
        assert_eq!(version(b"opencode v2.2.6"), Some((2, 2, 6)));
        assert_eq!(version(b"2.1.345 (Claude Code)"), Some((2, 1, 345)));
        assert_eq!(version(b"nothing here"), None);
    }

    #[test]
    fn the_environment_starts_with_home_and_nothing_secret() {
        let env = base_env().unwrap();
        assert_eq!(env[0].0, HOME);
        assert!(
            env.iter()
                .all(|(key, _)| !key.contains("KEY") && !key.contains("TOKEN"))
        );
    }
}
