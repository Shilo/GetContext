//! What every CLI adapter shares on Windows: the deadline and cancellation
//! budget, local path checks, an empty working folder outside any Git
//! repository, and the small environment a CLI starts with.

use super::ManualFallback::{self, *};
use std::env;
use std::ffi::OsString;
use std::io;
use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;
use tempfile::TempDir;
use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
use windows_sys::Win32::System::WindowsProgramming::DRIVE_FIXED;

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
pub(super) fn local_canonical(path: &Path) -> io::Result<PathBuf> {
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

/// The profile folders a CLI needs to find its own sign-in, and nothing
/// else from the app's environment: no inherited keys, proxies or tokens.
pub(super) fn base_env() -> Result<Vec<(&'static str, OsString)>, ManualFallback> {
    let mut env = Vec::new();
    for key in ["USERPROFILE", "SystemRoot", "LOCALAPPDATA", "APPDATA"] {
        env.push((key, required_directory(key)?.into_os_string()));
    }
    Ok(env)
}

/// An empty working folder and a separate scratch folder, both under TEMP,
/// outside the checkout and outside any Git repository. Dropping it removes
/// both.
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

/// A native executable at `path` under `base`, on a fixed local drive, and
/// not inside the checkout.
pub(super) fn native_exe(
    base: &Path,
    relative: &str,
    checkout: Option<&Path>,
) -> Result<PathBuf, ManualFallback> {
    let exe = local_canonical(&base.join(relative)).map_err(|error| match error.kind() {
        io::ErrorKind::NotFound => LauncherMissing,
        _ => UnverifiedLauncher,
    })?;
    if !exe.starts_with(base)
        || checkout.is_some_and(|checkout| exe.starts_with(checkout))
        || exe
            .extension()
            .is_none_or(|ext| !ext.eq_ignore_ascii_case("exe"))
        || !exe.is_file()
    {
        return Err(UnverifiedLauncher);
    }
    Ok(exe)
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
}
