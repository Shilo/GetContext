//! Optional NTFS file compression. The confirmation owns the opaque Plan.
//! All filesystem mutations use an exclusive handle to one verified file.
use crate::git::Git;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
// Elsewhere the private field only keeps a Plan from being built outside.
#[cfg_attr(not(windows), allow(clippy::manual_non_exhaustive))]
pub struct Plan {
    /// Logical bytes selected for compression, never a savings estimate.
    pub bytes: u64,
    pub files: usize,
    #[cfg(windows)]
    checkout: std::path::PathBuf,
    #[cfg(windows)]
    admin: std::path::PathBuf,
    #[cfg(windows)]
    registration: crate::cleanup::Registration,
    #[cfg(windows)]
    directory: std::path::PathBuf,
    #[cfg(windows)]
    proof: [u8; 32],
    #[cfg(not(windows))]
    _unsupported: (),
}

impl Plan {
    /// The owner who registered this path and the directory pinned through
    /// the checkout's pointer must be the *same* cached project.
    pub fn belongs_to(
        &self,
        repo: &crate::repositories::Repository,
        reg: &crate::cleanup::Registration,
    ) -> bool {
        #[cfg(windows)]
        return self.registration == *reg
            && self.admin.parent() == Some(repo.selected.common_dir.join("worktrees").as_path())
            && repo.worktrees.iter().any(|tree| {
                tree.available()
                    && !tree.is_main
                    && tree.path == self.checkout
                    && tree.git_dir.as_ref() == Some(&self.admin)
            });
        #[cfg(not(windows))]
        {
            let _ = (repo, reg);
            false
        }
    }
}

#[cfg(not(windows))]
pub fn inspect(_: &Git, _: &Path, _: &Path) -> Result<Plan, String> {
    Err("Compressing build files is available on Windows only.".into())
}

#[cfg(not(windows))]
pub fn apply(_: &Git, _: &Plan) -> Result<String, String> {
    Err("Compressing build files is available on Windows only.".into())
}

#[cfg(windows)]
pub use windows::{apply, inspect};

#[cfg(windows)]
mod windows {
    use super::*;
    use crate::artifact_removal::{
        DIRECTORY_ACCESS, FileIdentity, StopReason, field, final_name, identity, open_native,
        query_buffer, verify_type, verify_unnamed_stream, verify_volume, wide_name,
    };
    use crate::cleanup::{BuildKind, ScanLimits, parse_registrations};
    use crate::git::{BranchOid, StatusEntry, parse_status};
    use sha2::{Digest, Sha256};
    use std::ffi::OsStr;
    use std::fs::File;
    use std::io::Read;
    use std::mem::{offset_of, size_of};
    use std::os::windows::io::AsRawHandle;
    use std::path::{Component, PathBuf, Prefix};
    use std::ptr::null_mut;
    use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
    use windows_sys::Wdk::Storage::FileSystem::{FILE_DIRECTORY_FILE, FILE_NON_DIRECTORY_FILE};
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_FILES};
    use windows_sys::Win32::Storage::FileSystem::*;
    use windows_sys::Win32::System::{
        IO::DeviceIoControl, Ioctl::FSCTL_SET_COMPRESSION, SystemServices::FILE_FILE_COMPRESSION,
    };

    const CHANGED: &str = "The checkout changed or is in use. Scan again when it is idle.";
    const UNSAFE: &str = "This folder could not be verified for NTFS compression.";
    const GIT: &str =
        "Git could not confirm a clean, unlocked linked worktree and an ignored folder.";
    const LIMIT: &str = "This checkout exceeds the compression scan limit.";
    const UNSUPPORTED: u32 = FILE_ATTRIBUTE_REPARSE_POINT
        | FILE_ATTRIBUTE_OFFLINE
        | FILE_ATTRIBUTE_RECALL_ON_OPEN
        | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS
        | FILE_ATTRIBUTE_ENCRYPTED
        | FILE_ATTRIBUTE_SPARSE_FILE
        | FILE_ATTRIBUTE_DEVICE;
    const MIN_BYTES: u64 = 4097;
    const MAX_FILE: u64 = 512 * 1024 * 1024;
    type Check<T> = Result<T, &'static str>;

    macro_rules! query {
        ($file:expr,$class:ident,$ty:ty) => {{
            let mut info = <$ty>::default();
            // The class and fixed-size output type are paired at each call site.
            if unsafe {
                GetFileInformationByHandleEx(
                    $file.as_raw_handle(),
                    $class,
                    (&raw mut info).cast(),
                    size_of::<$ty>() as u32,
                )
            } == 0
            {
                Err(UNSAFE)
            } else {
                Ok(info)
            }
        }};
    }

    pub fn inspect(git: &Git, checkout: &Path, directory: &Path) -> Result<Plan, String> {
        scan(git, checkout, directory, SystemTime::now(), None)
            .map(|(plan, _)| plan)
            .map_err(String::from)
    }

    /// Call only after confirmation for this plan, under the caller's repository
    /// write guard. Completed files stay compressed if a later file fails.
    pub fn apply(git: &Git, plan: &Plan) -> Result<String, String> {
        execute(git, plan, SystemTime::now(), |_| {})
    }

    #[derive(Default)]
    struct Progress {
        done: usize,
        saving: i64,
    }

    impl Progress {
        fn summary(&self) -> String {
            let unit = if self.done == 1 { "file" } else { "files" };
            let delta = if self.saving < 0 {
                format!("{} more bytes on disk", -self.saving)
            } else {
                format!("{} bytes saved on disk", self.saving)
            };
            format!("Compressed {} {unit}. {delta}.", self.done)
        }
    }

    fn execute(
        git: &Git,
        plan: &Plan,
        now: SystemTime,
        mut before: impl FnMut(usize),
    ) -> Result<String, String> {
        let mut progress = Progress::default();
        let mut run = || -> Check<()> {
            let mut files = Vec::new();
            let (fresh, pins) = scan(git, &plan.checkout, &plan.directory, now, Some(&mut files))?;
            if &fresh != plan {
                return Err(CHANGED);
            }
            for target in files {
                before(progress.done);
                let mut parents = Vec::new();
                let mut binding = directory_binding([0; 32], pins.checkout())?;
                for part in target.path.parent().ok_or(UNSAFE)?.iter() {
                    let dir = open_dir(Some(parents.last().unwrap_or(pins.checkout())), part)?;
                    binding = directory_binding(binding, &dir)?;
                    parents.push(dir);
                }
                let parent = parents.last().ok_or(UNSAFE)?;
                if binding != target.binding {
                    return Err(CHANGED);
                }
                let file = open_native(
                    Some(parent),
                    target.path.file_name().ok_or(UNSAFE)?,
                    FILE_READ_DATA | FILE_WRITE_DATA | FILE_READ_ATTRIBUTES,
                    0,
                    FILE_NON_DIRECTORY_FILE,
                )
                .map_err(|_| CHANGED)?;
                if stamp(&file)? != target.stamp
                    || final_name(&file).map_err(|_| UNSAFE)?
                        != pins.name.join(&target.path).as_os_str()
                {
                    return Err(CHANGED);
                }
                verify_unnamed_stream(&file, target.stamp.bytes).map_err(|_| UNSAFE)?;
                let old = query!(file, FileStandardInfo, FILE_STANDARD_INFO)?.AllocationSize;
                // Git can replace the index without touching the working file.
                // Deny replacement only across this one control call.
                let _index = pins.check()?;
                if stamp(&file)? != target.stamp {
                    return Err(CHANGED);
                }
                compress(&file)?;
                let new = query!(file, FileCompressionInfo, FILE_COMPRESSION_INFO)
                    .map_err(|_| "Windows could not confirm the last file's compression.")?;
                if new.CompressionFormat == 0 || stamp(&file)?.bytes != target.stamp.bytes {
                    return Err("Windows could not confirm the last file's compression.");
                }
                progress.done += 1;
                progress.saving += old - new.CompressedFileSize;
            }
            Ok(())
        };
        let result = run();
        match result {
            Ok(()) => Ok(progress.summary()),
            Err(error) => Err(format!(
                "Compression stopped. {error} {} Only verified results are counted.",
                progress.summary()
            )),
        }
    }

    fn compress(file: &File) -> Check<()> {
        let format = COMPRESSION_FORMAT_DEFAULT;
        let mut returned = 0;
        // Synchronous file handle. The two-byte input lives through the call.
        let success = unsafe {
            DeviceIoControl(
                file.as_raw_handle(),
                FSCTL_SET_COMPRESSION,
                (&raw const format).cast(),
                size_of::<u16>() as u32,
                null_mut(),
                0,
                &mut returned,
                null_mut(),
            )
        };
        if success == 0 {
            Err(
                "Windows could not finish compressing the last file. Its compression state may have changed.",
            )
        } else {
            Ok(())
        }
    }

    fn open_dir(parent: Option<&File>, name: &OsStr) -> Check<File> {
        let dir = open_native(
            parent,
            name,
            DIRECTORY_ACCESS,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            FILE_DIRECTORY_FILE,
        )
        .map_err(|_| CHANGED)?;
        verify_type(&dir, true).map_err(|_| UNSAFE)?;
        Ok(dir)
    }

    fn valid(name: &OsStr) -> bool {
        name.to_str().is_some_and(|s| {
            !s.is_empty()
                && !s.ends_with(['.', ' '])
                && !s.contains(['\\', '/', ':', '~', '*', '?', '"', '<', '>', '|'])
                && !s.chars().any(char::is_control)
        })
    }

    // Resolve exactly one component at a time. This also rejects UNC, device,
    // substituted drives, alternate streams and silently normalized spellings.
    fn pin(path: &Path) -> Check<Vec<File>> {
        let mut parts = path.components();
        let Some(Component::Prefix(prefix)) = parts.next() else {
            return Err(UNSAFE);
        };
        let (Prefix::Disk(drive) | Prefix::VerbatimDisk(drive)) = prefix.kind() else {
            return Err(UNSAFE);
        };
        if parts.next() != Some(Component::RootDir) {
            return Err(UNSAFE);
        }
        let root = open_dir(None, OsStr::new(&format!(r"\??\{}:\", char::from(drive))))?;
        let mut name = PathBuf::from(verify_volume(&root).map_err(|_| UNSAFE)?);
        let mut flags = 0;
        // Only the capability bits are requested from the pinned volume.
        if unsafe {
            GetVolumeInformationByHandleW(
                root.as_raw_handle(),
                null_mut(),
                0,
                null_mut(),
                null_mut(),
                &mut flags,
                null_mut(),
                0,
            )
        } == 0
            || flags & FILE_FILE_COMPRESSION == 0
        {
            return Err(UNSAFE);
        }
        let mut chain = vec![root];
        for part in parts {
            let Component::Normal(segment) = part else {
                return Err(UNSAFE);
            };
            if !valid(segment) || chain.len() > 128 {
                return Err(UNSAFE);
            }
            chain.push(open_dir(chain.last(), segment)?);
            name.push(segment);
        }
        if chain.len() < 2
            || final_name(chain.last().unwrap()).map_err(|_| UNSAFE)? != name.as_os_str()
        {
            return Err(UNSAFE);
        }
        Ok(chain)
    }

    #[derive(Eq, PartialEq, Debug)]
    struct Stamp {
        id: FileIdentity,
        changed: i64,
        modified: i64,
        bytes: u64,
        attributes: u32,
    }

    fn stamp(file: &File) -> Check<Stamp> {
        let basic = query!(file, FileBasicInfo, FILE_BASIC_INFO)?;
        let info = query!(file, FileStandardInfo, FILE_STANDARD_INFO)?;
        if basic.FileAttributes & UNSUPPORTED != 0
            || info.Directory
            || info.DeletePending
            || info.NumberOfLinks != 1
        {
            return Err(UNSAFE);
        }
        Ok(Stamp {
            id: identity(file).map_err(|_| UNSAFE)?,
            changed: basic.ChangeTime,
            modified: basic.LastWriteTime,
            bytes: info.EndOfFile.try_into().map_err(|_| UNSAFE)?,
            attributes: basic.FileAttributes,
        })
    }

    fn metadata(parent: &File, name: &str) -> Check<File> {
        let file = open_native(
            Some(parent),
            OsStr::new(name),
            FILE_READ_ATTRIBUTES | FILE_READ_DATA,
            FILE_SHARE_READ,
            FILE_NON_DIRECTORY_FILE,
        )
        .map_err(|_| CHANGED)?;
        stamp(&file)?;
        Ok(file)
    }

    fn pointer(file: &File) -> Check<String> {
        let mut s = String::new();
        file.take(65537).read_to_string(&mut s).map_err(|_| GIT)?;
        let line = s.trim_end_matches(['\r', '\n']);
        if s.len() > 65536 || line.contains(['\r', '\n', '\0']) {
            return Err(GIT);
        }
        Ok(line.replace('/', r"\"))
    }

    fn plain(path: &Path) -> Check<&Path> {
        let text = path.to_str().ok_or(UNSAFE)?;
        Ok(Path::new(text.strip_prefix(r"\\?\").unwrap_or(text)))
    }

    struct Pins {
        root: Vec<File>,
        name: PathBuf,
        admin: Vec<File>,
        admin_path: PathBuf,
        index: Stamp,
        pointers: [File; 5],
    }

    impl Pins {
        fn new(checkout: &Path) -> Check<Self> {
            let root = pin(checkout)?;
            let folder = root.last().unwrap();
            let name = PathBuf::from(final_name(folder).map_err(|_| UNSAFE)?);
            let marker = metadata(folder, ".git")?;
            let line = pointer(&marker)?;
            let administrative = Path::new(line.strip_prefix("gitdir: ").ok_or(GIT)?);
            if administrative.parent().and_then(Path::file_name) != Some(OsStr::new("worktrees")) {
                return Err(GIT);
            }
            let admin = pin(administrative)?;
            let admin_path = administrative.canonicalize().map_err(|_| GIT)?;
            if plain(&admin_path)? != administrative {
                return Err(GIT);
            }
            let dir = admin.last().unwrap();
            let back = metadata(dir, "gitdir")?;
            let common = metadata(dir, "commondir")?;
            let head = metadata(dir, "HEAD")?;
            let ignore = metadata(folder, ".gitignore")?;
            if Path::new(&pointer(&back)?) != plain(checkout)?.join(".git")
                || pointer(&common)? != r"..\.."
            {
                return Err(GIT);
            }
            let index = stamp(&metadata(dir, "index")?)?;
            Ok(Self {
                root,
                name,
                admin,
                admin_path,
                index,
                pointers: [marker, back, common, head, ignore],
            })
        }

        fn checkout(&self) -> &File {
            self.root.last().unwrap()
        }

        fn check(&self) -> Check<File> {
            let dir = self.admin.last().unwrap();
            let index = metadata(dir, "index")?;
            if stamp(&index)? != self.index {
                return Err(CHANGED);
            }
            for marker in [
                "index.lock",
                "HEAD.lock",
                "locked",
                "MERGE_HEAD",
                "CHERRY_PICK_HEAD",
                "REVERT_HEAD",
                "REBASE_HEAD",
                "rebase-apply",
                "rebase-merge",
                "sequencer",
                "BISECT_LOG",
            ] {
                match open_native(
                    Some(dir),
                    OsStr::new(marker),
                    FILE_READ_ATTRIBUTES,
                    FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                    0,
                ) {
                    Err(StopReason::Io { error, .. })
                        if error.raw_os_error() == Some(ERROR_FILE_NOT_FOUND as i32) => {}
                    _ => return Err(CHANGED),
                }
            }
            Ok(index)
        }
    }

    fn git_check(
        git: &Git,
        path: &Path,
        directory: &Path,
        hash: &mut Sha256,
    ) -> Check<crate::cleanup::Registration> {
        let read = |args: &[&str]| {
            git.read(path, &args.iter().map(OsStr::new).collect::<Vec<_>>())
                .map_err(|_| GIT)
        };
        let list = read(&["worktree", "list", "--porcelain", "-z"])?;
        let root = plain(path)?;
        let top = read(&["rev-parse", "--show-toplevel"])?;
        if Path::new(
            std::str::from_utf8(&top)
                .map_err(|_| GIT)?
                .trim_end_matches(['\r', '\n']),
        ) != root
        {
            return Err(GIT);
        }
        let mut entries = parse_registrations(&list)
            .map_err(|_| GIT)?
            .into_iter()
            .filter(|r| r.path == root);
        let tree = entries.next().ok_or(GIT)?;
        if entries.next().is_some() || tree.main || tree.bare || tree.locked || tree.prunable {
            return Err(GIT);
        }
        let status = parse_status(&read(&[
            "status",
            "--porcelain=v2",
            "-z",
            "--branch",
            "--ignored=matching",
            "--untracked-files=normal",
            "--no-ahead-behind",
        ])?)
        .map_err(|_| GIT)?;
        let ignored = format!("{}/", directory.display());
        if status.branch.oid != tree.head.clone().map(BranchOid::Commit)
            || status
                .entries
                .iter()
                .any(|e| !matches!(e, StatusEntry::Ignored { .. }))
            || !status
                .entries
                .iter()
                .any(|e| e.path() == ignored.as_bytes())
        {
            return Err(GIT);
        }
        let (index, rule) = git.compression_index(path, directory).map_err(|_| GIT)?;
        // Only the pinned, tracked root .gitignore can supply the rule.
        let fields: Vec<_> = rule.split(|&b| b == 0).collect();
        if !matches!(fields.as_slice(), [b".gitignore",_,pattern,name,b""]
            if !pattern.is_empty() && !pattern.starts_with(b"!") && *name==directory.as_os_str().as_encoded_bytes())
        {
            return Err(GIT);
        }
        let mut tracked_ignore = false;
        for row in index.strip_suffix(&[0]).ok_or(GIT)?.split(|&b| b == 0) {
            let tab = row.iter().position(|&b| b == b'\t').ok_or(GIT)?;
            let header = &row[..tab];
            if !(header.starts_with(b"H 100644 ") || header.starts_with(b"H 100755 "))
                || !header.ends_with(b" 0")
            {
                return Err(GIT);
            }
            let name = &row[tab + 1..];
            tracked_ignore |= name == b".gitignore";
            let first = name.split(|&b| b == b'/').next().ok_or(GIT)?;
            if first.is_empty()
                || first.eq_ignore_ascii_case(directory.as_os_str().as_encoded_bytes())
                || first.contains(&b'~')
                || first.contains(&b'\\')
            {
                return Err(GIT);
            }
        }
        if !tracked_ignore {
            return Err(GIT);
        }
        hash.update(tree.head.as_deref().ok_or(GIT)?);
        hash.update(tree.branch.as_deref().unwrap_or_default());
        hash.update(Sha256::digest(index));
        Ok(tree)
    }

    struct Target {
        path: PathBuf,
        stamp: Stamp,
        binding: [u8; 32],
    }

    // Bind the full ancestry without retaining one handle per build directory.
    fn directory_binding(parent: [u8; 32], dir: &File) -> Check<[u8; 32]> {
        let mut hash = Sha256::new();
        hash.update(parent);
        hash.update(identity(dir).map_err(|_| UNSAFE)?.file_id);
        hash.update(
            query!(dir, FileBasicInfo, FILE_BASIC_INFO)?
                .ChangeTime
                .to_le_bytes(),
        );
        Ok(hash.finalize().into())
    }

    fn scan(
        git: &Git,
        checkout: &Path,
        directory: &Path,
        now: SystemTime,
        targets: Option<&mut Vec<Target>>,
    ) -> Check<(Plan, Pins)> {
        if !BuildKind::ALL
            .iter()
            .any(|kind| kind.directory().as_os_str() == directory.as_os_str())
        {
            return Err(UNSAFE);
        }
        let pins = Pins::new(checkout)?;
        pins.check()?;
        crate::cleanup::preflight::independent_index(&pins.admin_path)?;
        let common = pins.admin_path.parent().and_then(Path::parent).ok_or(GIT)?;
        crate::cleanup::preflight::registrations(common)?;
        let mut hash = Sha256::new();
        for file in pins.root.iter().chain(&pins.admin).chain(&pins.pointers) {
            let id = identity(file).map_err(|_| UNSAFE)?;
            hash.update(id.volume_serial.to_le_bytes());
            hash.update(id.file_id);
        }
        hash.update(pins.index.id.file_id);
        hash.update(pins.index.changed.to_le_bytes());
        let cutoff = now
            .checked_sub(ScanLimits::default().quiet_period)
            .ok_or(CHANGED)?
            .duration_since(UNIX_EPOCH)
            .map_err(|_| CHANGED)?;
        // Windows file times count 100 ns intervals since 1601-01-01.
        let cutoff = ((cutoff.as_nanos() / 100) + 116_444_736_000_000_000) as i64;
        if pins.index.modified > cutoff
            || pins
                .pointers
                .iter()
                .any(|file| !stamp(file).is_ok_and(|s| s.modified <= cutoff))
        {
            return Err(CHANGED);
        }
        let registration = git_check(git, checkout, directory, &mut hash)?;
        let mut walk = Walker {
            directory,
            targets,
            hash,
            cutoff,
            binding: [0; 32],
            started: Instant::now(),
            entries: 0,
            bytes: 0,
            files: 0,
            path_bytes: 0,
        };
        walk.visit(pins.checkout(), Path::new(""), 0)?;
        pins.check()?;
        if walk.files == 0 {
            return Err("No eligible uncompressed files larger than 4 KiB.");
        }
        Ok((
            Plan {
                checkout: checkout.into(),
                admin: pins.admin_path.clone(),
                registration,
                directory: directory.into(),
                proof: walk.hash.finalize().into(),
                files: walk.files,
                bytes: walk.bytes,
            },
            pins,
        ))
    }

    struct Walker<'a> {
        directory: &'a Path,
        targets: Option<&'a mut Vec<Target>>,
        binding: [u8; 32],
        hash: Sha256,
        cutoff: i64,
        started: Instant,
        entries: usize,
        bytes: u64,
        files: usize,
        path_bytes: usize,
    }

    impl Walker<'_> {
        fn visit(&mut self, dir: &File, path: &Path, depth: usize) -> Check<()> {
            if depth > 64 {
                return Err(LIMIT);
            }
            let before = query!(dir, FileBasicInfo, FILE_BASIC_INFO)?;
            if before.LastWriteTime > self.cutoff {
                return Err(CHANGED);
            }
            let parent_binding = self.binding;
            self.binding = directory_binding(parent_binding, dir)?;
            self.hash.update(self.binding);
            // NTFS can return stale directory timestamps in the parent listing.
            self.hash.update(before.LastWriteTime.to_le_bytes());
            let mut head = false;
            let mut objects = false;
            let mut buffer = vec![0u64; 1024];
            let mut class = FileFullDirectoryRestartInfo;
            loop {
                match query_buffer(dir, class, &mut buffer) {
                    Ok(()) => (),
                    Err(StopReason::Io { error, .. })
                        if error.raw_os_error() == Some(ERROR_NO_MORE_FILES as i32) =>
                    {
                        break;
                    }
                    _ => return Err(UNSAFE),
                }
                class = FileFullDirectoryInfo;
                // Entire buffer is initialized storage, borrowed until the next query.
                let mut data = unsafe {
                    std::slice::from_raw_parts(buffer.as_ptr().cast::<u8>(), buffer.len() * 8)
                };
                loop {
                    if data.len() < size_of::<FILE_FULL_DIR_INFO>() {
                        return Err(UNSAFE);
                    }
                    let name = wide_name(
                        data,
                        offset_of!(FILE_FULL_DIR_INFO, FileName),
                        field(data, offset_of!(FILE_FULL_DIR_INFO, FileNameLength)) as usize,
                    )
                    .map_err(|_| UNSAFE)?;
                    let next =
                        field(data, offset_of!(FILE_FULL_DIR_INFO, NextEntryOffset)) as usize;
                    if name != "." && name != ".." && !(depth == 0 && name == ".git") {
                        if !valid(&name) || name.eq_ignore_ascii_case(".git") {
                            return Err(UNSAFE);
                        }
                        head |= name.eq_ignore_ascii_case("HEAD");
                        objects |= name.eq_ignore_ascii_case("objects");
                        if head && objects {
                            return Err(UNSAFE);
                        }
                        self.entry(dir, path, &name, data, depth)?;
                    }
                    if next == 0 {
                        break;
                    }
                    data = data.get(next..).ok_or(UNSAFE)?;
                }
            }
            if before.ChangeTime != query!(dir, FileBasicInfo, FILE_BASIC_INFO)?.ChangeTime {
                return Err(CHANGED);
            }
            self.hash.update([0]);
            self.binding = parent_binding;
            Ok(())
        }

        fn entry(
            &mut self,
            dir: &File,
            path: &Path,
            name: &OsStr,
            data: &[u8],
            depth: usize,
        ) -> Check<()> {
            self.entries += 1;
            if self.entries > 100_000 || self.started.elapsed() > Duration::from_secs(5) {
                return Err(LIMIT);
            }
            let number =
                |offset: usize| i64::from_le_bytes(data[offset..offset + 8].try_into().unwrap());
            let attr = field(data, offset_of!(FILE_FULL_DIR_INFO, FileAttributes));
            let modified = number(offset_of!(FILE_FULL_DIR_INFO, LastWriteTime));
            let len = number(offset_of!(FILE_FULL_DIR_INFO, EndOfFile));
            if attr & UNSUPPORTED != 0 || modified <= 0 || modified > self.cutoff {
                return Err(CHANGED);
            }
            self.hash.update(name.as_encoded_bytes());
            self.hash.update([0]);
            if attr & FILE_ATTRIBUTE_DIRECTORY != 0 {
                self.hash.update(attr.to_le_bytes());
                return self.visit(&open_dir(Some(dir), name)?, &path.join(name), depth + 1);
            }
            self.hash.update(modified.to_le_bytes());
            self.hash.update(len.to_le_bytes());
            // A previous confirmation in the batch can change the compression
            // attribute and NTFS change time in another ignored build folder.
            if !path.starts_with(self.directory) {
                return Ok(());
            }
            self.hash.update(attr.to_le_bytes());
            self.hash
                .update(number(offset_of!(FILE_FULL_DIR_INFO, ChangeTime)).to_le_bytes());
            if len < MIN_BYTES as i64
                || len > MAX_FILE as i64
                || attr & (FILE_ATTRIBUTE_COMPRESSED | FILE_ATTRIBUTE_READONLY) != 0
            {
                return Ok(());
            }
            if field(data, offset_of!(FILE_FULL_DIR_INFO, EaSize)) != 0 {
                return Err(UNSAFE);
            }
            let file = open_native(
                Some(dir),
                name,
                FILE_READ_ATTRIBUTES | FILE_READ_DATA,
                FILE_SHARE_READ,
                FILE_NON_DIRECTORY_FILE,
            )
            .map_err(|_| CHANGED)?;
            let stamp = stamp(&file)?;
            if stamp.bytes != len as u64
                || stamp.modified != modified
                || stamp.attributes != attr
                || stamp.changed > self.cutoff
            {
                return Err(CHANGED);
            }
            verify_unnamed_stream(&file, stamp.bytes).map_err(|_| UNSAFE)?;
            self.hash.update(stamp.id.file_id);
            self.hash.update(stamp.changed.to_le_bytes());
            self.files += 1;
            self.bytes += stamp.bytes;
            self.path_bytes += path.as_os_str().len() + name.len() + 1;
            if self.files > 16384 || self.path_bytes > 4 * 1024 * 1024 {
                return Err(LIMIT);
            }
            // Only the confirmed pass needs the bounded per-file list.
            if let Some(targets) = &mut self.targets {
                targets.push(Target {
                    path: path.join(name),
                    stamp,
                    binding: self.binding,
                });
            }
            Ok(())
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::fs::{self, OpenOptions};
        use std::os::windows::fs::{MetadataExt, symlink_dir};
        use std::process::Command;
        use tempfile::TempDir;

        const DATA: &[u8] = &[b'x'; 262144];
        struct Fixture {
            temp: TempDir,
            root: PathBuf,
            main: PathBuf,
            git: Git,
        }

        fn command(path: &Path, args: &[&str]) -> String {
            let mut cmd = Command::new(Git::detect().unwrap().executable());
            for (k, _) in std::env::vars_os() {
                if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_") {
                    cmd.env_remove(k);
                }
            }
            let out = cmd
                .current_dir(path)
                .env("GIT_CONFIG_GLOBAL", "NUL")
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env("GIT_TERMINAL_PROMPT", "0")
                .env("GIT_OPTIONAL_LOCKS", "0")
                .args([
                    "-c",
                    "core.hooksPath=NUL",
                    "-c",
                    "core.fsmonitor=false",
                    "-c",
                    "core.quotepath=off",
                    "-c",
                    "gc.auto=0",
                    "-c",
                    "maintenance.auto=false",
                    "-c",
                    "user.name=Test",
                    "-c",
                    "user.email=test@example.invalid",
                ])
                .args(args)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{args:?} {}",
                String::from_utf8_lossy(&out.stderr)
            );
            String::from_utf8(out.stdout).unwrap()
        }

        fn compressed(path: &Path) -> bool {
            fs::metadata(path).unwrap().file_attributes() & FILE_ATTRIBUTE_COMPRESSED != 0
        }

        impl Fixture {
            fn new() -> Self {
                let temp = tempfile::Builder::new()
                    .prefix("igc-ntfs-")
                    .tempdir()
                    .unwrap();
                let root = temp.path().join("linked");
                let main = temp.path().join("main");
                command(temp.path(), &["init", "--template=", "-b", "main", "main"]);
                fs::write(
                    main.join(".gitignore"),
                    "/dist/\n/node_modules/\n/target/\n/.svelte-kit/\n",
                )
                .unwrap();
                command(&main, &["add", ".gitignore"]);
                command(&main, &["commit", "-m", "fixture"]);
                command(&main, &["worktree", "add", "--detach", "../linked", "HEAD"]);
                fs::create_dir(root.join("dist")).unwrap();
                fs::write(root.join("dist/a"), DATA).unwrap();
                Self {
                    temp,
                    root,
                    main,
                    git: Git::detect().unwrap(),
                }
            }
            fn later(&self) -> SystemTime {
                SystemTime::now() + Duration::from_secs(90_000)
            }
            fn plan(&self) -> Check<Plan> {
                scan(&self.git, &self.root, Path::new("dist"), self.later(), None).map(|v| v.0)
            }
            fn finish(self) {
                let changes = command(&self.root, &["status", "--porcelain", "--ignored", "-uall"]);
                assert!(
                    changes
                        .lines()
                        .all(|line| line.starts_with("!! dist/") || line.starts_with("!! target/")),
                    "{changes}"
                );
                assert!(command(&self.main, &["status", "--porcelain", "--ignored"]).is_empty());
                assert!(command(&self.main, &["stash", "list"]).is_empty());
                assert!(
                    command(
                        &self.root,
                        &["rev-list", "HEAD", "--not", "--branches", "--remotes"]
                    )
                    .is_empty()
                );
                command(&self.main, &["worktree", "remove", "../linked"]);
                self.temp.close().unwrap();
            }
        }

        #[test]
        fn binds_the_checkout_to_one_registered_owner() {
            let f = Fixture::new();
            let mut repo =
                crate::repositories::inspect(&f.main, |cwd, args| f.git.read(cwd, args)).unwrap();
            let checkout = f.root.canonicalize().unwrap();
            let (plan, pins) = scan(&f.git, &checkout, Path::new("dist"), f.later(), None).unwrap();
            drop(pins);
            let mut reg = plan.registration.clone();
            assert!(plan.belongs_to(&repo, &reg));
            reg.head = None;
            assert!(!plan.belongs_to(&repo, &reg));
            let admin = repo.worktrees[1].git_dir.take();
            assert!(!plan.belongs_to(&repo, &plan.registration));
            repo.worktrees[1].git_dir = admin;
            repo.selected.common_dir = f.temp.path().join("other/.git");
            assert!(!plan.belongs_to(&repo, &plan.registration));
            f.finish();
        }

        #[test]
        fn lossless_file_only_and_measured() {
            let f = Fixture::new();
            let file = f.root.join("dist/a");
            fs::write(f.root.join("dist/small"), b"keep").unwrap();
            assert!(inspect(&f.git, &f.root, Path::new("dist")).is_err());
            assert!(scan(&f.git, &f.main, Path::new("dist"), f.later(), None).is_err());
            assert!(scan(&f.git, &f.root, Path::new("dist/../dist"), f.later(), None).is_err());
            let plan = f.plan().unwrap();
            assert_eq!((plan.files, plan.bytes), (1, DATA.len() as u64));
            assert!(!compressed(&file));
            let summary = execute(&f.git, &plan, f.later(), |_| {}).unwrap();
            eprintln!("{summary}");
            assert!(summary.contains("Compressed 1 file."));
            assert!(!summary.contains(". 0 bytes"));
            assert!(compressed(&file));
            assert!(!compressed(&f.root.join("dist")));
            assert!(!compressed(&f.root.join("dist/small")));
            assert_eq!(fs::read(&file).unwrap(), DATA);
            assert!(f.plan().is_err());
            f.finish();
        }

        #[test]
        fn git_lock_dirty_index_and_disappearing_ignore() {
            let f = Fixture::new();
            let plan = f.plan().unwrap();
            command(&f.main, &["worktree", "lock", "../linked"]);
            assert!(execute(&f.git, &plan, f.later(), |_| {}).is_err());
            command(&f.main, &["worktree", "unlock", "../linked"]);
            command(
                &f.root,
                &["update-index", "--assume-unchanged", ".gitignore"],
            );
            assert!(f.plan().is_err());
            command(
                &f.root,
                &["update-index", "--no-assume-unchanged", ".gitignore"],
            );
            fs::write(f.root.join(".gitignore"), "").unwrap();
            assert!(f.plan().is_err());
            command(&f.root, &["restore", ".gitignore"]);
            let plan = f.plan().unwrap();
            let result = execute(&f.git, &plan, f.later(), |_| {
                command(&f.root, &["add", "-f", "dist/a"]);
            });
            assert!(result.is_err());
            assert!(!compressed(&f.root.join("dist/a")));
            assert!(f.plan().is_err());
            command(&f.root, &["restore", "--staged", "dist/a"]);
            f.finish();
        }

        #[test]
        fn hardlinks_streams_open_writers_and_file_replacement() {
            let f = Fixture::new();
            let file = f.root.join("dist/a");
            let peer = f.temp.path().join("peer");
            fs::hard_link(&file, &peer).unwrap();
            assert!(f.plan().is_err());
            fs::remove_file(peer).unwrap();
            let writer = OpenOptions::new().write(true).open(&file).unwrap();
            assert!(f.plan().is_err());
            drop(writer);
            let plan = f.plan().unwrap();
            let mut reading = None;
            let busy = execute(&f.git, &plan, f.later(), |_| {
                reading = Some(File::open(&file).unwrap());
            });
            drop(reading);
            assert!(busy.unwrap_err().contains("Compressed 0 files."));
            assert!(!compressed(&file));
            let result = execute(&f.git, &plan, f.later(), |_| {
                fs::rename(&file, f.root.join("dist/original")).unwrap();
                fs::write(&file, DATA).unwrap();
            });
            assert!(result.is_err());
            assert!(!compressed(&file));
            fs::write(f.root.join("dist/a:extra"), b"preserved").unwrap();
            assert!(f.plan().is_err());
            assert_eq!(fs::read(f.root.join("dist/a:extra")).unwrap(), b"preserved");
            f.finish();
        }

        #[test]
        fn equal_bytes_new_registration_and_late_hardlink_expire_confirmation() {
            let f = Fixture::new();
            let marker = f.root.join(".git");
            let plan = f.plan().unwrap();
            let old = f.temp.path().join("original-marker");
            fs::rename(&marker, &old).unwrap();
            fs::copy(&old, &marker).unwrap();
            assert!(execute(&f.git, &plan, f.later(), |_| {}).is_err());
            let plan = f.plan().unwrap();
            let peer = f.temp.path().join("linked-peer");
            let result = execute(&f.git, &plan, f.later(), |_| {
                fs::hard_link(f.root.join("dist/a"), &peer).unwrap();
            });
            assert!(result.is_err());
            assert!(!compressed(&peer));
            assert_eq!(fs::read(peer).unwrap(), DATA);
            f.finish();
        }

        #[test]
        fn clean_tracked_build_file_and_nested_git_marker_are_rejected() {
            let f = Fixture::new();
            fs::create_dir(f.root.join("dist/.git")).unwrap();
            assert!(f.plan().is_err());
            fs::remove_dir(f.root.join("dist/.git")).unwrap();
            command(&f.root, &["switch", "-c", "tracked"]);
            command(&f.root, &["add", "-f", "dist/a"]);
            command(&f.root, &["commit", "-m", "tracked output"]);
            fs::write(f.root.join("dist/b"), DATA).unwrap();
            assert!(f.plan().is_err());
            assert!(!compressed(&f.root.join("dist/a")));
            f.finish();
        }

        #[test]
        fn sibling_folders_can_be_confirmed_together() {
            let f = Fixture::new();
            let dir = f.root.join("target");
            fs::create_dir(&dir).unwrap();
            fs::write(dir.join("output"), DATA).unwrap();
            let first = f.plan().unwrap();
            let second = scan(&f.git, &f.root, Path::new("target"), f.later(), None)
                .unwrap()
                .0;
            execute(&f.git, &first, f.later(), |_| {}).unwrap();
            assert!(!compressed(&dir.join("output")));
            execute(&f.git, &second, f.later(), |_| {}).unwrap();
            assert!(compressed(&dir.join("output")));
            f.finish();
        }

        #[test]
        fn multiple_directory_buffers_and_verbatim_root() {
            let f = Fixture::new();
            for n in 0..256 {
                fs::write(f.root.join(format!("dist/file-{n:03}")), &DATA[..8192]).unwrap();
            }
            let root = fs::canonicalize(&f.root).unwrap();
            let started = Instant::now();
            let plan = scan(&f.git, &root, Path::new("dist"), f.later(), None)
                .unwrap()
                .0;
            assert_eq!(plan.files, 257);
            let elapsed = started.elapsed();
            let summary = execute(&f.git, &plan, f.later(), |_| {}).unwrap();
            eprintln!(
                "257 files. Inspect {elapsed:?}, apply {:?}. {summary}",
                started.elapsed() - elapsed
            );
            assert!(summary.contains("Compressed 257 files."));
            assert_eq!(
                fs::read(f.root.join("dist/file-255")).unwrap(),
                &DATA[..8192]
            );
            f.finish();
        }

        #[test]
        fn stop_after_one_when_parent_becomes_a_link() {
            let f = Fixture::new();
            let dir = f.root.join("dist/z");
            fs::create_dir(&dir).unwrap();
            fs::write(dir.join("second"), DATA).unwrap();
            let outside = f.temp.path().join("outside");
            fs::create_dir(&outside).unwrap();
            fs::write(outside.join("second"), DATA).unwrap();
            let plan = f.plan().unwrap();
            let result = execute(&f.git, &plan, f.later(), |done| {
                if done == 1 {
                    fs::rename(&dir, f.root.join("dist/original")).unwrap();
                    symlink_dir(&outside, &dir).unwrap();
                }
            });
            let refused = f.plan().is_err();
            if dir.is_symlink() {
                fs::remove_dir(&dir).unwrap();
            }
            assert!(refused);
            assert!(result.unwrap_err().contains("Compressed 1 file."));
            assert!(compressed(&f.root.join("dist/a")));
            assert!(!compressed(&outside.join("second")));
            assert_eq!(fs::read(outside.join("second")).unwrap(), DATA);
            f.finish();
        }
    }
}
