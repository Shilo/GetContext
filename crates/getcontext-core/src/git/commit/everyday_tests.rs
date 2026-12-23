//! What a developer commits every day, on real temporary repositories.

use super::tests::{Fixture, object_paths, select};
use super::*;
use crate::git::LocalDiff;
use std::sync::Mutex;

impl Fixture {
    fn preview(&self, selection: &[CommitSelection]) -> CommitPreview {
        self.git
            .prepare_commit(&self.path, selection, &AtomicBool::new(false))
            .unwrap()
    }

    fn worktree(&self, paths: &[&str]) -> CommitPreview {
        self.preview(
            &paths
                .iter()
                .map(|path| select(path, CommitSource::Worktree))
                .collect::<Vec<_>>(),
        )
    }

    fn commit(&self, paths: &[&str]) -> CommitResult {
        self.git
            .apply_commit(&self.worktree(paths).snapshot, "everyday")
            .unwrap()
    }

    fn problems(&self, selection: &[CommitSelection]) -> Vec<(String, String)> {
        match self
            .git
            .prepare_commit(&self.path, selection, &AtomicBool::new(false))
        {
            Err(CommitError::Files { problems }) => problems
                .into_iter()
                .map(|problem| (String::from_utf8(problem.path).unwrap(), problem.reason))
                .collect(),
            other => panic!("expected problems: {other:?}"),
        }
    }

    fn status(&self) -> String {
        String::from_utf8(self.git(&["status", "--porcelain"])).unwrap()
    }

    fn text(&self, args: &[&str]) -> String {
        String::from_utf8(self.git(args)).unwrap()
    }
}

fn seeded() -> Fixture {
    let f = Fixture::new();
    f.seed();
    f
}

fn names(paths: &[Vec<u8>]) -> Vec<&str> {
    paths
        .iter()
        .map(|path| std::str::from_utf8(path).unwrap())
        .collect()
}

#[test]
fn binary_legacy_encoded_and_large_files_commit_with_a_reason_instead_of_a_patch() {
    let f = seeded();
    let png = [b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".as_slice(), &[0; 200]].concat();
    f.write("logo.png", &png);
    f.write("latin.txt", b"caf\xe9\n");
    let line = b"a line of an ordinary generated text file\n";
    let mut lock = line.repeat(3 * 1024 * 1024 / line.len());
    f.write("lock.json", &lock);
    let asset = (0..12 * 1024 * 1024u32)
        .map(|n| (n.wrapping_mul(2_654_435_761) >> 24) as u8)
        .collect::<Vec<_>>();
    f.write("asset.bin", &asset);
    f.write("a", b"text\n");
    let objects = object_paths(&f.path.join(".git/objects"));
    let all = ["a", "asset.bin", "latin.txt", "lock.json", "logo.png"];
    let preview = f.worktree(&all);
    assert_eq!(objects, object_paths(&f.path.join(".git/objects")));
    let content: Vec<_> = preview.files.iter().map(|file| &file.content).collect();
    assert!(matches!(content[0], PatchContent::Text(text) if text.contains("+text\n")));
    assert_eq!(
        content[1..],
        [
            &PatchContent::TooLarge,
            &PatchContent::NotUtf8,
            &PatchContent::TooLarge,
            &PatchContent::Binary
        ]
    );
    assert_eq!(preview.files[1].after_size, Some(asset.len() as u64));
    f.git.apply_commit(&preview.snapshot, "assets").unwrap();
    assert_eq!(f.git(&["show", "HEAD:logo.png"]), png);
    assert_eq!(f.git(&["show", "HEAD:latin.txt"]), b"caf\xe9\n");
    assert_eq!(f.git(&["show", "HEAD:asset.bin"]), asset);
    assert_eq!(f.status(), "");

    // A small edit in a 3 MB file has a small patch to read.
    lock.extend_from_slice(b"one more\n");
    f.write("lock.json", &lock);
    let preview = f.worktree(&["lock.json"]);
    assert!(
        matches!(&preview.files[0].content, PatchContent::Text(text) if text.contains("+one more"))
    );
}

#[test]
fn hundreds_of_files_prepare_in_seconds() {
    let f = seeded();
    fs::create_dir(f.path.join("src")).unwrap();
    let paths: Vec<_> = (0..500).map(|nth| format!("src/file {nth}.txt")).collect();
    for path in &paths {
        f.write(path, format!("contents of {path}\n").repeat(200).as_bytes());
    }
    let paths: Vec<_> = paths.iter().map(String::as_str).collect();
    let started = Instant::now();
    let preview = f.worktree(&paths);
    let prepared = started.elapsed();
    assert_eq!(preview.files.len(), 500);
    f.git.apply_commit(&preview.snapshot, "many").unwrap();
    println!(
        "500 files: prepared in {prepared:?}, committed in {:?}",
        started.elapsed() - prepared
    );
    // About 5 s alone. A loaded machine running every suite took 27 s; one
    // process per file takes minutes there.
    assert!(prepared < Duration::from_secs(60), "{prepared:?}");
    assert_eq!(f.status(), "");
}

#[test]
fn files_with_nothing_to_commit_do_not_hold_back_the_others() {
    let f = seeded();
    f.git(&["config", "core.autocrlf", "true"]);
    f.write("b", b"original b\r\n");
    f.write("a", b"changed\r\n");
    assert!(f.status().contains(" M b"), "{}", f.status());
    let preview = f.worktree(&["a", "b", "c"]);
    assert_eq!(names(&preview.unchanged), ["b", "c"]);
    assert_eq!(preview.files.len(), 1);
    f.git
        .apply_commit(&preview.snapshot, "real change")
        .unwrap();
    assert_eq!(f.git(&["show", "HEAD:a"]), b"changed\n");
    assert_eq!(f.status(), "", "the line-ending row is settled too");

    f.write("b", b"original b\n");
    f.git(&["update-index", "--refresh"]);
    f.write("b", b"original b\r\n");
    if f.status().contains(" M b") {
        let error = f
            .git
            .preview_commit(&f.path, &[select("b", CommitSource::Worktree)])
            .unwrap_err();
        assert!(matches!(error, CommitError::NothingToCommit), "{error:?}");
        assert!(error.to_string().contains("line endings"));
    }
}

#[test]
fn line_endings_follow_the_index_as_git_add_does() {
    let f = seeded();
    f.write("crlf.txt", b"one\r\ntwo\r\n");
    f.git(&["add", "crlf.txt"]);
    f.git(&["commit", "-m", "stored with CRLF"]);
    f.git(&["config", "core.autocrlf", "true"]);
    f.write("crlf.txt", b"one\r\ntwo\r\nthree\r\n");
    let preview = f.worktree(&["crlf.txt"]);
    assert!(
        matches!(&preview.files[0].content, PatchContent::Text(text) if !text.contains("-one")),
        "{:?}",
        preview.files
    );
    f.git.apply_commit(&preview.snapshot, "one line").unwrap();
    assert_eq!(
        f.git(&["show", "HEAD:crlf.txt"]),
        b"one\r\ntwo\r\nthree\r\n"
    );
}

#[test]
fn every_file_that_cannot_be_committed_is_named_at_once() {
    let f = seeded();
    let inner = f.path.join("nested");
    fs::create_dir(&inner).unwrap();
    let nested = f.git.executable().to_owned();
    for args in [
        &["init", "-q", "--template="][..],
        &[
            "-c",
            "user.name=F",
            "-c",
            "user.email=f@example.invalid",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "x",
        ],
    ] {
        assert!(
            background_command(&nested, &inner)
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    }
    f.git(&[
        "update-index",
        "--add",
        "--cacheinfo",
        &format!("160000,{},module", f.head()),
    ]);
    f.git(&["config", "core.autocrlf", "true"]);
    f.git(&["config", "core.safecrlf", "true"]);
    fs::write(f.path.join(".gitattributes"), "*.art filter=broken\n").unwrap();
    f.git(&["config", "filter.broken.clean", "getcontext-missing-tool"]);
    f.git(&["config", "filter.broken.required", "true"]);
    f.write("lf.txt", b"unix\n");
    f.write("one.art", b"art\r\n");
    f.write("good.txt", b"fine\r\n");
    let selection = [
        select("good.txt", CommitSource::Worktree),
        select("lf.txt", CommitSource::Worktree),
        select("module", CommitSource::Staged),
        select("nested/", CommitSource::Worktree),
        select("one.art", CommitSource::Worktree),
    ];
    let problems = f.problems(&selection);
    let found: Vec<_> = problems.iter().map(|(path, _)| path.as_str()).collect();
    assert_eq!(
        found,
        ["lf.txt", "module", "nested/", "one.art"],
        "{problems:?}"
    );
    for ((_, reason), expected) in problems.iter().zip([
        "core.safecrlf",
        "submodule",
        "separate Git repository",
        "Git LFS",
    ]) {
        assert!(reason.contains(expected), "{reason}");
    }
    // Leaving them out is all it takes.
    f.git
        .apply_commit(&f.preview(&selection[..1]).snapshot, "good")
        .unwrap();
    assert_eq!(f.git(&["show", "HEAD:good.txt"]), b"fine\n");
    assert!(
        f.text(&["diff", "--cached", "--name-only"])
            .contains("module")
    );
}

#[test]
fn clean_filters_run_as_they_do_for_git_add() {
    let f = seeded();
    f.git(&["config", "filter.upper.clean", "tr a-z A-Z"]);
    f.git(&["config", "filter.upper.required", "true"]);
    f.write(".gitattributes", b"*.up filter=upper\n");
    f.write("x.up", b"pointer\n");
    f.commit(&[".gitattributes", "x.up"]);
    assert_eq!(f.git(&["show", "HEAD:x.up"]), b"POINTER\n");
    assert_eq!(fs::read(f.path.join("x.up")).unwrap(), b"pointer\n");
    assert_eq!(f.status(), "");
}

#[test]
fn files_as_new_as_the_index_run_their_filter_again() {
    let f = seeded();
    f.git(&["config", "filter.upper.clean", "tr a-z A-Z"]);
    f.git(&["config", "filter.upper.required", "true"]);
    f.write(".gitattributes", b"*.up filter=upper\n");
    f.write("x.up", b"pointer\n");
    // Git cannot trust the time of such a file, as after a checkout, and reads
    // it again whenever it writes an index. A later time keeps it that way.
    File::options()
        .write(true)
        .open(f.path.join("x.up"))
        .unwrap()
        .set_modified(SystemTime::now() + Duration::from_secs(3600))
        .unwrap();
    f.git(&["add", "."]);
    f.git(&["commit", "-m", "filtered"]);
    f.write("a", b"selected\n");
    f.commit(&["a"]);
    f.write("b", b"staged\n");
    f.git(&["add", "b"]);
    let preview = f.preview(&[select("b", CommitSource::Staged)]);
    f.git.apply_commit(&preview.snapshot, "staged").unwrap();
    assert_eq!(f.status(), "");
    assert_eq!(f.git(&["show", "HEAD:x.up"]), b"POINTER\n");
}

#[test]
fn renames_of_every_kind_commit() {
    // Moved with git mv, then edited, and a new file at the old path.
    let f = seeded();
    f.write("before", b"one\ntwo\nthree\nfour\nfive\nsix\n");
    f.git(&["commit", "-am", "longer"]);
    f.git(&["mv", "before", "after"]);
    f.write("after", b"one\ntwo\nthree\nfour\nfive\nsix\nseven\n");
    f.write("before", b"something new\n");
    // The rename alone leaves the new file untracked.
    let preview = f.worktree(&["after"]);
    assert_eq!(preview.files.len(), 1);
    assert_eq!(
        preview.files[0].old_path.as_deref(),
        Some(b"before".as_slice())
    );
    assert!(
        matches!(&preview.files[0].content, PatchContent::Text(text) if text.contains("+seven"))
    );
    // The review page reads the same edit.
    let patch = f
        .git
        .base_patch(&f.path, Some(&f.head()), b"after", Some(b"before"))
        .unwrap();
    assert!(patch.metadata.review_identity.is_some());
    assert!(String::from_utf8(patch.bytes).unwrap().contains("+seven"));
    f.git.apply_commit(&preview.snapshot, "move").unwrap();
    assert_eq!(f.status(), "?? before\n");
    f.commit(&["before"]);
    assert_eq!(f.status(), "");

    // Both together.
    f.git(&["mv", "after", "third"]);
    f.write("after", b"taken again\n");
    f.commit(&["third", "after"]);
    assert_eq!(f.git(&["show", "HEAD:after"]), b"taken again\n");
    assert_eq!(f.status(), "");

    // git add -N on a renamed file.
    fs::rename(f.path.join("third"), f.path.join("fourth")).unwrap();
    f.git(&["add", "-N", "fourth"]);
    f.commit(&["fourth"]);
    assert_eq!(
        f.text(&["ls-tree", "--name-only", "HEAD", "third", "fourth"]),
        "fourth\n"
    );
    assert_eq!(f.status(), "");

    // Only the case changed.
    f.git(&["mv", "fourth", "FOURTH"]);
    f.git
        .apply_commit(&f.snapshot(CommitSource::Staged, "FOURTH"), "case")
        .unwrap();
    let tree = f.text(&["ls-tree", "--name-only", "HEAD"]);
    assert!(
        tree.contains("FOURTH\n") && !tree.contains("fourth\n"),
        "{tree}"
    );
    assert_eq!(f.status(), "");
}

#[test]
fn a_folder_can_take_the_place_of_a_file_and_back() {
    let f = seeded();
    fs::remove_file(f.path.join("a")).unwrap();
    fs::create_dir(f.path.join("a")).unwrap();
    f.write("a/inside", b"new\n");
    let problems = f.problems(&[select("a/inside", CommitSource::Worktree)]);
    assert!(
        problems[0].1.contains("takes the place of a"),
        "{problems:?}"
    );
    f.commit(&["a", "a/inside"]);
    assert_eq!(f.git(&["show", "HEAD:a/inside"]), b"new\n");
    fs::remove_dir_all(f.path.join("a")).unwrap();
    f.write("a", b"file again\n");
    assert_eq!(f.problems(&[select("a", CommitSource::Worktree)]).len(), 1);
    f.commit(&["a", "a/inside"]);
    assert_eq!(f.git(&["show", "HEAD:a"]), b"file again\n");
    assert_eq!(f.status(), "");
}

#[test]
fn a_new_file_deleted_after_staging_leaves_only_the_others_to_commit() {
    let f = seeded();
    f.write("gone", b"staged\n");
    f.git(&["add", "gone"]);
    fs::remove_file(f.path.join("gone")).unwrap();
    f.write("a", b"changed\n");
    let preview = f.worktree(&["a", "gone"]);
    assert_eq!(names(&preview.unchanged), ["gone"]);
    f.git.apply_commit(&preview.snapshot, "a").unwrap();
    assert_eq!(f.status(), "");
}

#[test]
fn symlinks_commit_as_links() {
    let f = seeded();
    f.git(&["config", "core.symlinks", "true"]);
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_file("a", f.path.join("link"));
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink("a", f.path.join("link"));
    if made.is_err() {
        // Windows needs Developer Mode for links. The staged form still counts.
        println!("no permission to create links; testing the staged form only");
        fs::write(f.path.join(".git/target"), "a").unwrap();
        let oid = f.text(&["hash-object", "-w", ".git/target"]);
        f.git(&[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("120000,{},link", oid.trim()),
        ]);
        f.git
            .apply_commit(&f.snapshot(CommitSource::Staged, "link"), "link")
            .unwrap();
    } else {
        f.commit(&["link"]);
        assert_eq!(f.status(), "");
    }
    assert!(
        f.text(&["ls-tree", "HEAD", "link"])
            .starts_with("120000 blob")
    );
    assert_eq!(f.git(&["show", "HEAD:link"]), b"a");
}

#[test]
fn sparse_checkouts_and_locked_worktrees_commit() {
    let f = seeded();
    for folder in ["in", "out"] {
        fs::create_dir(f.path.join(folder)).unwrap();
        f.write(&format!("{folder}/file"), b"tracked\n");
    }
    f.git(&["add", "-A"]);
    f.git(&["commit", "-m", "folders"]);
    f.git(&["sparse-checkout", "set", "--cone", "--sparse-index", "in"]);
    assert!(!f.path.join("out/file").exists());
    f.write("in/file", b"edited\n");
    f.commit(&["in/file"]);
    assert_eq!(f.status(), "");
    assert_eq!(
        f.text(&["ls-tree", "-r", "--name-only", "HEAD", "out"]),
        "out/file\n"
    );
    assert!(f.text(&["ls-files", "--sparse", "-t"]).contains("S out/"));

    let linked = f._temp.path().join("locked");
    f.git(&[
        "worktree",
        "add",
        "--lock",
        "-b",
        "locked",
        linked.to_str().unwrap(),
    ]);
    fs::write(linked.join("a"), b"agent work\n").unwrap();
    let snapshot = f
        .git
        .preview_commit(&linked, &[select("a", CommitSource::Worktree)])
        .unwrap();
    f.git.apply_commit(&snapshot, "locked").unwrap();
    assert_eq!(f.git(&["show", "locked:a"]), b"agent work\n");
}

#[test]
fn a_squash_merge_offers_its_message_and_settles_it() {
    let f = seeded();
    f.git(&["checkout", "-q", "-b", "topic"]);
    f.write("a", b"topic\n");
    f.git(&["commit", "-am", "Topic work"]);
    f.git(&["checkout", "-q", "main"]);
    f.git(&["merge", "--squash", "topic"]);
    let preview = f.preview(&[select("a", CommitSource::Staged)]);
    assert!(preview.message.as_deref().unwrap().contains("Topic work"));
    f.git.apply_commit(&preview.snapshot, "Squashed").unwrap();
    assert!(!f.path.join(".git/SQUASH_MSG").exists());

    // A real operation still waits for its own end.
    f.write("a", b"main\n");
    f.git(&["commit", "-am", "main"]);
    f.write(
        ".git/MERGE_HEAD",
        f.text(&["rev-parse", "topic"]).as_bytes(),
    );
    f.write("b", b"later\n");
    let error = f
        .git
        .preview_commit(&f.path, &[select("b", CommitSource::Worktree)])
        .unwrap_err();
    assert!(
        error.to_string().contains("Finish or abort the merge"),
        "{error}"
    );
}

#[test]
fn an_index_refresh_between_preview_and_commit_changes_nothing() {
    let f = seeded();
    f.write("b", b"staged elsewhere\n");
    f.git(&["add", "b"]);
    f.write("a", b"selected\n");
    let preview = f.worktree(&["a"]);
    let index = f.path.join(".git/index");
    let before = fs::read(&index).unwrap();
    // Touching a file makes the next status rewrite its entry, if the time
    // differs in whole seconds.
    thread::sleep(Duration::from_millis(1100));
    f.write("c", b"original c\n");
    let status = Command::new(f.git.executable())
        .current_dir(&f.path)
        .args(["status"])
        .output()
        .unwrap();
    assert!(status.status.success());
    assert_ne!(fs::read(&index).unwrap(), before, "the index was refreshed");
    f.git.apply_commit(&preview.snapshot, "refreshed").unwrap();
    assert_eq!(f.status(), "M  b\n");
}

#[test]
fn a_slow_hook_that_sets_work_aside_finishes_and_loses_nothing() {
    let f = seeded();
    f.write("a", b"selected\n");
    f.write("b", b"not selected\n");
    // The pre-commit framework's pattern: put unstaged work in a patch, run
    // the checks for longer than any limit the app had, then restore it.
    f.hook(
        "pre-commit",
        "git diff > .git/set-aside.patch
git checkout -- .
[ \"$(cat b)\" = 'original b' ]
sleep 20
git apply .git/set-aside.patch",
    );
    let preview = f.worktree(&["a"]);
    let steps = Mutex::new(Vec::new());
    let started = Instant::now();
    f.git
        .apply_commit_watched(
            &preview.snapshot,
            "slow hook",
            &CommitWatch {
                stop: &AtomicBool::new(false),
                step: &|step| steps.lock().unwrap().push(step),
            },
        )
        .unwrap();
    assert!(started.elapsed() >= Duration::from_secs(20));
    assert_eq!(fs::read(f.path.join("b")).unwrap(), b"not selected\n");
    assert_eq!(f.git(&["show", "HEAD:a"]), b"selected\n");
    assert!(
        steps
            .lock()
            .unwrap()
            .contains(&CommitStep::Hook { hook: "pre-commit" })
    );
}

#[test]
fn stopping_a_hook_ends_it_and_names_what_it_changed() {
    let f = seeded();
    let head = f.head();
    f.write("a", b"selected\n");
    f.hook(
        "pre-commit",
        "echo half > a; touch .git/started; sleep 60; touch .git/finished",
    );
    let preview = f.worktree(&["a"]);
    let stop = AtomicBool::new(false);
    let started = Instant::now();
    let outcome = thread::scope(|scope| {
        let commit = scope.spawn(|| {
            f.git.apply_commit_watched(
                &preview.snapshot,
                "stopped",
                &CommitWatch {
                    stop: &stop,
                    step: &|_| {},
                },
            )
        });
        while !f.path.join(".git/started").exists() {
            assert!(started.elapsed() < Duration::from_secs(20));
            thread::sleep(Duration::from_millis(20));
        }
        stop.store(true, Ordering::Release);
        commit.join().unwrap()
    });
    assert!(started.elapsed() < Duration::from_secs(30));
    let error = outcome.unwrap_err();
    assert!(
        matches!(&error, CommitError::Stopped { changed, .. } if names(changed) == ["a"]),
        "{error:?}"
    );
    assert!(
        error
            .to_string()
            .starts_with("You stopped the pre-commit hook. Nothing was committed.")
    );
    assert_eq!(f.head(), head);
    assert!(!f.path.join(".git/index.lock").exists());
}

/// The real signers: the one that comes with Git, and the one of Windows, which
/// asks for a passphrase on a console that nobody sees.
#[cfg(windows)]
#[test]
fn a_signing_key_with_a_passphrase_gives_a_reason_instead_of_waiting() {
    let windows = PathBuf::from(std::env::var_os("SystemRoot").unwrap());
    let keygen = windows.join("System32/OpenSSH/ssh-keygen.exe");
    if !keygen.is_file() {
        return; // An optional part of Windows.
    }
    let f = seeded();
    let key = f.path.join(".git/signing-key");
    let made = Command::new(&keygen)
        .args(["-q", "-t", "ed25519", "-N", "secret words", "-f"])
        .arg(&key)
        .status()
        .unwrap();
    assert!(made.success());
    let head = f.head();
    f.git(&["config", "commit.gpgsign", "true"]);
    f.git(&["config", "gpg.format", "ssh"]);
    f.git(&["config", "user.signingkey", key.to_str().unwrap()]);
    f.write("a", b"selected\n");
    for program in ["ssh-keygen", keygen.to_str().unwrap()] {
        f.git(&["config", "gpg.ssh.program", program]);
        let preview = f.worktree(&["a"]);
        let (stop, signed) = (AtomicBool::new(false), AtomicBool::new(false));
        let error = thread::scope(|scope| {
            let commit = scope.spawn(|| {
                let watch = CommitWatch {
                    stop: &stop,
                    step: &|_| {},
                };
                let outcome = f.git.apply_commit_watched(&preview.snapshot, "x", &watch);
                signed.store(true, Ordering::Release);
                outcome.unwrap_err()
            });
            let started = Instant::now();
            while !signed.load(Ordering::Acquire) && started.elapsed() < Duration::from_secs(20) {
                thread::sleep(Duration::from_millis(20));
            }
            stop.store(true, Ordering::Release);
            commit.join().unwrap().to_string()
        });
        assert!(
            error.contains("Nothing was committed"),
            "{program}: {error}"
        );
        assert!(error.contains("SSH agent"), "{program}: {error}");
        assert!(!error.contains("commit-tree"), "{program}: {error}");
        assert_eq!(f.head(), head);
        assert_eq!(f.status(), " M a\n");
    }
}

#[test]
fn a_formatting_hook_asks_for_one_more_click_even_for_a_staged_version() {
    let f = seeded();
    f.hook(
        "pre-commit",
        "for file in $(git diff --cached --name-only); do
    git show \":$file\" | tr a-z A-Z > .git/formatted
    cp .git/formatted \"$file\"
    git add \"$file\"
done",
    );
    let head = f.head();
    f.write("a", b"staged text\n");
    f.git(&["add", "a"]);
    f.write("b", b"worktree text\n");
    let preview = f.preview(&[
        select("a", CommitSource::Staged),
        select("b", CommitSource::Worktree),
    ]);
    let Err(CommitError::HookChanged {
        changed,
        formatted: Some(formatted),
        ..
    }) = f.git.apply_commit(&preview.snapshot, "format")
    else {
        panic!("expected the formatted version");
    };
    assert_eq!(names(&changed), ["a", "b"]);
    assert_eq!(f.head(), head);
    let preview = f.git.preview_formatted(*formatted).unwrap();
    assert!(
        matches!(&preview.files[0].content, PatchContent::Text(text) if text.contains("+STAGED TEXT"))
    );
    assert_eq!(preview.files[0].source, LocalDiff::Staged);
    f.git.apply_commit(&preview.snapshot, "format").unwrap();
    assert_eq!(f.git(&["show", "HEAD:a"]), b"STAGED TEXT\n");
    assert_eq!(f.git(&["show", "HEAD:b"]), b"WORKTREE TEXT\n");
    assert_eq!(f.status(), "");
}

#[test]
fn a_hook_that_only_fixes_files_on_disk_asks_for_a_new_look() {
    let f = seeded();
    f.write("a", b"trailing  \n");
    f.hook(
        "pre-commit",
        "if grep -q ' $' a; then echo trailing > a; echo 'Fixing a'; exit 1; fi",
    );
    let error = f
        .git
        .apply_commit(&f.worktree(&["a"]).snapshot, "fix")
        .unwrap_err();
    assert!(
        matches!(&error, CommitError::HookChanged { changed, formatted: None, output, .. }
            if names(changed) == ["a"] && output.contains("Fixing a")),
        "{error:?}"
    );
    f.commit(&["a"]);
    assert_eq!(f.git(&["show", "HEAD:a"]), b"trailing\n");
}

#[test]
fn hooks_get_the_environment_of_a_native_commit() {
    let f = seeded();
    f.write("a", b"changed\n");
    f.hook(
        "pre-commit",
        "for name in GIT_ALLOW_PROTOCOL GIT_NO_LAZY_FETCH GIT_NO_REPLACE_OBJECTS GIT_OPTIONAL_LOCKS GIT_CONFIG_PARAMETERS; do
    if env | grep -q \"^$name=\"; then echo \"$name is set\"; exit 1; fi
done
[ \"$GIT_AUTHOR_EMAIL\" = fixture@example.invalid ]
[ -n \"$GIT_INDEX_FILE\" ]
i=0; while [ $i -lt 20000 ]; do echo 'a chatty test suite line' >&2; i=$((i+1)); done",
    );
    f.commit(&["a"]);
    // A failing hook answers in its own words, without passwords or colors.
    f.write("a", b"again\n");
    f.hook(
        "pre-commit",
        "printf '\\033[31mlint\\033[0m failed at https://me:secret@example.invalid/x\\n'; exit 1",
    );
    let error = f
        .git
        .apply_commit(&f.worktree(&["a"]).snapshot, "no")
        .unwrap_err();
    assert_eq!(
        error.to_string(),
        "The pre-commit hook stopped this commit:\n\nlint failed at https://***@example.invalid/x"
    );
    assert!(matches!(
        error,
        CommitError::HookFailed { code: Some(1), .. }
    ));
}

#[test]
fn a_background_job_of_a_post_commit_hook_neither_delays_the_commit_nor_ends() {
    let f = seeded();
    f.write("a", b"changed\n");
    f.hook("post-commit", "(sleep 4; touch .git/background-done) &");
    let started = Instant::now();
    let preview = f.worktree(&["a"]);
    let result = f.git.apply_commit(&preview.snapshot, "background").unwrap();
    assert!(
        result.post_hook_errors.is_empty(),
        "{:?}",
        result.post_hook_errors
    );
    let done = f.path.join(".git/background-done");
    assert!(!done.exists(), "waited {:?}", started.elapsed());
    while !done.exists() {
        assert!(
            started.elapsed() < Duration::from_secs(120),
            "the job was ended"
        );
        thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn a_missing_author_is_reported_and_saved_for_this_repository() {
    let f = seeded();
    f.git(&["config", "--unset", "user.name"]);
    f.git(&["config", "--unset", "user.email"]);
    f.git(&["config", "user.useConfigOnly", "true"]);
    // Empty values hide whatever this PC has configured globally.
    f.git(&["config", "user.name", ""]);
    f.git(&["config", "user.email", ""]);
    f.write("a", b"changed\n");
    let preview = f.worktree(&["a"]);
    assert!(preview.missing_identity.is_some());
    assert!(matches!(
        f.git.apply_commit(&preview.snapshot, "nobody"),
        Err(CommitError::IdentityMissing)
    ));
    assert!(
        f.git
            .set_commit_identity(&f.path, "Me", "not an address")
            .is_err()
    );
    f.git
        .set_commit_identity(&f.path, " Me ", "me@example.invalid")
        .unwrap();
    f.git.apply_commit(&preview.snapshot, "me").unwrap();
    assert_eq!(
        f.text(&["log", "-1", "--format=%an <%ae>"]),
        "Me <me@example.invalid>\n"
    );
}

#[test]
fn undo_last_commit_keeps_files_and_staging_and_returns_the_message() {
    let f = seeded();
    let root = f.head();
    f.write("a", b"second\n");
    f.git(&["commit", "-am", "Second\n\nWith a body"]);
    let second = f.head();
    f.write("a", b"third, unsaved\n");
    f.write("b", b"staged\n");
    f.git(&["add", "b"]);
    assert!(matches!(
        f.git.undo_last_commit(&f.path, &root),
        Err(CommitError::Drift)
    ));

    f.git(&["update-ref", "refs/remotes/origin/main", &second]);
    let error = f.git.undo_last_commit(&f.path, &second).unwrap_err();
    assert!(error.to_string().contains("on a remote already"), "{error}");
    f.git(&["update-ref", "-d", "refs/remotes/origin/main"]);

    let undone = f.git.undo_last_commit(&f.path, &second).unwrap();
    assert_eq!(undone.message, "Second\n\nWith a body");
    assert_eq!((undone.oid, undone.parent), (second.clone(), root.clone()));
    assert_eq!(f.head(), root);
    assert_eq!(f.status(), "MM a\nM  b\n");
    assert_eq!(fs::read(f.path.join("a")).unwrap(), b"third, unsaved\n");
    assert_eq!(f.git(&["show", ":a"]), b"second\n");
    assert!(f.text(&["reflog", "-1"]).contains("GetContext undo"));

    // The first commit and a merge have no single commit to go back to.
    let error = f.git.undo_last_commit(&f.path, &root).unwrap_err();
    assert!(error.to_string().contains("first commit"), "{error}");
    f.git(&["reset", "-q", "--hard", &second]);
    f.git(&["checkout", "-q", "-b", "side", &root]);
    f.git(&["commit", "--allow-empty", "-m", "side"]);
    f.git(&["merge", "-q", "--no-ff", "--no-edit", "main"]);
    let error = f.git.undo_last_commit(&f.path, &f.head()).unwrap_err();
    assert!(error.to_string().contains("merge commit"), "{error}");
}

#[test]
fn drafts_get_the_style_of_the_branch() {
    let f = seeded();
    f.git(&["commit", "--allow-empty", "-m", "feat(ui): newest"]);
    f.write("a", b"changed\n");
    let preview = f.worktree(&["a"]);
    let subjects = preview.snapshot.recent_subjects(&f.git).unwrap();
    assert_eq!(subjects, ["feat(ui): newest", "fixture"]);
    let input = preview.draft_input(&subjects, 4096);
    assert!(input.contains("- feat(ui): newest\n") && input.contains("+changed\n"));
}

#[test]
fn an_edit_right_after_staging_with_the_same_size_is_not_missed() {
    let f = seeded();
    for round in 0..8 {
        f.write("a", format!("version {round} staged\n").as_bytes());
        f.git(&["add", "a"]);
        let last = format!("version {round} edited\n");
        f.write("a", last.as_bytes());
        f.commit(&["a"]);
        assert_eq!(f.text(&["show", "HEAD:a"]), last);
        assert_eq!(f.status(), "");
    }
}

#[test]
fn git_lfs_files_commit_as_pointers() {
    let f = seeded();
    let installed = background_command(f.git.executable(), &f.path)
        .args(["lfs", "version"])
        .output()
        .unwrap();
    if !installed.status.success() {
        println!("Git LFS is not installed; skipped");
        return;
    }
    f.git(&["lfs", "install", "--local", "--skip-repo"]);
    f.write(
        ".gitattributes",
        b"*.bin filter=lfs diff=lfs merge=lfs -text\n",
    );
    f.write("big.bin", &[7; 100_000]);
    let preview = f.worktree(&[".gitattributes", "big.bin"]);
    assert!(
        matches!(&preview.files[1].content, PatchContent::Text(text) if text.contains("+size 100000")),
        "{:?}",
        preview.files
    );
    f.git.apply_commit(&preview.snapshot, "asset").unwrap();
    assert!(
        f.text(&["show", "HEAD:big.bin"])
            .starts_with("version https://git-lfs")
    );
    assert_eq!(f.status(), "");
}
