//! One cheap capacity reading per local drive, independent of file lengths.
use serde::Serialize;
use std::path::Path;

#[derive(Serialize)]
pub struct Capacity {
    pub drive: String,
    pub available: u64,
    pub total: u64,
}

#[cfg(windows)]
fn fixed_drive(path: &Path) -> Option<(u8, [u16; 4])> {
    use std::path::{Component, Prefix};
    use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
    use windows_sys::Win32::System::WindowsProgramming::DRIVE_FIXED;
    let Component::Prefix(prefix) = path.components().next()? else {
        return None;
    };
    let (Prefix::Disk(letter) | Prefix::VerbatimDisk(letter)) = prefix.kind() else {
        return None;
    };
    let root = [letter as u16, b':' as u16, b'\\' as u16, 0];
    // SAFETY: NUL-terminated drive root, alive through the call.
    (unsafe { GetDriveTypeW(root.as_ptr()) } == DRIVE_FIXED).then_some((letter, root))
}

/// Reject UNC, device, mapped and offline roots before a Windows cleanup
/// walk. A missing drive is not evidence for pruning its registration.
#[cfg(windows)]
pub fn local(path: &Path) -> bool {
    path.is_absolute() && fixed_drive(path).is_some()
}

/// Reject network and user-space (FUSE) file systems before a cleanup walk,
/// as Windows rejects every drive that is not fixed. A path that does not
/// exist yet is judged by the nearest folder above it that does.
#[cfg(unix)]
pub fn local(path: &Path) -> bool {
    path.is_absolute()
        && path
            .ancestors()
            .find_map(|folder| unix::statfs(folder).ok())
            .is_some_and(|stats| unix::local_file_system(&stats))
}

#[cfg(not(any(windows, unix)))]
pub fn local(_: &Path) -> bool {
    false
}

#[cfg(windows)]
pub fn capacity(path: &Path) -> Option<Capacity> {
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let (letter, root) = fixed_drive(path)?;
    let (mut available, mut total) = (0, 0);
    // SAFETY: null-terminated local drive root and distinct live u64 outputs.
    if unsafe {
        GetDiskFreeSpaceExW(
            root.as_ptr(),
            &mut available,
            &mut total,
            std::ptr::null_mut(),
        )
    } == 0
        || total == 0
        || available > total
    {
        return None;
    }
    Some(Capacity {
        drive: format!("{}:", letter as char),
        available,
        total,
    })
}

/// The free and total space of the file system holding `path`, named by
/// its mount point.
#[cfg(unix)]
pub fn capacity(path: &Path) -> Option<Capacity> {
    if !local(path) {
        return None;
    }
    let stats = unix::statfs(path).ok()?;
    // Linux counts blocks in fragments; macOS in its fundamental block size.
    #[cfg(target_os = "linux")]
    let block = stats.f_frsize as u64;
    #[cfg(not(target_os = "linux"))]
    let block = stats.f_bsize as u64;
    let total = (stats.f_blocks as u64).checked_mul(block)?;
    let available = (stats.f_bavail as u64).checked_mul(block)?;
    (total > 0 && available <= total).then(|| Capacity {
        drive: unix::mount_point(path).to_string_lossy().into_owned(),
        available,
        total,
    })
}

#[cfg(not(any(windows, unix)))]
pub fn capacity(_: &Path) -> Option<Capacity> {
    None
}

#[cfg(unix)]
mod unix {
    use std::ffi::CString;
    use std::io;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::MetadataExt;
    use std::path::{Path, PathBuf};

    pub(super) fn statfs(path: &Path) -> io::Result<libc::statfs> {
        let path = CString::new(path.as_os_str().as_bytes()).map_err(io::Error::other)?;
        let mut stats = std::mem::MaybeUninit::<libc::statfs>::uninit();
        // SAFETY: a NUL-terminated path and a buffer the call fills on success.
        if unsafe { libc::statfs(path.as_ptr(), stats.as_mut_ptr()) } != 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: statfs succeeded, so it initialized the buffer.
        Ok(unsafe { stats.assume_init() })
    }

    /// macOS marks local volumes itself.
    #[cfg(target_os = "macos")]
    pub(super) fn local_file_system(stats: &libc::statfs) -> bool {
        stats.f_flags & libc::MNT_LOCAL as u32 != 0
    }

    /// Linux names the file system type; refuse the network and FUSE ones.
    #[cfg(not(target_os = "macos"))]
    pub(super) fn local_file_system(stats: &libc::statfs) -> bool {
        const REMOTE: [i64; 10] = [
            0x6969,      // NFS
            0x517B,      // SMB
            0xFF53_4D42, // CIFS
            0xFE53_4D42, // SMB2
            0x564C,      // NCP
            0x5346_414F, // AFS
            0x7375_7245, // Coda
            0x0102_1997, // 9P, including WSL's Windows drives
            0x00C3_6400, // Ceph
            0x6573_5546, // FUSE: sshfs, rclone and other user-space mounts
        ];
        #[allow(clippy::unnecessary_cast)]
        let kind = stats.f_type as i64;
        !REMOTE.contains(&kind)
    }

    /// The top folder of the file system that holds `path`.
    pub(super) fn mount_point(path: &Path) -> PathBuf {
        let device = |folder: &Path| folder.metadata().ok().map(|meta| meta.dev());
        let mut top = path.to_path_buf();
        let Some(own) = device(path) else { return top };
        for folder in path.ancestors().skip(1) {
            if device(folder) != Some(own) {
                break;
            }
            top = folder.to_path_buf();
        }
        top
    }
}

#[cfg(all(unix, test))]
#[test]
fn local_unix_folders_report_their_space() {
    let temp = tempfile::tempdir().unwrap();
    assert!(local(temp.path()));
    // Judged by the nearest existing folder.
    assert!(local(&temp.path().join("not-yet").join("deeper")));
    assert!(!local(Path::new("relative/path")));
    let space = capacity(temp.path()).unwrap();
    assert!(space.total > 0 && space.available <= space.total);
    assert!(temp.path().starts_with(&space.drive));
}

#[cfg(all(windows, test))]
#[test]
fn only_fixed_local_absolute_paths_are_offered() {
    for example in [
        r"\\server\share\repo",
        r"\\?\UNC\server\share",
        r"\\.\device",
        "relative",
        "C:folder",
    ] {
        assert!(!local(Path::new(example)));
    }
    let here = std::env::temp_dir();
    assert!(local(&here));
    let space = capacity(&here).unwrap();
    assert!(space.total > 0 && space.available <= space.total);
}
