use getcontext_core::git::{
    Git, LineEndings, LocalDiff, LocalFile, REVIEW_FILE_LIMIT, ReviewChangeKind, ReviewError,
    ReviewIdentity, TreeKind,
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

    fn local_identity(&self, scope: LocalDiff, path: &str, old: Option<&str>) -> ReviewIdentity {
        self.git
            .local_patch(&self.path, scope, path.as_bytes(), old.map(str::as_bytes))
            .unwrap()
            .metadata
            .review_identity
            .expect("local identity")
    }

    fn commit_identity(&self, path: &str, old: Option<&str>) -> ReviewIdentity {
        let range = self.git.commit_range(&self.path, b"HEAD").unwrap();
        let patch = self
            .git
            .range_patch(&self.path, &range, path.as_bytes(), old.map(str::as_bytes))
            .unwrap();
        let identity = patch.metadata.review_identity.expect("commit identity");
        assert_eq!(
            patch.metadata.change.unwrap().review_identity().as_ref(),
            Some(&identity)
        );
        identity
    }
}

#[test]
fn normalized_worktree_identity_survives_staging_commit_amend_and_equivalent_rebase() {
    for format in ["sha1", "sha256"] {
        let f = Repo::with_format(format);
        let path = "nested/-résumé.txt";
        f.run(&["config", "core.autocrlf", "true"]);
        f.write("nested/base.txt", b"base\n");
        f.commit("base");
        f.run(&["switch", "-c", "review"]);

        f.write(path, b"first\r\nsecond\r\n");
        let untracked = f.local_identity(LocalDiff::Untracked, path, None);
        let object = &untracked.after.as_ref().unwrap().oid;
        assert!(
            !f.path
                .join(".git/objects")
                .join(&object[..2])
                .join(&object[2..])
                .exists()
        );
        f.run(&["add", "--", path]);
        assert_eq!(untracked, f.local_identity(LocalDiff::Staged, path, None));
        f.run(&["commit", "-m", "add text"]);
        assert_eq!(untracked, f.commit_identity(path, None));

        f.write(path, b"first\r\nthird\r\n");
        // Supply a repository-relative path even when invoked below the root.
        let unstaged = f
            .git
            .local_patch(
                &f.path.join("nested"),
                LocalDiff::Unstaged,
                path.as_bytes(),
                None,
            )
            .unwrap()
            .metadata
            .review_identity
            .unwrap();
        f.run(&["add", "--", path]);
        assert_eq!(unstaged, f.local_identity(LocalDiff::Staged, path, None));
        f.run(&["commit", "-m", "revise text"]);
        assert_eq!(unstaged, f.commit_identity(path, None));
        f.run(&["commit", "--amend", "-m", "reword message"]);
        assert_eq!(unstaged, f.commit_identity(path, None));

        f.run(&["switch", "main"]);
        f.write("unrelated.txt", b"new base commit\n");
        f.commit("unrelated upstream");
        f.run(&["switch", "review"]);
        let original = f.git.commit_range(&f.path, b"HEAD").unwrap();
        f.run(&["rebase", "main"]);
        let rebased = f.git.commit_range(&f.path, b"HEAD").unwrap();
        assert_ne!(original, rebased);
        assert_eq!(unstaged, f.commit_identity(path, None));
    }
}

#[test]
fn review_identity_distinguishes_base_modes_and_rename_paths_and_tracks_deletions() {
    let f = Repo::new();
    f.write("file.txt", b"first base\n");
    f.write("source.txt", b"same contents\n");
    f.commit("base");
    f.run(&["switch", "-c", "review"]);
    f.write("file.txt", b"same result\n");
    f.commit("update text");
    let original = f.commit_identity("file.txt", None);

    f.run(&["switch", "main"]);
    f.write("file.txt", b"second base\n");
    f.commit("upstream changed input");
    f.run(&["switch", "review"]);
    f.run(&["reset", "--hard", "main"]);
    f.write("file.txt", b"same result\n");
    f.commit("reapply text to changed base");
    let changed_base = f.commit_identity("file.txt", None);
    assert_eq!(original.after, changed_base.after);
    assert_ne!(original, changed_base);

    f.run(&["update-index", "--chmod=+x", "file.txt"]);
    let staged_mode = f.local_identity(LocalDiff::Staged, "file.txt", None);
    assert_eq!(staged_mode.before.as_ref().unwrap().mode, 0o100644);
    assert_eq!(staged_mode.after.as_ref().unwrap().mode, 0o100755);
    assert_eq!(
        staged_mode.after.as_ref().unwrap().oid,
        original.after.as_ref().unwrap().oid
    );
    assert_ne!(staged_mode, changed_base);
    f.run(&["commit", "-m", "change mode"]);
    assert_eq!(staged_mode, f.commit_identity("file.txt", None));

    f.run(&["mv", "--", "source.txt", "target.txt"]);
    let staged_move = f.local_identity(LocalDiff::Staged, "target.txt", Some("source.txt"));
    f.run(&["commit", "-m", "rename"]);
    assert_eq!(
        staged_move,
        f.commit_identity("target.txt", Some("source.txt"))
    );
    f.run(&["mv", "--", "target.txt", "alternative-source.txt"]);
    f.run(&["commit", "-m", "change source"]);
    f.run(&["mv", "--", "alternative-source.txt", "target.txt"]);
    let different_source = f.local_identity(
        LocalDiff::Staged,
        "target.txt",
        Some("alternative-source.txt"),
    );
    assert_eq!(staged_move.path, different_source.path);
    assert_eq!(staged_move.before, different_source.before);
    assert_eq!(staged_move.after, different_source.after);
    assert_ne!(staged_move, different_source);
    f.run(&["commit", "-m", "restore target"]);
    f.run(&["mv", "--", "target.txt", "elsewhere.txt"]);
    let second_move = f.local_identity(LocalDiff::Staged, "elsewhere.txt", Some("target.txt"));
    assert_eq!(staged_move.after, second_move.after);
    assert_ne!(staged_move, second_move);
    f.run(&["commit", "-m", "rename again"]);

    fs::remove_file(f.path.join("elsewhere.txt")).unwrap();
    let deletion = f.local_identity(LocalDiff::Unstaged, "elsewhere.txt", None);
    assert!(deletion.after.is_none());
    assert_eq!(deletion.before, second_move.after);
    f.run(&["add", "-A"]);
    assert_eq!(
        deletion,
        f.local_identity(LocalDiff::Staged, "elsewhere.txt", None)
    );
    f.run(&["commit", "-m", "delete"]);
    assert_eq!(deletion, f.commit_identity("elsewhere.txt", None));
}

#[test]
fn legacy_index_crlf_is_preserved_and_index_only_attributes_fail_closed() {
    let f = Repo::new();
    f.write("legacy.txt", b"legacy index contents\r\n");
    f.commit("CRLF blob before automatic conversion");
    f.run(&["config", "core.autocrlf", "true"]);
    f.write("legacy.txt", b"changed CRLF contents\r\n");
    let unstaged = f.local_identity(LocalDiff::Unstaged, "legacy.txt", None);
    f.run(&["add", "--", "legacy.txt"]);
    assert_eq!(
        unstaged,
        f.local_identity(LocalDiff::Staged, "legacy.txt", None)
    );
    f.run(&["commit", "-m", "keep indexed CRLF"]);
    assert_eq!(unstaged, f.commit_identity("legacy.txt", None));

    f.run(&["config", "core.autocrlf", "false"]);
    f.write(".gitattributes", b"*.txt text\n");
    f.run(&["add", "--", ".gitattributes"]);
    fs::remove_file(f.path.join(".gitattributes")).unwrap();
    f.write("index-attrs.txt", b"would normalize when staged\r\n");
    let patch = f
        .git
        .local_patch(&f.path, LocalDiff::Untracked, b"index-attrs.txt", None)
        .unwrap();
    assert!(patch.metadata.review_identity.is_none());
}

#[cfg(unix)]
#[test]
fn untracked_identity_uses_the_mode_git_will_stage() {
    use std::os::unix::fs::PermissionsExt;

    for (filemode, expected) in [("true", 0o100755), ("false", 0o100644)] {
        let f = Repo::new();
        f.run(&["config", "core.filemode", filemode]);
        f.write("script", b"some content\n");
        fs::set_permissions(f.path.join("script"), fs::Permissions::from_mode(0o755)).unwrap();
        let untracked = f.local_identity(LocalDiff::Untracked, "script", None);
        assert_eq!(untracked.after.as_ref().unwrap().mode, expected);
        f.run(&["add", "--", "script"]);
        assert_eq!(
            untracked,
            f.local_identity(LocalDiff::Staged, "script", None)
        );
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
    assert!(patch.metadata.review_identity.is_none());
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
fn only_the_effective_clean_driver_blocks_worktree_identity() {
    let f = Repo::new();
    f.write(
        ".gitattributes",
        b"*.txt filter=match\n*.dat filter=Match\n*.bin filter=inactive\n",
    );
    f.commit("attributes");
    f.run(&[
        "config",
        "filter.match.process",
        "echo started > process-ran",
    ]);
    f.run(&[
        "config",
        "filter.inactive.smudge",
        "echo started > smudge-ran",
    ]);
    f.run(&["config", "filter.inactive.clean", ""]);
    for path in ["new.txt", "new.dat", "new.bin", "new.md"] {
        f.write(path, b"review contents\n");
        let patch = f
            .git
            .local_patch(&f.path, LocalDiff::Untracked, path.as_bytes(), None)
            .unwrap();
        assert_eq!(patch.metadata.review_identity.is_none(), path == "new.txt");
    }
    assert!(!f.path.join("process-ran").exists());
    assert!(!f.path.join("smudge-ran").exists());
}

/// Path, old path, and whether Git tracks it.
type Edit = (&'static str, Option<&'static str>, bool);

#[test]
fn files_read_together_have_the_identities_their_patches_have() {
    let f = Repo::new();
    f.write(
        ".gitattributes",
        b"*.lf text eol=lf\n*.enc text working-tree-encoding=UTF-16LE\n*.ext filter=fixture\n",
    );
    let crlf = b"one\r\ntwo\r\n";
    f.write("kept-crlf.txt", crlf);
    f.write("lf.txt", b"one\ntwo\n");
    f.write("forced.lf", b"one\ntwo\n");
    f.write("same.txt", b"same\n");
    f.write("deleted.txt", b"deleted\n");
    f.write(
        "folder/[old] name.txt",
        b"a file that moves\nand keeps most lines\nof its text\n",
    );
    f.commit("base");
    f.run(&["config", "core.autocrlf", "true"]);
    f.run(&[
        "config",
        "filter.fixture.clean",
        "echo ran > filter-ran; cat",
    ]);

    f.write("kept-crlf.txt", b"one\r\ntwo\r\nthree\r\n");
    f.write("lf.txt", b"one\r\ntwo\r\nthree\r\n");
    f.write("forced.lf", b"one\r\ntwo\r\nthree\r\n");
    fs::remove_file(f.path.join("deleted.txt")).unwrap();
    f.run(&["mv", "folder/[old] name.txt", "folder/new-é.txt"]);
    f.write(
        "folder/new-é.txt",
        b"a file that moves\r\nand keeps most lines\r\nof its text, nearly\r\n",
    );
    f.write("staged.txt", b"staged\r\n");
    f.run(&["add", "staged.txt"]);
    f.write("new one.txt", b"new\r\n");
    f.write("binary.bin", b"\0\r\n\x01");
    f.write(
        "large.txt",
        &b"many lines\r\n".repeat(REVIEW_FILE_LIMIT / 11),
    );
    f.write("words.enc", b"a\0b\0");
    f.write("filtered.ext", b"text\n");
    fs::create_dir(f.path.join("empty")).unwrap();

    let edits: [Edit; 13] = [
        ("kept-crlf.txt", None, true),
        ("lf.txt", None, true),
        ("forced.lf", None, true),
        ("same.txt", None, true),
        ("deleted.txt", None, true),
        ("folder/new-é.txt", Some("folder/[old] name.txt"), true),
        ("staged.txt", None, true),
        ("new one.txt", None, false),
        ("binary.bin", None, false),
        ("filtered.ext", None, false),
        ("gone since.txt", None, false),
        ("words.enc", None, false),
        ("large.txt", None, false),
    ];
    let files: Vec<LocalFile> = edits
        .iter()
        .map(|(path, old_path, tracked)| LocalFile {
            path: path.as_bytes(),
            old_path: old_path.map(str::as_bytes),
            untracked: !tracked,
        })
        .collect();
    let head = f.git.commit_range(&f.path, b"HEAD").unwrap().after;
    let together = f
        .git
        .local_identities(&f.path, Some(&head), &files)
        .unwrap();
    for ((path, old_path, tracked), identity) in edits.iter().zip(&together).take(11) {
        let old_path = old_path.map(str::as_bytes);
        let alone = if *tracked {
            f.git
                .base_patch(&f.path, Some(&head), path.as_bytes(), old_path)
        } else {
            f.git
                .local_patch(&f.path, LocalDiff::Untracked, path.as_bytes(), None)
        };
        let alone = alone.ok().and_then(|patch| patch.metadata.review_identity);
        assert_eq!(*identity, alone, "{path}");
        let known = !matches!(*path, "same.txt" | "filtered.ext" | "gone since.txt");
        assert_eq!(identity.is_some(), known, "{path}");
    }
    // A failed re-encoding would leave no name for the file, so none is asked for.
    assert_eq!(together[11], None);
    assert!(!f.path.join("filter-ran").exists());

    // Each keeps its identity once it is committed, also one too large to show.
    f.run(&["config", "--unset", "filter.fixture.clean"]);
    f.commit("all of it");
    let range = f.git.commit_range(&f.path, b"HEAD").unwrap();
    let committed = f.git.range_files(&f.path, &range).unwrap();
    for (path, identity) in edits.iter().map(|edit| edit.0).zip(&together) {
        let Some(identity) = identity else { continue };
        let change = committed
            .iter()
            .find(|change| change.path == path.as_bytes());
        assert_eq!(
            change.unwrap().review_identity().as_ref(),
            Some(identity),
            "{path}"
        );
    }
    assert!(together[12].is_some());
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

fn commit_at(repo: &Repo, time: i64, subject: &str) {
    let date = format!("--date=@{time} +0000");
    repo.run(&["commit", "--allow-empty", &date, "-m", subject]);
}

#[test]
fn work_starts_at_the_nearer_of_the_local_and_remote_base() {
    let repo = Repo::new();
    let subjects = || {
        let work = repo.git.work_base(&repo.path, 0).unwrap();
        assert_eq!(work.base.as_deref(), Some("main"));
        let subjects: Vec<_> = work
            .commits
            .into_iter()
            .map(|commit| commit.subject)
            .collect();
        subjects.join(",")
    };
    commit_at(&repo, 1, "base");
    repo.run(&["switch", "-c", "upstream"]);
    commit_at(&repo, 2, "someone else 1");
    commit_at(&repo, 3, "someone else 2");
    repo.run(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
    // Local main is stale and the branch starts at the fetched origin/main.
    repo.run(&["switch", "-c", "fresh"]);
    commit_at(&repo, 4, "mine");
    assert_eq!(subjects(), "mine");
    // Local main is ahead and the branch starts there.
    repo.run(&["switch", "main"]);
    commit_at(&repo, 5, "not pushed yet");
    repo.run(&["switch", "-c", "stacked"]);
    commit_at(&repo, 6, "mine too");
    assert_eq!(subjects(), "mine too");
}

#[test]
fn the_base_branch_lists_everything_since_the_baseline_and_says_when_it_cannot() {
    let repo = Repo::new();
    for index in 0..120 {
        commit_at(&repo, 1000 + index, &format!("commit {index}"));
    }
    let work = |baseline| repo.git.work_base(&repo.path, baseline).unwrap();
    let recent = work(1100);
    assert_eq!((recent.commits.len(), recent.truncated), (20, false));
    assert_eq!(recent.commits[19].subject, "commit 100");
    assert_eq!(recent.before, Some(recent.commits[19].parents[0].clone()));
    let exact = work(1020);
    assert_eq!((exact.commits.len(), exact.truncated), (100, false));
    let many = work(1010);
    assert_eq!((many.commits.len(), many.truncated), (100, true));
    // The files of the unlisted commits still count as this work.
    let start = repo.git.history(&repo.path, b"HEAD", 110, 1).unwrap();
    assert_eq!(start.commits[0].subject, "commit 9");
    assert_eq!(many.before, Some(start.commits[0].oid.clone()));
    assert_eq!((work(0).before, work(0).truncated), (None, true));
    assert_eq!(work(5000).commits.len(), 0);
}

#[test]
fn a_pull_request_is_described_by_messages_files_and_the_repositorys_template() {
    let repo = Repo::new();
    repo.write("kept.txt", b"one\n");
    repo.write(
        ".github/PULL_REQUEST_TEMPLATE.md",
        b"## Why\r\n\r\n## Tests\r\n",
    );
    repo.commit("base");
    repo.run(&["checkout", "-b", "feat"]);
    repo.write("kept.txt", b"one\ntwo\n");
    repo.write("server/.env", b"TOKEN=hunter2\n");
    repo.run(&["add", "-A"]);
    repo.run(&["commit", "-m", "Add a line\n\nReaders asked for it."]);
    let work = repo.git.work_base(&repo.path, 0).unwrap();
    let input = repo
        .git
        .pull_request_input(&repo.path, &work, 64 * 1024)
        .unwrap();
    assert_eq!(
        input,
        "Commits on this branch, newest first:\n- Add a line\n  \n  Readers asked for it.\n\nFiles changed (2):\n- kept.txt (+1 -0)\n- server/.env (contents withheld)\n"
    );
    assert!(
        repo.git
            .pull_request_input(&repo.path, &work, 160)
            .unwrap()
            .len()
            <= 160
    );
    let head = work.head.unwrap();
    assert_eq!(
        repo.git.pull_request_template(&repo.path, &head).unwrap(),
        Some("## Why\n\n## Tests".into())
    );
}
