mod merge_fixture;

use getcontext_core::git::integrate::{MergeMode, MergeSource, MergeState};
use merge_fixture::{Fixture, refusal};
use std::fs;
use std::sync::atomic::{AtomicBool, Ordering};

const MERGE: MergeMode = MergeMode::Merge;
const SQUASH: MergeMode = MergeMode::Squash;

#[test]
fn a_preview_changes_nothing_and_the_merge_can_be_undone() {
    let fixture = Fixture::new();
    fixture.branch(
        "feat/ü",
        &[
            ("dir a/neu ü.txt", "new\n"),
            ("file.txt", "1\n2\n3\n4\nfive\n"),
        ],
    );
    let before = fixture.commit(&[("file.txt", "one\n2\n3\n4\n5\n")]);
    // Work that the merge does not touch stays where it is.
    fixture.write("other.txt", "my edit\n");
    fixture.write("untracked.txt", "mine\n");
    let status = fixture.status();
    let index = fs::read(fixture.root.join(".git/index")).unwrap();

    let preview = fixture.preview("feat/ü");
    assert_eq!(preview.source_name, "feat/ü");
    assert_eq!(preview.commit_count, 1);
    assert!(!preview.more);
    assert_eq!(preview.commits[0].subject, "change dir a/neu ü.txt");
    assert_eq!(preview.commits[0].author_name, "Fixture");
    assert_eq!((&preview.blocked, &preview.merge_blocked), (&None, &None));
    assert!(preview.conflicts.is_empty() && preview.dirty.is_empty());
    assert!(!preview.fast_forward && !preview.up_to_date);
    assert_eq!(fixture.head(), before);
    assert_eq!(fs::read(fixture.root.join(".git/index")).unwrap(), index);

    let merged = fixture.merge("feat/ü", MERGE).unwrap();
    assert_eq!(merged.state, MergeState::Done);
    assert_eq!(merged.head, fixture.head());
    assert_eq!(fixture.read("file.txt"), "one\n2\n3\n4\nfive\n");
    assert_eq!(fixture.read("dir a/neu ü.txt"), "new\n");
    assert_eq!(fixture.status(), status);
    assert_eq!(
        fixture.run(&["log", "-1", "--format=%s %P"]),
        format!("Merge branch 'feat/ü' {before} {}", preview.source_oid)
    );
    assert!(fixture.preview("feat/ü").up_to_date);
    refusal(fixture.merge("feat/ü", MERGE), "already has everything");

    let head = fixture.git.undo_merge(&merged.undo.unwrap()).unwrap();
    assert_eq!((&head, &fixture.head()), (&before, &before));
    assert_eq!(fixture.status(), status);
    assert_eq!(fixture.read("other.txt"), "my edit\n");
    assert!(!fixture.root.join("dir a").exists());
}

#[test]
fn a_fast_forward_moves_the_branch_and_back() {
    let fixture = Fixture::new();
    let tip = fixture.branch("feat", &[("new.txt", "new\n")]);
    let before = fixture.head();
    fixture.hook("post-merge", "echo ran > ../post-merge");
    assert!(fixture.preview("feat").fast_forward);
    // Staged work elsewhere does not matter to a fast-forward.
    fixture.write("other.txt", "staged\n");
    fixture.run(&["add", "other.txt"]);
    let merged = fixture.merge("feat", MERGE).unwrap();
    assert_eq!(
        (merged.state, merged.head.as_str()),
        (MergeState::Done, &*tip)
    );
    assert!(fixture.sandbox.path().join("post-merge").exists());
    let undo = merged.undo.unwrap();
    refusal(fixture.git.undo_merge(&undo), "other.txt is staged");
    fixture.run(&["restore", "--staged", "other.txt"]);
    assert_eq!(fixture.git.undo_merge(&undo).unwrap(), before);
    assert_eq!(fixture.read("other.txt"), "staged\n");
    assert!(!fixture.root.join("new.txt").exists());

    fixture.run(&["config", "merge.ff", "false"]);
    assert!(!fixture.preview("feat").fast_forward);
    let merged = fixture.merge("feat", MERGE).unwrap();
    assert_ne!(merged.head, tip);
}

#[test]
fn git_settings_are_respected_or_explained() {
    let fixture = Fixture::new();
    fixture.branch(
        "feat",
        &[("new.txt", "new\n"), ("file.txt", "1\nb\n3\n4\n5\n")],
    );
    fixture.commit(&[("file.txt", "1\na\n3\n4\n5\n")]);
    assert_eq!(fixture.preview("feat").conflicts, ["file.txt"]);

    // Merge options of the branch count for the prediction as well.
    fixture.run(&[
        "config",
        "branch.main.mergeOptions",
        "-X theirs --no-commit",
    ]);
    assert!(fixture.preview("feat").conflicts.is_empty());
    let merged = fixture.merge("feat", MERGE).unwrap();
    assert_eq!(merged.state, MergeState::Done);
    assert_eq!(fixture.read("file.txt"), "1\nb\n3\n4\n5\n");
    fixture.git.undo_merge(&merged.undo.unwrap()).unwrap();

    fixture.run(&["config", "branch.main.mergeOptions", "-s ours"]);
    let blocked = fixture.preview("feat").blocked.unwrap();
    assert!(blocked.contains("strategy \"ours\""), "{blocked}");
    fixture.run(&["config", "branch.main.mergeOptions", "-X theirs"]);

    for value in ["only", "false"] {
        fixture.run(&["config", "merge.ff", value]);
        let preview = fixture.preview("feat");
        assert_eq!(preview.merge_blocked.is_some(), value == "only");
        assert_eq!(preview.blocked, None);
        if value == "only" {
            refusal(fixture.merge("feat", MERGE), "merge.ff=only");
        }
        // A squash makes no merge commit, so it works with both.
        let squashed = fixture.merge("feat", SQUASH).unwrap();
        assert_eq!(squashed.state, MergeState::Staged);
        fixture.git.undo_merge(&squashed.undo.unwrap()).unwrap();
        assert_eq!(fixture.status(), "");
    }
    fixture.run(&["config", "--unset", "merge.ff"]);
    fixture.run(&["config", "merge.verifySignatures", "true"]);
    let blocked = fixture.preview("feat").blocked.unwrap();
    assert!(blocked.contains("not signed"), "{blocked}");
    refusal(fixture.merge("feat", MERGE), "not signed");
}

#[test]
fn merge_drivers_attributes_and_renames_count_in_the_preview() {
    let fixture = Fixture::new();
    fixture.commit(&[
        (".gitattributes", "lock.txt merge=mine\n"),
        ("lock.txt", "0\n"),
    ]);
    fixture.run(&["config", "merge.mine.driver", "true"]);
    fixture.run(&["switch", "-q", "-c", "feat"]);
    fixture.run(&["mv", "file.txt", "moved.txt"]);
    fixture.commit(&[("lock.txt", "theirs\n")]);
    fixture.run(&["switch", "-q", "main"]);
    fixture.commit(&[("lock.txt", "ours\n"), ("file.txt", "one\n2\n3\n4\n5\n")]);

    let preview = fixture.preview("feat");
    assert_eq!(preview.conflicts, [""; 0]);
    let merged = fixture.merge("feat", MERGE).unwrap();
    assert_eq!(merged.state, MergeState::Done);
    assert_eq!(fixture.read("lock.txt"), "ours\n");
    assert_eq!(fixture.read("moved.txt"), "one\n2\n3\n4\n5\n");

    fixture.git.undo_merge(&merged.undo.unwrap()).unwrap();
    fixture.run(&["config", "merge.renames", "false"]);
    assert_eq!(fixture.preview("feat").conflicts, ["file.txt"]);
}

#[test]
fn local_files_in_the_way_are_named_before_anything_happens() {
    let fixture = Fixture::new();
    fixture.branch(
        "feat",
        &[
            ("new.txt", "new\n"),
            ("secret.env", "theirs\n"),
            ("file.txt", "1\n2\n3\n4\nF\n"),
        ],
    );
    fixture.commit(&[(".gitignore", "*.env\n")]);
    let head = fixture.head();
    let blocked = |files: &[&str]| {
        assert_eq!(fixture.preview("feat").dirty, files);
        for mode in [MERGE, SQUASH] {
            refusal(fixture.merge("feat", mode), files[0]);
        }
        assert_eq!(fixture.head(), head);
    };
    fixture.write("file.txt", "edited\n");
    blocked(&["file.txt"]);
    fixture.run(&["restore", "file.txt"]);
    fixture.write("new.txt", "untracked\n");
    blocked(&["new.txt"]);
    fs::remove_file(fixture.root.join("new.txt")).unwrap();
    // Git itself would replace an ignored file without a word.
    fixture.write("secret.env", "mine\n");
    blocked(&["secret.env"]);
    assert_eq!(fixture.read("secret.env"), "mine\n");
    fs::remove_file(fixture.root.join("secret.env")).unwrap();
    // A merge commit needs an index without other changes.
    fixture.write("other.txt", "staged\n");
    fixture.run(&["add", "other.txt"]);
    blocked(&["other.txt"]);
    fixture.run(&["restore", "--staged", "--worktree", "other.txt"]);
    fixture.write("later.txt", "later\n");
    fixture.run(&["add", "-N", "later.txt"]);
    blocked(&["later.txt"]);
    fixture.run(&["reset", "-q"]);
    assert_eq!(
        fixture.merge("feat", MERGE).unwrap().state,
        MergeState::Done
    );
}

#[cfg(windows)]
#[test]
fn a_file_another_program_has_open_stops_the_merge_first() {
    use std::os::windows::fs::OpenOptionsExt;
    let fixture = Fixture::new();
    fixture.branch("feat", &[("file.txt", "x\n"), ("a.txt", "a\n")]);
    let head = fixture.head();
    let open = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(fixture.root.join("file.txt"))
        .unwrap();
    refusal(fixture.merge("feat", MERGE), "has file.txt open");
    assert_eq!((fixture.head(), fixture.status()), (head, String::new()));
    drop(open);
    fixture.merge("feat", MERGE).unwrap();
}

#[test]
fn finds_the_base_that_is_further_on_and_the_upstream() {
    let fixture = Fixture::new();
    let remote = fixture.sandbox.path().join("remote.git");
    let base = |cwd| {
        fixture
            .git
            .merge_preview(&fixture.state_in(cwd), &MergeSource::Base)
    };
    let tree = fixture.worktree("feat");
    assert_eq!(base(&tree).unwrap().source_name, "main");
    refusal(base(&fixture.root), "the base branch itself");
    refusal(
        fixture
            .git
            .merge_preview(&fixture.state_in(&tree), &MergeSource::Upstream),
        "Publish it first",
    );

    fixture.run(&[
        "init",
        "-q",
        "--bare",
        "-b",
        "main",
        remote.to_str().unwrap(),
    ]);
    fixture.run(&["remote", "add", "origin", remote.to_str().unwrap()]);
    let first = fixture.head();
    let second = fixture.commit(&[("b.txt", "b\n")]);
    fixture.run(&["push", "-q", "-u", "origin", "main"]);
    fixture.run(&["remote", "set-head", "origin", "main"]);
    // The local main is behind.
    fixture.run(&["reset", "-q", "--hard", &first]);
    let found = base(&tree).unwrap();
    assert_eq!(
        (&*found.source_name, &found.source_oid),
        ("origin/main", &second)
    );
    assert_eq!(base(&fixture.root).unwrap().source_name, "origin/main");
    let upstream = fixture
        .git
        .merge_preview(&fixture.state(), &MergeSource::Upstream)
        .unwrap();
    assert_eq!(
        (&*upstream.source_name, upstream.fast_forward),
        ("origin/main", true)
    );
    // The local main has more.
    fixture.run(&["merge", "-q", "--ff-only", "origin/main"]);
    let third = fixture.commit(&[("c.txt", "c\n")]);
    let found = base(&tree).unwrap();
    assert_eq!((&*found.source_name, &found.source_oid), ("main", &third));
    // Both went on, and the branch was cut from the local one.
    fixture.run_in(&tree, &["reset", "-q", "--hard", "main"]);
    fixture.run(&["switch", "-q", "--detach", "origin/main"]);
    fixture.commit(&[("d.txt", "d\n")]);
    fixture.run(&["push", "-q", "origin", "HEAD:main"]);
    fixture.run(&["switch", "-q", "main"]);
    fixture.commit(&[("e.txt", "e\n")]);
    assert_eq!(base(&tree).unwrap().source_name, "main");
    // The message names what was merged.
    let source = fixture.run(&["rev-parse", "origin/main"]);
    fixture
        .git
        .merge(&fixture.state_in(&tree), &source, "origin/main", MERGE)
        .unwrap();
    assert_eq!(
        fixture.run_in(&tree, &["log", "-1", "--format=%s"]),
        "Merge remote-tracking branch 'origin/main' into feat"
    );
}

#[test]
fn separate_histories_and_a_running_operation_block_the_merge() {
    let fixture = Fixture::new();
    fixture.run(&["switch", "-q", "--orphan", "island"]);
    fixture.commit(&[("i.txt", "i\n")]);
    fixture.run(&["switch", "-q", "main"]);
    let blocked = fixture.preview("island").blocked.unwrap();
    assert!(blocked.contains("no commit in common"), "{blocked}");
    refusal(fixture.merge("island", MERGE), "no commit in common");

    fixture.branch("feat", &[("file.txt", "theirs\n")]);
    fixture.commit(&[("file.txt", "ours\n")]);
    fixture.stops(&["merge", "feat"]);
    let blocked = fixture.preview("feat").blocked.unwrap();
    assert_eq!(blocked, "Finish or abort the merge first.");
    refusal(
        fixture.merge("feat", MERGE),
        "Finish or abort the merge first.",
    );
    fixture.run(&["merge", "--abort"]);
    // The commit in the preview is the one that is merged, or nothing.
    refusal(
        fixture
            .git
            .merge(&fixture.state(), &"0".repeat(40), "feat", MERGE),
        "not in the repository",
    );
    let stale = fixture.state();
    let tip = fixture.run(&["rev-parse", "feat"]);
    fixture.commit(&[("later.txt", "l\n")]);
    refusal(
        fixture.git.merge(&stale, &tip, "feat", MERGE),
        "This folder changed",
    );
}

#[test]
fn a_failing_hook_leaves_a_merge_that_can_be_finished() {
    let fixture = Fixture::new();
    fixture.branch("feat", &[("new.txt", "new\n")]);
    let before = fixture.commit(&[("mine.txt", "mine\n")]);
    fixture.hook("pre-merge-commit", "echo tests failed; exit 1");
    let merged = fixture.merge("feat", MERGE).unwrap();
    assert_eq!(merged.state, MergeState::Stopped);
    assert_eq!(merged.message.as_deref(), Some("tests failed"));
    assert!(merged.undo.is_none());
    let state = fixture.operation();
    assert!(state.can_continue && state.can_abort && state.files.is_empty());
    let done = fixture.git.abort_operation(&fixture.state()).unwrap();
    assert_eq!(done.head.as_deref(), Some(&*before));
    assert_eq!(fixture.status(), "");

    // Signing is a step of its own.
    fs::remove_file(fixture.root.join(".git/hooks/pre-merge-commit")).unwrap();
    fixture.run(&["config", "commit.gpgsign", "true"]);
    fixture.run(&["config", "gpg.program", "no-such-program"]);
    let merged = fixture.merge("feat", MERGE).unwrap();
    assert_eq!(merged.state, MergeState::Stopped);
    assert!(merged.message.unwrap().contains("sign"));
    fixture.run(&["config", "commit.gpgsign", "false"]);
    fixture.hook("commit-msg", "echo 'Checked: yes' >> \"$1\"");
    let done = fixture.git.continue_operation(&fixture.state()).unwrap();
    assert!(done.operation.is_none());
    assert_eq!(
        fixture.run(&["log", "-1", "--format=%s %(trailers:only,unfold)"]),
        "Merge branch 'feat' Checked: yes"
    );
}

#[test]
fn a_squash_is_staged_with_a_message_and_leaves_nothing_behind() {
    let fixture = Fixture::new();
    fixture.branch("feat", &[("new.txt", "new\n")]);
    let head = fixture.commit(&[("mine.txt", "mine\n")]);
    let squashed = fixture.merge("feat", SQUASH).unwrap();
    assert_eq!(squashed.state, MergeState::Staged);
    assert_eq!(squashed.message.as_deref(), Some("change new.txt"));
    assert_eq!(
        (fixture.head(), fixture.status()),
        (head.clone(), "A  new.txt".into())
    );
    for name in ["SQUASH_MSG", "MERGE_MSG", "MERGE_HEAD"] {
        assert!(!fixture.root.join(".git").join(name).exists(), "{name}");
    }
    assert!(
        fixture
            .git
            .operation_state(&fixture.root)
            .unwrap()
            .is_none()
    );

    let undo = squashed.undo.unwrap();
    fixture.write("new.txt", "new and more\n");
    refusal(fixture.git.undo_merge(&undo), "new.txt changed since");
    fixture.write("new.txt", "new\n");
    fixture.write("extra.txt", "extra\n");
    fixture.run(&["add", "extra.txt"]);
    refusal(
        fixture.git.undo_merge(&undo),
        "not the merge result anymore",
    );
    fixture.run(&["rm", "-q", "--cached", "extra.txt"]);
    fixture.write("other.txt", "edit\n");
    assert_eq!(fixture.git.undo_merge(&undo).unwrap(), head);
    assert_eq!(fixture.status(), " M other.txt\n?? extra.txt");
    assert!(!fixture.root.join("new.txt").exists());
    fixture.run(&["restore", "other.txt"]);

    fixture.run(&["switch", "-q", "feat"]);
    fixture.commit(&[("second.txt", "2\n")]);
    fixture.run(&["switch", "-q", "main"]);
    let squashed = fixture.merge("feat", SQUASH).unwrap();
    assert_eq!(
        squashed.message.as_deref(),
        Some("Merge feat\n\n- change new.txt\n- change second.txt")
    );
    fixture.run(&["commit", "-q", "-m", "all of it"]);
    refusal(
        fixture.git.undo_merge(&squashed.undo.unwrap()),
        "new commits since",
    );
    // Git cannot abort a squash that stopped, so it never starts.
    fixture.branch("clash", &[("file.txt", "x\n")]);
    fixture.commit(&[("file.txt", "y\n")]);
    refusal(fixture.merge("clash", SQUASH), "cannot be aborted");
    assert!(!fixture.root.join(".git/SQUASH_MSG").exists());
}

#[test]
fn a_merge_is_not_undone_once_something_depends_on_it() {
    let fixture = Fixture::new();
    let remote = fixture.sandbox.path().join("remote.git");
    fixture.run(&[
        "init",
        "-q",
        "--bare",
        "-b",
        "main",
        remote.to_str().unwrap(),
    ]);
    fixture.run(&["remote", "add", "origin", remote.to_str().unwrap()]);
    fixture.branch(
        "feat",
        &[("new.txt", "new\n"), ("file.txt", "1\n2\n3\n4\nF\n")],
    );
    fixture.commit(&[("mine.txt", "mine\n")]);
    fixture.run(&["push", "-q", "origin", "feat", "main"]);
    let merged = fixture.merge("feat", MERGE).unwrap();
    let undo = merged.undo.unwrap();

    fixture.write("file.txt", "work\n");
    refusal(fixture.git.undo_merge(&undo), "file.txt changed since");
    assert_eq!(fixture.read("file.txt"), "work\n");
    fixture.run(&["restore", "file.txt"]);
    fixture.commit(&[("next.txt", "next\n")]);
    refusal(fixture.git.undo_merge(&undo), "new commits since");
    fixture.run(&["reset", "-q", "--hard", "HEAD~1"]);
    fixture.run(&["switch", "-q", "feat"]);
    refusal(fixture.git.undo_merge(&undo), "another branch now");
    fixture.run(&["switch", "-q", "main"]);
    fixture.run(&["push", "-q", "origin", "main"]);
    refusal(fixture.git.undo_merge(&undo), "already on origin/main");

    // A fast-forward to a commit the remote had before is not a push.
    fixture.run(&["switch", "-q", "-c", "old", "main~1"]);
    let merged = fixture.merge("main", MERGE).unwrap();
    fixture.git.undo_merge(&merged.undo.unwrap()).unwrap();
}

#[test]
fn accepts_a_worktrees_branch_into_the_main_folder() {
    let fixture = Fixture::new();
    let (tree, second) = (fixture.worktree("agent/one"), fixture.worktree("agent/two"));
    fixture.commit_in(&tree, &[("one.txt", "1\n")]);
    fixture.commit_in(&second, &[("two.txt", "2\n")]);
    fixture.write_in(&tree, "draft.txt", "not committed\n");
    fixture.write("other.txt", "my own edit\n");

    let state = fixture.state_in(&tree);
    let preview = fixture.git.merge_into_preview(&state, "main").unwrap();
    assert!(preview.merge.fast_forward && preview.merge.blocked.is_none());
    assert_eq!(preview.uncommitted, 1);
    let path = preview.target_path.unwrap();
    assert!(
        path.ends_with("main ü") && !path.starts_with(r"\\?\"),
        "{path}"
    );
    let target = Some(preview.target_oid.as_str());
    let (first, folder) = fixture
        .git
        .merge_into(&state, "main", target, MERGE)
        .unwrap();
    assert_eq!(first.state, MergeState::Done);
    assert_eq!(folder.unwrap(), fixture.state().root);
    assert_eq!(
        (fixture.read("one.txt"), fixture.read("other.txt")),
        ("1\n".into(), "my own edit\n".into())
    );
    assert_eq!(fixture.status_in(&tree), "?? draft.txt");

    // The main folder moved after this preview.
    let state = fixture.state_in(&second);
    refusal(
        fixture.git.merge_into(&state, "main", target, MERGE),
        "main got new commits since you looked",
    );
    let (merged, _) = fixture.git.merge_into(&state, "main", None, MERGE).unwrap();
    assert_eq!(
        fixture.run(&["log", "-1", "--format=%s"]),
        "Merge branch 'agent/two'"
    );
    refusal(
        fixture.git.merge_into(&state, "main", None, MERGE),
        "already has everything",
    );
    assert_eq!(
        fixture.git.undo_merge(&merged.undo.unwrap()).unwrap(),
        first.head
    );
    assert!(!fixture.root.join("two.txt").exists());
    assert_eq!(fixture.read("other.txt"), "my own edit\n");

    fixture.run(&["restore", "other.txt"]);
    let (squashed, _) = fixture
        .git
        .merge_into(&state, "main", None, SQUASH)
        .unwrap();
    assert_eq!(squashed.state, MergeState::Staged);
    assert_eq!(fixture.status(), "A  two.txt");
}

#[test]
fn problems_in_the_other_folder_name_it() {
    let fixture = Fixture::new();
    let tree = fixture.worktree("agent");
    fixture.commit_in(&tree, &[("file.txt", "agent\n")]);
    let state = fixture.state_in(&tree);
    let into = |target: &str| fixture.git.merge_into(&state, target, None, MERGE);

    fixture.write("file.txt", "mine\n");
    let preview = fixture.git.merge_into_preview(&state, "main").unwrap();
    assert_eq!(preview.merge.dirty, ["file.txt"]);
    let message = refusal(into("main"), "file.txt");
    assert!(message.contains("main ü: "), "{message}");
    fixture.run(&["restore", "file.txt"]);

    let main = fixture.commit(&[("file.txt", "main\n")]);
    let preview = fixture.git.merge_into_preview(&state, "main").unwrap();
    assert_eq!(preview.merge.conflicts, ["file.txt"]);
    assert!(
        preview
            .merge
            .blocked
            .unwrap()
            .contains("Update this branch from main first")
    );
    refusal(into("main"), "Update this branch from main first");
    assert_eq!((fixture.head(), fixture.status()), (main, String::new()));

    fixture.run(&["branch", "side", "HEAD~1"]);
    fixture.run(&["switch", "-q", "side"]);
    fixture.commit(&[("file.txt", "side\n")]);
    fixture.run(&["switch", "-q", "main"]);
    fixture.stops(&["merge", "side"]);
    let blocked = fixture
        .git
        .merge_into_preview(&state, "main")
        .unwrap()
        .merge
        .blocked
        .unwrap();
    assert!(
        blocked.contains("main ü: Finish or abort the merge first."),
        "{blocked}"
    );
    refusal(into("main"), "main ü: Finish or abort the merge first.");
    fixture.run(&["merge", "--abort"]);

    fixture.stops_in(&tree, &["merge", "main"]);
    let message = refusal(into("main"), "Finish or abort the merge first.");
    assert!(message.contains("agent: "), "{message}");
    refusal(fixture.git.merge_into_preview(&state, "main"), "agent: ");
    fixture.run_in(&tree, &["merge", "--abort"]);

    refusal(into("agent"), "is on agent itself");
    refusal(into("nothing"), "no local branch named nothing");
}

#[test]
fn a_hook_in_the_main_folder_leaves_it_as_it_was() {
    let fixture = Fixture::new();
    let tree = fixture.worktree("agent");
    fixture.commit_in(&tree, &[("a.txt", "a\n")]);
    let main = fixture.commit(&[("m.txt", "m\n")]);
    fixture.hook("pre-merge-commit", "echo lint failed; exit 1");
    let result = fixture
        .git
        .merge_into(&fixture.state_in(&tree), "main", None, MERGE);
    let message = refusal(result, "lint failed");
    assert!(message.contains("main ü: The merge could not be committed, so it was taken back."));
    assert_eq!((fixture.head(), fixture.status()), (main, String::new()));
    assert!(
        fixture
            .git
            .operation_state(&fixture.root)
            .unwrap()
            .is_none()
    );
}

#[test]
fn a_base_branch_in_no_folder_moves_forward_only() {
    let fixture = Fixture::new();
    fixture.run(&["branch", "base"]);
    let base = fixture.run(&["rev-parse", "base"]);
    let tip = fixture.commit(&[("a.txt", "a\n")]);
    let state = fixture.state();
    let preview = fixture.git.merge_into_preview(&state, "base").unwrap();
    assert_eq!(
        (preview.target_path, preview.merge.fast_forward),
        (None, true)
    );
    refusal(
        fixture.git.merge_into(&state, "base", None, SQUASH),
        "needs a folder",
    );
    let (merged, folder) = fixture
        .git
        .merge_into(&state, "base", Some(&base), MERGE)
        .unwrap();
    assert_eq!((folder, merged.state), (None, MergeState::Done));
    assert_eq!(fixture.run(&["rev-parse", "base"]), tip);
    let undo = merged.undo.unwrap();
    let tree = fixture.sandbox.path().join("late");
    fixture.run(&["worktree", "add", "-q", tree.to_str().unwrap(), "base"]);
    refusal(fixture.git.undo_merge(&undo), "is open in");
    fixture.run(&["worktree", "remove", tree.to_str().unwrap()]);
    assert_eq!(fixture.git.undo_merge(&undo).unwrap(), base);
    assert_eq!(fixture.run(&["rev-parse", "base"]), base);

    // Without a folder there is no place for a merge commit.
    fixture.run(&["switch", "-q", "base"]);
    fixture.commit(&[("b.txt", "b\n")]);
    fixture.commit(&[("a2.txt", "a\n")]);
    fixture.run(&["switch", "-q", "main"]);
    let blocked = fixture
        .git
        .merge_into_preview(&state, "base")
        .unwrap()
        .merge
        .blocked
        .unwrap();
    assert!(
        blocked.contains("no folder has base checked out"),
        "{blocked}"
    );
    refusal(
        fixture.git.merge_into(&state, "base", None, MERGE),
        "no folder has base",
    );

    // A rebase takes the branch out of its folder, but will move it.
    fixture.run(&["worktree", "add", "-q", tree.to_str().unwrap(), "base"]);
    let mut rebase = fixture.command(&tree, &["rebase", "-i", "--exec", "exit 1", "HEAD~1"]);
    assert!(
        !rebase
            .env("GIT_SEQUENCE_EDITOR", ":")
            .output()
            .unwrap()
            .status
            .success()
    );
    refusal(
        fixture.git.merge_into(&state, "base", None, MERGE),
        "A rebase of base is not finished in",
    );
}

#[test]
fn a_detached_worktree_can_be_accepted_too() {
    let fixture = Fixture::new();
    let tree = fixture.sandbox.path().join("codex");
    fixture.run(&["worktree", "add", "-q", "--detach", tree.to_str().unwrap()]);
    let tip = fixture.commit_in(&tree, &[("a.txt", "a\n")]);
    fixture.commit(&[("m.txt", "m\n")]);
    let state = fixture.state_in(&tree);
    fixture.git.merge_into(&state, "main", None, MERGE).unwrap();
    assert_eq!(
        fixture.run(&["log", "-1", "--format=%s"]),
        format!("Merge commit '{}'", &tip[..10])
    );
}

#[test]
fn background_status_reads_do_not_disturb_a_merge() {
    let fixture = Fixture::new();
    let many: Vec<(String, String)> = (0..400)
        .map(|index| (format!("many/{index}.txt"), format!("{index}\n")))
        .collect();
    let many: Vec<(&str, &str)> = many.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    fixture.run(&["switch", "-q", "-c", "feat"]);
    for (path, content) in &many {
        fixture.write(path, content);
    }
    fixture.run(&["add", "many"]);
    fixture.commit(&many[..1]);
    fixture.run(&["switch", "-q", "main"]);
    fixture.commit(&[("m.txt", "m\n")]);
    let stop = AtomicBool::new(false);
    std::thread::scope(|scope| {
        for _ in 0..2 {
            scope.spawn(|| {
                while !stop.load(Ordering::Relaxed) {
                    fixture.git.status(&fixture.root).unwrap();
                }
            });
        }
        let result = (0..3).try_for_each(|_| {
            let merged = fixture.merge("feat", MERGE)?;
            fixture.git.undo_merge(&merged.undo.unwrap()).map(|_| ())
        });
        stop.store(true, Ordering::Relaxed);
        result.unwrap();
    });
    assert_eq!(fixture.status(), "");
}

/// `conf/` with a file on `main` is a file on `feat`.
fn folder_becomes_file() -> Fixture {
    let fixture = Fixture::new();
    fixture.commit(&[(".gitignore", "*.env\n"), ("conf/a.txt", "a\n")]);
    fixture.run(&["switch", "-qc", "feat"]);
    fixture.run(&["rm", "-qr", "conf"]);
    fixture.commit(&[("conf", "file\n")]);
    fixture.run(&["switch", "-q", "main"]);
    fixture
}

#[test]
fn ignored_files_in_a_folder_that_becomes_a_file_are_kept() {
    for fast_forward in [true, false] {
        let fixture = folder_becomes_file();
        if !fast_forward {
            fixture.commit(&[("other.txt", "main\n")]);
        }
        fixture.write("conf/x.env", "secret\n");
        let head = fixture.head();
        assert_eq!(fixture.preview("feat").dirty, ["conf/x.env"]);
        fixture.merge("feat", MERGE).unwrap_err();
        assert_eq!(fixture.read("conf/x.env"), "secret\n");
        assert_eq!((fixture.head(), fixture.status()), (head, String::new()));
    }

    // The same on the way back.
    let fixture = Fixture::new();
    fixture.commit(&[(".gitignore", "*.env\n"), ("conf", "file\n")]);
    fixture.run(&["switch", "-qc", "feat"]);
    fixture.run(&["rm", "-q", "conf"]);
    fixture.commit(&[("conf/a.txt", "a\n")]);
    fixture.run(&["switch", "-q", "main"]);
    let undo = fixture.merge("feat", MERGE).unwrap().undo.unwrap();
    fixture.write("conf/x.env", "secret\n");
    refusal(fixture.git.undo_merge(&undo), "conf/x.env");
    assert_eq!(fixture.read("conf/x.env"), "secret\n");
}

#[test]
fn a_merge_that_cannot_start_keeps_edits_git_was_told_to_overlook() {
    let fixture = Fixture::new();
    fixture.commit(&[("local.json", "shared\n")]);
    fixture.branch("feat", &[("local.json", "feat\n")]);
    fixture.commit(&[("other.txt", "main\n")]);
    fixture.run(&["update-index", "--assume-unchanged", "local.json"]);
    assert_eq!(fixture.preview("feat").blocked, None);
    fixture.write("local.json", "mine\n");
    let blocked = fixture.preview("feat").blocked.unwrap();
    assert!(blocked.contains("local.json"), "{blocked}");
    refusal(fixture.merge("feat", MERGE), "--no-assume-unchanged");
    assert_eq!(fixture.read("local.json"), "mine\n");
}

/// Git for Windows would create the files before the long one and then stop.
#[test]
#[cfg(windows)]
fn a_path_that_is_too_long_is_found_before_anything_changes() {
    let fixture = Fixture::new();
    let long = format!("{}/{}/x.txt", "d".repeat(120), "e".repeat(120));
    let blob = fixture.run(&["rev-parse", "HEAD:other.txt"]);
    let deep = fixture.branch("deep", &[("aa.txt", "1\n")]);
    fixture.run(&["read-tree", &deep]);
    fixture.run(&[
        "update-index",
        "--add",
        "--cacheinfo",
        &format!("100644,{blob},{long}"),
    ]);
    let tree = fixture.run(&["write-tree"]);
    let commit = fixture.run(&["commit-tree", "-p", &deep, "-m", "long", &tree]);
    fixture.run(&["update-ref", "refs/heads/deep", &commit]);
    fixture.run(&["read-tree", "HEAD"]);
    fixture.run(&["update-index", "-q", "--refresh"]);
    fixture.run(&["config", "core.longpaths", "false"]);

    fixture.merge("deep", MERGE).unwrap_err();
    assert_eq!(fixture.status(), "");
    fixture
        .git
        .switch_branch(&fixture.state(), "deep")
        .unwrap_err();
    assert_eq!(fixture.status(), "");
    fixture.run(&["config", "core.longpaths", "true"]);
    fixture.merge("deep", MERGE).unwrap();
}

/// As with Git LFS when its server cannot be reached.
#[test]
fn an_action_that_stops_halfway_says_which_files_changed() {
    let fixture = Fixture::new();
    fixture.commit(&[(".gitattributes", "z.txt filter=away\n"), ("a.txt", "1\n")]);
    fixture.commit(&[("z.txt", "1\n")]);
    let feat = fixture.branch("feat", &[("a.txt", "2\n"), ("z.txt", "2\n")]);
    fixture.run(&["config", "filter.away.required", "true"]);
    let away = |away: bool| {
        let command = if away { "false" } else { "cat" };
        fixture.run(&["config", "filter.away.smudge", command]);
        fixture.run(&["config", "filter.away.clean", "cat"]);
    };
    let halfway = |result: Result<(), String>, action: &str| {
        let message = result.unwrap_err();
        let expected = format!("stopped in the middle of {action} and left a.txt and 1 more file");
        assert!(message.contains(&expected), "{message}");
        away(false);
        fixture.run(&["reset", "-q", "--hard"]);
    };

    away(true);
    let merged = fixture.merge("feat", MERGE).map(drop);
    halfway(merged.map_err(|error| error.to_string()), "the merge");
    let undo = fixture.merge("feat", MERGE).unwrap().undo.unwrap();
    away(true);
    let undone = fixture.git.undo_merge(&undo).map(drop);
    halfway(
        undone.map_err(|error| error.to_string()),
        "undoing the merge",
    );
    away(true);
    let reverted = fixture.git.revert_commit(&fixture.state(), &feat, false);
    halfway(
        reverted.map(drop).map_err(|error| error.to_string()),
        "the revert",
    );
    assert_eq!((fixture.head(), fixture.status()), (feat, String::new()));
}
