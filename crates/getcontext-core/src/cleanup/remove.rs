//! File-only removal for a caller-proven, complete artifact tree on local NTFS.

use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{OsStr, OsString, c_void};
use std::fs::File;
use std::io::{self, Read};
use std::mem::{offset_of, size_of};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::path::{Component, Path, PathBuf, Prefix};
use std::ptr::{null, null_mut};
use windows_sys::Wdk::Foundation::OBJECT_ATTRIBUTES;
use windows_sys::Wdk::Storage::FileSystem::{
    FILE_DIRECTORY_FILE, FILE_NON_DIRECTORY_FILE, FILE_OPEN, FILE_OPEN_REPARSE_POINT,
    FILE_SYNCHRONOUS_IO_NONALERT, FileEaInformation, FileStreamInformation, NtCreateFile,
    NtQueryInformationFile,
};
use windows_sys::Win32::Foundation::{
    ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_FILES, HANDLE, OBJ_CASE_INSENSITIVE, RtlNtStatusToDosError,
    STATUS_DELETE_PENDING, UNICODE_STRING,
};
use windows_sys::Win32::Storage::FileSystem::{
    DELETE, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_TAG_INFO,
    FILE_DISPOSITION_INFO, FILE_FULL_DIR_INFO, FILE_ID_INFO, FILE_INFO_BY_HANDLE_CLASS,
    FILE_LIST_DIRECTORY, FILE_READ_ATTRIBUTES, FILE_READ_DATA, FILE_SHARE_DELETE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, FILE_STANDARD_INFO, FILE_STREAM_INFO, FILE_TRAVERSE, FileAttributeTagInfo,
    FileDispositionInfo, FileFullDirectoryInfo, FileFullDirectoryRestartInfo, FileIdInfo,
    FileStandardInfo, FileStreamInfo, GetFileInformationByHandleEx, GetFinalPathNameByHandleW,
    GetVolumeInformationByHandleW, SYNCHRONIZE, SetFileInformationByHandle, VOLUME_NAME_GUID,
};
use windows_sys::Win32::System::IO::IO_STATUS_BLOCK;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FileIdentity {
    pub volume_serial: u64,
    pub file_id: [u8; 16],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ArtifactFile {
    pub identity: FileIdentity,
    pub logical_bytes: u64,
    pub sha256: [u8; 32],
}

/// The caller must independently establish that every listed file is rebuildable
/// and that the evidence belongs to the approved artifact root. This API does
/// not create evidence from current contents or infer trust from Git ignores.
/// All descendants, including empty directories, must be listed by exact name.
/// Use an exact, drive-letter path for the root and backslash-separated
/// relative paths for its descendants.
pub struct TrustedArtifactManifest {
    pub root: PathBuf,
    pub root_identity: FileIdentity,
    pub directories: BTreeMap<PathBuf, FileIdentity>,
    pub files: BTreeMap<PathBuf, ArtifactFile>,
}

#[derive(Debug, Default)]
pub struct RemovalOutcome {
    /// Relative names whose original directory entries were confirmed gone.
    pub removed: Vec<PathBuf>,
    /// The operation stops at the first failure. All later files are untouched.
    pub stopped: Option<RemovalStop>,
}

#[derive(Debug)]
pub struct RemovalStop {
    /// Relative to the artifact root, except for errors opening the root or its ancestors.
    pub path: PathBuf,
    pub reason: StopReason,
    /// The disposition succeeded but the original entry could not be confirmed gone.
    pub disposition_accepted: bool,
}

#[derive(Debug)]
pub enum StopReason {
    InvalidManifest,
    UnsupportedVolume,
    ReparsePoint,
    UnexpectedType,
    UnexpectedEntry,
    MissingEntry,
    IdentityChanged,
    ContentsChanged,
    MultipleLinks,
    AlternateData,
    DeletePending,
    EntryStillPresent,
    Io {
        operation: &'static str,
        error: io::Error,
    },
}

pub(crate) type Checked<T> = Result<T, StopReason>;

impl RemovalStop {
    fn at(path: &Path, reason: StopReason) -> Self {
        Self {
            path: path.to_owned(),
            reason,
            disposition_accepted: false,
        }
    }
}

struct Staged {
    // The drive root and each ancestor above the artifact directory stay open.
    _ancestors: Vec<File>,
    root_name: OsString,
    directories: BTreeMap<PathBuf, File>,
    files: BTreeMap<PathBuf, File>,
    children: BTreeMap<PathBuf, BTreeSet<OsString>>,
}

pub(crate) const DIRECTORY_ACCESS: u32 = FILE_LIST_DIRECTORY | FILE_TRAVERSE | FILE_READ_ATTRIBUTES;

/// Removes only the verified file entries. Every directory survives.
///
/// The caller needs independent control over concurrent named-stream and
/// extended-attribute writers. NTFS sharing applies per stream and the
/// last verification and disposition are separate calls. New directory
/// entries after the final inventory are outside the deletion handle set.
pub fn remove_trusted_artifacts(manifest: &TrustedArtifactManifest) -> RemovalOutcome {
    remove(manifest, || {})
}

fn remove(
    manifest: &TrustedArtifactManifest,
    before_revalidation: impl FnOnce(),
) -> RemovalOutcome {
    let mut outcome = RemovalOutcome::default();
    let staged = stage(manifest).and_then(|staged| {
        before_revalidation();
        staged.revalidate(manifest)?;
        Ok(staged)
    });
    let Staged {
        _ancestors,
        directories,
        files,
        ..
    } = match staged {
        Ok(staged) => staged,
        Err(stop) => {
            outcome.stopped = Some(stop);
            return outcome;
        }
    };
    for (path, file) in files {
        let evidence = &manifest.files[&path];
        let parent = &directories[path.parent().unwrap()];
        let name = path.file_name().unwrap();
        let result = verify_binding(parent, name, evidence.identity)
            .and_then(|()| verify_file(&file, evidence))
            .and_then(|()| set_disposition(&file));
        if let Err(reason) = result {
            outcome.stopped = Some(RemovalStop::at(&path, reason));
            break;
        }
        drop(file);
        match confirm_gone(parent, name, evidence.identity) {
            Ok(()) => outcome.removed.push(path),
            Err(reason) => {
                let mut stop = RemovalStop::at(&path, reason);
                stop.disposition_accepted = true;
                outcome.stopped = Some(stop);
                break;
            }
        }
    }
    outcome
}

fn stage(manifest: &TrustedArtifactManifest) -> Result<Staged, RemovalStop> {
    // Validate all manifest paths before opening any file with DELETE access.
    let mut children = BTreeMap::from([(PathBuf::new(), BTreeSet::new())]);
    for path in manifest.directories.keys() {
        children.insert(path.clone(), BTreeSet::new());
    }
    for path in manifest.directories.keys().chain(manifest.files.keys()) {
        if !valid_relative(path) {
            return Err(RemovalStop::at(path, StopReason::InvalidManifest));
        }
        let parent = children
            .get_mut(path.parent().unwrap())
            .ok_or_else(|| RemovalStop::at(path, StopReason::InvalidManifest))?;
        if !parent.insert(path.file_name().unwrap().to_owned()) {
            return Err(RemovalStop::at(path, StopReason::InvalidManifest));
        }
    }
    let (ancestors, root, root_name) = open_root(manifest)?;
    let mut directories = BTreeMap::from([(PathBuf::new(), root)]);
    // Component ordering puts a directory before its descendants.
    for (path, expected) in &manifest.directories {
        let file = open_entry(&directories[path.parent().unwrap()], path, true)
            .and_then(|file| {
                verify_directory(&file, *expected)?;
                Ok(file)
            })
            .map_err(|reason| RemovalStop::at(path, reason))?;
        directories.insert(path.clone(), file);
    }
    let mut files = BTreeMap::new();
    for path in manifest.files.keys() {
        let file = open_entry(&directories[path.parent().unwrap()], path, false)
            .map_err(|reason| RemovalStop::at(path, reason))?;
        files.insert(path.clone(), file);
    }
    Ok(Staged {
        _ancestors: ancestors,
        root_name,
        directories,
        files,
        children,
    })
}

impl Staged {
    fn revalidate(&self, manifest: &TrustedArtifactManifest) -> Result<(), RemovalStop> {
        for (path, file) in &self.files {
            let evidence = &manifest.files[path];
            verify_file(file, evidence)
                .and_then(|()| verify_digest(file, evidence))
                .map_err(|reason| RemovalStop::at(path, reason))?;
        }
        for (path, file) in &self.directories {
            let expected = if path.as_os_str().is_empty() {
                manifest.root_identity
            } else {
                manifest.directories[path]
            };
            verify_directory(file, expected).map_err(|reason| RemovalStop::at(path, reason))?;
            if let (Some(parent), Some(name)) = (path.parent(), path.file_name()) {
                verify_binding(&self.directories[parent], name, expected)
                    .map_err(|reason| RemovalStop::at(path, reason))?;
            }
            check_listing(file, path, &self.children[path])?;
        }
        for file in &self._ancestors {
            verify_type(file, true).map_err(|reason| RemovalStop::at(&manifest.root, reason))?;
        }
        let current_name = final_name(&self.directories[Path::new("")])
            .map_err(|reason| RemovalStop::at(&manifest.root, reason))?;
        if current_name != self.root_name {
            return Err(RemovalStop::at(&manifest.root, StopReason::IdentityChanged));
        }
        Ok(())
    }
}

fn valid_relative(path: &Path) -> bool {
    !path.as_os_str().is_empty()
        && path
            .components()
            .all(|part| matches!(part, Component::Normal(name) if valid_name(name)))
        && path.components().collect::<PathBuf>().as_os_str() == path.as_os_str()
}

fn valid_name(name: &OsStr) -> bool {
    let units: Vec<_> = name.encode_wide().collect();
    !name.eq_ignore_ascii_case(".git")
        && !units.is_empty()
        && units.len() <= 255
        && !matches!(units.last(), Some(32 | 46))
        && !units.iter().any(|&unit| {
            unit < 32 || matches!(unit, 34 | 42 | 47 | 58 | 60 | 62 | 63 | 92 | 124 | 126)
        })
}

fn open_root(
    manifest: &TrustedArtifactManifest,
) -> Result<(Vec<File>, File, OsString), RemovalStop> {
    let path = &manifest.root;
    let mut components = path.components();
    let Some(Component::Prefix(prefix)) = components.next() else {
        return Err(RemovalStop::at(path, StopReason::InvalidManifest));
    };
    let Prefix::Disk(drive) = prefix.kind() else {
        return Err(RemovalStop::at(path, StopReason::InvalidManifest));
    };
    if components.next() != Some(Component::RootDir) {
        return Err(RemovalStop::at(path, StopReason::InvalidManifest));
    }
    let mut current = PathBuf::from(format!("{}:\\", char::from(drive)));
    let mut parts = Vec::new();
    for part in components {
        let Component::Normal(name) = part else {
            return Err(RemovalStop::at(path, StopReason::InvalidManifest));
        };
        if !valid_name(name) {
            return Err(RemovalStop::at(path, StopReason::InvalidManifest));
        }
        current.push(name);
        parts.push(name);
    }
    if parts.is_empty() || current.as_os_str() != path.as_os_str() {
        return Err(RemovalStop::at(path, StopReason::InvalidManifest));
    }

    let native_root = OsString::from(format!(r"\??\{}:\", char::from(drive)));
    let mut current = PathBuf::from(format!("{}:\\", char::from(drive)));
    let (root, mut name) = open_native(
        None,
        &native_root,
        DIRECTORY_ACCESS,
        FILE_SHARE_READ,
        FILE_DIRECTORY_FILE,
    )
    .and_then(|file| {
        verify_type(&file, true)?;
        let name = verify_volume(&file)?;
        Ok((file, PathBuf::from(name)))
    })
    .map_err(|reason| RemovalStop::at(&current, reason))?;
    let mut ancestors = vec![root];
    for part in parts {
        current.push(part);
        name.push(part);
        let child = open_entry(ancestors.last().unwrap(), Path::new(part), true)
            .and_then(|file| {
                verify_type(&file, true)?;
                Ok(file)
            })
            .map_err(|reason| RemovalStop::at(&current, reason))?;
        ancestors.push(child);
    }
    let root = ancestors.pop().unwrap();
    verify_directory(&root, manifest.root_identity)
        .map_err(|reason| RemovalStop::at(path, reason))?;
    let actual_name = final_name(&root).map_err(|reason| RemovalStop::at(path, reason))?;
    if actual_name != name.as_os_str() {
        return Err(RemovalStop::at(path, StopReason::IdentityChanged));
    }
    Ok((ancestors, root, actual_name))
}

fn open_entry(parent: &File, path: &Path, directory: bool) -> Checked<File> {
    let (access, share, options) = if directory {
        (DIRECTORY_ACCESS, FILE_SHARE_READ, FILE_DIRECTORY_FILE)
    } else {
        (
            FILE_READ_DATA | FILE_READ_ATTRIBUTES | DELETE,
            0,
            FILE_NON_DIRECTORY_FILE,
        )
    };
    open_native(
        Some(parent),
        path.file_name().unwrap(),
        access,
        share,
        options,
    )
}

pub(crate) fn open_native(
    parent: Option<&File>,
    name: &OsStr,
    access: u32,
    share: u32,
    options: u32,
) -> Checked<File> {
    let mut name: Vec<_> = name.encode_wide().collect();
    let length = u16::try_from(name.len() * 2).map_err(|_| StopReason::InvalidManifest)?;
    let mut name = UNICODE_STRING {
        Length: length,
        MaximumLength: length,
        Buffer: name.as_mut_ptr(),
    };
    let attributes = OBJECT_ATTRIBUTES {
        Length: size_of::<OBJECT_ATTRIBUTES>() as u32,
        RootDirectory: parent.map_or(null_mut(), AsRawHandle::as_raw_handle),
        ObjectName: &mut name,
        Attributes: OBJ_CASE_INSENSITIVE,
        SecurityDescriptor: null(),
        SecurityQualityOfService: null(),
    };
    let mut handle: HANDLE = null_mut();
    let mut status_block = IO_STATUS_BLOCK::default();
    // Relative opens contain a single validated component. The kernel resolves
    // it against the pinned parent, and OPEN_REPARSE_POINT opens only the entry.
    let status = unsafe {
        NtCreateFile(
            &mut handle,
            access | SYNCHRONIZE,
            &attributes,
            &mut status_block,
            null(),
            0,
            share,
            FILE_OPEN,
            options | FILE_OPEN_REPARSE_POINT | FILE_SYNCHRONOUS_IO_NONALERT,
            null(),
            0,
        )
    };
    if status == STATUS_DELETE_PENDING {
        return Err(StopReason::DeletePending);
    }
    if status < 0 {
        let code = unsafe { RtlNtStatusToDosError(status) };
        return Err(io_error(
            "open entry",
            io::Error::from_raw_os_error(code as i32),
        ));
    }
    // NtCreateFile succeeded and ownership of the handle transfers to File.
    Ok(unsafe { File::from_raw_handle(handle) })
}

pub(crate) fn verify_volume(file: &File) -> Checked<OsString> {
    let handle = file.as_raw_handle();
    let mut filesystem = [0_u16; 32];
    let success = unsafe {
        GetVolumeInformationByHandleW(
            handle,
            null_mut(),
            0,
            null_mut(),
            null_mut(),
            null_mut(),
            filesystem.as_mut_ptr(),
            filesystem.len() as u32,
        )
    };
    if success == 0 {
        return Err(last_error("query filesystem"));
    }
    if !filesystem.starts_with(&[b'N' as u16, b'T' as u16, b'F' as u16, b'S' as u16, 0]) {
        return Err(StopReason::UnsupportedVolume);
    }

    // A normalized GUID path exists for local volumes. Require the drive
    // handle to name the volume root, including when a drive is substituted.
    let name = final_name(file)?;
    let spelling = name.to_string_lossy();
    if spelling.len() != 49 || !spelling.starts_with(r"\\?\Volume{") || !spelling.ends_with(r"}\") {
        return Err(StopReason::UnsupportedVolume);
    }
    Ok(name)
}

pub(crate) fn final_name(file: &File) -> Checked<OsString> {
    let mut buffer = vec![0_u16; 512];
    loop {
        let length = unsafe {
            GetFinalPathNameByHandleW(
                file.as_raw_handle(),
                buffer.as_mut_ptr(),
                buffer.len() as u32,
                VOLUME_NAME_GUID,
            )
        } as usize;
        if length == 0 {
            return Err(last_error("resolve local NTFS name"));
        }
        if length < buffer.len() {
            return Ok(OsString::from_wide(&buffer[..length]));
        }
        buffer.resize(length + 1, 0);
    }
}

macro_rules! query {
    ($file:expr, $class:expr, $ty:ty) => {{
        let mut info = <$ty>::default();
        let ok = unsafe {
            GetFileInformationByHandleEx(
                $file.as_raw_handle(),
                $class,
                (&mut info as *mut $ty).cast(),
                size_of::<$ty>() as u32,
            )
        };
        if ok == 0 {
            Err(last_error(stringify!($class)))
        } else {
            Ok(info)
        }
    }};
}

pub(crate) fn identity(file: &File) -> Checked<FileIdentity> {
    let info = query!(file, FileIdInfo, FILE_ID_INFO)?;
    Ok(FileIdentity {
        volume_serial: info.VolumeSerialNumber,
        file_id: info.FileId.Identifier,
    })
}

pub(crate) fn verify_type(file: &File, directory: bool) -> Checked<()> {
    let attributes = query!(file, FileAttributeTagInfo, FILE_ATTRIBUTE_TAG_INFO)?.FileAttributes;
    if attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(StopReason::ReparsePoint);
    }
    if (attributes & FILE_ATTRIBUTE_DIRECTORY != 0) != directory {
        return Err(StopReason::UnexpectedType);
    }
    Ok(())
}

fn verify_directory(file: &File, expected: FileIdentity) -> Checked<()> {
    verify_type(file, true)?;
    if identity(file)? != expected {
        return Err(StopReason::IdentityChanged);
    }
    Ok(())
}

fn verify_file(file: &File, expected: &ArtifactFile) -> Checked<()> {
    verify_type(file, false)?;
    if identity(file)? != expected.identity {
        return Err(StopReason::IdentityChanged);
    }
    let info = query!(file, FileStandardInfo, FILE_STANDARD_INFO)?;
    if info.DeletePending {
        return Err(StopReason::DeletePending);
    }
    if info.NumberOfLinks != 1 {
        return Err(StopReason::MultipleLinks);
    }
    if u64::try_from(info.EndOfFile).ok() != Some(expected.logical_bytes) {
        return Err(StopReason::ContentsChanged);
    }
    verify_unnamed_stream(file, expected.logical_bytes)
}

fn verify_digest(mut file: &File, expected: &ArtifactFile) -> Checked<()> {
    let mut hash = Sha256::new();
    let mut buffer = [0; 32 * 1024];
    let mut total = 0;
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|error| io_error("hash file", error))?;
        if read == 0 {
            break;
        }
        total += read as u64;
        hash.update(&buffer[..read]);
    }
    if total != expected.logical_bytes || <[u8; 32]>::from(hash.finalize()) != expected.sha256 {
        return Err(StopReason::ContentsChanged);
    }
    Ok(())
}

pub(crate) fn no_extended_attributes(file: &File) -> bool {
    let mut io = IO_STATUS_BLOCK::default();
    let mut size = 0u32;
    // SAFETY: A synchronous handle and a live FILE_EA_INFORMATION output
    // (one ULONG). Any unsupported or incomplete response fails closed.
    let result = unsafe {
        NtQueryInformationFile(
            file.as_raw_handle(),
            &mut io,
            (&raw mut size).cast(),
            size_of::<u32>() as u32,
            FileEaInformation,
        )
    };
    result == 0 && io.Information == size_of::<u32>() && size == 0
}

/// Git can unlink files and prune their now-empty parent directories. Neither
/// is expendable if NTFS stores data outside the ordinary file contents.
pub(crate) fn verify_git_entry(file: &File, directory: bool) -> Checked<()> {
    verify_type(file, directory)?;
    let info = query!(file, FileStandardInfo, FILE_STANDARD_INFO)?;
    if info.DeletePending {
        return Err(StopReason::DeletePending);
    }
    if !directory {
        if info.NumberOfLinks != 1 {
            return Err(StopReason::MultipleLinks);
        }
        return verify_unnamed_stream(file, info.EndOfFile as u64);
    }
    if !no_extended_attributes(file) {
        return Err(StopReason::ContentsChanged);
    }
    let mut io = IO_STATUS_BLOCK::default();
    let mut streams = [0u64; 64];
    // SAFETY: synchronous file handle, aligned initialized storage. An NTFS
    // directory with no named streams must return an empty stream listing.
    let status = unsafe {
        NtQueryInformationFile(
            file.as_raw_handle(),
            &mut io,
            streams.as_mut_ptr().cast(),
            size_of_val(&streams) as u32,
            FileStreamInformation,
        )
    };
    if status != 0 || io.Information != 0 {
        return Err(StopReason::AlternateData);
    }
    Ok(())
}

pub(crate) fn verify_unnamed_stream(file: &File, logical_bytes: u64) -> Checked<()> {
    if !no_extended_attributes(file) {
        return Err(StopReason::ContentsChanged);
    }
    // An oversized stream list is also a rejection. No data from a named
    // NTFS stream is covered by the caller's SHA-256 of the unnamed stream.
    let mut buffer = [0_u64; 64];
    query_buffer(file, FileStreamInfo, &mut buffer)?;
    let bytes = buffer.as_bytes();
    let name = wide_name(
        bytes,
        offset_of!(FILE_STREAM_INFO, StreamName),
        field(bytes, offset_of!(FILE_STREAM_INFO, StreamNameLength)) as usize,
    )?;
    if field(bytes, offset_of!(FILE_STREAM_INFO, NextEntryOffset)) != 0
        || name != OsStr::new("::$DATA")
        || buffer[1] != logical_bytes
    {
        return Err(StopReason::AlternateData);
    }
    Ok(())
}

fn check_listing(
    file: &File,
    path: &Path,
    expected: &BTreeSet<OsString>,
) -> Result<(), RemovalStop> {
    let mut seen = BTreeSet::new();
    let mut buffer = [0_u64; 1024];
    let mut class = FileFullDirectoryRestartInfo;
    loop {
        match query_buffer(file, class, &mut buffer) {
            Ok(()) => {}
            Err(StopReason::Io { error, .. })
                if error.raw_os_error() == Some(ERROR_NO_MORE_FILES as i32) =>
            {
                break;
            }
            Err(reason) => return Err(RemovalStop::at(path, reason)),
        }
        class = FileFullDirectoryInfo;
        let mut bytes = buffer.as_bytes();
        loop {
            let next = field(bytes, offset_of!(FILE_FULL_DIR_INFO, NextEntryOffset)) as usize;
            let name = wide_name(
                bytes,
                offset_of!(FILE_FULL_DIR_INFO, FileName),
                field(bytes, offset_of!(FILE_FULL_DIR_INFO, FileNameLength)) as usize,
            )
            .map_err(|reason| RemovalStop::at(path, reason))?;
            if name != OsStr::new(".") && name != OsStr::new("..") {
                let entry = path.join(&name);
                if !expected.contains(&name) || !seen.insert(name) {
                    return Err(RemovalStop::at(&entry, StopReason::UnexpectedEntry));
                }
                let attributes = field(bytes, offset_of!(FILE_FULL_DIR_INFO, FileAttributes));
                if attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                    return Err(RemovalStop::at(&entry, StopReason::ReparsePoint));
                }
                if field(bytes, offset_of!(FILE_FULL_DIR_INFO, EaSize)) != 0 {
                    return Err(RemovalStop::at(&entry, StopReason::AlternateData));
                }
            }
            if next == 0 {
                break;
            }
            bytes = bytes
                .get(next..)
                .filter(|rest| rest.len() >= size_of::<FILE_FULL_DIR_INFO>())
                .ok_or_else(|| RemovalStop::at(path, invalid_buffer()))?;
        }
    }
    if let Some(missing) = expected.difference(&seen).next() {
        return Err(RemovalStop::at(
            &path.join(missing),
            StopReason::MissingEntry,
        ));
    }
    Ok(())
}

pub(crate) fn query_buffer(
    file: &File,
    class: FILE_INFO_BY_HANDLE_CLASS,
    buffer: &mut [u64],
) -> Checked<()> {
    let ok = unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            class,
            buffer.as_mut_ptr().cast(),
            size_of_val(buffer) as u32,
        )
    };
    if ok == 0 {
        return Err(last_error(if class == FileStreamInfo {
            "list streams"
        } else {
            "list directory"
        }));
    }
    Ok(())
}

trait AlignedBytes {
    fn as_bytes(&self) -> &[u8];
}

impl AlignedBytes for [u64] {
    fn as_bytes(&self) -> &[u8] {
        // Every byte is initialized and shared access is bounded by the slice.
        unsafe { std::slice::from_raw_parts(self.as_ptr().cast(), size_of_val(self)) }
    }
}

pub(crate) fn field(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
}

pub(crate) fn wide_name(bytes: &[u8], offset: usize, length: usize) -> Checked<OsString> {
    let tail = bytes.get(offset..).ok_or_else(invalid_buffer)?;
    let name = tail
        .get(..length)
        .filter(|name| name.len() % 2 == 0)
        .ok_or_else(invalid_buffer)?;
    let units: Vec<_> = name
        .as_chunks::<2>()
        .0
        .iter()
        .copied()
        .map(u16::from_le_bytes)
        .collect();
    Ok(OsString::from_wide(&units))
}

fn set_disposition(file: &File) -> Checked<()> {
    let disposition = FILE_DISPOSITION_INFO { DeleteFile: true };
    let ok = unsafe {
        SetFileInformationByHandle(
            file.as_raw_handle(),
            FileDispositionInfo,
            (&raw const disposition).cast::<c_void>(),
            size_of::<FILE_DISPOSITION_INFO>() as u32,
        )
    };
    if ok == 0 {
        return Err(last_error("set file disposition"));
    }
    Ok(())
}

fn confirm_gone(parent: &File, name: &OsStr, original: FileIdentity) -> Checked<()> {
    match open_entry_metadata(parent, name) {
        Ok(entry) if identity(&entry)? != original => Ok(()),
        Ok(_) => Err(StopReason::EntryStillPresent),
        Err(StopReason::Io { error, .. })
            if error.raw_os_error() == Some(ERROR_FILE_NOT_FOUND as i32) =>
        {
            Ok(())
        }
        Err(reason) => Err(reason),
    }
}

fn verify_binding(parent: &File, name: &OsStr, expected: FileIdentity) -> Checked<()> {
    if identity(&open_entry_metadata(parent, name)?)? != expected {
        return Err(StopReason::IdentityChanged);
    }
    Ok(())
}

fn open_entry_metadata(parent: &File, name: &OsStr) -> Checked<File> {
    open_native(
        Some(parent),
        name,
        FILE_READ_ATTRIBUTES,
        FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
        0,
    )
}

fn invalid_buffer() -> StopReason {
    io_error(
        "parse directory or stream listing",
        io::ErrorKind::InvalidData.into(),
    )
}

fn last_error(operation: &'static str) -> StopReason {
    io_error(operation, io::Error::last_os_error())
}

fn io_error(operation: &'static str, error: io::Error) -> StopReason {
    StopReason::Io { operation, error }
}

#[cfg(test)]
#[path = "remove_tests.rs"]
mod tests;
