//! Clone a remote into a new checkout without replacing a destination.

use super::sync::{SyncError, inherit_transport_environment, run_write};
use super::{Git, background_command};
use crate::discovery::canonical_folder;
use serde::Serialize;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use url::Url;

pub const STAGING_PREFIX: &str = ".igc-clone-";
const TIMEOUT: Duration = Duration::from_secs(15 * 60);

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CloneProblem {
    Remote,
    Parent,
    Name,
    DestinationExists,
    DestinationUnavailable,
    PathTooLong,
    Authentication,
    HostKey,
    Connection,
    TimedOut,
    GitFailed,
    MoveFailed,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloneError {
    pub problem: CloneProblem,
    pub path: Option<PathBuf>,
    pub remaining: Option<PathBuf>,
    pub downloaded: bool,
}

impl CloneError {
    fn new(problem: CloneProblem) -> Self {
        Self {
            problem,
            path: None,
            remaining: None,
            downloaded: false,
        }
    }
}

impl Git {
    pub fn clone_repository(
        &self,
        remote: &str,
        parent: &Path,
        name: &str,
        finishing: impl FnOnce(),
    ) -> Result<PathBuf, CloneError> {
        let protocol = transport(remote).ok_or_else(|| CloneError::new(CloneProblem::Remote))?;
        if !valid_name(name) {
            return Err(CloneError::new(CloneProblem::Name));
        }
        let parent = if parent.is_absolute() {
            canonical_folder(parent).ok()
        } else {
            None
        }
        .map(PathBuf::from)
        .and_then(|path| path.canonicalize().ok())
        .ok_or_else(|| CloneError::new(CloneProblem::Parent))?;
        let destination = parent.join(name);
        let at_destination = |problem| CloneError {
            path: Some(destination.clone()),
            ..CloneError::new(problem)
        };
        // Git review commands use the checkout as their process directory.
        // Windows cannot use an extended-length path as that directory.
        #[cfg(windows)]
        if git_path(&destination)
            .to_string_lossy()
            .encode_utf16()
            .count()
            >= 260
        {
            return Err(at_destination(CloneProblem::PathTooLong));
        }
        ensure_absent(&destination).map_err(at_destination)?;

        // Keep the wrapper on interruption. The app removes only an empty
        // wrapper, never a tree that could contain files or reparse points.
        let stage = tempfile::Builder::new()
            .prefix(STAGING_PREFIX)
            .tempdir_in(&parent)
            .map_err(|_| at_destination(CloneProblem::DestinationUnavailable))?
            .keep();
        let checkout = stage.join("checkout");
        // Keep Git's process working directory short. Git handles the long
        // checkout path as an argument with core.longpaths enabled.
        let cwd = self
            .executable
            .parent()
            .expect("Git executable has a parent");
        let mut command = background_command(&self.executable, cwd);
        inherit_transport_environment(&mut command);
        command
            .env("GIT_ALLOW_PROTOCOL", protocol)
            .args([
                "-c",
                "core.longpaths=true",
                "-c",
                "core.hooksPath=/dev/null",
                "clone",
                "--no-local",
                "--template=",
                "--no-recurse-submodules",
                "-c",
                "core.longpaths=true",
                "--",
            ])
            .arg(remote)
            .arg(git_path(&checkout));
        let result = run_write(&mut command, "clone", Instant::now(), TIMEOUT)
            .map_err(|error| (git_problem(error), false))
            .and_then(|_| {
                finishing();
                move_new(&checkout, &destination).map_err(|_| {
                    (
                        ensure_absent(&destination)
                            .err()
                            .unwrap_or(CloneProblem::MoveFailed),
                        true,
                    )
                })
            });
        let remaining = match fs::remove_dir(&stage) {
            Ok(()) => None,
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(_) => Some(stage),
        };
        match result {
            Ok(()) => Ok(destination),
            Err((problem, downloaded)) => Err(CloneError {
                remaining,
                downloaded,
                ..at_destination(problem)
            }),
        }
    }
}

/// The path as Git takes it: on Windows without the `\\?\` prefix and with
/// `/` separators, elsewhere unchanged.
fn git_path(path: &Path) -> OsString {
    if cfg!(not(windows)) {
        return path.as_os_str().to_owned();
    }
    let raw = path.to_string_lossy();
    if let Some(unc) = raw.strip_prefix(r"\\?\UNC\") {
        format!("//{unc}").replace('\\', "/").into()
    } else {
        raw.strip_prefix(r"\\?\")
            .unwrap_or(&raw)
            .replace('\\', "/")
            .into()
    }
}

fn ensure_absent(path: &Path) -> Result<(), CloneProblem> {
    match fs::symlink_metadata(path) {
        Ok(_) => Err(CloneProblem::DestinationExists),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(CloneProblem::DestinationUnavailable),
    }
}

#[cfg(windows)]
fn move_new(source: &Path, destination: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::MoveFileW;
    let wide = |path: &Path| {
        path.as_os_str()
            .encode_wide()
            .chain(Some(0))
            .collect::<Vec<_>>()
    };
    // MoveFileW fails atomically if another process has claimed the name.
    // Both buffers remain NUL-terminated and alive for the duration of the call.
    if unsafe { MoveFileW(wide(source).as_ptr(), wide(destination).as_ptr()) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Rename that fails atomically if another process has claimed the name.
#[cfg(unix)]
fn move_new(source: &Path, destination: &Path) -> io::Result<()> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let c = |path: &Path| CString::new(path.as_os_str().as_bytes()).map_err(io::Error::other);
    let (from, to) = (c(source)?, c(destination)?);
    // SAFETY: both strings are NUL-terminated and outlive the call.
    #[cfg(target_os = "macos")]
    let status = unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_EXCL) };
    #[cfg(not(target_os = "macos"))]
    let status = unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            from.as_ptr(),
            libc::AT_FDCWD,
            to.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    if status != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn git_problem(error: SyncError) -> CloneProblem {
    match error {
        SyncError::Authentication => CloneProblem::Authentication,
        SyncError::HostKeyVerification => CloneProblem::HostKey,
        SyncError::Transport => CloneProblem::Connection,
        SyncError::Timeout { .. } => CloneProblem::TimedOut,
        SyncError::PathTooLong => CloneProblem::PathTooLong,
        _ => CloneProblem::GitFailed,
    }
}

fn valid_name(name: &str) -> bool {
    let base = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    let device = matches!(
        base.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || base
        .strip_prefix("COM")
        .or_else(|| base.strip_prefix("LPT"))
        .is_some_and(|suffix| {
            matches!(
                suffix,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        });
    !device
        && !name.is_empty()
        && name == name.trim()
        && !name.ends_with('.')
        && name.encode_utf16().count() <= 255
        && !name.eq_ignore_ascii_case(".git")
        && !name.to_ascii_lowercase().starts_with(STAGING_PREFIX)
        && !name
            .chars()
            .any(|c| c.is_control() || "<>:\"/\\|?*".contains(c))
}

fn transport(remote: &str) -> Option<&'static str> {
    if remote.is_empty()
        || remote.len() > 8192
        || remote.starts_with('-')
        || remote
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || "\\?#".contains(c))
    {
        return None;
    }
    if remote.contains("://") {
        let (scheme, address) = remote.split_once("://")?;
        let url = Url::parse(remote).ok()?;
        let authority = address.split('/').next()?;
        let path = !url.path().trim_matches('/').is_empty();
        return match scheme {
            "https"
                if path && !authority.is_empty() && url.has_host() && !authority.contains('@') =>
            {
                Some("https")
            }
            "ssh"
                if path && !authority.is_empty() && url.has_host() && url.password().is_none() =>
            {
                Some("ssh")
            }
            "file" if address.starts_with('/') && url.to_file_path().is_ok() => Some("file"),
            _ => None,
        };
    }
    let (user_host, path) = remote.split_once(':')?;
    let (user, host) = user_host.rsplit_once('@').unwrap_or(("", user_host));
    // A drive path is not scp syntax. Restrict this shorthand to unambiguous
    // host names and require ssh:// for IPv6 literals.
    (!host.is_empty()
        && !host.starts_with('-')
        && (host.len() > 1 || user_host.contains('@'))
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b))
        && user
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b))
        && !user.starts_with('-')
        && !path.is_empty()
        && !path.starts_with(':'))
    .then_some("ssh")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ops::ControlFlow;

    fn remote(git: &Git, folder: &Path) -> String {
        let source = folder.join("remote with spaces.git");
        fs::create_dir(&source).unwrap();
        let run = |args: &[&str]| {
            let output = background_command(git.executable(), &source)
                .args(args)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
        };
        run(&["init", "--initial-branch=main", "--template="]);
        fs::write(source.join("README.md"), b"clone fixture\n").unwrap();
        run(&["add", "--", "README.md"]);
        run(&[
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.hooksPath=/dev/null",
            "commit",
            "-m",
            "Fixture",
        ]);
        Url::from_directory_path(source)
            .unwrap()
            .as_str()
            .trim_end_matches('/')
            .to_owned()
    }

    #[test]
    fn clones_into_a_long_windows_path_and_leaves_origin_configured() {
        let git = Git::detect().unwrap();
        let temp = tempfile::tempdir().unwrap();
        let remote = remote(&git, temp.path());
        let name = "checkout folder ".repeat(4) + "main";
        // Pad the parent so the checkout path is 240 characters, whatever the temp folder's length.
        let pad = 236 - (temp.path().as_os_str().len() + 1 + name.len() + 1);
        let parent = temp
            .path()
            .join("long parent with spaces ".repeat(10)[..pad].to_owned() + "root");
        fs::create_dir(&parent).unwrap();
        let path = git
            .clone_repository(&remote, &parent, &name, || {})
            .unwrap();
        #[cfg(windows)]
        assert!(git_path(&path).len() > 220);
        assert_eq!(
            fs::read_to_string(path.join("README.md")).unwrap().trim(),
            "clone fixture"
        );
        let output = background_command(git.executable(), &path)
            .args([
                "-c",
                "core.longpaths=true",
                "config",
                "--local",
                "--get",
                "remote.origin.url",
            ])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(String::from_utf8(output.stdout).unwrap().trim(), remote);
        crate::repositories::inspect(&path, |cwd, args| git.read(cwd, args)).unwrap();
        assert!(git.status(&path).unwrap().entries.is_empty());
        assert_eq!(fs::read_dir(parent).unwrap().count(), 1);
    }

    #[cfg(windows)]
    #[test]
    fn overlong_checkout_is_reported_before_creating_files() {
        let git = Git::detect().unwrap();
        let temp = tempfile::tempdir().unwrap();
        let name = "x".repeat(255);
        let error = git
            .clone_repository(
                "https://example.invalid/org/repo.git",
                temp.path(),
                &name,
                || panic!(),
            )
            .unwrap_err();
        assert_eq!(error.problem, CloneProblem::PathTooLong);
        assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 0);
    }

    #[test]
    fn destination_race_keeps_both_folders_and_hides_staging_from_discovery() {
        let git = Git::detect().unwrap();
        let temp = tempfile::tempdir().unwrap();
        let remote = remote(&git, temp.path());
        let parent = temp.path().join("downloads");
        fs::create_dir(&parent).unwrap();
        let destination = parent.join("same-name");
        let error = git
            .clone_repository(&remote, &parent, "same-name", || {
                fs::create_dir(&destination).unwrap();
            })
            .unwrap_err();
        assert_eq!(error.problem, CloneProblem::DestinationExists);
        assert!(error.downloaded);
        assert_eq!(fs::read_dir(&destination).unwrap().count(), 0);
        let saved = error.remaining.unwrap();
        assert!(saved.join("checkout").join("README.md").is_file());
        assert_eq!(
            git.clone_repository(&remote, &parent, "same-name", || panic!())
                .unwrap_err()
                .problem,
            CloneProblem::DestinationExists
        );
        let mut discovered = Vec::new();
        crate::discovery::scan(&parent, |event| {
            if let crate::discovery::DiscoveryEvent::Candidate { path, .. } = event {
                discovered.push(path);
            }
            ControlFlow::Continue(())
        });
        assert!(discovered.is_empty());
    }

    #[test]
    fn failed_remote_never_creates_final_destination() {
        let git = Git::detect().unwrap();
        let temp = tempfile::tempdir().unwrap();
        let remote = Url::from_directory_path(temp.path().join("missing.git")).unwrap();
        let error = git
            .clone_repository(remote.as_str(), temp.path(), "local", || panic!())
            .unwrap_err();
        assert!(!error.downloaded);
        assert!(!temp.path().join("local").exists());
    }

    #[test]
    fn allows_supported_transport_and_rejects_credentials_helpers_and_path_traversal() {
        assert_eq!(transport("https://example.com/org/repo.git"), Some("https"));
        assert_eq!(
            transport("ssh://git@example.com:2222/org/repo.git"),
            Some("ssh")
        );
        assert_eq!(transport("git@example.com:org/repo.git"), Some("ssh"));
        for remote in [
            "https://user:secret@example.com/r",
            "https://example.com/r?token=secret",
            "ssh://git:secret@example.com/r",
            "ext::anything",
            r"C:\repo",
            "https:///host/r",
        ] {
            assert_eq!(transport(remote), None, "{remote}");
        }
        for name in [
            "..",
            "nested/folder",
            r"nested\folder",
            "repo:stream",
            "LPT¹.git",
            ".git",
            "repo.",
            "repo ",
            ".IGC-CLONE-old",
        ] {
            assert!(!valid_name(name), "{name}");
        }
        assert!(valid_name("A repository (local)"));
    }
}
