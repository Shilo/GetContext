//! Discards in these tests really use the Recycle Bin of the drive that holds
//! the temporary folder. Every fixture removes exactly the entries it made.
#![cfg(windows)]

use getcontext_core::git::Git;
use getcontext_core::git::worktree_files::{
    DiscardFile, DiscardUndo, Discarded, FileError, IgnoreScope, checkout_file,
};
use getcontext_core::git::write::{CheckoutState, WriteError};
use std::cell::RefCell;
use std::fs;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use tempfile::TempDir;

struct Fixture {
    git: Git,
    sandbox: TempDir,
    root: PathBuf,
    recycled: RefCell<Vec<PathBuf>>,
}

/// Removes a folder from the Recycle Bin: its content `$R<id>` and the record
/// `$I<id>` beside it. Nothing else is touched.
impl Drop for Fixture {
    fn drop(&mut self) {
        for folder in self.recycled.borrow().iter() {
            let id = folder
                .file_name()
                .and_then(|name| name.to_str())
                .and_then(|name| name.strip_prefix("$R"))
                .expect("a recycled item");
            let record = folder.with_file_name(format!("$I{id}"));
            allow_writes(folder);
            fs::remove_dir_all(folder).unwrap();
            fs::remove_file(record).unwrap();
        }
    }
}

#[allow(clippy::permissions_set_readonly_false)]
fn allow_writes(folder: &Path) {
    for entry in fs::read_dir(folder).unwrap() {
        let entry = entry.unwrap();
        if entry.file_type().unwrap().is_dir() {
            allow_writes(&entry.path());
        } else {
            let mut permissions = entry.metadata().unwrap().permissions();
            permissions.set_readonly(false);
            fs::set_permissions(entry.path(), permissions).unwrap();
        }
    }
}

impl Fixture {
    fn new() -> Self {
        let sandbox = TempDir::new().unwrap();
        let root = sandbox.path().join("checkout");
        fs::create_dir(&root).unwrap();
        let fixture = Self {
            git: Git::detect().unwrap(),
            sandbox,
            root,
            recycled: RefCell::default(),
        };
        fixture.run(&["init", "--initial-branch=main", "--template="]);
        for (key, value) in [
            ("user.name", "Fixture"),
            ("user.email", "fixture@example.invalid"),
            ("commit.gpgsign", "false"),
            ("core.autocrlf", "false"),
            ("core.longpaths", "true"),
        ] {
            fixture.run(&["config", key, value]);
        }
        fixture
    }

    fn with(files: &[(&str, &str)]) -> Self {
        let fixture = Self::new();
        for (path, content) in files {
            fixture.write(path, content);
        }
        fixture.run(&["add", "-A"]);
        fixture.run(&["commit", "--allow-empty", "-qm", "base"]);
        fixture
    }

    fn try_run_in(&self, cwd: &Path, args: &[&str]) -> std::process::Output {
        let mut command = Command::new(self.git.executable());
        for (key, _) in std::env::vars_os() {
            if key.to_string_lossy().to_uppercase().starts_with("GIT_") {
                command.env_remove(key);
            }
        }
        command.current_dir(cwd).args(args).output().unwrap()
    }

    fn run_in(&self, cwd: &Path, args: &[&str]) -> String {
        let output = self.try_run_in(cwd, args);
        assert!(
            output.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout)
            .unwrap()
            .trim_end()
            .to_owned()
    }

    fn run(&self, args: &[&str]) -> String {
        self.run_in(&self.root, args)
    }

    fn status(&self) -> String {
        self.run(&["status", "--porcelain", "-uall"])
    }

    /// Everything a discard can change: status with object IDs, and content.
    fn picture(&self, paths: &[&str]) -> (String, Vec<Option<Vec<u8>>>) {
        (
            self.run(&["status", "--porcelain=v2", "-uall"]),
            paths
                .iter()
                .map(|path| fs::read(self.path(path)).ok())
                .collect(),
        )
    }

    fn path(&self, path: &str) -> PathBuf {
        fs::canonicalize(&self.root)
            .unwrap()
            .join(path.replace('/', "\\"))
    }

    fn write(&self, path: &str, content: impl AsRef<[u8]>) {
        let path = self.path(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.path(path)).unwrap()
    }

    fn state(&self) -> CheckoutState {
        self.git.checkout_state(&self.root).unwrap()
    }

    fn discard_changes(&self, files: &[(&str, Option<&str>)]) -> Result<Discarded, FileError> {
        let files: Vec<_> = files
            .iter()
            .map(|(path, previous)| DiscardFile {
                path: (*path).to_owned(),
                previous_path: previous.map(str::to_owned),
            })
            .collect();
        let result = self
            .git
            .discard_files(&self.state(), &files, self.sandbox.path());
        if let Ok(done) = &result
            && let Some(folder) = done.undo.recycled_folder()
        {
            self.recycled.borrow_mut().push(folder.to_owned());
        }
        // Whatever happened, no copy stays outside the bin.
        let left: Vec<_> = fs::read_dir(self.sandbox.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter(|name| name.starts_with("Discarded"))
            .collect();
        assert_eq!(left, Vec::<String>::new());
        result
    }

    fn discard(&self, paths: &[&str]) -> Result<Discarded, FileError> {
        self.discard_changes(&paths.iter().map(|path| (*path, None)).collect::<Vec<_>>())
    }

    /// Finds what a failed discard put into the Recycle Bin, to remove it.
    fn forget(&self, label: &str) {
        let drive = self.sandbox.path().to_str().unwrap()[..2].to_owned();
        let name: Vec<u8> = label.encode_utf16().flat_map(u16::to_le_bytes).collect();
        for account in fs::read_dir(drive + "\\$Recycle.Bin").unwrap().flatten() {
            let Ok(entries) = fs::read_dir(account.path()) else {
                continue;
            };
            for entry in entries.flatten() {
                let file = entry.file_name().into_string().unwrap_or_default();
                if let Some(id) = file.strip_prefix("$I")
                    && fs::read(entry.path())
                        .is_ok_and(|info| info.windows(name.len()).any(|part| part == name))
                {
                    let item = account.path().join(format!("$R{id}"));
                    self.recycled.borrow_mut().push(item);
                }
            }
        }
    }

    fn undo(&self, undo: &DiscardUndo) -> Result<usize, FileError> {
        self.git.undo_discard(undo)
    }

    fn junction(&self, link: &str, target: &Path) {
        let output = Command::new("cmd.exe")
            .args(["/d", "/c", "mklink", "/J"])
            .arg(self.root.join(link))
            .arg(target)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
    }
}

fn refusal<T: std::fmt::Debug>(result: Result<T, FileError>) -> String {
    match result {
        Err(FileError::Refused(message)) => message,
        other => panic!("{other:?}"),
    }
}

#[test]
fn discards_every_kind_of_change_and_brings_it_back() {
    let long = format!("{}/deep.txt", ["a-folder-with-a-long-name"; 12].join("/"));
    let binary = [0u8, 255, 13, 10, 0, 1];
    let fixture = Fixture::with(&[
        ("modified.txt", "old\n"),
        ("staged.txt", "old\n"),
        ("both.txt", "old\n"),
        ("deleted.txt", "old\n"),
        ("removed.txt", "old\n"),
        ("before.txt", "a file long enough to be seen as renamed\n"),
        ("readonly.txt", "old\n"),
        ("staged-then-deleted.txt", "old\n"),
        ("untouched.txt", "old\n"),
        (&long, "old\n"),
    ]);
    fixture.write("modified.txt", binary);
    fixture.write("staged.txt", "staged\n");
    fixture.write("both.txt", "only staged\n");
    fixture.write("staged-then-deleted.txt", "only in the index\n");
    fixture.write("added.txt", "added\n");
    fixture.run(&["mv", "before.txt", "after.txt"]);
    fixture.run(&[
        "add",
        "staged.txt",
        "both.txt",
        "added.txt",
        "staged-then-deleted.txt",
    ]);
    fixture.run(&["rm", "-q", "removed.txt"]);
    fixture.write("both.txt", "newest\n");
    fs::remove_file(fixture.path("deleted.txt")).unwrap();
    fs::remove_file(fixture.path("staged-then-deleted.txt")).unwrap();
    fixture.write("readonly.txt", "mine\n");
    let mut permissions = fs::metadata(fixture.path("readonly.txt"))
        .unwrap()
        .permissions();
    permissions.set_readonly(true);
    fs::set_permissions(fixture.path("readonly.txt"), permissions).unwrap();
    fixture.write(&long, "mine\n");
    fixture.write("new/dir/[x] #1!.txt", "new\n");
    fixture.write("empty.txt", "");
    fixture.write("intent.txt", "announced\n");
    fixture.run(&["add", "-N", "intent.txt"]);
    fixture.write("untouched.txt", "stays changed\n");

    let changes = [
        ("modified.txt", None),
        ("staged.txt", None),
        ("both.txt", None),
        ("deleted.txt", None),
        ("removed.txt", None),
        ("after.txt", Some("before.txt")),
        ("readonly.txt", None),
        ("staged-then-deleted.txt", None),
        (long.as_str(), None),
        ("added.txt", None),
        ("new/dir/[x] #1!.txt", None),
        ("empty.txt", None),
        ("intent.txt", None),
    ];
    let paths: Vec<&str> = changes
        .iter()
        .flat_map(|(path, previous)| [Some(*path), *previous])
        .flatten()
        .collect();
    let before = fixture.picture(&paths);

    let done = fixture.discard_changes(&changes).unwrap();
    assert_eq!((done.discarded, done.recycled), (13, 10));
    assert_eq!(fixture.status(), " M untouched.txt");
    assert_eq!(fixture.read("both.txt"), "old\n");
    assert!(!fixture.path("new").exists());

    // The bin has the exact bytes, and the staged version that no file had.
    let bin = done.undo.recycled_folder().unwrap();
    let saved = |path: &str| fs::read(bin.join(path.replace('/', "\\"))).unwrap();
    assert_eq!(saved("modified.txt"), binary);
    assert_eq!(saved("both.txt"), b"newest\n");
    assert_eq!(saved("Staged versions/both.txt"), b"only staged\n");
    assert_eq!(
        saved("Staged versions/staged-then-deleted.txt"),
        b"only in the index\n"
    );
    assert_eq!(saved(&long), b"mine\n");
    assert_eq!(saved("new/dir/[x] #1!.txt"), b"new\n");

    // 13 changes, and the old name of the renamed file.
    assert_eq!(fixture.undo(&done.undo), Ok(14));
    assert_eq!(fixture.picture(&paths), before);
    assert!(
        fs::metadata(fixture.path("readonly.txt"))
            .unwrap()
            .permissions()
            .readonly()
    );
    // A second time the files are not as the discard left them.
    assert!(refusal(fixture.undo(&done.undo)).contains("nothing was restored"));
}

#[test]
fn a_repository_may_use_the_name_of_the_folder_for_staged_versions() {
    let fixture = Fixture::with(&[("both.txt", "old\n"), ("Staged Versions/both.txt", "old\n")]);
    for path in ["both.txt", "Staged Versions/both.txt"] {
        fixture.write(path, format!("staged {path}\n"));
        fixture.run(&["add", path]);
        fixture.write(path, "newest\n");
    }
    let paths = ["both.txt", "Staged Versions/both.txt"];
    let before = fixture.picture(&paths);
    let done = fixture.discard(&paths).unwrap();
    let bin = done.undo.recycled_folder().unwrap();
    let saved = |path: &str| fs::read_to_string(bin.join(path)).unwrap();
    assert_eq!(saved("Staged Versions/both.txt"), "newest\n");
    assert_eq!(saved("Staged versions 2/both.txt"), "staged both.txt\n");
    assert_eq!(
        saved("Staged versions 2/Staged Versions/both.txt"),
        "staged Staged Versions/both.txt\n"
    );
    assert_eq!(fixture.undo(&done.undo), Ok(2));
    assert_eq!(fixture.picture(&paths), before);
}

#[test]
fn undo_refuses_after_any_change() {
    let fixture = Fixture::with(&[("a.txt", "old\n"), ("b.txt", "old\n")]);
    fixture.write("a.txt", "mine\n");
    fixture.write("new.txt", "new\n");
    let done = fixture.discard(&["a.txt", "new.txt"]).unwrap();

    fixture.write("new.txt", "another agent\n");
    let message = refusal(fixture.undo(&done.undo));
    assert!(
        message.starts_with("new.txt changed since") && message.contains("Discarded from checkout"),
        "{message}"
    );
    assert_eq!(fixture.read("new.txt"), "another agent\n");
    assert_eq!(fixture.read("a.txt"), "old\n");
    fs::remove_file(fixture.path("new.txt")).unwrap();

    let blob = fixture.run(&["hash-object", "-w", "b.txt"]);
    fixture.run(&[
        "update-index",
        "--add",
        "--cacheinfo",
        &format!("100644,{blob},new.txt"),
    ]);
    assert!(refusal(fixture.undo(&done.undo)).contains("were staged or committed"));
    fixture.run(&["rm", "-q", "--cached", "new.txt"]);
    fixture.run(&["switch", "-q", "-c", "other"]);
    assert!(refusal(fixture.undo(&done.undo)).contains("another branch"));
    fixture.run(&["switch", "-q", "main"]);
    // Other work and commits do not matter.
    fixture.write("b.txt", "committed\n");
    fixture.run(&["commit", "-qam", "more"]);
    assert_eq!(fixture.undo(&done.undo), Ok(2));
    assert_eq!(fixture.status(), " M a.txt\n?? new.txt");
}

#[test]
fn discards_before_the_first_commit() {
    let fixture = Fixture::new();
    fixture.write("a.txt", "staged\n");
    fixture.write("dir/b.txt", "new\n");
    fixture.run(&["add", "a.txt"]);
    let done = fixture.discard(&["a.txt", "dir/b.txt"]).unwrap();
    assert_eq!(fixture.status(), "");
    assert!(!fixture.path("a.txt").exists() && !fixture.path("dir").exists());
    assert_eq!(fixture.undo(&done.undo), Ok(2));
    assert_eq!(fixture.status(), "A  a.txt\n?? dir/b.txt");
}

/// `git restore` deletes whatever stands where a file must go.
#[test]
fn never_deletes_what_took_the_place_of_a_file() {
    let fixture = Fixture::with(&[
        ("a", "old\n"),
        ("dir/b.txt", "old\n"),
        ("old.txt", "a file long enough to be seen as renamed\n"),
    ]);
    fs::remove_file(fixture.path("a")).unwrap();
    fixture.write("a/precious.txt", "precious\n");
    fs::remove_dir_all(fixture.path("dir")).unwrap();
    fixture.write("dir", "precious\n");
    fixture.run(&["mv", "old.txt", "renamed.txt"]);
    fixture.write("old.txt", "precious\n");

    assert!(refusal(fixture.discard(&["a"])).contains("a/precious.txt is in the place of a"));
    assert!(refusal(fixture.discard(&["dir/b.txt"])).contains("dir is in the place of dir/b.txt"));
    let rename = ("renamed.txt", Some("old.txt"));
    assert!(refusal(fixture.discard_changes(&[rename])).contains("new file at old.txt"));
    assert_eq!(fixture.read("a/precious.txt"), "precious\n");
    assert_eq!(fixture.read("dir"), "precious\n");
    assert_eq!(fixture.read("old.txt"), "precious\n");

    // Chosen as well, they go to the bin like everything else.
    let all = [
        ("a", None),
        ("a/precious.txt", None),
        ("dir/b.txt", None),
        ("dir", None),
        ("old.txt", None),
        rename,
    ];
    let before = fixture.status();
    let done = fixture.discard_changes(&all).unwrap();
    assert_eq!(fixture.status(), "");
    assert_eq!(done.recycled, 4);
    assert!(fixture.undo(&done.undo).is_ok());
    assert_eq!(fixture.status(), before);
    assert_eq!(fixture.read("a/precious.txt"), "precious\n");
}

#[test]
fn refuses_to_discard_what_it_cannot_keep_or_undo() {
    let fixture = Fixture::with(&[("a.txt", "old\n"), ("b.txt", "old\n")]);
    fixture.write("a.txt", "mine\n");
    fixture.write("b.txt", "mine\n");
    let unchanged = || {
        assert_eq!(fixture.read("a.txt"), "mine\n");
        assert_eq!(fixture.read("b.txt"), "mine\n");
    };
    // Open in another program: with and without a chance to read it.
    for share in [0, 3] {
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(share)
            .open(fixture.path("b.txt"))
            .unwrap();
        let message = refusal(fixture.discard(&["a.txt", "b.txt"]));
        assert!(
            message.contains("Another program has b.txt open"),
            "{message}"
        );
        drop(held);
        unchanged();
    }
    // A status or a virus scan reads the file and lets go of it soon.
    let reader = fs::OpenOptions::new()
        .read(true)
        .share_mode(3)
        .open(fixture.path("b.txt"))
        .unwrap();
    let done = std::thread::scope(|scope| {
        scope.spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(300));
            drop(reader);
        });
        fixture.discard(&["b.txt"]).unwrap()
    });
    assert_eq!(fixture.read("b.txt"), "old\n");
    fixture.undo(&done.undo).unwrap();
    unchanged();
    // No place to put the copy together.
    let files = [DiscardFile {
        path: "a.txt".into(),
        previous_path: None,
    }];
    let missing = fixture.sandbox.path().join("missing");
    assert!(
        fixture
            .git
            .discard_files(&fixture.state(), &files, &missing)
            .is_err()
    );
    unchanged();

    // Not what the user saw.
    assert!(refusal(fixture.discard(&["clean.txt"])).contains("changed since you looked"));
    let renamed = fixture.discard_changes(&[("a.txt", Some("b.txt"))]);
    assert!(refusal(renamed).contains("changed since you looked"));
    for path in ["../a.txt", ".git/config", "a.txt:x", "C:/x", ""] {
        assert!(refusal(fixture.discard(&[path])).contains("cannot work with the name"));
    }
    let lock = fixture.path(".git/index.lock");
    fs::write(&lock, "").unwrap();
    assert!(matches!(
        fixture.discard(&["a.txt"]),
        Err(FileError::Write(WriteError::Locked { path: Some(_) }))
    ));
    fs::remove_file(lock).unwrap();
    unchanged();
}

#[test]
fn never_follows_links_or_enters_other_repositories() {
    let fixture = Fixture::with(&[("dir/a.txt", "old\n")]);
    let outside = fixture.sandbox.path().join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("a.txt"), "outside\n").unwrap();
    fs::remove_dir_all(fixture.path("dir")).unwrap();
    fixture.junction("dir", &outside);
    for path in ["dir/a.txt", "dir"] {
        let message = fixture.discard(&[path]).unwrap_err().to_string();
        assert!(!message.is_empty());
    }
    assert!(refusal(checkout_file(&fixture.root, "dir/a.txt")).contains("dir is a link"));
    assert_eq!(
        fs::read_to_string(outside.join("a.txt")).unwrap(),
        "outside\n"
    );
    fs::remove_dir(fixture.path("dir")).unwrap();

    let nested = fixture.path("nested");
    fs::create_dir(&nested).unwrap();
    fixture.run_in(&nested, &["init", "-q"]);
    assert!(refusal(fixture.discard(&["nested/"])).contains("its own repository"));

    fixture.run(&["checkout", "-q", "--", "dir"]);
    fixture.run(&["switch", "-q", "-c", "side"]);
    fixture.write("dir/a.txt", "side\n");
    fixture.run(&["commit", "-qam", "side"]);
    fixture.run(&["switch", "-q", "main"]);
    fixture.write("dir/a.txt", "main\n");
    fixture.run(&["commit", "-qam", "main"]);
    assert!(
        !fixture
            .try_run_in(&fixture.root, &["merge", "side"])
            .status
            .success()
    );
    assert!(matches!(
        fixture.discard(&["dir/a.txt"]),
        Err(FileError::Write(WriteError::OperationInProgress { .. }))
    ));
    fs::remove_file(fixture.path(".git/MERGE_HEAD")).unwrap();
    assert!(refusal(fixture.discard(&["dir/a.txt"])).contains("merge conflict"));
}

#[test]
fn ignores_exactly_what_was_chosen() {
    let fixture = Fixture::with(&[("tracked.log", "x\n")]);
    let ignore = |path: &str, scope| fixture.git.ignore_path(&fixture.root, path, scope);
    let names = [
        "#a!.txt",
        "!b.txt",
        "d [1]/c.txt",
        "d 1/c.txt",
        "sub/#a!.txt",
        "ü.txt",
    ];
    for name in names {
        fixture.write(name, "x");
    }
    ignore("#a!.txt", IgnoreScope::File).unwrap();
    assert_eq!(fixture.read(".gitignore"), "/#a!.txt\n");
    ignore("#a!.txt", IgnoreScope::File).unwrap();
    assert_eq!(fixture.read(".gitignore"), "/#a!.txt\n");
    ignore("!b.txt", IgnoreScope::File).unwrap();
    ignore("d [1]/c.txt", IgnoreScope::Folder).unwrap();
    ignore("ü.txt", IgnoreScope::File).unwrap();
    assert_eq!(
        fixture.status(),
        "?? .gitignore\n?? \"d 1/c.txt\"\n?? sub/#a!.txt"
    );

    // Windows line endings and no final newline.
    fixture.write(".gitignore", "one\r\ntwo");
    ignore("x/y.LOG", IgnoreScope::Extension).unwrap();
    assert_eq!(fixture.read(".gitignore"), "one\r\ntwo\r\n*.LOG\r\n");
    ignore("two", IgnoreScope::File).unwrap();
    assert_eq!(
        fixture.read(".gitignore"),
        "one\r\ntwo\r\n*.LOG\r\n/two\r\n"
    );
    ignore("z", IgnoreScope::File).unwrap();
    assert!(fixture.read(".gitignore").ends_with("/two\r\n/z\r\n"));

    let kept = fixture.read(".gitignore");
    assert!(refusal(ignore("tracked.log", IgnoreScope::File)).contains("already tracks"));
    assert!(refusal(ignore("x", IgnoreScope::Folder)).contains("folder of its own"));
    assert!(refusal(ignore(".env", IgnoreScope::Extension)).contains("no file extension"));
    assert!(refusal(ignore("../x", IgnoreScope::File)).contains("cannot work with"));
    assert_eq!(fixture.read(".gitignore"), kept);
    fixture.write(".gitignore", b"\xff\xfea\0\n\0");
    assert!(refusal(ignore("q", IgnoreScope::File)).contains("UTF-16"));
}

#[test]
fn sets_changes_aside_and_restores_them_with_their_staged_state() {
    let fixture = Fixture::with(&[
        ("both.txt", "old\n"),
        ("edited.txt", "old\n"),
        ("gone.txt", "old\n"),
        (".gitignore", "ignored\n"),
    ]);
    fixture.write("both.txt", "staged\n");
    fixture.write("added.txt", "added\n");
    fixture.run(&["add", "both.txt", "added.txt"]);
    fixture.write("both.txt", "newest\n");
    fixture.write("edited.txt", "mine\n");
    fs::remove_file(fixture.path("gone.txt")).unwrap();
    fixture.write("sub/new.txt", "untracked\n");
    fixture.write("ignored", "stays\n");
    let nested = fixture.path("nested");
    fs::create_dir(&nested).unwrap();
    fixture.run_in(&nested, &["init", "-q"]);
    fs::write(nested.join("work.txt"), "an agent's work\n").unwrap();
    let paths = ["both.txt", "edited.txt", "added.txt", "sub/new.txt"];
    let before = fixture.picture(&paths);

    let head = fixture.state();
    let oid = fixture
        .git
        .stash_changes(&head, Some(" before\nthe fix "))
        .unwrap();
    assert_eq!(fixture.status(), "?? nested/");
    assert_eq!(fixture.read("ignored"), "stays\n");
    assert!(nested.join("work.txt").exists());
    let list = fixture.git.stash_list(&fixture.root).unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(
        (&list[0].oid, list[0].message.as_str(), list[0].files),
        (&oid, "before the fix", 5)
    );
    assert_eq!(list[0].branch.as_deref(), Some("main"));
    assert!(list[0].app && list[0].created_at > 1_600_000_000);

    // It fits on another commit too, where another file changed.
    fixture.write("other.txt", "other\n");
    fixture.run(&["add", "other.txt"]);
    fixture.run(&["commit", "-qm", "other"]);
    fixture.write("unrelated.txt", "x\n");
    assert_eq!(fixture.git.apply_stash(&fixture.state(), &oid), Ok(false));
    fs::remove_file(fixture.path("unrelated.txt")).unwrap();
    assert_eq!(fixture.picture(&paths), before);
    assert_eq!(fixture.git.stash_list(&fixture.root), Ok(vec![]));

    // `git stash` alone cannot take a file announced with `git add -N`.
    fixture.write("announced.txt", "x\n");
    fixture.run(&["add", "-N", "announced.txt"]);
    fixture.git.stash_changes(&fixture.state(), None).unwrap();
    assert_eq!(fixture.status(), "?? nested/");
    assert!(
        refusal(fixture.git.stash_changes(&fixture.state(), None)).contains("no changes to set")
    );
    assert_eq!(
        fixture.git.stash_list(&fixture.root).unwrap()[0].message,
        "Set aside"
    );
}

#[test]
fn restoring_leaves_other_staged_work_as_it_is() {
    let fixture = Fixture::with(&[("mine.txt", "old\n"), ("other.txt", "old\n")]);
    fixture.write("mine.txt", "staged\n");
    fixture.write("added.txt", "added\n");
    fixture.run(&["add", "mine.txt", "added.txt"]);
    let oid = fixture.git.stash_changes(&fixture.state(), None).unwrap();

    fixture.write("other.txt", "staged by an agent\n");
    fixture.run(&["add", "other.txt"]);
    fixture.write("other.txt", "newest\n");
    // The files come back. The entry stays, because its staged part does not.
    assert_eq!(fixture.git.apply_stash(&fixture.state(), &oid), Ok(true));
    assert_eq!(fixture.run(&["show", ":other.txt"]), "staged by an agent");
    assert_eq!(fixture.read("other.txt"), "newest\n");
    assert_eq!(fixture.read("mine.txt"), "staged\n");
    assert_eq!(fixture.read("added.txt"), "added\n");
    assert_eq!(fixture.git.stash_list(&fixture.root).unwrap().len(), 1);
}

#[test]
fn a_stash_that_does_not_fit_changes_nothing() {
    let fixture = Fixture::with(&[("a.txt", "1\n2\n3\n4\n5\n6\n7\n8\n9\n"), ("b.txt", "old\n")]);
    fixture.write("a.txt", "mine\n2\n3\n4\n5\n6\n7\n8\n9\n");
    fixture.write("new.txt", "new\n");
    fixture.write("dir/deep.txt", "new\n");
    let oid = fixture.git.stash_changes(&fixture.state(), None).unwrap();
    let apply = || fixture.git.apply_stash(&fixture.state(), &oid);
    let refused_for = |files: &str| {
        let before = fixture.picture(&["a.txt", "new.txt"]);
        let message = refusal(apply());
        assert!(message.ends_with(&format!("\n\n{files}")), "{message}");
        assert_eq!(fixture.picture(&["a.txt", "new.txt"]), before);
        assert_eq!(fixture.git.stash_list(&fixture.root).unwrap().len(), 1);
    };
    // Local changes, an untracked file, a file for a folder, an ignored file.
    fixture.write("a.txt", "local\n");
    refused_for("a.txt");
    fixture.run(&["checkout", "-q", "--", "a.txt"]);
    fixture.write("new.txt", "someone else's\n");
    fixture.write("dir", "a file\n");
    refused_for("dir\nnew.txt");
    fs::remove_file(fixture.path("dir")).unwrap();
    fs::write(fixture.path(".git/info-exclude"), "").unwrap();
    fixture.run(&["config", "core.excludesFile", ".git/info-exclude"]);
    fs::write(fixture.path(".git/info-exclude"), "new.txt\n").unwrap();
    refused_for("new.txt");
    fs::remove_file(fixture.path("new.txt")).unwrap();

    // A commit that changed the same line.
    fixture.write("a.txt", "theirs\n2\n3\n4\n5\n6\n7\n8\n9\n");
    fixture.run(&["commit", "-qam", "same line"]);
    refused_for("a.txt");
    fixture.run(&["reset", "-q", "--hard", "HEAD~1"]);
    // One that changed another line of the same file merges.
    fixture.write("a.txt", "1\n2\n3\n4\n5\n6\n7\n8\ntheirs\n");
    fixture.run(&["commit", "-qam", "other line"]);
    assert_eq!(apply(), Ok(false));
    assert_eq!(fixture.read("a.txt"), "mine\n2\n3\n4\n5\n6\n7\n8\ntheirs\n");
    assert_eq!(fixture.status(), " M a.txt\n?? dir/deep.txt");
    assert_eq!(fixture.read("new.txt"), "new\n");
    assert!(refusal(apply()).contains("not in the list anymore"));
}

#[test]
fn worktrees_share_the_stack_without_mixing_entries() {
    let fixture = Fixture::with(&[("a.txt", "old\n")]);
    let tree = fixture.sandbox.path().join("tree");
    fixture.run(&[
        "worktree",
        "add",
        "-q",
        "-b",
        "agent",
        tree.to_str().unwrap(),
    ]);
    fixture.write("a.txt", "main's\n");
    let ours = fixture
        .git
        .stash_changes(&fixture.state(), Some("ours"))
        .unwrap();
    fs::write(tree.join("a.txt"), "agent's\n").unwrap();
    fixture.run_in(&tree, &["stash", "push", "-q", "-m", "theirs"]);
    let list = fixture.git.stash_list(&fixture.root).unwrap();
    let described: Vec<_> = list
        .iter()
        .map(|stash| (stash.message.as_str(), stash.branch.as_deref(), stash.app))
        .collect();
    assert_eq!(
        described,
        [
            ("theirs", Some("agent"), false),
            ("ours", Some("main"), true)
        ]
    );
    let theirs = list[0].oid.clone();

    assert_eq!(fixture.git.apply_stash(&fixture.state(), &ours), Ok(false));
    assert_eq!(fixture.read("a.txt"), "main's\n");
    let left = || -> Vec<_> {
        fixture
            .git
            .stash_list(&fixture.root)
            .unwrap()
            .into_iter()
            .map(|stash| (stash.oid, stash.message, stash.branch))
            .collect()
    };
    let entry = (theirs.clone(), "theirs".into(), Some("agent".into()));
    assert_eq!(left(), std::slice::from_ref(&entry));

    fixture.git.drop_stash(&fixture.root, &theirs).unwrap();
    assert_eq!(left(), []);
    assert!(refusal(fixture.git.drop_stash(&fixture.root, &theirs)).contains("not in the list"));
    let restore = |oid: &str| fixture.git.restore_stash(&fixture.root, oid, "theirs");
    restore(&theirs).unwrap();
    restore(&theirs).unwrap();
    assert_eq!(left(), [entry]);
    let commit = fixture.run(&["rev-parse", "HEAD"]);
    for oid in [commit.as_str(), "main", &"0".repeat(40)] {
        assert!(refusal(restore(oid)).contains("cannot be restored"));
    }
}

/// Git LFS is such a filter: Git stores something else than the folder shows.
#[test]
fn files_behind_a_filter_come_back_converted() {
    let fixture = Fixture::new();
    fixture.run(&["config", "filter.fake.clean", "sed s/shown/stored/"]);
    fixture.run(&["config", "filter.fake.smudge", "sed s/stored/shown/"]);
    fixture.run(&["config", "filter.fake.required", "true"]);
    fixture.write(".gitattributes", "*.big filter=fake\n");
    fixture.write("a.big", "shown one\n");
    fixture.run(&["add", "-A"]);
    fixture.run(&["commit", "-qm", "base"]);
    assert_eq!(fixture.run(&["show", "HEAD:a.big"]), "stored one");
    fixture.write("a.big", "shown two\n");

    let done = fixture.discard(&["a.big"]).unwrap();
    assert_eq!(fixture.read("a.big"), "shown one\n");
    fixture.undo(&done.undo).unwrap();
    assert_eq!(fixture.read("a.big"), "shown two\n");
    let oid = fixture.git.stash_changes(&fixture.state(), None).unwrap();
    assert_eq!(fixture.read("a.big"), "shown one\n");
    assert_eq!(fixture.git.apply_stash(&fixture.state(), &oid), Ok(false));
    assert_eq!(fixture.read("a.big"), "shown two\n");
}

#[test]
fn setting_aside_refuses_what_a_file_and_a_folder_in_its_place_would_lose() {
    let excluded = |fixture: &Fixture| {
        fixture.write(".git/info/exclude", "*.env\n/conf\n");
    };
    let refused = |fixture: &Fixture, name: &str| {
        let status = fixture.status();
        let message = refusal(fixture.git.stash_changes(&fixture.state(), None));
        assert!(message.contains(name), "{message}");
        assert_eq!(fixture.status(), status);
        assert_eq!(fixture.run(&["stash", "list"]), "");
    };

    // A file became a folder with an ignored file or a repository in it.
    let fixture = Fixture::with(&[("config", "old\n")]);
    excluded(&fixture);
    fs::remove_file(fixture.path("config")).unwrap();
    fixture.write("config/secret.env", "mine\n");
    refused(&fixture, "config took the place of config");
    assert_eq!(fixture.read("config/secret.env"), "mine\n");
    fs::remove_file(fixture.path("config/secret.env")).unwrap();
    fixture.run(&["init", "-q", "config"]);
    fixture.write("config/work.txt", "work\n");
    refused(&fixture, "config took the place of config");
    assert_eq!(fixture.read("config/work.txt"), "work\n");

    // A folder became an ignored file.
    let fixture = Fixture::with(&[("conf/a.txt", "a\n")]);
    excluded(&fixture);
    fs::remove_dir_all(fixture.path("conf")).unwrap();
    fixture.write("conf", "mine\n");
    refused(&fixture, "conf took the place of conf/a.txt");
    assert_eq!(fixture.read("conf"), "mine\n");
}

#[test]
fn what_can_be_set_aside_can_be_restored() {
    // A new file under the old name of a tracked one would never fit again.
    let fixture = Fixture::with(&[("a.txt", "one\n"), ("b.txt", "one\n")]);
    fixture.run(&["rm", "-q", "--cached", "a.txt"]);
    fixture.write("a.txt", "mine\n");
    let message = refusal(fixture.git.stash_changes(&fixture.state(), None));
    assert!(message.contains("a.txt"), "{message}");
    assert_eq!(fixture.read("a.txt"), "mine\n");

    // An ignored one is not touched at all.
    fixture.write(".git/info/exclude", "a.txt\n");
    let oid = fixture.git.stash_changes(&fixture.state(), None).unwrap();
    fixture.git.apply_stash(&fixture.state(), &oid).unwrap();
    assert_eq!(fixture.read("a.txt"), "mine\n");
    assert_eq!(fixture.status(), "D  a.txt");

    // Plain deletions and renames still work.
    let fixture = Fixture::with(&[("a.txt", "one\n"), ("dir/b.txt", "two\n")]);
    fixture.run(&["mv", "a.txt", "c.txt"]);
    fs::remove_dir_all(fixture.path("dir")).unwrap();
    let status = fixture.status();
    let oid = fixture.git.stash_changes(&fixture.state(), None).unwrap();
    assert_eq!(fixture.status(), "");
    fixture.git.apply_stash(&fixture.state(), &oid).unwrap();
    assert_eq!(fixture.status(), status);
}

#[test]
fn setting_aside_keeps_edits_that_git_was_told_to_overlook() {
    let fixture = Fixture::with(&[("local.json", "shared\n"), ("b.txt", "b\n")]);
    fixture.run(&["update-index", "--assume-unchanged", "local.json"]);
    fixture.write("b.txt", "changed\n");
    // Without an edit the flag does not matter.
    let oid = fixture.git.stash_changes(&fixture.state(), None).unwrap();
    fixture.git.apply_stash(&fixture.state(), &oid).unwrap();
    fixture.write("local.json", "mine\n");
    let message = refusal(fixture.git.stash_changes(&fixture.state(), None));
    assert!(
        message.contains("local.json") && message.contains("--no-assume-unchanged"),
        "{message}"
    );
    assert_eq!(fixture.read("local.json"), "mine\n");
    assert_eq!(fixture.read("b.txt"), "changed\n");
}

#[test]
fn setting_aside_never_empties_a_folder_behind_a_link() {
    let fixture = Fixture::with(&[("a.txt", "a\n")]);
    let outside = fixture.sandbox.path().join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("work.txt"), "work\n").unwrap();
    fixture.junction("link", &outside);
    let message = refusal(fixture.git.stash_changes(&fixture.state(), None));
    assert!(message.contains("link"), "{message}");
    assert_eq!(
        fs::read_to_string(outside.join("work.txt")).unwrap(),
        "work\n"
    );
    assert!(
        fs::symlink_metadata(fixture.path("link"))
            .unwrap()
            .is_symlink()
    );
}

#[test]
fn an_open_file_stops_a_restore_before_it_starts() {
    let fixture = Fixture::with(&[("a.txt", "1\n"), ("m.txt", "1\n"), ("z.txt", "1\n")]);
    for path in ["a.txt", "m.txt", "z.txt", "new.txt"] {
        fixture.write(path, "mine\n");
    }
    let oid = fixture.git.stash_changes(&fixture.state(), None).unwrap();
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(fixture.path("m.txt"))
        .unwrap();
    let error = fixture
        .git
        .apply_stash(&fixture.state(), &oid)
        .unwrap_err()
        .to_string();
    assert!(error.contains("has m.txt open"), "{error}");
    assert_eq!(fixture.status(), "");
    drop(held);
    fixture.git.apply_stash(&fixture.state(), &oid).unwrap();
    assert_eq!(fixture.read("new.txt"), "mine\n");
}

#[test]
fn an_open_file_stops_setting_aside_before_it_starts() {
    let fixture = Fixture::with(&[("a.txt", "1\n"), ("m.txt", "1\n"), ("z.txt", "1\n")]);
    for path in ["a.txt", "m.txt", "z.txt", "new.txt"] {
        fixture.write(path, "mine\n");
    }
    let status = fixture.status();
    for path in ["m.txt", "new.txt"] {
        let _held = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(fixture.path(path))
            .unwrap();
        assert_eq!(
            fixture.git.stash_changes(&fixture.state(), None),
            Err(FileError::Write(WriteError::FileOpen { path: path.into() }))
        );
        assert_eq!(fixture.status(), status);
        assert_eq!(fixture.run(&["stash", "list"]), "");
    }
    fixture.git.stash_changes(&fixture.state(), None).unwrap();
    assert_eq!(fixture.status(), "");
}

/// Windows lets others open the file of a running program, but not delete it.
/// Denies everyone these rights to a file or folder until it is dropped.
struct Denied(PathBuf);

impl Denied {
    fn new(path: PathBuf, rights: &str) -> Self {
        icacls(&path, &["/deny", &format!("*S-1-1-0:{rights}")]);
        Self(path)
    }
}

impl Drop for Denied {
    fn drop(&mut self) {
        icacls(&self.0, &["/remove:d", "*S-1-1-0"]);
    }
}

fn icacls(path: &Path, args: &[&str]) {
    let output = Command::new("icacls").arg(path).args(args).output();
    assert!(output.unwrap().status.success());
}

#[test]
fn missing_permission_stops_setting_aside_before_it_starts() {
    let fixture = Fixture::with(&[("a.txt", "1\n"), ("deep/z.txt", "1\n")]);
    fixture.write("a.txt", "mine\n");
    fixture.write("deep/z.txt", "mine\n");
    let status = fixture.status();
    {
        let _folder = Denied::new(fixture.path("deep"), "(DC)");
        let _file = Denied::new(fixture.path("deep/z.txt"), "(DE)");
        assert_eq!(
            fixture.git.stash_changes(&fixture.state(), None),
            Err(FileError::Write(WriteError::FileDenied {
                path: "deep/z.txt".into()
            }))
        );
        assert_eq!(fixture.status(), status);
    }
    {
        // Nothing can be saved, as on a full disk. The attempt above saved what
        // it saw, so there has to be something new.
        fixture.write("a.txt", "mine again\n");
        let _objects = Denied::new(fixture.path(".git/objects"), "(OI)(CI)(WD,AD)");
        let error = fixture.git.stash_changes(&fixture.state(), None);
        let error = error.unwrap_err().to_string();
        assert!(error.contains("insufficient permission"), "{error}");
        assert_eq!(fixture.status(), status);
    }
    assert_eq!(fixture.run(&["stash", "list"]), "");
    fixture.git.stash_changes(&fixture.state(), None).unwrap();
    assert_eq!(fixture.status(), "");
}

#[test]
fn sets_aside_where_git_stash_would() {
    // Line endings that change with the settings, no name for commits, no
    // branch, and a part of the repository that is not checked out.
    let fixture = Fixture::with(&[
        ("a.txt", "a\nb\n"),
        ("in/b.txt", "1\n"),
        ("out/c.txt", "1\n"),
    ]);
    fixture.run(&["sparse-checkout", "set", "--no-cone", "/*", "!/out/"]);
    fixture.run(&["checkout", "-q", "--detach"]);
    fixture.run(&["config", "core.autocrlf", "true"]);
    fixture.run(&["config", "user.name", ""]);
    assert!(!fixture.path("out/c.txt").exists());
    fixture.write("a.txt", "a\r\nmine\r\n");
    fixture.write("in/b.txt", "2\r\n");
    fixture.run(&["add", "in/b.txt"]);
    fixture.write("new.txt", "x\r\n");
    let paths = ["a.txt", "in/b.txt", "new.txt", "out/c.txt"];
    let before = fixture.picture(&paths);
    let oid = fixture.git.stash_changes(&fixture.state(), None).unwrap();
    assert_eq!(fixture.status(), "");
    assert_eq!(fixture.read("a.txt"), "a\r\nb\r\n");
    assert!(!fixture.path("out/c.txt").exists());
    fixture.git.apply_stash(&fixture.state(), &oid).unwrap();
    assert_eq!(fixture.picture(&paths), before);
}

#[test]
fn setting_aside_leaves_submodules_as_they_are() {
    let library = Fixture::with(&[("s.txt", "1\n")]);
    let fixture = Fixture::with(&[("a.txt", "1\n")]);
    let source = library.root.to_str().unwrap();
    fixture.run(&[
        "-c",
        "protocol.file.allow=always",
        "submodule",
        "add",
        "-q",
        source,
        "sub",
    ]);
    fixture.write("a.txt", "mine\n");
    let refused_unchanged = || {
        let status = fixture.status();
        let refusal = refusal(fixture.git.stash_changes(&fixture.state(), None));
        assert!(
            refusal.starts_with("sub is a submodule with a staged"),
            "{refusal}"
        );
        assert_eq!(fixture.status(), status);
        assert_eq!(fixture.run(&["stash", "list"]), "");
    };
    // A new submodule, then a new commit in it.
    refused_unchanged();
    fixture.run(&["commit", "-qm", "sub", "--", ".gitmodules", "sub"]);
    library.write("s.txt", "2\n");
    library.run(&["commit", "-qam", "next"]);
    fixture.run_in(&fixture.path("sub"), &["pull", "-q"]);
    let paths = ["a.txt", "sub/s.txt"];
    let before = fixture.picture(&paths);
    let oid = fixture.git.stash_changes(&fixture.state(), None).unwrap();
    assert_eq!(fixture.status(), " M sub");
    fixture.git.apply_stash(&fixture.state(), &oid).unwrap();
    assert_eq!(fixture.picture(&paths), before);
    fixture.run(&["add", "sub"]);
    refused_unchanged();
}

#[test]
fn a_running_program_stops_an_action_before_it_starts() {
    let fixture = Fixture::with(&[("a.txt", "1\n")]);
    fixture.write("a.txt", "mine\n");
    let system = std::env::var("SystemRoot").unwrap();
    fs::copy(
        Path::new(&system).join("System32\\PING.EXE"),
        fixture.path("tool.exe"),
    )
    .unwrap();
    let mut running = Command::new(fixture.path("tool.exe"))
        .args(["-n", "60", "127.0.0.1"])
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let status = fixture.status();
    let aside = fixture.git.stash_changes(&fixture.state(), None);
    let discarded = fixture.discard(&["a.txt", "tool.exe"]);
    let after = fixture.status();
    running.kill().unwrap();
    running.wait().unwrap();
    let error = aside.unwrap_err().to_string();
    assert!(error.contains("has tool.exe open"), "{error}");
    let error = discarded.unwrap_err().to_string();
    assert!(error.contains("has tool.exe open"), "{error}");
    assert_eq!(after, status);
    assert_eq!(fixture.run(&["stash", "list"]), "");
}

/// Runs `action` while an agent waits for `ready` and then writes a file.
fn with_an_agent<T>(
    ready: impl Fn() -> bool + Sync,
    write: impl Fn() + Sync,
    action: impl FnOnce() -> T,
) -> T {
    let over = AtomicBool::new(false);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            while !ready() {
                if over.load(Ordering::Relaxed) {
                    return;
                }
            }
            write();
        });
        let result = action();
        over.store(true, Ordering::Relaxed);
        result
    })
}

#[test]
fn setting_aside_keeps_what_an_agent_writes_meanwhile() {
    let fixture = Fixture::with(&[("a.txt", "1\n"), ("clean.txt", "1\n")]);
    fixture.write("a.txt", "mine\n");
    let folder = fixture.path("agent");
    fs::create_dir(&folder).unwrap();
    let over = AtomicBool::new(false);
    let (oid, count) = std::thread::scope(|scope| {
        let agent = scope.spawn(|| {
            let mut count = 0;
            while !over.load(Ordering::Relaxed) {
                fs::write(folder.join(format!("{count}.txt")), "new\n").unwrap();
                count += 1;
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            count
        });
        let oid = fixture.git.stash_changes(&fixture.state(), None);
        over.store(true, Ordering::Relaxed);
        (oid.unwrap(), agent.join().unwrap())
    });
    let saved = fixture.run(&["ls-tree", "-r", "--name-only", &format!("{oid}^3")]);
    let saved: Vec<_> = saved.lines().collect();
    for index in 0..count {
        let path = format!("agent/{index}.txt");
        assert!(
            fixture.path(&path).exists() != saved.contains(&path.as_str()),
            "{path}"
        );
    }
    assert_eq!(fixture.read("a.txt"), "1\n");
}

#[test]
fn a_discard_and_its_undo_keep_what_an_agent_writes_meanwhile() {
    const NEW: usize = 200;
    let fixture = Fixture::with(&[("a.txt", "1\n"), ("z.txt", "1\n")]);
    fixture.write("a.txt", "mine\n");
    fixture.write("z.txt", "mine\n");
    let new: Vec<_> = (0..NEW)
        .map(|index| format!("new/{index:03}.txt"))
        .collect();
    for path in &new {
        fixture.write(path, "mine\n");
    }
    let mut paths: Vec<_> = new.iter().map(String::as_str).collect();
    paths.extend(["a.txt", "z.txt"]);

    // The new files go first, one after the other.
    let first = fixture.path("new/000.txt");
    let last = fixture.path("z.txt");
    let result = with_an_agent(
        || !first.exists(),
        || fs::write(&last, "agent\n").unwrap(),
        || fixture.discard(&paths),
    );
    let message = refusal(result);
    assert!(
        message.contains("z.txt changed just now") && message.contains("Recycle Bin"),
        "{message}"
    );
    assert_eq!(fixture.read("z.txt"), "agent\n");
    let label = message.split('"').nth(1).unwrap().to_owned();
    fixture.forget(&label);

    for path in &new {
        fixture.write(path, "mine\n");
    }
    let done = fixture.discard(&paths).unwrap();
    assert_eq!(fixture.status(), "");
    let result = with_an_agent(
        || first.exists(),
        || fs::write(&last, "agent\n").unwrap(),
        || fixture.undo(&done.undo),
    );
    let message = refusal(result);
    assert!(
        message.contains("could not write z.txt (it changed just now)")
            && message.contains("Recycle Bin"),
        "{message}"
    );
    assert_eq!(fixture.read("z.txt"), "agent\n");
}
