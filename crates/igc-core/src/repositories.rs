//! Git-confirmed repository metadata and checkout resolution.

use std::collections::HashSet;
use std::ffi::OsStr;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckoutIdentity {
    pub root: PathBuf,
    /// Canonical repository key shared by the main and linked checkouts.
    pub common_dir: PathBuf,
    pub bare: bool,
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
        f.write_str(self.0)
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
            Self::NotCheckoutRoot => f.write_str("Path is not an exact Git checkout root"),
            Self::UnknownCheckout => {
                f.write_str("Checkout is absent from the repository inventory")
            }
            Self::UnavailableCheckout => {
                f.write_str("Checkout does not have an available working tree")
            }
            Self::RepositoryChanged => {
                f.write_str("Checkout now belongs to a different repository")
            }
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
    for tree in &mut worktrees {
        if !tree.prunable
            && let Ok(path) = canonicalize(&tree.path)
        {
            tree.path = path;
        }
    }
    if let Some(main) = worktrees.first_mut()
        && !selected.bare
        && main.path == selected.common_dir
    {
        // Git can report the administrative directory for a main checkout
        // with a separate Git directory, including initialized submodules.
        let admin = git(
            &mut read,
            &selected.root,
            ["rev-parse", "--absolute-git-dir"],
        )?;
        let admin = utf8(&admin)
            .and_then(output_path)
            .map_err(RepositoryError::Output)?;
        if canonicalize(&admin).map_err(RepositoryError::Filesystem)? == selected.common_dir {
            main.path = selected.root.clone();
        }
    }
    let mut seen = HashSet::new();
    worktrees.retain(|tree| seen.insert(tree.path.clone()));
    if !worktrees
        .iter()
        .any(|tree| tree.path == selected.root && tree.bare == selected.bare && !tree.prunable)
    {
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
        if known.bare || known.prunable {
            return Err(RepositoryError::UnavailableCheckout);
        }
        let root = canonicalize(requested).map_err(RepositoryError::Filesystem)?;
        if root != known.path {
            return Err(RepositoryError::RepositoryChanged);
        }
        let current = identify(root, &mut read)?;
        if current.bare || current.common_dir != self.selected.common_dir {
            return Err(RepositoryError::RepositoryChanged);
        }
        Ok(current)
    }
}

fn identify<E>(
    root: PathBuf,
    read: &mut impl FnMut(&Path, &[&OsStr]) -> Result<Vec<u8>, E>,
) -> Result<CheckoutIdentity, RepositoryError<E>> {
    // Git emits the common directory last so a newline in a filesystem name
    // cannot be mistaken for one of the fixed fields above it.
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
    let common_dir = output_path(common_dir).map_err(RepositoryError::Output)?;
    let common_dir = canonicalize(&common_dir).map_err(RepositoryError::Filesystem)?;
    if bare && common_dir != root {
        return Err(RepositoryError::NotCheckoutRoot);
    }
    Ok(CheckoutIdentity {
        root,
        common_dir,
        bare,
    })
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
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return false;
        }
    }
    metadata.is_file()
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
