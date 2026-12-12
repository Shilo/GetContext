//! Keep ordinary writers out while checking contents. No path is opened
//! through a reparse point. Pin each ancestor before opening the next one.
use super::*;
use crate::artifact_removal::{
    DIRECTORY_ACCESS, FileIdentity, StopReason, field, open_native, query_buffer, wide_name,
};
use std::collections::BTreeSet;
use std::ffi::OsString;
use std::mem::offset_of;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use windows_sys::Wdk::Storage::FileSystem::{
    FILE_DIRECTORY_FILE, FILE_NON_DIRECTORY_FILE, FileStreamInformation, NtQueryInformationFile,
};
use windows_sys::Win32::Foundation::ERROR_NO_MORE_FILES;
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::System::IO::IO_STATUS_BLOCK;

#[derive(Debug, Clone, Eq, PartialEq)]
pub(super) struct Stamp {
    pub id: FileIdentity,
    pub dir: bool,
    pub modified: SystemTime,
    pub bytes: u64,
}

const UNSAFE: &str =
    "A file is in use, linked, unreadable or has extra NTFS data. Keep this checkout.";
const PATH: &str =
    "Check the checkout path. Cleanup needs an exact local NTFS path without links or junctions.";

pub(super) fn normalize(p: &Path) -> Result<PathBuf> {
    let s = p.to_str().ok_or(PATH)?.replace('/', "\\");
    let s = s.strip_prefix(r"\\?\").unwrap_or(&s);
    let path = PathBuf::from(s);
    let normalized = path.components().collect::<PathBuf>();
    let valid = path.components().skip(2).all(|part| {
        let std::path::Component::Normal(name) = part else {
            return false;
        };
        name.to_str()
            .is_some_and(|n| !n.ends_with([' ', '.']) && !n.contains([':', '~']))
    });
    if !path.is_absolute()
        || s.as_bytes().get(1) != Some(&b':')
        || normalized.as_os_str() != path.as_os_str()
        || !valid
    {
        return Err(PATH.into());
    }
    Ok(path)
}

fn open(path: &Path, dir: bool) -> Result<File> {
    let file = File::options()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
        .open(path)
        .map_err(|_| UNSAFE)?;
    let m = file.metadata().map_err(|_| UNSAFE)?;
    if m.file_attributes() & (FILE_ATTRIBUTE_REPARSE_POINT | FILE_ATTRIBUTE_OFFLINE) != 0
        || m.is_dir() != dir
    {
        return Err(PATH.into());
    }
    Ok(file)
}

pub(super) fn pin(path: &Path, held: &mut Vec<File>) -> Result<FileIdentity> {
    let mut current = PathBuf::new();
    for part in path.components() {
        current.push(part);
        if !current.is_absolute() {
            continue;
        }
        let file = open(&current, true)?;
        if current.parent().is_none() {
            let mut fs = [0u16; 16];
            let mut guid = [0u16; 64];
            // Require the root of a local volume. A mapped network drive
            // has no volume GUID path and SUBST includes extra components.
            // SAFETY: live handle and a writable buffer of the given length.
            let length = unsafe {
                GetFinalPathNameByHandleW(
                    file.as_raw_handle(),
                    guid.as_mut_ptr(),
                    guid.len() as u32,
                    VOLUME_NAME_GUID,
                )
            };
            if length != 49
                || !String::from_utf16_lossy(&guid[..49]).starts_with(r"\\?\Volume{")
                || guid[48] != b'\\' as u16
            {
                return Err(PATH.into());
            }
            // SAFETY: The file is open and the only output is this UTF-16 buffer.
            let ok = unsafe {
                GetVolumeInformationByHandleW(
                    file.as_raw_handle(),
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    fs.as_mut_ptr(),
                    fs.len() as u32,
                )
            };
            if ok == 0 || !fs.starts_with(&[78, 84, 70, 83, 0]) {
                return Err(PATH.into());
            }
        }
        held.push(file);
    }
    if normalize(&fs::canonicalize(path).map_err(|_| PATH)?)? != path {
        return Err(PATH.into());
    }
    identity(held.last().ok_or(PATH)?)
}

fn identity(file: &File) -> Result<FileIdentity> {
    let mut info = FILE_ID_INFO::default();
    // SAFETY: the class, output struct and byte length agree.
    if unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            FileIdInfo,
            (&raw mut info).cast(),
            size_of_val(&info) as u32,
        )
    } == 0
    {
        return Err(UNSAFE.into());
    }
    Ok(FileIdentity {
        volume_serial: info.VolumeSerialNumber,
        file_id: info.FileId.Identifier,
    })
}

fn validate_data(file: &File, dir: bool) -> Result<()> {
    let mut standard = FILE_STANDARD_INFO::default();
    // SAFETY: same typed query contract as FileIdInfo.
    if unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            FileStandardInfo,
            (&raw mut standard).cast(),
            size_of_val(&standard) as u32,
        )
    } == 0
        || standard.DeletePending
        || (!dir && standard.NumberOfLinks != 1)
    {
        return Err(UNSAFE.into());
    }
    if !crate::artifact_removal::no_extended_attributes(file) {
        return Err(UNSAFE.into());
    }
    {
        let mut io = IO_STATUS_BLOCK::default();
        let mut data = [0u64; 64];
        // SAFETY: synchronous File, aligned initialized buffer, exact capacity.
        let status = unsafe {
            NtQueryInformationFile(
                file.as_raw_handle(),
                &mut io,
                data.as_mut_ptr().cast(),
                size_of_val(&data) as u32,
                FileStreamInformation,
            )
        };
        if status != 0 {
            return Err(UNSAFE.into());
        }
        if dir {
            if io.Information != 0 {
                return Err(UNSAFE.into());
            }
        } else {
            // FILE_STREAM_INFORMATION: exactly one unnamed ::$DATA stream.
            if io.Information < 38
                || data[0] != (14u64 << 32)
                || data[1] != standard.EndOfFile as u64
                || data[3] != u64::from_le_bytes(*b":\0:\0$\0D\0")
                || data[4] & 0xffff_ffff_ffff != u64::from_le_bytes(*b"A\0T\0A\0\0\0")
            {
                return Err(UNSAFE.into());
            }
        }
    }
    Ok(())
}

pub(super) fn checked(path: &Path, dir: bool) -> Result<(File, Stamp)> {
    let file = open(path, dir)?;
    let stamp = stamp(&file, dir)?;
    Ok((file, stamp))
}

pub(super) fn stamp(file: &File, dir: bool) -> Result<Stamp> {
    validate_data(file, dir)?;
    let m = file.metadata().map_err(|_| UNSAFE)?;
    if m.is_dir() != dir
        || m.file_attributes() & (FILE_ATTRIBUTE_REPARSE_POINT | FILE_ATTRIBUTE_OFFLINE) != 0
        || m.file_attributes() & FILE_ATTRIBUTE_READONLY != 0 && !dir
    {
        return Err(UNSAFE.into());
    }
    Ok(Stamp {
        id: identity(file)?,
        dir,
        modified: m.modified().map_err(|_| UNSAFE)?,
        bytes: m.len(),
    })
}

// Parent pinned, one component only, OPEN_REPARSE_POINT. Opening an entry
// never marks it for deletion. An exact proof must still match the handle.
pub(super) fn exclusive(parent: &File, path: &Path, dir: bool) -> Result<File> {
    let (access, options) = if dir {
        (DIRECTORY_ACCESS, FILE_DIRECTORY_FILE)
    } else {
        (
            FILE_READ_ATTRIBUTES | FILE_READ_DATA,
            FILE_NON_DIRECTORY_FILE,
        )
    };
    open_native(
        Some(parent),
        path.file_name().ok_or(PATH)?,
        access | DELETE,
        0,
        options,
    )
    .map_err(|_| UNSAFE.into())
}

// A second path-based listing would conflict with the exclusive directory
// handle. Compare the names from the handle itself, stopping at any extra.
pub(super) fn listing(dir: &File, expected: &BTreeSet<OsString>) -> Result<()> {
    let mut buffer = [0u64; 1024];
    let mut class = FileFullDirectoryRestartInfo;
    let mut seen = BTreeSet::new();
    loop {
        match query_buffer(dir, class, &mut buffer) {
            Ok(()) => (),
            Err(StopReason::Io { error, .. })
                if error.raw_os_error() == Some(ERROR_NO_MORE_FILES as i32) =>
            {
                break;
            }
            _ => return Err(UNSAFE.into()),
        }
        class = FileFullDirectoryInfo;
        // SAFETY: initialized storage, borrowed only until the next query.
        let mut data = unsafe {
            std::slice::from_raw_parts(buffer.as_ptr().cast::<u8>(), size_of_val(&buffer))
        };
        loop {
            if data.len() < size_of::<FILE_FULL_DIR_INFO>() {
                return Err(UNSAFE.into());
            }
            let name = wide_name(
                data,
                offset_of!(FILE_FULL_DIR_INFO, FileName),
                field(data, offset_of!(FILE_FULL_DIR_INFO, FileNameLength)) as usize,
            )
            .map_err(|_| UNSAFE)?;
            if name != "." && name != ".." && (!expected.contains(&name) || !seen.insert(name)) {
                return Err(CHANGED.into());
            }
            let next = field(data, offset_of!(FILE_FULL_DIR_INFO, NextEntryOffset)) as usize;
            if next == 0 {
                break;
            }
            data = data.get(next..).ok_or(UNSAFE)?;
        }
    }
    if &seen != expected {
        return Err(CHANGED.into());
    }
    Ok(())
}

pub(super) fn dispose(file: File, expected: &Stamp) -> Result<()> {
    // Check streams and link count again after hashing the unnamed stream.
    let current = stamp(&file, expected.dir)?;
    if current.id != expected.id || (!expected.dir && &current != expected) {
        return Err(CHANGED.into());
    }
    let disposition = FILE_DISPOSITION_INFO { DeleteFile: true };
    // SAFETY: exact typed input and size. NTFS itself rejects a directory
    // with remaining children, including arrivals after the last listing.
    if unsafe {
        SetFileInformationByHandle(
            file.as_raw_handle(),
            FileDispositionInfo,
            (&raw const disposition).cast(),
            size_of_val(&disposition) as u32,
        )
    } == 0
    {
        return Err("Windows refused to remove a verified entry.".into());
    }
    Ok(())
}
