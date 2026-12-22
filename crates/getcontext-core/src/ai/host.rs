//! What every CLI adapter shares on Windows: the deadline and cancellation
//! budget, local path checks, an empty working folder outside any Git
//! repository, and the small environment a CLI starts with.

use super::ManualFallback::{self, *};
use std::env;
use std::ffi::OsString;
use std::io;
use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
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
        .ok_or(NotStarted)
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
        let temp = local_canonical(&env::temp_dir()).map_err(|_| NotStarted)?;
        if checkout.is_some_and(|checkout| temp.starts_with(checkout)) || !outside_git(&temp) {
            return Err(NotStarted);
        }
        let folder = |suffix: &str| {
            tempfile::Builder::new()
                .prefix(&format!("{prefix}{suffix}"))
                .tempdir_in(&temp)
                .map_err(|_| NotStarted)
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
            Err(NotStarted)
        }
    }
}

impl Drop for Sandbox {
    /// The programs of a stopped run hold their working folder for a moment
    /// after they were ended. `TempDir` tries only once and would leave it.
    fn drop(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(1);
        for folder in [&self.cwd, &self.scratch] {
            while std::fs::remove_dir_all(folder.path()).is_err()
                && !absent(folder.path())
                && Instant::now() < deadline
            {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }
}

/// One place an official installer puts a tool's executable.
pub(super) struct Place {
    path: PathBuf,
    /// The installer's own folder. Links in `path` must resolve inside it.
    root: PathBuf,
}

/// The folders installers use, each resolved. The app builds paths from them
/// and never searches PATH, which a repository's tools can extend.
pub(super) struct Installs {
    pub home: PathBuf,
    local: Option<PathBuf>,
    roaming: Option<PathBuf>,
    program_files: Option<PathBuf>,
}

impl Installs {
    pub fn discover() -> Result<Self, ManualFallback> {
        let folder = |key| required_directory(key).ok();
        Ok(Self {
            home: required_directory("USERPROFILE")?,
            local: folder("LOCALAPPDATA"),
            roaming: folder("APPDATA"),
            program_files: folder("ProgramFiles"),
        })
    }

    #[cfg(test)]
    pub fn under(home: &Path) -> Self {
        Self {
            home: home.to_owned(),
            local: Some(home.join(r"AppData\Local")),
            roaming: Some(home.join(r"AppData\Roaming")),
            program_files: None,
        }
    }

    /// `relative` under the user's profile, staying inside `root` there.
    pub fn profile(&self, root: &str, relative: &str) -> Place {
        let root = self.home.join(root);
        Place {
            path: root.join(relative),
            root,
        }
    }

    /// `relative` under the user's local app data, resolving inside `root`.
    pub fn local(&self, relative: &str, root: PathBuf) -> Option<Place> {
        self.local.as_ref().map(|local| Place {
            path: local.join(relative),
            root,
        })
    }

    /// A WinGet portable package, for this user and for the whole computer.
    /// The folder is the real install; the command link needs no trust.
    pub fn winget(&self, package: &str, exe: &str) -> Vec<Place> {
        let user = self
            .local
            .as_ref()
            .map(|dir| dir.join(r"Microsoft\WinGet\Packages"));
        let machine = self
            .program_files
            .as_ref()
            .map(|dir| dir.join(r"WinGet\Packages"));
        [user, machine]
            .into_iter()
            .flatten()
            .map(|packages| {
                let root =
                    packages.join(format!("{package}_Microsoft.Winget.Source_8wekyb3d8bbwe"));
                Place {
                    path: root.join(exe),
                    root,
                }
            })
            .collect()
    }

    /// The native binary inside a global npm install, below `node_modules`.
    /// npm's own `.cmd` shim would need a shell.
    pub fn npm(&self, relative: &str) -> Option<Place> {
        self.roaming.as_ref().map(|roaming| {
            let root = roaming.join(r"npm\node_modules");
            Place {
                path: root.join(relative),
                root,
            }
        })
    }

    /// A Scoop app's executable. `current` links to the version folder, and
    /// the shim beside it is skipped: this is the program it would start.
    pub fn scoop(&self, app: &str, exe: &str) -> Place {
        self.profile(&format!(r"scoop\apps\{app}"), &format!(r"current\{exe}"))
    }
}

/// The first of `places` that holds a native executable the app may run: on a
/// fixed local drive, really inside its installer's folder after every link,
/// and not inside the checkout.
pub(super) fn find(
    places: impl IntoIterator<Item = Place>,
    checkout: Option<&Path>,
) -> Result<PathBuf, ManualFallback> {
    let mut refused = false;
    for place in places {
        let exe = match local_canonical(&place.path) {
            Ok(exe) => exe,
            Err(error) => {
                refused |= !matches!(
                    error.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
                );
                continue;
            }
        };
        let trusted = local_canonical(&place.root).is_ok_and(|root| exe.starts_with(root))
            && checkout.is_none_or(|checkout| !exe.starts_with(checkout))
            && exe
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
            && exe.is_file();
        if trusted {
            return Ok(exe);
        }
        refused = true;
    }
    Err(if refused {
        UnverifiedLauncher
    } else {
        LauncherMissing
    })
}

/// Whether `found` is one the app can use: from `oldest`, in the same major
/// version. The tools promise nothing across major versions.
pub(super) fn check_version(
    found: Option<(u32, u32, u32)>,
    oldest: (u32, u32, u32),
) -> Result<(), ManualFallback> {
    match found {
        None => Err(UnreadableVersion),
        Some(found) if found.0 > oldest.0 => Err(NewerVersion),
        Some(found) if found < oldest => Err(OlderVersion),
        Some(_) => Ok(()),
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
        assert_eq!(check_version(Some((2, 1, 0)), (2, 0, 9)), Ok(()));
        assert_eq!(check_version(Some((2, 0, 8)), (2, 0, 9)), Err(OlderVersion));
        assert_eq!(check_version(Some((3, 0, 0)), (2, 0, 9)), Err(NewerVersion));
        assert_eq!(check_version(None, (2, 0, 9)), Err(UnreadableVersion));
    }

    #[test]
    fn a_link_out_of_the_installers_folder_is_refused_and_the_next_place_used() {
        let temp = tempfile::tempdir().unwrap();
        let home = local_canonical(temp.path()).unwrap();
        let installs = Installs::under(&home);
        let exe = |path: PathBuf| {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, b"inert").unwrap();
            path
        };
        let link = |from: PathBuf, to: PathBuf| {
            std::fs::create_dir_all(from.parent().unwrap()).unwrap();
            // A junction needs no privilege, unlike a symbolic link.
            let done = std::process::Command::new("cmd")
                .args(["/c", "mklink", "/J"])
                .args([from, to])
                .output()
                .unwrap();
            assert!(done.status.success());
        };
        let places = || {
            [
                installs.scoop("tool", "tool.exe"),
                installs.scoop("other", "tool.exe"),
            ]
        };
        assert_eq!(find(places(), None), Err(LauncherMissing));

        // Scoop's own `current` link stays in the app's folder.
        let real = exe(home.join(r"scoop\apps\other\1.0\tool.exe"));
        link(
            home.join(r"scoop\apps\other\current"),
            home.join(r"scoop\apps\other\1.0"),
        );
        assert_eq!(find(places(), None), Ok(real.clone()));

        // One that leads elsewhere is not run, and never hides a good one.
        exe(home.join(r"elsewhere\tool.exe"));
        link(
            home.join(r"scoop\apps\tool\current"),
            home.join("elsewhere"),
        );
        assert_eq!(find(places(), None), Ok(real.clone()));
        assert_eq!(
            find([installs.scoop("tool", "tool.exe")], None),
            Err(UnverifiedLauncher)
        );
        // Nothing inside the checkout runs.
        assert_eq!(find(places(), Some(&home)), Err(UnverifiedLauncher));
    }
}
