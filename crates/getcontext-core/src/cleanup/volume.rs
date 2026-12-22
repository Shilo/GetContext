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

#[cfg(not(windows))]
pub fn local(path: &Path) -> bool {
    path.is_absolute()
}

/// Network shares, mapped network drives and WSL folders. Removable drives are
/// neither remote nor `local`.
#[cfg(windows)]
pub fn remote(path: &Path) -> bool {
    use std::path::{Component, Prefix};
    use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
    use windows_sys::Win32::System::WindowsProgramming::DRIVE_REMOTE;
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return false;
    };
    match prefix.kind() {
        Prefix::UNC(..) | Prefix::VerbatimUNC(..) => true,
        Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
            let root = [letter as u16, b':' as u16, b'\\' as u16, 0];
            // SAFETY: NUL-terminated drive root, alive through the call.
            unsafe { GetDriveTypeW(root.as_ptr()) == DRIVE_REMOTE }
        }
        _ => false,
    }
}

#[cfg(not(windows))]
pub fn remote(_: &Path) -> bool {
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

#[cfg(not(windows))]
pub fn capacity(_: &Path) -> Option<Capacity> {
    None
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
    assert!(local(&here) && !remote(&here));
    for share in [
        r"\\server\share\repo",
        r"\\?\UNC\server\share",
        r"\\wsl.localhost\Ubuntu\home\me\repo",
        r"\\wsl$\Ubuntu\home",
    ] {
        assert!(remote(Path::new(share)), "{share}");
    }
    assert!(!remote(Path::new(r"\\.\device")) && !remote(Path::new("relative")));
    let space = capacity(&here).unwrap();
    assert!(space.total > 0 && space.available <= space.total);
}
