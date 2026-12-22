//! Git-confirmed repository metadata and checkout resolution.

use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::fmt;
use std::fs;
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckoutIdentity {
    pub root: PathBuf,
    /// Canonical repository key shared by the main and linked checkouts.
    pub common_dir: PathBuf,
    pub bare: bool,
    #[serde(default)]
    pub git_dir: PathBuf,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Repository {
    /// The exact checkout supplied to `inspect`, which may itself be linked.
    pub selected: CheckoutIdentity,
    /// Main checkout first, followed by Git's registered linked worktrees.
    pub worktrees: Vec<Worktree>,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Worktree {
    /// Canonical when accessible in an inventory, otherwise Git's recorded path.
    pub path: PathBuf,
    pub is_main: bool,
    pub bare: bool,
    pub head: Option<String>,
    /// A short local branch name or a full ref for a custom symbolic HEAD.
    pub branch: Option<String>,
    pub detached: bool,
    pub locked: bool,
    pub lock_reason: Option<String>,
    pub prunable: bool,
    pub prune_reason: Option<String>,
    /// Registered administrative directory, retained when a checkout is absent.
    #[serde(default)]
    pub git_dir: Option<PathBuf>,
    #[serde(default)]
    pub present: bool,
}

impl Worktree {
    pub fn available(&self) -> bool {
        !self.bare && !self.prunable && self.present && self.git_dir.is_some()
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Submodule {
    pub name: String,
    /// Declared checkout-relative path. Inventory does not open this path.
    pub path: PathBuf,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ParseError(&'static str);

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Git described this repository in a form the app does not know ({}).",
            self.0
        )
    }
}

impl std::error::Error for ParseError {}

#[derive(Debug)]
pub enum RepositoryError<E> {
    Git(E),
    Filesystem(io::Error),
    Output(ParseError),
    NotCheckoutRoot,
    UnknownCheckout,
    UnavailableCheckout,
    RepositoryChanged,
}

impl<E: fmt::Display> fmt::Display for RepositoryError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Git(error) => write!(f, "{error}"),
            Self::Filesystem(error) => write!(f, "{error}"),
            Self::Output(error) => write!(f, "{error}"),
            Self::NotCheckoutRoot => {
                f.write_str("This folder is not the top folder of a Git checkout.")
            }
            Self::UnknownCheckout => {
                f.write_str("Git no longer lists this checkout. Refresh the repository list.")
            }
            Self::UnavailableCheckout => f.write_str(
                "The folder of this checkout is not available. Refresh the repository list.",
            ),
            Self::RepositoryChanged => f.write_str(
                "This folder now belongs to a different repository. Refresh the repository list.",
            ),
        }
    }
}

impl<E: std::error::Error + 'static> std::error::Error for RepositoryError<E> {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Git(error) => Some(error),
            Self::Filesystem(error) => Some(error),
            Self::Output(error) => Some(error),
            _ => None,
        }
    }
}

/// Confirm a discovery candidate and enumerate its registered worktrees.
///
/// The injected reader must use the supplied directory as the Git working
/// directory, clear inherited repository overrides, enforce the application's
/// background Git flags, and return Git failures (including dubious ownership).
pub fn inspect<E>(
    candidate: &Path,
    mut read: impl FnMut(&Path, &[&OsStr]) -> Result<Vec<u8>, E>,
) -> Result<Repository, RepositoryError<E>> {
    let root = canonicalize(candidate).map_err(RepositoryError::Filesystem)?;
    let selected = identify(root, &mut read)?;
    let output = git(
        &mut read,
        &selected.root,
        ["worktree", "list", "--porcelain", "-z"],
    )?;
    let mut worktrees = parse_worktree_porcelain(&output).map_err(RepositoryError::Output)?;
    let admins = linked_admins(&selected.common_dir);
    for tree in &mut worktrees {
        // The Git registry can report the common directory for a main worktree
        // using a separate Git directory. Only an exact checkout can supply
        // the missing working-tree path.
        if tree.is_main && !selected.bare && selected.git_dir == selected.common_dir {
            tree.path = selected.root.clone();
        } else if let Some(path) = canonical_registered_folder(&tree.path) {
            tree.path = path;
        }
        tree.git_dir = if tree.is_main {
            Some(selected.common_dir.clone())
        } else {
            admins.get(&registry_spelling(&tree.path)).cloned()
        };
        tree.present = !tree.bare
            && !tree.prunable
            && tree.git_dir.as_ref().is_some_and(|admin| {
                checkout_marker_matches(&tree.path, admin, &selected.common_dir)
            });
    }
    let mut seen = HashSet::new();
    worktrees.retain(|tree| seen.insert(tree.path.clone()));
    if !worktrees.iter().any(|tree| {
        tree.path == selected.root
            && tree.bare == selected.bare
            && (tree.bare || tree.available())
            && tree.git_dir.as_ref() == Some(&selected.git_dir)
    }) {
        return Err(RepositoryError::UnknownCheckout);
    }
    Ok(Repository {
        selected,
        worktrees,
    })
}

impl Repository {
    /// Revalidate a path from this inventory before requesting Git status.
    /// Use the emitted path so a redirected checkout cannot select another
    /// inventory entry. A later Git read must still handle filesystem races.
    pub fn resolve_checkout<E>(
        &self,
        requested: &Path,
        mut read: impl FnMut(&Path, &[&OsStr]) -> Result<Vec<u8>, E>,
    ) -> Result<CheckoutIdentity, RepositoryError<E>> {
        let known = self
            .worktrees
            .iter()
            .find(|tree| tree.path == requested)
            .ok_or(RepositoryError::UnknownCheckout)?;
        if !known.available() {
            return Err(RepositoryError::UnavailableCheckout);
        }
        let root = canonicalize(requested).map_err(RepositoryError::Filesystem)?;
        if root != known.path {
            return Err(RepositoryError::RepositoryChanged);
        }
        let current = identify(root, &mut read)?;
        if current.bare
            || current.common_dir != self.selected.common_dir
            || known.git_dir.as_ref() != Some(&current.git_dir)
            || !checkout_marker_matches(&current.root, &current.git_dir, &current.common_dir)
        {
            return Err(RepositoryError::RepositoryChanged);
        }
        Ok(current)
    }
}

fn identify<E>(
    root: PathBuf,
    read: &mut impl FnMut(&Path, &[&OsStr]) -> Result<Vec<u8>, E>,
) -> Result<CheckoutIdentity, RepositoryError<E>> {
    // On Unix each path has its own output so embedded newlines stay intact.
    // Git for Windows paths cannot contain newlines, so one query can emit both.
    let output = git(
        read,
        &root,
        [
            "rev-parse",
            "--is-bare-repository",
            "--is-inside-work-tree",
            "--show-cdup",
            "--path-format=absolute",
            "--git-common-dir",
            #[cfg(windows)]
            "--absolute-git-dir",
        ],
    )?;
    let output = utf8(&output).map_err(RepositoryError::Output)?;
    let (bare, common_dir) = if let Some(path) = output.strip_prefix("true\nfalse\n") {
        // Git omits show-cdup outside a working tree.
        (true, path)
    } else if let Some(path) = output.strip_prefix("false\ntrue\n\n") {
        (false, path)
    } else if output.starts_with("false\n") {
        return Err(RepositoryError::NotCheckoutRoot);
    } else {
        return Err(RepositoryError::Output(ParseError(
            "Invalid rev-parse output",
        )));
    };
    #[cfg(windows)]
    let (common_dir, git_dir) = common_dir
        .split_once('\n')
        .filter(|(_, git_dir)| {
            git_dir
                .strip_suffix('\n')
                .is_some_and(|path| !path.contains('\n'))
        })
        .ok_or(RepositoryError::Output(ParseError(
            "Invalid rev-parse directory fields",
        )))?;
    #[cfg(windows)]
    let common_dir = absolute_path(common_dir).ok_or(RepositoryError::Output(ParseError(
        "Invalid common directory",
    )))?;
    #[cfg(not(windows))]
    let common_dir = output_path(common_dir).map_err(RepositoryError::Output)?;
    let common_dir = canonicalize(&common_dir).map_err(RepositoryError::Filesystem)?;
    if bare && common_dir != root {
        return Err(RepositoryError::NotCheckoutRoot);
    }
    #[cfg(not(windows))]
    let output = git(read, &root, ["rev-parse", "--absolute-git-dir"])?;
    #[cfg(not(windows))]
    let git_dir = utf8(&output).map_err(RepositoryError::Output)?;
    let git_dir = output_path(git_dir).map_err(RepositoryError::Output)?;
    let git_dir = canonicalize(&git_dir).map_err(RepositoryError::Filesystem)?;
    Ok(CheckoutIdentity {
        root,
        common_dir,
        bare,
        git_dir,
    })
}

fn registry_spelling(path: &Path) -> PathBuf {
    #[cfg(windows)]
    if let Some(path) = path.to_str() {
        if let Some(unc) = path.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!(r"\\{unc}"));
        }
        if let Some(drive) = path.strip_prefix(r"\\?\")
            && drive.as_bytes().get(1) == Some(&b':')
        {
            return PathBuf::from(drive);
        }
    }
    path.components().collect()
}

fn linked_admins(common: &Path) -> HashMap<PathBuf, PathBuf> {
    let directory = common.join("worktrees");
    let mut admins = HashMap::new();
    if canonicalize(&directory).is_ok_and(|path| path == directory)
        && let Ok(entries) = fs::read_dir(&directory)
    {
        for entry in entries.flatten() {
            let admin = entry.path();
            if !canonicalize(&admin).is_ok_and(|path| path == admin) {
                continue;
            }
            if let Some(marker) = read_pointer(&admin.join("gitdir"), "") {
                let marker = admin.join(marker);
                if let Some(path) = marker
                    .parent()
                    .filter(|_| marker.file_name() == Some(OsStr::new(".git")))
                {
                    let canonical = canonical_registered_folder(path);
                    let key = registry_spelling(canonical.as_deref().unwrap_or(path));
                    // Duplicate registrations are ambiguous until Git repairs them.
                    admins
                        .entry(key)
                        .and_modify(|value| *value = None)
                        .or_insert(Some(admin));
                }
            }
        }
    }
    admins
        .into_iter()
        .filter_map(|(path, admin)| Some((path, admin?)))
        .collect()
}

fn canonical_registered_folder(path: &Path) -> Option<PathBuf> {
    crate::discovery::canonical_folder(path).ok()?;
    canonicalize(path).ok()
}

fn linked_registration_matches(root: &Path, admin: &Path) -> bool {
    read_pointer(&admin.join("gitdir"), "").is_some_and(|marker| {
        canonicalize(&admin.join(marker)).is_ok_and(|path| path == root.join(".git"))
    })
}

pub fn checkout_marker_matches(root: &Path, git_dir: &Path, common_dir: &Path) -> bool {
    if root == common_dir || !canonicalize(root).is_ok_and(|path| path == root) {
        return false;
    }
    let marker = root.join(".git");
    let Ok(metadata) = fs::symlink_metadata(&marker) else {
        return false;
    };
    if is_link(&metadata)
        || !fs::symlink_metadata(git_dir.join("HEAD")).is_ok_and(|metadata| regular_file(&metadata))
    {
        return false;
    }
    let target = if metadata.is_dir() {
        marker
    } else if let Some(target) = read_pointer(&marker, "gitdir: ") {
        root.join(target)
    } else {
        return false;
    };
    canonicalize(&target).is_ok_and(|target| target == git_dir)
        && (git_dir == common_dir
            || (git_dir.parent() == Some(common_dir.join("worktrees").as_path())
                && read_pointer(&git_dir.join("commondir"), "").is_some_and(|target| {
                    canonicalize(&git_dir.join(target)).is_ok_and(|path| path == common_dir)
                })
                && linked_registration_matches(root, git_dir)))
}

pub(crate) fn read_pointer(path: &Path, prefix: &str) -> Option<PathBuf> {
    const MAX: u64 = 128 * 1024;
    let metadata = fs::symlink_metadata(path).ok()?;
    if !regular_file(&metadata) || metadata.len() > MAX {
        return None;
    }
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(0x0020_0000); // FILE_FLAG_OPEN_REPARSE_POINT
    }
    let file = options.open(path).ok()?;
    if !regular_file(&file.metadata().ok()?) {
        return None;
    }
    let mut text = String::new();
    file.take(MAX + 1).read_to_string(&mut text).ok()?;
    let target = text.strip_prefix(prefix)?.trim_end_matches(['\r', '\n']);
    (text.len() as u64 <= MAX && !target.is_empty() && !target.contains(['\0', '\r', '\n']))
        .then(|| PathBuf::from(target))
}

fn git<E, const N: usize>(
    read: &mut impl FnMut(&Path, &[&OsStr]) -> Result<Vec<u8>, E>,
    root: &Path,
    args: [&str; N],
) -> Result<Vec<u8>, RepositoryError<E>> {
    read(root, &args.map(OsStr::new)).map_err(RepositoryError::Git)
}

fn canonicalize(path: &Path) -> io::Result<PathBuf> {
    // Resolve aliases through the filesystem. Keep Windows verbatim drive and
    // UNC prefixes, and preserve case-distinct names on case-sensitive volumes.
    let canonical = fs::canonicalize(path)?;
    if canonical.to_str().is_none() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Path is not UTF-8",
        ));
    }
    Ok(canonical)
}

fn utf8(output: &[u8]) -> Result<&str, ParseError> {
    std::str::from_utf8(output).map_err(|_| ParseError("Git metadata is not UTF-8"))
}

fn absolute_path(path: &str) -> Option<PathBuf> {
    if path.contains('\0') {
        return None;
    }
    let path = Path::new(path);
    path.is_absolute().then(|| path.components().collect())
}

fn output_path(output: &str) -> Result<PathBuf, ParseError> {
    output
        .strip_suffix('\n')
        .and_then(absolute_path)
        .ok_or(ParseError("Invalid Git directory"))
}

/// Parse `git worktree list --porcelain -z`. Git guarantees that the first
/// record represents the main checkout (or bare repository).
pub fn parse_worktree_porcelain(output: &[u8]) -> Result<Vec<Worktree>, ParseError> {
    let output = utf8(output)?;
    if output.is_empty() {
        return Ok(Vec::new());
    }
    let output = output
        .strip_suffix('\0')
        .ok_or(ParseError("Unterminated worktree field"))?;
    let mut trees = Vec::new();
    let mut current = None;
    for field in output.split('\0') {
        if field.is_empty() {
            let tree: Worktree = current.take().ok_or(ParseError("Empty worktree record"))?;
            let valid = if tree.bare {
                tree.is_main && tree.head.is_none() && tree.branch.is_none() && !tree.detached
            } else {
                tree.head.is_some() && (tree.branch.is_some() ^ tree.detached)
            };
            if !valid {
                return Err(ParseError("Invalid worktree HEAD state"));
            }
            trees.push(tree);
            continue;
        }
        let (key, value) = field
            .split_once(' ')
            .map_or((field, None), |(k, v)| (k, Some(v)));
        if key == "worktree" {
            if current.is_some() {
                return Err(ParseError("Unterminated worktree record"));
            }
            let path = value
                .and_then(absolute_path)
                .ok_or(ParseError("Invalid worktree path"))?;
            current = Some(Worktree {
                path,
                is_main: trees.is_empty(),
                ..Worktree::default()
            });
            continue;
        }
        let tree = current
            .as_mut()
            .ok_or(ParseError("Missing worktree path"))?;
        match key {
            "HEAD" if tree.head.is_none() => {
                let oid = value.filter(|oid| {
                    (oid.len() == 40 || oid.len() == 64)
                        && oid.bytes().all(|byte| byte.is_ascii_hexdigit())
                });
                tree.head = Some(
                    oid.ok_or(ParseError("Invalid worktree object ID"))?
                        .to_owned(),
                );
            }
            "branch" if tree.branch.is_none() => {
                let branch = value
                    .filter(|name| name.starts_with("refs/") && !name.ends_with('/'))
                    .ok_or(ParseError("Invalid worktree branch"))?;
                tree.branch = Some(
                    branch
                        .strip_prefix("refs/heads/")
                        .unwrap_or(branch)
                        .to_owned(),
                );
            }
            "bare" if !tree.bare && value.is_none() => tree.bare = true,
            "detached" if !tree.detached && value.is_none() => tree.detached = true,
            "locked" if !tree.locked => {
                tree.locked = true;
                tree.lock_reason = value.map(str::to_owned);
            }
            "prunable" if !tree.prunable => {
                tree.prunable = true;
                tree.prune_reason = value.map(str::to_owned);
            }
            "HEAD" | "branch" | "bare" | "detached" | "locked" | "prunable" => {
                return Err(ParseError("Duplicate or invalid worktree field"));
            }
            _ => {} // Future Git versions may add attributes.
        }
    }
    if current.is_some() {
        return Err(ParseError("Unterminated worktree record"));
    }
    Ok(trees)
}

/// Inventory declarations from this checkout's regular `.gitmodules` file.
/// A missing file or bare checkout has no declarations. Includes are disabled.
pub fn read_submodules<E>(
    checkout: &CheckoutIdentity,
    mut read: impl FnMut(&Path, &[&OsStr]) -> Result<Vec<u8>, E>,
) -> Result<Vec<Submodule>, RepositoryError<E>> {
    if checkout.bare {
        return Ok(Vec::new());
    }
    match fs::symlink_metadata(checkout.root.join(".gitmodules")) {
        Ok(metadata) if regular_file(&metadata) => {}
        Ok(_) => {
            return Err(RepositoryError::Filesystem(io::Error::new(
                io::ErrorKind::InvalidData,
                ".gitmodules is not a regular file",
            )));
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(RepositoryError::Filesystem(error)),
    }
    let output = git(
        &mut read,
        &checkout.root,
        [
            "config",
            "--null",
            "--no-includes",
            "--file",
            ".gitmodules",
            "--list",
        ],
    )?;
    parse_submodule_config(&output).map_err(RepositoryError::Output)
}

fn regular_file(metadata: &fs::Metadata) -> bool {
    metadata.is_file() && !is_link(metadata)
}

fn is_link(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    metadata.is_symlink()
}

/// Parse NUL-delimited `git config --list` output. Git separates each key
/// and value with a newline and handles quoting before emitting the value.
pub fn parse_submodule_config(output: &[u8]) -> Result<Vec<Submodule>, ParseError> {
    let output = utf8(output)?;
    if !output.is_empty() && !output.ends_with('\0') {
        return Err(ParseError("Unterminated Git config record"));
    }
    let mut modules = Vec::new();
    for entry in output.split_terminator('\0') {
        let (key, value) = entry
            .split_once('\n')
            .map_or((entry, None), |(k, v)| (k, Some(v)));
        let Some(name) = key
            .strip_prefix("submodule.")
            .and_then(|key| key.strip_suffix(".path"))
        else {
            continue;
        };
        let path = value
            .filter(|value| !value.is_empty())
            .map(Path::new)
            .ok_or(ParseError("Missing submodule path"))?;
        if name.is_empty()
            || !path
                .components()
                .all(|part| matches!(part, Component::Normal(_)))
        {
            return Err(ParseError("Invalid submodule declaration"));
        }
        modules.push(Submodule {
            name: name.to_owned(),
            path: path.to_owned(),
        });
    }
    Ok(modules)
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum AgentTool {
    Claude,
    Codex,
    T3Code,
    Cursor,
    Copilot,
}

/// Optional tool conventions supplied by settings. All matches are display hints.
#[derive(Debug, Default)]
pub struct ToolSignatures {
    /// Worktree locations, including `<custom CODEX_HOME>/worktrees`.
    pub worktree_roots: Vec<(PathBuf, AgentTool)>,
    pub branch_prefixes: Vec<(String, AgentTool)>,
}

impl ToolSignatures {
    pub fn label(&self, tree: &Worktree) -> Option<AgentTool> {
        use AgentTool::*;
        for (root, tool) in &self.worktree_roots {
            if root.is_absolute() {
                let canonical = canonicalize(root);
                let root = canonical.as_deref().unwrap_or(root);
                if tree.path != root && tree.path.starts_with(root) {
                    return Some(*tool);
                }
            }
        }
        if !tree.is_main {
            for (components, tool) in [
                (&[".claude", "worktrees"][..], Claude),
                (&[".codex", "worktrees"][..], Codex),
                (&[".t3", "worktrees"][..], T3Code),
                (&[".t3-worktrees"][..], T3Code),
            ] {
                if has_directory_signature(&tree.path, components) {
                    return Some(tool);
                }
            }
        }
        let branch = tree.branch.as_deref()?;
        self.branch_prefixes
            .iter()
            .find(|(prefix, _)| !prefix.is_empty() && branch.starts_with(prefix))
            .map(|(_, tool)| *tool)
            .or_else(|| {
                [
                    ("claude/", Claude),
                    ("worktree-", Claude),
                    ("codex/", Codex),
                    ("t3/", T3Code),
                    ("t3code/", T3Code),
                    ("cursor/", Cursor),
                    ("copilot/", Copilot),
                ]
                .into_iter()
                .find(|(prefix, _)| branch.starts_with(prefix))
                .map(|(_, tool)| tool)
            })
    }
}

fn has_directory_signature(path: &Path, signature: &[&str]) -> bool {
    path.parent().is_some_and(|parent| {
        let components: Vec<_> = parent.iter().collect();
        components.windows(signature.len()).any(|window| {
            window.iter().zip(signature).all(|(actual, expected)| {
                if cfg!(windows) {
                    actual.eq_ignore_ascii_case(expected)
                } else {
                    actual == expected
                }
            })
        })
    })
}
