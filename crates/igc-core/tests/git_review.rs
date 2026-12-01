use igc_core::git::{
    Git, LineEndings, LocalDiff, REVIEW_FILE_LIMIT, ReviewChangeKind, ReviewError, TreeKind,
};
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use tempfile::TempDir;

struct Repo {
    git: Git,
    _temp: TempDir,
    path: PathBuf,
}

impl Repo {
    fn new() -> Self {
        Self::with_format("sha1")
    }

    fn with_format(format: &str) -> Self {
        let git = Git::detect().unwrap();
        let temp = TempDir::new().unwrap();
        let path = temp.path().join("review fixture");
        fs::create_dir(&path).unwrap();
        let repo = Self {
            git,
            _temp: temp,
            path,
        };
        repo.run(&["init", "-b", "main", &format!("--object-format={format}")]);
        for (key, value) in [
            ("user.name", "Fixture"),
            ("user.email", "fixture@example.invalid"),
            ("commit.gpgsign", "false"),
            ("core.autocrlf", "false"),
            ("core.hooksPath", "missing-hooks"),
        ] {
            repo.run(&["config", key, value]);
        }
        repo
    }

    fn run(&self, args: &[&str]) {
        let mut command = Command::new(self.git.executable());
        for (key, _) in std::env::vars_os() {
            if key
                .to_string_lossy()
                .to_ascii_uppercase()
                .starts_with("GIT_")
            {
                command.env_remove(key);
            }
        }
        let output = command
            .current_dir(&self.path)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env(
                "GIT_CONFIG_GLOBAL",
                self._temp.path().join("absent-global-config"),
            )
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    fn write(&self, path: &str, bytes: &[u8]) {
        let path = self.path.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    fn commit(&self, subject: &str) {
        self.run(&["add", "-A"]);
        self.run(&["commit", "-m", subject]);
    }
}

#[test]
fn local_scopes_and_unborn_history_keep_index_and_worktree_separate() {
    for format in ["sha1", "sha256"] {
        let f = Repo::with_format(format);
        let p = "-rénamé file.txt";
        let (git, cwd) = (&f.git, &f.path);
        let initial = git.history(cwd, b"HEAD", 0, 5).unwrap();
        assert!(initial.tip.is_none() && initial.commits.is_empty());
        assert!(
            git.review_tree(cwd, b"HEAD", b"")
                .unwrap()
                .entries
                .is_empty()
        );

        f.write(p, b"staged\n");
        let patch = git
            .local_patch(cwd, LocalDiff::Untracked, p.as_bytes(), None)
            .unwrap();
        assert_eq!(patch.metadata.change.unwrap().kind, ReviewChangeKind::Added);
        assert!(
            String::from_utf8(patch.bytes)
                .unwrap()
                .contains("@@ -0,0 +1 @@\n+staged\n")
        );

        f.run(&["add", "--", p]);
        f.write(p, b"unstaged\n");
        let index = fs::read(cwd.join(".git/index")).unwrap();
        let lock = cwd.join(".git/index.lock");
        fs::write(&lock, b"agent is writing").unwrap();
        let first = git
            .local_patch(cwd, LocalDiff::Staged, p.as_bytes(), None)
            .unwrap();
        assert_eq!(first.metadata.change.unwrap().kind, ReviewChangeKind::Added);
        assert!(
            String::from_utf8(first.bytes)
                .unwrap()
                .contains("+staged\n")
        );
        let second = git
            .local_patch(cwd, LocalDiff::Unstaged, p.as_bytes(), None)
            .unwrap();
        assert_eq!(
            second.metadata.change.unwrap().kind,
            ReviewChangeKind::Modified
        );
        assert!(
            String::from_utf8(second.bytes)
                .unwrap()
                .contains("-staged\n+unstaged\n")
        );
        assert_eq!(
            git.read_worktree_file(cwd, p.as_bytes()).unwrap().bytes,
            b"unstaged\n"
        );
        assert_eq!(fs::read(cwd.join(".git/index")).unwrap(), index);
        assert_eq!(fs::read(&lock).unwrap(), b"agent is writing");
        fs::remove_file(cwd.join(p)).unwrap();
        let deleted = git
            .local_patch(cwd, LocalDiff::Unstaged, p.as_bytes(), None)
            .unwrap();
        assert_eq!(
            deleted.metadata.change.unwrap().kind,
            ReviewChangeKind::Deleted
        );
        assert!(
            String::from_utf8(deleted.bytes)
                .unwrap()
                .contains("@@ -1 +0,0 @@\n-staged\n")
        );
    }
}

#[test]
fn pinned_history_tree_and_merge_base_review_are_consistent() {
    let f = Repo::new();
    let (git, cwd) = (&f.git, &f.path);
    let original = b"tree/old.txt";
    let renamed = "tree/-ñ name.txt";
    f.write("tree/old.txt", b"contents stay the same\n");
    f.write("tree/deeper/file.txt", b"nested\n");
    f.write("gone.txt", b"gone soon\n");
    f.commit("first");
    let root = git.commit_range(cwd, b"HEAD").unwrap();
    assert!(root.before.is_none());
    let root_patch = git.range_patch(cwd, &root, original, None).unwrap();
    assert_eq!(
        root_patch.metadata.change.unwrap().kind,
        ReviewChangeKind::Added
    );
    assert!(
        root_patch
            .bytes
            .windows(10)
            .any(|part| part == b"+contents ")
    );

    f.run(&["switch", "-c", "review"]);
    f.run(&["mv", "--", "tree/old.txt", renamed]);
    let staged = git
        .local_patch(cwd, LocalDiff::Staged, renamed.as_bytes(), Some(original))
        .unwrap();
    assert_eq!(
        staged.metadata.change.unwrap().kind,
        ReviewChangeKind::Renamed
    );
    fs::remove_file(cwd.join("gone.txt")).unwrap();
    f.commit("révision");
    let page = git.history(cwd, b"review", 0, 1).unwrap();
    assert_eq!(page.next_offset, Some(1));
    assert_eq!(page.commits[0].subject, "révision");
    let tip = page.tip.unwrap();
    let commit = git.commit_range(cwd, tip.as_bytes()).unwrap();
    assert_eq!(commit.before, Some(root.after.clone()));

    f.run(&["switch", "main"]);
    f.write("main-only.txt", b"should not appear\n");
    f.commit("divergence");
    let range = git
        .branch_range(cwd, b"refs/heads/main", b"refs/heads/review")
        .unwrap();
    assert_eq!(range, commit);
    let files = git.range_files(cwd, &range).unwrap();
    assert_eq!(files.len(), 2);
    let rename = files
        .iter()
        .find(|file| file.path == renamed.as_bytes())
        .unwrap();
    assert_eq!(rename.kind, ReviewChangeKind::Renamed);
    assert_eq!(rename.old_path.as_deref(), Some(original.as_slice()));
    assert_eq!(rename.similarity, Some(100));
    let patch = git
        .range_patch(cwd, &range, &rename.path, rename.old_path.as_deref())
        .unwrap();
    assert!(
        String::from_utf8(patch.bytes)
            .unwrap()
            .contains("similarity index 100%")
    );
    let gone = git.range_patch(cwd, &range, b"gone.txt", None).unwrap();
    assert_eq!(
        gone.metadata.change.unwrap().kind,
        ReviewChangeKind::Deleted
    );
    assert!(gone.metadata.after.is_none());

    let tree = git.review_tree(cwd, tip.as_bytes(), b"").unwrap();
    assert_eq!(tree.entries.len(), 1);
    assert_eq!(tree.entries[0].kind, TreeKind::Directory);
    let tree = git.review_tree(cwd, tip.as_bytes(), b"tree").unwrap();
    assert_eq!(tree.entries.len(), 2);
    let file = git
        .read_commit_file(&cwd.join("tree"), tip.as_bytes(), renamed.as_bytes())
        .unwrap();
    assert_eq!(file.bytes, b"contents stay the same\n");
    let patch = git
        .range_patch(
            &cwd.join("tree"),
            &range,
            renamed.as_bytes(),
            Some(original),
        )
        .unwrap();
    assert_eq!(
        patch.metadata.change.unwrap().kind,
        ReviewChangeKind::Renamed
    );
    let refs = git.review_refs(cwd).unwrap();
    assert!(
        refs.refs
            .iter()
            .any(|reference| reference.name == b"refs/heads/review" && reference.oid == tip)
    );
    let page = git.history(cwd, tip.as_bytes(), 1, 1).unwrap();
    assert_eq!(page.commits[0].oid, root.after);
    assert_eq!(page.next_offset, None);
}

#[test]
fn binaries_large_objects_pointers_and_line_endings_have_metadata() {
    let f = Repo::new();
    let (git, cwd) = (&f.git, &f.path);
    let pointer = format!(
        "version https://git-lfs.github.com/spec/v1\noid sha256:{}\nsize 123\n",
        "a".repeat(64)
    );
    f.write("sample.bin", b"\0\x01\x02");
    f.write("large.txt", &vec![b'x'; REVIEW_FILE_LIMIT + 1]);
    f.write("pointer.txt", pointer.as_bytes());
    f.write("text.txt", b"alpha\nbeta\n");
    f.commit("base");

    let range = git.commit_range(cwd, b"HEAD").unwrap();
    let binary = git.range_patch(cwd, &range, b"sample.bin", None).unwrap();
    assert!(binary.metadata.binary);
    assert_eq!(binary.metadata.after.unwrap().binary, Some(true));
    let huge = git.range_patch(cwd, &range, b"large.txt", None).unwrap();
    assert!(huge.metadata.too_large && huge.bytes.is_empty());
    assert_eq!(
        huge.metadata.after.unwrap().size,
        REVIEW_FILE_LIMIT as u64 + 1
    );
    assert!(
        git.read_worktree_file(cwd, b"large.txt")
            .unwrap()
            .metadata
            .too_large
    );
    let lfs = git.read_commit_file(cwd, b"HEAD", b"pointer.txt").unwrap();
    assert_eq!(lfs.metadata.lfs.unwrap().size, 123);
    assert_eq!(lfs.bytes, pointer.as_bytes());

    f.write("text.txt", b"alpha\r\nbeta\r\n");
    let text = git
        .local_patch(cwd, LocalDiff::Unstaged, b"text.txt", None)
        .unwrap();
    assert!(text.metadata.line_endings_only);
    assert_eq!(
        text.metadata.after.unwrap().line_endings,
        Some(LineEndings::Crlf)
    );
    f.run(&["config", "core.autocrlf", "true"]);
    let text = git
        .local_patch(cwd, LocalDiff::Unstaged, b"text.txt", None)
        .unwrap();
    assert!(text.metadata.line_endings_only);
    assert!(text.bytes.is_empty());
}

#[test]
fn literal_path_validation_and_links_do_not_expose_other_files() {
    let f = Repo::new();
    let (git, cwd) = (&f.git, &f.path);
    f.write("file [a].txt", b"tracked\n");
    f.write("dir/secret", b"tracked too\n");
    f.commit("base");
    for path in [
        b"../secret".as_slice(),
        b"/secret",
        b"dir//secret",
        b".git/config",
        b"x\0y",
    ] {
        assert_eq!(
            git.read_worktree_file(cwd, path),
            Err(ReviewError::InvalidPath)
        );
        assert_eq!(
            git.read_commit_file(cwd, b"HEAD", path),
            Err(ReviewError::InvalidPath)
        );
    }
    assert_eq!(
        git.resolve_review_ref(cwd, b"HEAD~1"),
        Err(ReviewError::InvalidRevision)
    );
    assert_eq!(
        git.resolve_review_ref(cwd, b"--output=malicious"),
        Err(ReviewError::InvalidRevision)
    );
    assert_eq!(
        git.read_commit_file(cwd, b"HEAD", b"file [a].txt")
            .unwrap()
            .bytes,
        b"tracked\n"
    );

    let outside = f._temp.path().join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("secret"), b"outside content").unwrap();
    fs::remove_dir_all(cwd.join("dir")).unwrap();
    #[cfg(windows)]
    {
        use std::os::windows::fs::symlink_file;
        let output = Command::new("cmd.exe")
            .args(["/d", "/c", "mklink", "/J", "dir"])
            .arg(&outside)
            .current_dir(cwd)
            .output()
            .unwrap();
        assert!(output.status.success(), "{:?}", output);
        let _ = symlink_file(outside.join("secret"), cwd.join("file-link"));
        for path in [
            b"dir\\secret".as_slice(),
            b"file.txt:stream",
            b"NUL.txt",
            b".git./config",
        ] {
            assert_eq!(
                git.read_worktree_file(cwd, path),
                Err(ReviewError::InvalidPath)
            );
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        symlink(&outside, cwd.join("dir")).unwrap();
        symlink(outside.join("secret"), cwd.join("file-link")).unwrap();
    }
    assert_eq!(
        git.read_worktree_file(cwd, b"dir/secret"),
        Err(ReviewError::UnsafeWorktreePath)
    );
    assert_eq!(
        git.local_patch(cwd, LocalDiff::Unstaged, b"dir/secret", None),
        Err(ReviewError::UnsafeWorktreePath)
    );
    if fs::symlink_metadata(cwd.join("file-link")).is_ok() {
        assert_eq!(
            git.read_worktree_file(cwd, b"file-link"),
            Err(ReviewError::UnsafeWorktreePath)
        );
    }
    #[cfg(windows)]
    fs::remove_dir(cwd.join("dir")).unwrap();
}

#[test]
fn diff_helpers_and_clean_filters_do_not_run() {
    let f = Repo::new();
    let (git, cwd) = (&f.git, &f.path);
    f.write(".gitattributes", b"*.txt filter=fixture diff=fixture\n");
    f.write("file.txt", b"old\n");
    f.commit("base");
    f.run(&[
        "config",
        "filter.fixture.clean",
        "echo filter > filter-ran; cat",
    ]);
    f.run(&["config", "filter.fixture.required", "true"]);
    f.run(&["config", "diff.fixture.command", "echo diff > diff-ran"]);
    f.run(&[
        "config",
        "diff.fixture.textconv",
        "echo textconv > textconv-ran",
    ]);
    f.run(&["config", "diff.external", "echo diff > diff-ran"]);
    f.write("file.txt", b"changed\n");
    let patch = git
        .local_patch(cwd, LocalDiff::Unstaged, b"file.txt", None)
        .unwrap();
    assert!(
        String::from_utf8(patch.bytes)
            .unwrap()
            .contains("-old\n+changed\n")
    );
    for marker in ["filter-ran", "diff-ran", "textconv-ran"] {
        assert!(!cwd.join(marker).exists(), "{marker}");
    }
}

#[test]
fn capped_patch_retains_change_and_file_sizes() {
    let f = Repo::new();
    let lines = 800_000;
    f.write("many-lines.txt", &b"a\n".repeat(lines));
    f.commit("old");
    f.write("many-lines.txt", &b"b\n".repeat(lines));
    f.commit("new");

    let range = f.git.commit_range(&f.path, b"HEAD").unwrap();
    let patch = f
        .git
        .range_patch(&f.path, &range, b"many-lines.txt", None)
        .unwrap();
    assert!(patch.metadata.too_large && patch.bytes.is_empty());
    assert_eq!(
        patch.metadata.change.unwrap().kind,
        ReviewChangeKind::Modified
    );
    for side in [
        patch.metadata.before.unwrap(),
        patch.metadata.after.unwrap(),
    ] {
        assert_eq!(side.size, (2 * lines) as u64);
        assert!(!side.too_large);
    }
}

#[cfg(unix)]
#[test]
fn review_preserves_non_utf8_and_newlines_in_git_paths() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;

    let f = Repo::new();
    let name = b"file-\xff\n.txt";
    let path = f.path.join(OsStr::from_bytes(name));
    fs::write(&path, b"base\n").unwrap();
    f.commit("root");
    let range = f.git.commit_range(&f.path, b"HEAD").unwrap();
    assert_eq!(f.git.range_files(&f.path, &range).unwrap()[0].path, name);
    assert_eq!(
        f.git.review_tree(&f.path, b"HEAD", b"").unwrap().entries[0].name,
        name
    );
    assert_eq!(
        f.git
            .read_commit_file(&f.path, b"HEAD", name)
            .unwrap()
            .bytes,
        b"base\n"
    );
    fs::write(&path, b"current\n").unwrap();
    assert_eq!(
        f.git.read_worktree_file(&f.path, name).unwrap().bytes,
        b"current\n"
    );
}
