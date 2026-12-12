//! Display hints only. A matching name, or even a recorded thread, says
//! nothing about who wrote the files or whether the checkout is idle.
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, Serialize)]
pub struct Origin {
    pub tool: String,
    pub evidence: String,
    pub session: Option<String>,
}

/// Pure, including for missing worktrees. Prefer the most specific folder
/// convention over a branch name, which may have been picked up by any tool.
pub fn identify(path: Option<&Path>, branch: Option<&str>) -> Option<Origin> {
    let (tool, evidence) = if let Some(tool) = path.and_then(layout) {
        (tool, "Folder layout suggests this tool".to_owned())
    } else {
        let branch = short_branch(branch?);
        let (prefix, tool) = [
            ("claude/", "Claude"),
            ("worktree-", "Claude"),
            ("codex/", "Codex"),
            ("t3/", "T3 Code"),
            ("t3code/", "T3 Code"),
            ("t3-", "T3 Code"),
            ("t3code-", "T3 Code"),
            ("grok/", "Grok Build"),
            ("cursor/", "Cursor"),
            ("copilot/", "GitHub Copilot"),
            ("opencode/", "OpenCode"),
        ]
        .into_iter()
        .find(|(prefix, _)| {
            branch
                .strip_prefix(prefix)
                .is_some_and(|suffix| match *prefix {
                    "t3-" | "t3code-" => {
                        suffix.len() == 8 && suffix.bytes().all(|b| b.is_ascii_hexdigit())
                    }
                    _ => !suffix.is_empty(),
                })
        })?;
        (
            tool,
            format!("Possible match from the {prefix} branch prefix alone"),
        )
    };
    Some(Origin {
        tool: tool.into(),
        evidence,
        session: None,
    })
}

fn short_branch(branch: &str) -> &str {
    branch.strip_prefix("refs/heads/").unwrap_or(branch)
}

fn layout(path: &Path) -> Option<&'static str> {
    if path.components().any(|c| c == Component::ParentDir) {
        return None;
    }
    // Match whole components and the checkout depth, never a substring or
    // any descendant (e.g. a nested checkout under an agent's worktree).
    let parent = path.parent()?;
    let group = parent.parent()?;
    [
        (parent, ".claude/worktrees", "Claude"),
        (parent, ".t3-worktrees", "T3 Code"),
        (group, ".t3/worktrees", "T3 Code"),
        (group, ".codex/worktrees", "Codex"),
        (group, ".grok/worktrees", "Grok Build"),
        (group, ".cursor/worktrees", "Cursor"),
        (group, "opencode/worktree", "OpenCode"),
    ]
    .into_iter()
    .find_map(|(root, suffix, tool)| {
        let mut parts = root.iter().rev();
        Path::new(suffix)
            .iter()
            .rev()
            .all(|expected| {
                parts.next().is_some_and(|actual| {
                    actual == expected || (cfg!(windows) && actual.eq_ignore_ascii_case(expected))
                })
            })
            .then_some(tool)
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CodexOwner {
    version: u8,
    owner_thread_id: String,
}

/// Explicit opt-in only. Read the dedicated Codex record for this checkout,
/// never a chat index, transcript, title, profile, or global settings file.
/// The caller supplies a trusted local home and a registered checkout.
/// Return no match on ambiguity, even when a branch name looks convincing.
pub fn registered_session(
    home: &Path,
    path: &Path,
    branch: Option<&str>,
    admin: &Path,
) -> Option<Origin> {
    read_session(home, path, branch, Some(admin))
}

#[cfg(test)]
fn session(home: &Path, path: &Path, branch: Option<&str>) -> Option<Origin> {
    read_session(home, path, branch, None)
}

fn read_session(
    home: &Path,
    path: &Path,
    branch: Option<&str>,
    expected_admin: Option<&Path>,
) -> Option<Origin> {
    let bucket = path.parent()?;
    let id = bucket.file_name()?.to_str()?;
    if id.len() != 4
        || !id.bytes().all(|b| b.is_ascii_hexdigit())
        || plain(bucket.parent()?) != plain(&home.join(".codex/worktrees"))
        || !local(path)
    {
        return None;
    }
    let checkout = super::filesystem::directory(path).ok()?;
    let marker = checkout.join(".git");
    let pointer = small_file(&marker)?;
    let admin = Path::new(pointer.strip_prefix("gitdir: ")?);
    if expected_admin.is_some_and(|expected| plain(expected) != plain(admin))
        || !admin.parent()?.ends_with(".git/worktrees")
        || !local(admin)
    {
        return None;
    }
    let admin = super::filesystem::directory(admin).ok()?;
    // Never resolve a third path supplied by gitdir or commondir.
    let back = small_file(&admin.join("gitdir"))?;
    if plain(Path::new(&back)) != plain(&marker) || small_file(&admin.join("commondir"))? != "../.."
    {
        return None;
    }
    let head = small_file(&admin.join("HEAD"))?;
    match branch {
        Some(name) if head.strip_prefix("ref: refs/heads/")? == short_branch(name) => {}
        None if super::registration::valid_oid(head.as_bytes()) => {}
        _ => return None,
    }

    let record = small_file(&admin.join("codex-thread.json"))?;
    if !record.trim_start().starts_with('{') {
        return None;
    }
    let owner: CodexOwner = serde_json::from_str(&record).ok()?;
    if owner.version != 1 || !uuid(&owner.owner_thread_id) || small_file(&marker)? != pointer {
        return None;
    }
    Some(Origin {
        tool: "Codex".into(),
        evidence: "This worktree’s Git metadata lists a Codex thread".into(),
        session: Some(owner.owner_thread_id),
    })
}

// Git typically writes C:/... while Rust canonicalizes to a verbatim path.
// Preserve case, including on Windows volumes with case-sensitive directories.
pub(super) fn plain(path: &Path) -> PathBuf {
    #[cfg(windows)]
    if let Some(value) = path.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
        return PathBuf::from(value);
    }
    path.to_owned()
}

fn local(path: &Path) -> bool {
    if !path.is_absolute()
        || path.as_os_str().as_encoded_bytes().starts_with(b"//")
        || path.components().count() > 128
    {
        return false;
    }
    #[cfg(windows)]
    {
        use std::path::Prefix;
        use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
        use windows_sys::Win32::System::WindowsProgramming::DRIVE_FIXED;

        let Some(Component::Prefix(prefix)) = path.components().next() else {
            return false;
        };
        let (Prefix::Disk(drive) | Prefix::VerbatimDisk(drive)) = prefix.kind() else {
            return false;
        };
        let root = [u16::from(drive), b':' as u16, b'\\' as u16, 0];
        // SAFETY: root is a NUL-terminated drive root, alive for this call.
        if unsafe { GetDriveTypeW(root.as_ptr()) } != DRIVE_FIXED {
            return false;
        }
    }
    path.components().all(|c| match c {
        Component::ParentDir => false,
        Component::Normal(s) => s
            .to_str()
            .is_some_and(|s| !s.contains([':', '\0', '\n', '\r'])),
        _ => true,
    })
}

fn small_file(path: &Path) -> Option<String> {
    const MAX: u64 = 8192;
    let before = fs::symlink_metadata(path).ok()?;
    if !before.is_file() || before.len() > MAX {
        return None;
    }
    let mut options = File::options();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT;
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let file = options.open(path).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() != before.len() || !single_file(&file, &meta) {
        return None;
    }
    let mut s = String::new();
    file.take(MAX + 1).read_to_string(&mut s).ok()?;
    if s.len() as u64 != meta.len() {
        return None;
    }
    s.truncate(s.trim_end_matches(['\r', '\n']).len());
    Some(s)
}

#[cfg(windows)]
fn single_file(file: &File, meta: &fs::Metadata) -> bool {
    use std::os::windows::{fs::MetadataExt, io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_REPARSE_POINT, GetFileInformationByHandle,
    };
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the open file owns the handle and info is writable.
    let ok = unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) };
    ok != 0
        && info.nNumberOfLinks == 1
        && meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0
}

#[cfg(unix)]
fn single_file(_: &File, meta: &fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    meta.nlink() == 1
}

fn uuid(s: &str) -> bool {
    s.len() == 36
        && s.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
        && s.bytes().any(|b| b != b'-' && b != b'0')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_layouts_only_and_never_infer_a_session() {
        for (path, tool) in [
            ("p/.claude/worktrees/feature", "Claude"),
            ("p/.t3-worktrees/legacy", "T3 Code"),
            ("h/.t3/worktrees/p/t3-abcdef12-12345678abcdef12", "T3 Code"),
            ("h/.codex/worktrees/abcd/p", "Codex"),
            ("h/.grok/worktrees/p/topic", "Grok Build"),
            ("h/.cursor/worktrees/p/topic", "Cursor"),
            ("h/.local/share/opencode/worktree/aa00bb/topic", "OpenCode"),
        ] {
            let hint = identify(Some(Path::new(path)), Some("copilot/old")).unwrap();
            assert_eq!(hint.tool, tool);
            assert!(hint.session.is_none() && hint.evidence.contains("suggests"));
        }
        for path in [
            "p/not.claude/worktrees/x",
            "p/.t3/worktrees/repo",
            "p/.codex/worktrees/abcd/p/deeper",
            "p/.grok/worktrees/a/../b",
        ] {
            assert!(identify(Some(Path::new(path)), None).is_none());
        }
    }

    #[test]
    fn only_local_branch_prefixes_count_as_weak_evidence() {
        for (name, tool) in [
            ("refs/heads/claude/topic", "Claude"),
            ("worktree-x", "Claude"),
            ("t3/deep/topic", "T3 Code"),
            ("t3-0f123abc", "T3 Code"),
            ("t3code/topic", "T3 Code"),
            ("codex/x", "Codex"),
            ("copilot/x", "GitHub Copilot"),
            ("cursor/x", "Cursor"),
            ("grok/x", "Grok Build"),
            ("opencode/x", "OpenCode"),
        ] {
            let hint = identify(None, Some(name)).unwrap();
            assert_eq!(hint.tool, tool);
            assert!(hint.evidence.contains("prefix alone") && hint.session.is_none());
        }
        for name in [
            "",
            "t3/",
            "worktree-",
            "grokish",
            "t3-team",
            "feat/claude/x",
            "refs/remotes/origin/codex/x",
        ] {
            assert!(identify(None, Some(name)).is_none());
        }
    }

    const ID: &str = "019435ed-8765-7abc-a58e-f930450d8439";

    // Synthetic pointer files only, no Git process, agent, or user data.
    fn fixture() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let home = tempfile::tempdir().unwrap();
        let tree = home.path().join(".codex/worktrees/ab09/project");
        let admin = home.path().join("space ü/.git/worktrees/project");
        fs::create_dir_all(&tree).unwrap();
        fs::create_dir_all(&admin).unwrap();
        fs::write(tree.join(".git"), format!("gitdir: {}\n", admin.display())).unwrap();
        fs::write(
            admin.join("gitdir"),
            format!("{}\n", tree.join(".git").display()),
        )
        .unwrap();
        fs::write(admin.join("commondir"), "../..\n").unwrap();
        fs::write(admin.join("HEAD"), "a".repeat(40)).unwrap();
        fs::write(
            admin.join("codex-thread.json"),
            format!(r#"{{"version":1,"ownerThreadId":"{ID}"}}"#),
        )
        .unwrap();
        (home, tree, admin)
    }

    #[test]
    fn dedicated_record_requires_matching_checkout_and_head() {
        let (home, path, admin) = fixture();
        let origin = session(home.path(), &path, None).unwrap();
        assert!(registered_session(home.path(), &path, None, &admin).is_some());
        assert!(
            registered_session(home.path(), &path, None, &admin.with_file_name("other")).is_none()
        );
        assert_eq!(origin.session.as_deref(), Some(ID));
        assert_eq!(origin.tool, "Codex");
        assert!(session(home.path().parent().unwrap(), &path, None).is_none());
        assert!(session(home.path(), &path, Some("codex/fix")).is_none());
        fs::write(admin.join("HEAD"), "ref: refs/heads/codex/fix\n").unwrap();
        assert!(session(home.path(), &path, Some("refs/heads/codex/fix")).is_some());
        assert!(session(home.path(), &path, Some("codex/other")).is_none());
        fs::write(admin.join("gitdir"), "another/project/.git\n").unwrap();
        assert!(session(home.path(), &path, Some("codex/fix")).is_none());
    }

    #[test]
    fn canonical_checkout_matches_git_slashes_but_not_stale_registration() {
        let (home, path, admin) = fixture();
        let canonical = fs::canonicalize(&path).unwrap();
        let git_path = |p: &Path| plain(p).to_string_lossy().replace('\\', "/");
        fs::write(path.join(".git"), format!("gitdir: {}\n", git_path(&admin))).unwrap();
        fs::write(admin.join("gitdir"), format!("{}/.git\n", git_path(&path))).unwrap();
        assert!(session(home.path(), &canonical, None).is_some());
        fs::write(admin.join("commondir"), "../unrelated\n").unwrap();
        assert!(session(home.path(), &canonical, None).is_none());
        fs::write(admin.join("commondir"), "../..\n").unwrap();
        fs::write(admin.join("gitdir"), format!("{}2/.git\n", git_path(&path))).unwrap();
        assert!(session(home.path(), &canonical, None).is_none());
    }

    #[test]
    fn reject_unknown_missing_oversized_and_linked_records() {
        let (home, path, admin) = fixture();
        let owner = admin.join("codex-thread.json");
        fs::hard_link(&owner, admin.join("other")).unwrap();
        assert!(session(home.path(), &path, None).is_none());
        fs::remove_file(&owner).unwrap();
        assert!(session(home.path(), &path, None).is_none());
        for value in [
            format!(r#"{{"version":2,"ownerThreadId":"{ID}"}}"#),
            format!(r#"[1,"{ID}"]"#),
            format!(r#"{{"version":1,"ownerThreadId":"{ID}","extra":1}}"#),
            format!(
                r#"{{"version":1,"ownerThreadId":"{ID}"}}{}"#,
                " ".repeat(8192)
            ),
            r#"{"version":1,"ownerThreadId":"https://example.org"}"#.into(),
            r#"{"version":1,"ownerThreadId":"00000000-0000-0000-0000-000000000000"}"#.into(),
        ] {
            fs::write(&owner, value).unwrap();
            assert!(session(home.path(), &path, None).is_none());
        }
    }

    #[test]
    fn no_relative_or_network_pointer_resolution() {
        let (home, path, _) = fixture();
        for target in [
            "../other/.git/worktrees/x",
            "//example.invalid/repo/.git/worktrees/x",
            r"\\?\UNC\example.invalid\repo\.git\worktrees\x",
        ] {
            fs::write(path.join(".git"), format!("gitdir: {target}")).unwrap();
            assert!(session(home.path(), &path, None).is_none());
        }
    }
}
