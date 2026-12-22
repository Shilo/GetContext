mod merge_fixture;

use getcontext_core::git::integrate::{
    ConflictFile, ConflictKind, ConflictSide, IntegrateError, MergeMode, MergeState,
    OperationState, Progress, ProgressState,
};
use getcontext_core::git::write::Operation;
use merge_fixture::{Fixture, refusal};
use std::fs;
use std::path::Path;

use ConflictSide::{File, Other, This};

type Resolved = Result<Option<OperationState>, IntegrateError>;

fn resolve_in(fixture: &Fixture, cwd: &Path, path: &str, side: ConflictSide) -> Resolved {
    let identity = fixture
        .git
        .operation_state(cwd)?
        .and_then(|state| state.files.into_iter().find(|file| file.path == path))
        .and_then(|file| file.identity);
    fixture.git.resolve_conflict(
        &fixture.state_in(cwd),
        path,
        side,
        identity.as_deref(),
        fixture.sandbox.path(),
    )
}

fn resolve(fixture: &Fixture, path: &str, side: ConflictSide) -> Resolved {
    resolve_in(fixture, &fixture.root, path, side)
}

fn go_on(fixture: &Fixture) -> Result<Progress, IntegrateError> {
    fixture.git.continue_operation(&fixture.state())
}

fn abort(fixture: &Fixture) -> Result<Progress, IntegrateError> {
    fixture.git.abort_operation(&fixture.state())
}

#[track_caller]
fn file<'a>(state: &'a OperationState, path: &str) -> &'a ConflictFile {
    state
        .files
        .iter()
        .find(|file| file.path == path)
        .unwrap_or_else(|| panic!("{path} in {:?}", state.files))
}

/// `main` and `feat` both changed the second line of `file.txt`.
fn clash() -> Fixture {
    let fixture = Fixture::new();
    fixture.branch(
        "feat",
        &[("file.txt", "1\nfeat\n3\n4\n5\n"), ("new.txt", "new\n")],
    );
    fixture.commit(&[("file.txt", "1\nmain\n3\n4\n5\n")]);
    fixture
}

#[test]
fn every_kind_of_conflict_is_named_and_resolved() {
    let fixture = Fixture::new();
    fixture.commit(&[
        (".gitattributes", "wide.txt conflict-marker-size=12\n"),
        ("both.txt", "a\nb\nc\n"),
        ("crlf ü.txt", "a\r\nb\r\nc\r\n"),
        ("wide.txt", "<<<<<<< not a marker\nb\nc\n"),
        (
            "guide.txt",
            "See:\n<<<<<<< HEAD\n=======\n>>>>>>> feat\n\nend\n",
        ),
        ("image.bin", "\0base"),
        ("gone here.txt", "a\nb\n"),
        ("gone there.txt", "a\nb\n"),
        ("gone there 2.txt", "a\nb\n"),
        ("old name.txt", "many\nlines\nthat\nstay\nthe\nsame\n"),
    ]);
    fixture.run(&["switch", "-q", "-c", "feat"]);
    fixture.run(&["rm", "-q", "gone there.txt", "gone there 2.txt"]);
    fixture.run(&["mv", "old name.txt", "their name.txt"]);
    fixture.commit(&[
        ("both.txt", "a\ntheirs\nc\n"),
        ("crlf ü.txt", "a\r\ntheirs\r\nc\r\n"),
        ("wide.txt", "<<<<<<< not a marker\ntheirs\nc\n"),
        (
            "guide.txt",
            "See:\n<<<<<<< HEAD\n=======\n>>>>>>> feat\n\ntheirs\n",
        ),
        ("image.bin", "\0theirs"),
        ("gone here.txt", "a\ntheirs\n"),
        ("added.txt", "theirs\n"),
    ]);
    fixture.run(&["switch", "-q", "main"]);
    fixture.run(&["rm", "-q", "gone here.txt"]);
    fixture.run(&["mv", "old name.txt", "our name.txt"]);
    fixture.commit(&[
        ("both.txt", "a\nours\nc\n"),
        ("crlf ü.txt", "a\r\nours\r\nc\r\n"),
        ("wide.txt", "<<<<<<< not a marker\nours\nc\n"),
        (
            "guide.txt",
            "See:\n<<<<<<< HEAD\n=======\n>>>>>>> feat\n\nours\n",
        ),
        ("image.bin", "\0ours"),
        ("gone there.txt", "a\nours\n"),
        ("gone there 2.txt", "a\nours\n"),
        ("added.txt", "ours\n"),
    ]);
    let predicted = fixture.preview("feat").conflicts;
    let merged = fixture.merge("feat", MergeMode::Merge).unwrap();
    assert_eq!(merged.state, MergeState::Conflicts);
    let state = fixture.operation();
    assert_eq!(state.operation, Operation::Merge);
    assert_eq!((&*state.this_side, &*state.other_side), ("main", "feat"));
    assert_eq!(state.message.as_deref(), Some("Merge branch 'feat'"));
    assert!(!state.can_continue && state.can_abort && !state.can_skip);
    let mut listed: Vec<&str> = state.files.iter().map(|file| &*file.path).collect();
    listed.sort_unstable();
    assert_eq!(listed, predicted);
    use ConflictKind::{BothAdded, BothModified, DeletedHere, DeletedThere};
    for (path, kind, markers, binary) in [
        ("both.txt", BothModified, true, false),
        ("crlf ü.txt", BothModified, true, false),
        ("wide.txt", BothModified, true, false),
        ("guide.txt", BothModified, true, false),
        ("image.bin", BothModified, false, true),
        ("added.txt", BothAdded, true, false),
        ("gone here.txt", DeletedHere, false, false),
        ("gone there.txt", DeletedThere, false, false),
        ("old name.txt", ConflictKind::Other, false, false),
        ("our name.txt", ConflictKind::Other, false, false),
        ("their name.txt", ConflictKind::Other, false, false),
    ] {
        let file = file(&state, path);
        assert_eq!(
            (file.kind, file.markers, file.binary, file.resolved),
            (kind, markers, binary, false),
            "{path}"
        );
        assert_eq!(file.detail.is_some(), kind == ConflictKind::Other);
    }

    refusal(
        resolve(&fixture, "both.txt", File),
        "conflict marker in line 2",
    );
    refusal(
        resolve(&fixture, "crlf ü.txt", File),
        "conflict marker in line 2",
    );
    refusal(
        resolve(&fixture, "wide.txt", File),
        "conflict marker in line 2",
    );
    refusal(
        resolve(&fixture, "guide.txt", File),
        "conflict marker in line",
    );
    refusal(
        resolve(&fixture, "other.txt", This),
        "has no conflict anymore",
    );
    refusal(go_on(&fixture), "not resolved yet");

    fixture.write("both.txt", "a\nboth\nc\n");
    fixture.write("wide.txt", "<<<<<<< not a marker\nboth\nc\n");
    fixture.write(
        "guide.txt",
        "See:\n<<<<<<< HEAD\n=======\n>>>>>>> feat\n\nboth\n",
    );
    for path in ["both.txt", "wide.txt", "guide.txt"] {
        let state = resolve(&fixture, path, File).unwrap().unwrap();
        let file = file(&state, path);
        assert!(file.resolved && !file.markers, "{path}");
    }
    for (path, side) in [
        ("crlf ü.txt", Other),
        ("image.bin", Other),
        ("added.txt", This),
        ("gone here.txt", This),
        ("gone there.txt", This),
        ("gone there 2.txt", Other),
        ("old name.txt", This),
        ("our name.txt", This),
        ("their name.txt", This),
    ] {
        resolve(&fixture, path, side).unwrap();
    }
    assert_eq!(fixture.read("crlf ü.txt"), "a\r\ntheirs\r\nc\r\n");
    assert_eq!(fixture.read("image.bin"), "\0theirs");
    assert_eq!(fixture.read("added.txt"), "ours\n");
    assert_eq!(fixture.read("gone there.txt"), "a\nours\n");
    for path in [
        "gone here.txt",
        "gone there 2.txt",
        "old name.txt",
        "their name.txt",
    ] {
        assert!(!fixture.root.join(path).exists(), "{path}");
    }
    let state = fixture.operation();
    assert!(state.can_continue, "{:?}", state.files);
    let done = go_on(&fixture).unwrap();
    assert_eq!((done.state, &done.operation), (ProgressState::Done, &None));
    assert_eq!(fixture.status(), "");
    assert_eq!(
        fixture.run(&["log", "-1", "--format=%s"]),
        "Merge branch 'feat'"
    );
    assert!(
        fixture
            .git
            .operation_state(&fixture.root)
            .unwrap()
            .is_none()
    );

    // The index remembers what was resolved. That is not the next operation's.
    fixture.branch("again", &[("other.txt", "theirs\n")]);
    fixture.commit(&[("other.txt", "ours\n")]);
    fixture.stops(&["merge", "again"]);
    let state = fixture.operation();
    assert_eq!(state.files.len(), 1, "{:?}", state.files);
}

#[test]
fn an_edit_at_the_same_moment_is_not_marked_as_resolved() {
    let fixture = clash();
    fixture.stops(&["merge", "feat"]);
    let seen = fixture.operation().files[0].identity.clone();
    fixture.write("file.txt", "an agent resolved this\n");
    for side in [This, File] {
        refusal(
            fixture.git.resolve_conflict(
                &fixture.state(),
                "file.txt",
                side,
                seen.as_deref(),
                fixture.sandbox.path(),
            ),
            "changed since you looked",
        );
    }
    assert!(fixture.status().contains("UU file.txt"));
    assert!(
        resolve(&fixture, "file.txt", File)
            .unwrap()
            .unwrap()
            .can_continue
    );
    // Edited after it was marked: what would be committed is not what is there.
    fixture.write("file.txt", "and changed it again\n");
    let state = fixture.operation();
    assert!(!state.files[0].resolved && !state.can_continue);
    refusal(go_on(&fixture), "file.txt is not resolved yet");
    resolve(&fixture, "file.txt", File).unwrap();
    go_on(&fixture).unwrap();
    assert_eq!(
        fixture.run(&["show", "HEAD:file.txt"]),
        "and changed it again"
    );
}

#[test]
fn staged_markers_do_not_get_committed() {
    let fixture = clash();
    fixture.run(&["config", "merge.conflictStyle", "zdiff3"]);
    fixture.stops(&["merge", "feat"]);
    // What an agent's `git add .` does.
    fixture.run(&["add", "."]);
    let state = fixture.operation();
    assert!(state.files[0].markers && !state.can_continue);
    refusal(go_on(&fixture), "still has conflict markers");
    // A resolved file can still be decided the other way.
    resolve(&fixture, "file.txt", Other).unwrap();
    assert_eq!(fixture.read("file.txt"), "1\nfeat\n3\n4\n5\n");
    go_on(&fixture).unwrap();
}

#[cfg(windows)]
#[test]
fn work_in_a_file_goes_to_the_recycle_bin_when_a_side_replaces_it() {
    let fixture = clash();
    fixture.stops(&["merge", "feat"]);
    fixture.write("file.txt", "half resolved by an agent\n");
    let recycled = || {
        let drive = &fixture.sandbox.path().to_str().unwrap()[..2];
        let mut found = Vec::new();
        for account in fs::read_dir(format!(r"{drive}\$Recycle.Bin"))
            .unwrap()
            .flatten()
        {
            for entry in fs::read_dir(account.path()).into_iter().flatten().flatten() {
                let copy = entry.path().join("file.txt");
                if entry.file_name().to_string_lossy().starts_with("$R")
                    && fs::read(copy).is_ok_and(|text| text == b"half resolved by an agent\n")
                {
                    found.push(entry.path());
                }
            }
        }
        found
    };
    let before = recycled();
    resolve(&fixture, "file.txt", This).unwrap();
    assert_eq!(fixture.read("file.txt"), "1\nmain\n3\n4\n5\n");
    let new: Vec<_> = recycled()
        .into_iter()
        .filter(|path| !before.contains(path))
        .collect();
    assert_eq!(new.len(), 1);
    // Only the entry this test made.
    let id = new[0].file_name().unwrap().to_str().unwrap()[2..].to_owned();
    fs::remove_dir_all(&new[0]).unwrap();
    fs::remove_file(new[0].with_file_name(format!("$I{id}"))).unwrap();
    // Nothing worth keeping is left now, so nothing else goes there.
    resolve(&fixture, "file.txt", Other).unwrap();
    assert_eq!(recycled(), before);
}

#[test]
fn a_rebase_names_its_swapped_sides_and_keeps_local_changes() {
    let fixture = clash();
    let tree = fixture.sandbox.path().join("agent tree");
    fixture.run(&["worktree", "add", "-q", tree.to_str().unwrap(), "feat"]);
    fixture.commit_in(&tree, &[("file.txt", "1\nsecond\n3\n4\n5\n")]);
    let before = fixture.head_in(&tree);
    fixture.write_in(&tree, "other.txt", "local edit\n");
    let start = || fixture.stops_in(&tree, &["rebase", "--autostash", "main"]);
    let state = || fixture.git.operation_state(&tree).unwrap().unwrap();

    start();
    let now = state();
    assert_eq!(now.operation, Operation::Rebase);
    assert_eq!((now.step, now.steps), (Some(1), Some(2)));
    assert_eq!(
        (now.source_name.as_deref(), now.target_name.as_deref()),
        (Some("feat"), Some("main"))
    );
    assert_eq!((&*now.this_side, &*now.other_side), ("main", "feat"));
    assert_eq!(now.message.as_deref(), Some("change file.txt"));
    let after = resolve_in(&fixture, &tree, "file.txt", Other)
        .unwrap()
        .unwrap();
    assert!(after.can_continue);
    assert_eq!(
        fs::read_to_string(tree.join("file.txt")).unwrap(),
        "1\nfeat\n3\n4\n5\n"
    );
    let aborted = fixture
        .git
        .abort_operation(&fixture.state_in(&tree))
        .unwrap();
    assert_eq!(
        (aborted.state, aborted.head.as_ref()),
        (ProgressState::Done, Some(&before))
    );
    assert_eq!(
        fs::read_to_string(tree.join("other.txt")).unwrap(),
        "local edit\n"
    );
    assert_eq!(fixture.status_in(&tree), " M other.txt");

    start();
    resolve_in(&fixture, &tree, "file.txt", This).unwrap();
    let next = fixture
        .git
        .continue_operation(&fixture.state_in(&tree))
        .unwrap();
    assert_eq!(next.state, ProgressState::Conflicts);
    let next = next.operation.unwrap();
    assert_eq!((next.step, next.files.len()), (Some(2), 1));
    assert!(!next.files[0].resolved);
    resolve_in(&fixture, &tree, "file.txt", Other).unwrap();
    let done = fixture
        .git
        .continue_operation(&fixture.state_in(&tree))
        .unwrap();
    assert_eq!((done.state, done.message), (ProgressState::Done, None));
    assert_eq!(fixture.status_in(&tree), " M other.txt");
    assert_eq!(fixture.run_in(&tree, &["branch", "--show-current"]), "feat");
}

#[test]
fn the_other_rebase_backend_and_patches_work_the_same() {
    let fixture = clash();
    fixture.run(&["switch", "-q", "feat"]);
    let before = fixture.head();
    fixture.stops(&["rebase", "--apply", "main"]);
    let state = fixture.operation();
    assert_eq!(state.operation, Operation::Rebase);
    assert_eq!((state.step, state.steps), (Some(1), Some(1)));
    assert_eq!((&*state.this_side, &*state.other_side), ("main", "feat"));
    resolve(&fixture, "file.txt", Other).unwrap();
    assert_eq!(go_on(&fixture).unwrap().state, ProgressState::Done);
    assert_eq!(
        fixture.run(&["rev-parse", "HEAD~1"]),
        fixture.run(&["rev-parse", "main"])
    );

    let patch = fixture.sandbox.path().join("one.patch");
    fs::write(
        &patch,
        fixture.run(&["format-patch", "-1", "--stdout", &before]) + "\n",
    )
    .unwrap();
    fixture.run(&["switch", "-q", "main"]);
    let head = fixture.head();
    fixture.stops(&["am", "--3way", patch.to_str().unwrap()]);
    let state = fixture.operation();
    assert_eq!(
        (state.operation, &*state.other_side),
        (Operation::Patch, "the patch")
    );
    assert_eq!(state.files.len(), 1);
    assert_eq!(abort(&fixture).unwrap().head, Some(head));
    assert_eq!(fixture.status(), "");
}

#[test]
fn an_empty_cherry_pick_is_skipped_and_a_series_goes_back() {
    let fixture = clash();
    let tip = fixture.run(&["rev-parse", "feat"]);
    let before = fixture.head();
    fixture.run(&["switch", "-q", "feat"]);
    fixture.commit(&[("last.txt", "last\n")]);
    fixture.run(&["switch", "-q", "main"]);
    let series = ["cherry-pick", "main~1..feat"];
    fixture.stops(&series);
    let state = fixture.operation();
    assert_eq!(state.operation, Operation::CherryPick);
    assert_eq!(
        (&*state.this_side, state.other_side.clone()),
        ("main", format!("{} (change file.txt)", &tip[..10]))
    );
    refusal(
        fixture.git.skip_operation(&fixture.state()),
        "would lose them",
    );
    resolve(&fixture, "file.txt", This).unwrap();
    // The commit also brought a file, which an agent took out again.
    fixture.run(&["rm", "-q", "-f", "new.txt"]);
    let state = fixture.operation();
    assert!(state.can_skip && !state.can_continue);
    assert!(state.note.unwrap().contains("Skip it"));
    refusal(go_on(&fixture), "Skip it");
    let done = fixture.git.skip_operation(&fixture.state()).unwrap();
    assert_eq!(done.state, ProgressState::Done);
    assert_eq!(
        fixture.run(&["log", "-1", "--format=%s"]),
        "change last.txt"
    );

    fixture.run(&["reset", "-q", "--hard", &before]);
    fixture.stops(&["cherry-pick", "feat", "feat~1"]);
    assert_ne!(fixture.head(), before);
    assert_eq!(abort(&fixture).unwrap().head, Some(before));
    assert_eq!(fixture.status(), "");
}

#[test]
fn a_revert_and_a_bisect_can_be_finished_or_left() {
    let fixture = clash();
    let changed = fixture.head();
    fixture.commit(&[("file.txt", "1\nlater\n3\n4\n5\n")]);
    fixture.stops(&["revert", "--no-edit", &changed]);
    let state = fixture.operation();
    assert_eq!(state.operation, Operation::Revert);
    assert_eq!(
        state.other_side,
        format!("before {} (change file.txt)", &changed[..10])
    );
    resolve(&fixture, "file.txt", Other).unwrap();
    assert_eq!(fixture.read("file.txt"), "1\n2\n3\n4\n5\n");
    assert_eq!(go_on(&fixture).unwrap().state, ProgressState::Done);
    assert_eq!(
        fixture.run(&["log", "-1", "--format=%s"]),
        "Revert \"change file.txt\""
    );

    let head = fixture.head();
    fixture.run(&["bisect", "start", "HEAD", "HEAD~3"]);
    let state = fixture.operation();
    assert_eq!(
        (state.operation, state.source_name.as_deref()),
        (Operation::Bisect, Some("main"))
    );
    assert!(!state.can_continue && state.can_abort);
    refusal(go_on(&fixture), "bisect ends");
    assert_eq!(abort(&fixture).unwrap().head, Some(head));
    assert_eq!(fixture.run(&["branch", "--show-current"]), "main");
}

#[test]
fn an_abort_keeps_everything_that_is_not_part_of_the_merge() {
    let fixture = clash();
    fixture.commit(&[("more.txt", "more\n")]);
    fixture.branch(
        "two",
        &[
            ("file.txt", "1\ntwo\n3\n4\n5\n"),
            ("other.txt", "two\n"),
            ("sub/new.txt", "n\n"),
        ],
    );
    fixture.commit(&[("file.txt", "1\nours\n3\n4\n5\n")]);
    fixture.write("more.txt", "before the merge\n");
    fixture.stops(&["merge", "two"]);
    let head = fixture.head();

    // `git merge --abort` would delete this file without a word.
    fixture.write("agent.txt", "mine\n");
    fixture.run(&["add", "agent.txt"]);
    let message = refusal(abort(&fixture), "agent.txt changed since the merge stopped");
    assert!(message.contains("nothing changed"), "{message}");
    assert_eq!(fixture.read("agent.txt"), "mine\n");
    fixture.run(&["restore", "--staged", "agent.txt"]);
    // A change on top of what Git merged by itself, staged or not.
    fixture.write("other.txt", "two and more\n");
    refusal(abort(&fixture), "other.txt changed since");
    fixture.run(&["add", "other.txt"]);
    refusal(abort(&fixture), "other.txt changed since");
    fixture.write("other.txt", "two\n");
    fixture.run(&["add", "other.txt"]);

    // A resolution is part of the merge.
    resolve(&fixture, "file.txt", Other).unwrap();
    assert_eq!(abort(&fixture).unwrap().head, Some(head));
    assert_eq!(fixture.status(), " M more.txt\n?? agent.txt");
    assert_eq!(fixture.read("more.txt"), "before the merge\n");
    refusal(abort(&fixture), "No operation is waiting");

    // Aborting a rebase resets every file, so any other change counts.
    fixture.run(&["restore", "more.txt"]);
    fixture.run(&["switch", "-q", "two"]);
    fixture.stops(&["rebase", "main"]);
    fixture.write("more.txt", "during the rebase\n");
    refusal(abort(&fixture), "more.txt changed since the rebase stopped");
    refusal(
        resolve(&fixture, "file.txt", This).and_then(|_| go_on(&fixture)),
        "more.txt is changed but not part of this step",
    );
    fixture.run(&["restore", "more.txt"]);
    abort(&fixture).unwrap();
    assert_eq!(fixture.run(&["branch", "--show-current"]), "two");
}

#[test]
fn a_hook_stops_the_commit_and_the_next_try_works() {
    let fixture = clash();
    fixture.hook("pre-commit", "echo not yet; exit 1");
    fixture.stops(&["merge", "feat"]);
    resolve(&fixture, "file.txt", This).unwrap();
    let stopped = go_on(&fixture).unwrap();
    assert_eq!(stopped.state, ProgressState::Stopped);
    assert_eq!(stopped.message.as_deref(), Some("not yet"));
    assert!(stopped.operation.unwrap().can_continue);
    fs::remove_file(fixture.root.join(".git/hooks/pre-commit")).unwrap();
    assert_eq!(go_on(&fixture).unwrap().state, ProgressState::Done);
}

#[test]
fn an_autostash_that_does_not_fit_is_reported() {
    let fixture = clash();
    fixture.run(&["switch", "-q", "feat"]);
    fixture.write("file.txt", "1\nfeat and local\n3\n4\n5\n");
    fixture.stops(&["rebase", "--autostash", "main"]);
    resolve(&fixture, "file.txt", This).unwrap();
    let done = go_on(&fixture).unwrap();
    assert!(done.message.unwrap().contains("list of changes set aside"));
    assert_eq!(fixture.git.stash_list(&fixture.root).unwrap().len(), 1);
}

#[test]
fn conflicts_without_an_operation_can_be_resolved() {
    let fixture = Fixture::new();
    fixture.write("file.txt", "set aside\n");
    fixture.run(&["stash", "push", "-q"]);
    fixture.commit(&[("file.txt", "committed\n")]);
    fixture.stops(&["stash", "pop"]);
    let state = fixture.operation();
    assert_eq!(state.operation, Operation::Other);
    assert!(!state.can_continue && !state.can_abort && state.note.is_some());
    assert!(resolve(&fixture, "file.txt", Other).unwrap().is_none());
    assert_eq!(fixture.read("file.txt"), "set aside\n");
}

#[test]
fn a_recorded_resolution_only_needs_to_be_accepted() {
    let fixture = clash();
    fixture.run(&["config", "rerere.enabled", "true"]);
    fixture.stops(&["merge", "feat"]);
    fixture.write("file.txt", "1\nboth\n3\n4\n5\n");
    fixture.run(&["add", "file.txt"]);
    fixture.run(&["rerere"]);
    fixture.run(&["merge", "--abort"]);
    for auto in ["false", "true"] {
        fixture.run(&["config", "rerere.autoUpdate", auto]);
        let merged = fixture.merge("feat", MergeMode::Merge).unwrap();
        assert_eq!(merged.state, MergeState::Conflicts);
        let state = fixture.operation();
        assert!(!state.files[0].markers);
        assert_eq!(state.files[0].resolved, auto == "true");
        assert_eq!(fixture.read("file.txt"), "1\nboth\n3\n4\n5\n");
        if auto == "false" {
            abort(&fixture).unwrap();
        }
    }
    go_on(&fixture).unwrap();
}

#[test]
fn a_submodule_conflict_only_changes_what_is_recorded() {
    let fixture = Fixture::new();
    let sub = fixture.root.join("sub");
    fs::create_dir(&sub).unwrap();
    fixture.init(&sub);
    let base = fixture.commit_in(&sub, &[("s.txt", "base\n")]);
    let ours = fixture.commit_in(&sub, &[("s.txt", "ours\n")]);
    fixture.run_in(&sub, &["switch", "-q", "-c", "x", &base]);
    let theirs = fixture.commit_in(&sub, &[("s.txt", "theirs\n")]);
    let record = |oid: &str| {
        let entry = format!("160000,{oid},sub");
        fixture.run(&["update-index", "--add", "--cacheinfo", &entry]);
        fixture.run(&["commit", "-q", "-m", "sub"]);
    };
    record(&base);
    fixture.run(&["switch", "-q", "-c", "feat"]);
    record(&theirs);
    fixture.run(&["switch", "-q", "main"]);
    record(&ours);
    fixture.stops(&["merge", "feat"]);
    let state = fixture.operation();
    assert_eq!(state.files[0].kind, ConflictKind::Other);
    assert!(
        state.files[0]
            .detail
            .as_ref()
            .unwrap()
            .contains("submodule")
    );
    fixture.run_in(&sub, &["checkout", "-q", &ours]);
    resolve(&fixture, "sub", Other).unwrap();
    assert!(fixture.run(&["ls-files", "-s", "sub"]).contains(&theirs));
    assert_eq!(fixture.head_in(&sub), ours);
}

#[test]
fn a_patch_that_does_not_fit_is_not_called_finished() {
    let fixture = clash();
    let patch = fixture.sandbox.path().join("one.patch");
    fs::write(
        &patch,
        fixture.run(&["format-patch", "-1", "--stdout", "feat"]) + "\n",
    )
    .unwrap();
    fixture.stops(&["am", patch.to_str().unwrap()]);
    let state = fixture.operation();
    assert!(!state.can_skip && !state.can_continue && state.can_abort);
    let note = state.note.unwrap();
    assert!(note.contains("does not fit"), "{note}");
    refusal(go_on(&fixture), "does not fit");
    fixture.git.skip_operation(&fixture.state()).unwrap_err();
    abort(&fixture).unwrap();
    assert_eq!(fixture.status(), "");
}

#[test]
fn leaving_a_rebase_or_bisect_keeps_files_git_does_not_mention() {
    // An edit that Git was told to overlook.
    let fixture = Fixture::new();
    fixture.commit(&[("local.json", "shared\n")]);
    fixture.branch("feat", &[("file.txt", "feat\n")]);
    fixture.commit(&[("file.txt", "main\n")]);
    fixture.run(&["switch", "-q", "feat"]);
    fixture.stops(&["rebase", "main"]);
    fixture.run(&["update-index", "--assume-unchanged", "local.json"]);
    fixture.write("local.json", "mine\n");
    refusal(abort(&fixture), "local.json");
    assert_eq!(fixture.read("local.json"), "mine\n");
    fixture.write("local.json", "shared\n");
    abort(&fixture).unwrap();

    // An ignored file in a folder that is a file on the branch.
    let fixture = Fixture::new();
    fixture.commit(&[(".gitignore", "*.env\n"), ("conf/a.txt", "a\n")]);
    fixture.run(&["switch", "-qc", "feat"]);
    fixture.commit(&[("file.txt", "feat\n")]);
    fixture.run(&["rm", "-qr", "conf"]);
    fixture.commit(&[("conf", "file\n")]);
    fixture.run(&["switch", "-q", "main"]);
    fixture.commit(&[("file.txt", "main\n")]);
    fixture.run(&["switch", "-q", "feat"]);
    fixture.stops(&["rebase", "main"]);
    fixture.write("conf/x.env", "secret\n");
    refusal(abort(&fixture), "conf/x.env");
    assert_eq!(fixture.read("conf/x.env"), "secret\n");

    // An ignored file that the branch tracks, but not the commit being tested.
    let fixture = Fixture::new();
    fixture.commit(&[("two.txt", "2\n")]);
    fixture.commit(&[("three.txt", "3\n")]);
    fixture.commit(&[("local.env", "shared\n")]);
    fixture.run(&["bisect", "start", "HEAD", "HEAD~3"]);
    fixture.write(".git/info/exclude", "*.env\n");
    fixture.write("local.env", "mine\n");
    refusal(abort(&fixture), "local.env");
    assert_eq!(fixture.read("local.env"), "mine\n");
    fs::remove_file(fixture.root.join("local.env")).unwrap();
    abort(&fixture).unwrap();
    assert_eq!(fixture.run(&["branch", "--show-current"]), "main");
}

/// The app reads this without a click, so the repository's own programs must
/// not run.
#[test]
fn reading_the_operation_runs_no_filters() {
    let fixture = clash();
    fixture.commit(&[(".gitattributes", "other.txt filter=mark\n")]);
    fixture.stops(&["merge", "feat"]);
    let mark = fixture.sandbox.path().join("ran");
    let path = mark.to_string_lossy().replace('\\', "/");
    fixture.run(&[
        "config",
        "filter.mark.clean",
        &format!("sh -c 'echo ran > \"{path}\"; cat'"),
    ]);
    // The same size, so that only the content can tell.
    fixture.write("other.txt", "OTHER\n");
    assert_eq!(fixture.operation().files.len(), 1);
    assert!(!mark.exists());
}

/// Git was stopped while it put the files back: some have their old content
/// already, and one is gone.
#[test]
fn choosing_a_version_keeps_an_edit_made_meanwhile() {
    let fixture = clash();
    fixture.merge("feat", MergeMode::Merge).unwrap();
    // The first thing that happens after the checks is a write to the index.
    fixture.hook("post-index-change", "printf 'agent\\n' > file.txt");
    let message = refusal(resolve(&fixture, "file.txt", Other), "file.txt changed");
    assert_eq!(fixture.read("file.txt"), "agent\n", "{message}");
    fs::remove_file(fixture.root.join(".git/hooks/post-index-change")).unwrap();
    assert_eq!(fixture.run(&["ls-files", "--unmerged"]).lines().count(), 3);
    resolve(&fixture, "file.txt", Other).unwrap();
}

#[test]
fn an_abort_that_stopped_halfway_can_go_on() {
    let fixture = Fixture::new();
    let files = ["a.txt", "b.txt", "c.txt", "gone.txt"];
    fixture.commit(&files.map(|path| (path, "1\n")));
    fixture.run(&["switch", "-q", "-c", "feat"]);
    fixture.run(&["rm", "-q", "gone.txt"]);
    fixture.commit(&["file.txt", "a.txt", "b.txt", "c.txt"].map(|path| (path, "2\n")));
    fixture.run(&["switch", "-q", "main"]);
    let head = fixture.commit(&[("file.txt", "main\n")]);
    fixture.merge("feat", MergeMode::Merge).unwrap();
    fixture.write("a.txt", "1\n");
    fixture.write("gone.txt", "1\n");
    fs::remove_file(fixture.root.join("b.txt")).unwrap();
    fixture.write("c.txt", "mine\n");
    let message = refusal(abort(&fixture), "c.txt changed since the merge");
    assert!(!message.contains("a.txt") && !message.contains("b.txt"));
    // What the message asks for.
    fs::remove_file(fixture.root.join("c.txt")).unwrap();
    abort(&fixture).unwrap();
    assert_eq!((fixture.head(), fixture.status()), (head, String::new()));
}
