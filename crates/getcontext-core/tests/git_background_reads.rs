//! The app reads a folder all the time, also while a click changes it. These
//! readers do not wait for their turn, as after the time limit in `turns.rs`.
#![cfg(windows)]
mod merge_fixture;

use getcontext_core::git::integrate::MergeMode;
use getcontext_core::git::sync::{SyncAction, Transfer};
use getcontext_core::git::worktree_files::DiscardFile;
use merge_fixture::Fixture;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

const FILES: usize = 80;

fn content(version: &str, index: usize) -> String {
    format!("{version} {index}\n").repeat(3000)
}

fn paths() -> Vec<String> {
    (0..FILES)
        .map(|index| format!("many/{index}.txt"))
        .collect()
}

fn fill(fixture: &Fixture, cwd: &Path, version: &str) {
    for (index, path) in paths().iter().enumerate() {
        fixture.write_in(cwd, path, content(version, index));
    }
}

fn holds(fixture: &Fixture, version: &str) {
    for (index, path) in paths().iter().enumerate() {
        assert!(
            fixture.read(path) == content(version, index),
            "{path} is not {version}"
        );
    }
}

fn many(version: &str) -> Fixture {
    let fixture = Fixture::new();
    save(&fixture, version);
    fixture
}

fn save(fixture: &Fixture, version: &str) -> String {
    fill(fixture, &fixture.root, version);
    fixture.run(&["add", "many"]);
    fixture.commit(&[("version", version)])
}

/// Runs `action` while Git reads the folder in the background.
fn while_read(fixture: &Fixture, mut action: impl FnMut()) {
    struct Stop<'a>(&'a AtomicBool);
    impl Drop for Stop<'_> {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Relaxed);
        }
    }
    let stop = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let _stop = Stop(&stop);
        for _ in 0..2 {
            scope.spawn(|| {
                while !stop.load(Ordering::Relaxed) {
                    let _ = fixture.git.status(&fixture.root);
                }
            });
        }
        scope.spawn(|| {
            while !stop.load(Ordering::Relaxed) {
                let _ = fixture
                    .command(&fixture.root, &["--no-optional-locks", "diff", "HEAD"])
                    .output();
            }
        });
        for _ in 0..3 {
            action();
        }
    });
}

/// Git's own reset gives up when a reader has a file open, so try again.
fn reset(fixture: &Fixture, target: &str) {
    let done = (0..20).any(|_| {
        let args = ["reset", "-q", "--hard", target];
        let output = fixture.command(&fixture.root, &args).output();
        output.unwrap().status.success()
    });
    assert!(done);
}

/// Removes one discarded folder and its record from the Recycle Bin.
fn forget(folder: &Path) {
    let id = folder
        .file_name()
        .unwrap()
        .to_str()
        .unwrap()
        .strip_prefix("$R")
        .unwrap()
        .to_owned();
    fs::remove_dir_all(folder).unwrap();
    fs::remove_file(folder.with_file_name(format!("$I{id}"))).unwrap();
}

#[test]
fn a_discard_and_its_undo() {
    let fixture = many("old");
    let mut files = paths();
    files.push("new.txt".into());
    let files: Vec<_> = files
        .into_iter()
        .map(|path| DiscardFile {
            path,
            previous_path: None,
        })
        .collect();
    fill(&fixture, &fixture.root, "mine");
    fixture.write("new.txt", "mine\n");
    while_read(&fixture, || {
        let done = fixture
            .git
            .discard_files(&fixture.state(), &files, fixture.sandbox.path())
            .unwrap();
        holds(&fixture, "old");
        assert!(!fixture.root.join("new.txt").exists());
        let undone = fixture.git.undo_discard(&done.undo);
        forget(done.undo.recycled_folder().unwrap());
        undone.unwrap();
        holds(&fixture, "mine");
        assert_eq!(fixture.read("new.txt"), "mine\n");
    });
}

#[test]
fn setting_aside_and_restoring() {
    let fixture = many("old");
    fill(&fixture, &fixture.root, "mine");
    for index in 0..50 {
        fixture.write(&format!("new/{index}.txt"), content("new", index));
    }
    while_read(&fixture, || {
        let oid = fixture.git.stash_changes(&fixture.state(), None).unwrap();
        holds(&fixture, "old");
        assert_eq!(fixture.status(), "");
        fixture.git.apply_stash(&fixture.state(), &oid).unwrap();
        holds(&fixture, "mine");
        assert_eq!(fixture.run(&["stash", "list"]), "");
    });
}

#[test]
fn a_revert_and_undoing_the_commit() {
    let fixture = many("old");
    let head = save(&fixture, "newer");
    while_read(&fixture, || {
        let reverted = fixture
            .git
            .revert_commit(&fixture.state(), &head, false)
            .unwrap();
        holds(&fixture, "old");
        fixture
            .git
            .undo_last_commit(&fixture.root, &reverted.head)
            .unwrap();
        assert_eq!(fixture.head(), head);
        holds(&fixture, "old");
        reset(&fixture, "HEAD");
    });
}

#[test]
fn a_pull() {
    let fixture = many("old");
    let remote = fixture.sandbox.path().join("remote.git");
    let remote = remote.to_str().unwrap();
    fixture.run(&["init", "-q", "--bare", "--initial-branch=main", remote]);
    fixture.run(&["remote", "add", "origin", remote]);
    let old = fixture.head();
    let newer = save(&fixture, "newer");
    fixture.run(&["push", "-q", "-u", "origin", "main"]);
    while_read(&fixture, || {
        reset(&fixture, &old);
        let target = fixture.git.sync_target(&fixture.root).unwrap();
        fixture
            .git
            .sync(&target, SyncAction::PullFastForward, &Transfer::default())
            .unwrap();
        assert_eq!(fixture.head(), newer);
        holds(&fixture, "newer");
    });
}

#[test]
fn an_abort() {
    let fixture = many("old");
    fixture.run(&["switch", "-q", "-c", "feat"]);
    fixture.commit(&[("file.txt", "feat\n")]);
    save(&fixture, "feat");
    fixture.run(&["switch", "-q", "main"]);
    fixture.commit(&[("file.txt", "main\n")]);
    while_read(&fixture, || {
        fixture.merge("feat", MergeMode::Merge).unwrap();
        holds(&fixture, "feat");
        fixture.git.abort_operation(&fixture.state()).unwrap();
        holds(&fixture, "old");
        assert_eq!(fixture.status(), "");
    });
}
