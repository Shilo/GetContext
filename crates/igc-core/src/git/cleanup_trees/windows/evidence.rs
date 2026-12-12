use super::*;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;

const EXTRA: &str = "There are ignored, untracked, nested or unexpected files. Keep this checkout.";
const DIRTY: &str = "Files or staging differ from the commit, or the index hides changes.";
const ADMIN: &str =
    "Git has a lock, an unfinished operation or extra worktree metadata. Check it before cleanup.";
const LIMIT: &str = "The checkout exceeds the cleanup verification limit.";
const RECENT: &str = "This checkout has changed within the last 24 hours.";
const MAX_BYTES: usize = 64 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Inventory(pub(super) BTreeMap<PathBuf, (ntfs::Stamp, [u8; 32])>);

pub(super) struct Scan<'a> {
    pub git: &'a Git,
    pub now: SystemTime,
    pub started: Instant,
    pub held: Vec<File>,
}

impl Scan<'_> {
    pub fn query(&self, cwd: &Path, args: &[&str], input: Option<Vec<u8>>) -> Result<Vec<u8>> {
        let mut command = command(self.git, cwd);
        command.args(args);
        let output = run_bounded(&mut command, args[0], self.started, MAX_BYTES, input)
            .map_err(|_| "Git could not complete the cleanup check.")?;
        if !output.status.success() || !output.stderr.is_empty() {
            return Err("Git could not verify the worktree and its history.".into());
        }
        Ok(output.stdout)
    }

    fn visit(
        &mut self,
        root: &Path,
        allowed: &BTreeSet<PathBuf>,
        admin: bool,
        mut check: impl FnMut(&str, &[u8]) -> Result<()>,
    ) -> Result<Inventory> {
        let fail = if admin { ADMIN } else { EXTRA };
        let mut pending = vec![(PathBuf::new(), true)];
        let mut entries = BTreeMap::new();
        let mut remaining = MAX_BYTES;
        while let Some((name, dir)) = pending.pop() {
            if self.started.elapsed() >= TIMEOUT {
                return Err(LIMIT.into());
            }
            let path = root.join(&name);
            let (file, stamp) = ntfs::checked(&path, dir)?;
            let key = name.to_str().ok_or(fail)?;
            if admin && dir != matches!(key, "" | "logs" | "refs") {
                return Err(ADMIN.into());
            }
            if !self
                .now
                .duration_since(stamp.modified)
                .is_ok_and(|age| age.as_secs() >= 86400)
            {
                return Err(RECENT.into());
            }
            let mut bytes = Vec::new();
            if dir {
                for entry in fs::read_dir(path).map_err(|_| fail)? {
                    let entry = entry.map_err(|_| fail)?;
                    let child = name.join(entry.file_name());
                    if !allowed.contains(&child) || pending.len() + entries.len() > 16_384 {
                        return Err(fail.into());
                    }
                    pending.push((child, entry.file_type().map_err(|_| fail)?.is_dir()));
                }
            } else {
                remaining = remaining
                    .checked_sub(usize::try_from(stamp.bytes).map_err(|_| LIMIT)?)
                    .ok_or(LIMIT)?;
                (&file)
                    .take(stamp.bytes + 1)
                    .read_to_end(&mut bytes)
                    .map_err(|_| fail)?;
                if bytes.len() as u64 != stamp.bytes {
                    return Err(fail.into());
                }
                check(key, &bytes)?;
            }
            self.held.push(file);
            entries.insert(name, (stamp, Sha256::digest(&bytes).into()));
        }
        Ok(Inventory(entries))
    }

    pub fn admin(
        &mut self,
        root: &Path,
        dir: &Path,
        path: &Path,
        branch: &str,
        head: &str,
    ) -> Result<Inventory> {
        let allowed = [
            "HEAD",
            "index",
            "commondir",
            "gitdir",
            "ORIG_HEAD",
            "logs",
            "logs/HEAD",
            "refs",
            "COMMIT_EDITMSG",
        ]
        .into_iter()
        .map(PathBuf::from)
        .collect();
        let mut history = BTreeSet::new();
        let mut message = None;
        let mut required = BTreeSet::from(["HEAD", "index", "commondir", "gitdir"]);
        let inventory = self.visit(dir, &allowed, true, |key, bytes| {
            required.remove(key);
            let line = bytes.strip_suffix(b"\n").ok_or(ADMIN);
            match key {
                "HEAD" if line? == format!("ref: {branch}").as_bytes() => {}
                "commondir" if line? == b"../.." => {}
                "gitdir" if pointer(line?)? == path.join(".git") => {}
                "index" if bytes.starts_with(b"DIRC") => {}
                "ORIG_HEAD" => {
                    history.insert(line?.to_vec());
                }
                "logs\\HEAD" => {
                    for record in line?.split(|&b| b == b'\n') {
                        let mut fields = record.split(|&b| b == b' ');
                        for _ in 0..2 {
                            let oid = fields.next().ok_or(ADMIN)?;
                            if oid.len() != head.len() {
                                return Err(ADMIN.into());
                            }
                            if oid.iter().any(|b| *b != b'0') {
                                history.insert(oid.to_vec());
                            }
                        }
                    }
                }
                "COMMIT_EDITMSG" => message = Some(bytes.to_vec()),
                _ => return Err(ADMIN.into()),
            }
            Ok(())
        })?;
        if !required.is_empty() {
            return Err(ADMIN.into());
        }
        if let Some(message) = message {
            let committed = self.query(
                root,
                &[
                    "log",
                    "-1",
                    "--no-show-signature",
                    "--format=%B",
                    head,
                    "--",
                ],
                None,
            )?;
            if committed.strip_suffix(b"\n") != Some(message.as_slice()) {
                return Err("A saved commit message may contain unique text.".into());
            }
        }
        let mut input = format!("^{head}\n").into_bytes();
        let start = input.len();
        for oid in history {
            if oid.len() != head.len() || !oid.iter().all(u8::is_ascii_hexdigit) {
                return Err(ADMIN.into());
            }
            if oid == head.as_bytes() {
                continue;
            }
            input.extend(oid);
            input.push(b'\n');
        }
        if !crate::git::cleanup_commits(&mut command(self.git, root), self.started, &input[start..])
        {
            return Err(ADMIN.into());
        }
        if !self
            .query(root, &["rev-list", "--max-count=1", "--stdin"], Some(input))?
            .is_empty()
        {
            return Err(
                "The worktree history includes commits outside the retained branch.".into(),
            );
        }
        Ok(inventory)
    }

    pub fn checkout(&mut self, path: &Path, admin: &Path, head: &str) -> Result<Inventory> {
        let tree = self.query(path, &["ls-tree", "-r", "-z", head], None)?;
        let mut expected = Vec::new();
        let mut allowed = BTreeSet::from([PathBuf::from(".git")]);
        let mut blobs = BTreeMap::new();
        let mut input = Vec::new();
        for row in tree.split(|&b| b == 0).filter(|row| !row.is_empty()) {
            let (info, name) = std::str::from_utf8(row)
                .map_err(|_| DIRTY)?
                .split_once('\t')
                .ok_or(DIRTY)?;
            let (mode, oid) = info
                .split_once(" blob ")
                .ok_or("This checkout contains a submodule.")?;
            if !matches!(mode, "100644" | "100755")
                || oid.len() != head.len()
                || !oid.bytes().all(|b| b.is_ascii_hexdigit())
            {
                return Err("This checkout contains a link or unsupported file.".into());
            }
            let relative = PathBuf::from(name.replace('/', "\\"));
            let valid = relative.components().all(|part| {
                matches!(part, std::path::Component::Normal(n) if !n.eq_ignore_ascii_case(".git"))
            });
            if !valid
                || blobs.len() >= 8192
                || name.contains('\\')
                || name.len() > 4096
                || relative.components().count() > 128
            {
                return Err(LIMIT.into());
            }
            for entry in relative.ancestors() {
                allowed.insert(entry.to_owned());
            }
            expected.extend(format!("H {mode} {oid} 0\t{name}\0").bytes());
            input.extend(format!("{oid}\n").bytes());
            blobs.insert(relative, oid);
        }
        if expected != self.query(path, &["ls-files", "-v", "--stage", "-z"], None)? {
            return Err(DIRTY.into());
        }
        // A stage-zero index can still be the only record of the blobs
        // needed by Git to recreate a conflict after it was resolved.
        if !self
            .query(path, &["ls-files", "--resolve-undo", "-z"], None)?
            .is_empty()
        {
            return Err("Git has saved conflict recovery data in this checkout.".into());
        }
        let data = self.query(path, &["cat-file", "--batch"], Some(input))?;
        let mut rest = data.as_slice();
        let mut objects = BTreeMap::new();
        while !rest.is_empty() {
            let end = rest.iter().position(|b| *b == b'\n').ok_or(DIRTY)?;
            let (oid, size) = std::str::from_utf8(&rest[..end])
                .map_err(|_| DIRTY)?
                .split_once(" blob ")
                .ok_or(DIRTY)?;
            let (body, tail) = rest[end + 1..]
                .split_at_checked(size.parse().map_err(|_| DIRTY)?)
                .ok_or(DIRTY)?;
            objects.insert(oid, body);
            rest = tail.strip_prefix(b"\n").ok_or(DIRTY)?;
        }
        let mut gitfile = false;
        let inventory = self.visit(path, &allowed, false, |name, bytes| {
            if name == ".git" {
                gitfile = pointer(
                    bytes
                        .strip_prefix(b"gitdir: ")
                        .and_then(|b| b.strip_suffix(b"\n"))
                        .ok_or(ADMIN)?,
                )? == admin;
                return Ok(());
            }
            let oid = blobs.remove(Path::new(name)).ok_or(EXTRA)?;
            let committed = objects.get(oid).ok_or(DIRTY)?;
            if !matches_blob(bytes, committed) {
                return Err(DIRTY.into());
            }
            Ok(())
        })?;
        if !gitfile || !blobs.is_empty() {
            return Err(DIRTY.into());
        }
        Ok(inventory)
    }
}

pub(super) fn pointer(bytes: &[u8]) -> Result<PathBuf> {
    ntfs::normalize(Path::new(std::str::from_utf8(bytes).map_err(|_| ADMIN)?))
}

fn matches_blob(actual: &[u8], expected: &[u8]) -> bool {
    if actual == expected {
        return true;
    }
    // Git for Windows may check out every LF as CRLF. No lossy clean
    // filters, mixed conversions, trimming or other transformations.
    if expected.contains(&0) || expected.windows(2).any(|w| w == b"\r\n") {
        return false;
    }
    let mut bytes = actual.iter().copied();
    expected
        .iter()
        .all(|&b| (b != b'\n' || bytes.next() == Some(b'\r')) && bytes.next() == Some(b))
        && bytes.next().is_none()
}
