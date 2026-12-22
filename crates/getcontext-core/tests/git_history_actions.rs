use getcontext_core::git::Git;
use getcontext_core::git::ReviewError;
use getcontext_core::git::history_actions::{
    HistoryQuery, HistorySearch, RevertError, RevertState, SearchFrom, SearchLimits,
};
use getcontext_core::git::web::{WebError, WebTarget};
use getcontext_core::git::write::{CheckoutState, WriteError};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicBool;
use std::time::Duration;
use tempfile::TempDir;

struct Fixture {
    git: Git,
    _sandbox: TempDir,
    root: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let sandbox = TempDir::new().unwrap();
        let root = sandbox.path().join("checkout");
        fs::create_dir(&root).unwrap();
        let fixture = Self {
            git: Git::detect().unwrap(),
            _sandbox: sandbox,
            root,
        };
        fixture.run(&["init", "--initial-branch=main", "--template="]);
        for (key, value) in [
            ("user.name", "Fixture"),
            ("user.email", "fixture@example.invalid"),
            ("commit.gpgsign", "false"),
            ("core.autocrlf", "false"),
        ] {
            fixture.run(&["config", key, value]);
        }
        fixture
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(self.git.executable());
        for (key, _) in std::env::vars_os() {
            if key.to_string_lossy().to_uppercase().starts_with("GIT_") {
                command.env_remove(key);
            }
        }
        command.current_dir(&self.root).args(args);
        command
    }

    fn run(&self, args: &[&str]) -> String {
        self.run_with(args, b"")
    }

    fn run_with(&self, args: &[&str], input: &[u8]) -> String {
        let mut child = self
            .command(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(input).unwrap();
        let output = child.wait_with_output().unwrap();
        assert!(
            output.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).trim().to_owned()
    }

    fn write(&self, path: &str, content: &str) {
        let path = self.root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.root.join(path)).unwrap()
    }

    fn commit(&self, path: &str, content: &str, message: &str) -> String {
        self.write(path, content);
        self.run(&["add", "-A"]);
        self.commit_all(message)
    }

    fn commit_all(&self, message: &str) -> String {
        self.run_with(&["commit", "--allow-empty", "-F", "-"], message.as_bytes());
        self.head()
    }

    fn head(&self) -> String {
        self.run(&["rev-parse", "HEAD"])
    }

    fn state(&self) -> CheckoutState {
        self.git.checkout_state(&self.root).unwrap()
    }

    fn hook(&self, name: &str, script: &str) {
        let path = self.root.join(".git/hooks").join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        }
    }

    fn search(&self, query: &HistoryQuery, from: &SearchFrom, page: usize) -> HistorySearch {
        self.git
            .search_history(
                &self.root,
                query,
                from,
                SearchLimits {
                    page,
                    time: Duration::from_secs(60),
                },
                &AtomicBool::new(false),
            )
            .unwrap()
    }

    fn found(&self, query: &HistoryQuery) -> Vec<String> {
        let page = self.search(query, &SearchFrom::default(), 100);
        assert_eq!(page.next_offset, None);
        assert!(!page.cut);
        subjects(&page)
    }

    fn revert(&self, commit: &str) -> Result<RevertState, RevertError> {
        self.git
            .revert_commit(&self.state(), commit, false)
            .map(|reverted| {
                assert_eq!(reverted.head, self.head());
                reverted.state
            })
    }

    /// A remote-tracking branch, as a fetch or push would leave it.
    fn track(&self, name: &str, commit: &str) {
        self.run(&["update-ref", &format!("refs/remotes/{name}"), commit]);
    }

    fn clean(&self) -> bool {
        self.run(&["status", "--porcelain"]).is_empty()
            && !self.root.join(".git/REVERT_HEAD").exists()
    }
}

fn subjects(page: &HistorySearch) -> Vec<String> {
    page.commits
        .iter()
        .map(|found| found.commit.subject.clone())
        .collect()
}

fn text(text: &str) -> HistoryQuery {
    HistoryQuery {
        text: Some(text.into()),
        path: None,
    }
}

fn file(path: &[u8]) -> HistoryQuery {
    HistoryQuery {
        text: None,
        path: Some(path.into()),
    }
}

fn message(result: Result<RevertState, RevertError>) -> String {
    result.unwrap_err().to_string()
}

#[test]
fn text_is_literal_and_found_in_subject_body_and_author() {
    let fixture = Fixture::new();
    fixture.commit_all("Add a.*b [x]");
    fixture.commit_all("Second\n\nExplains the CAFÉ menu.");
    fixture.run(&[
        "commit",
        "--allow-empty",
        "--author=Zoë Tester <zoe@example.invalid>",
        "-m",
        "Third",
    ]);

    assert_eq!(fixture.found(&text("A.*B [X]")), ["Add a.*b [x]"]);
    assert_eq!(fixture.found(&text("a..b")), Vec::<String>::new());
    assert_eq!(fixture.found(&text("café")), ["Second"]);
    assert_eq!(fixture.found(&text("ZOË")), ["Third"]);
    assert_eq!(
        fixture.found(&text("example.invalid")),
        Vec::<String>::new()
    );
    assert_eq!(fixture.found(&text("  ")).len(), 3);
}

#[test]
fn an_id_prefix_finds_its_commit_once() {
    let fixture = Fixture::new();
    let first = fixture.commit_all("First");
    fixture.commit_all("Second");
    fixture.commit_all(&format!("Follow up on {}", &first[..12]));

    let query = text(&first[..12].to_uppercase());
    assert_eq!(
        fixture.found(&query),
        ["First", &format!("Follow up on {}", &first[..12])]
    );
    assert_eq!(fixture.found(&text(&first)), ["First"]);

    // Not on the tip's history.
    fixture.run(&["checkout", "-q", "--orphan", "other"]);
    fixture.commit_all("Other");
    assert_eq!(fixture.found(&text(&first)), Vec::<String>::new());
}

#[test]
fn pages_continue_from_the_first_tip() {
    let fixture = Fixture::new();
    for number in 1..=5 {
        fixture.commit_all(&format!("match {number}"));
        fixture.commit_all("other");
    }
    let first = fixture.search(&text("match"), &SearchFrom::default(), 2);
    assert_eq!(subjects(&first), ["match 5", "match 4"]);
    assert!(!first.cut);
    fixture.commit_all("match new");

    let next = |page: &HistorySearch| {
        fixture.search(
            &text("match"),
            &SearchFrom {
                tip: page.tip.clone(),
                offset: page.next_offset.unwrap(),
                path: None,
            },
            2,
        )
    };
    let second = next(&first);
    assert_eq!(subjects(&second), ["match 3", "match 2"]);
    let third = next(&second);
    assert_eq!(subjects(&third), ["match 1"]);
    assert_eq!(third.next_offset, None);
    assert_eq!(third.searched, 10);
}

#[test]
fn a_cut_search_goes_on_where_it_stopped() {
    let fixture = Fixture::new();
    fixture.commit_all("needle");
    for _ in 0..6 {
        fixture.commit_all("hay");
    }
    let mut from = SearchFrom::default();
    let mut found = Vec::new();
    let mut pages = 0;
    loop {
        let page = fixture
            .git
            .search_history(
                &fixture.root,
                &text("needle"),
                &from,
                SearchLimits {
                    page: 100,
                    time: Duration::ZERO,
                },
                &AtomicBool::new(false),
            )
            .unwrap();
        found.extend(subjects(&page));
        pages += 1;
        assert!(pages < 20);
        let Some(offset) = page.next_offset else {
            break;
        };
        assert!(page.cut);
        assert!(offset > from.offset);
        assert_eq!(page.searched, offset);
        from.offset = offset;
        from.tip = page.tip;
    }
    assert_eq!(found, ["needle"]);
    assert!(pages > 3);
}

#[test]
fn a_replaced_search_stops() {
    let fixture = Fixture::new();
    fixture.commit_all("First");
    let result = fixture.git.search_history(
        &fixture.root,
        &text("First"),
        &SearchFrom::default(),
        SearchLimits::default(),
        &AtomicBool::new(true),
    );
    assert!(matches!(result, Err(ReviewError::SearchReplaced)));
}

#[test]
fn an_empty_repository_has_nothing_to_find() {
    let fixture = Fixture::new();
    let page = fixture.search(&text("x"), &SearchFrom::default(), 10);
    assert_eq!((page.tip, page.commits.len()), (None, 0));
}

#[test]
fn file_history_follows_renames_over_pages() {
    let fixture = Fixture::new();
    let content = "one\ntwo\nthree\nfour\nfive\nsix\n";
    fixture.commit("old name.txt", content, "Create");
    fixture.commit("other.txt", "x", "Unrelated");
    fixture.commit("old name.txt", &format!("{content}seven\n"), "Edit old");
    fs::create_dir(fixture.root.join("dir")).unwrap();
    fixture.run(&["mv", "old name.txt", "dir/näme.txt"]);
    fixture.commit_all("Rename");
    fixture.commit("other.txt", "y", "Unrelated again");
    fixture.commit(
        "dir/näme.txt",
        &format!("{content}seven\neight\n"),
        "Edit new",
    );

    let query = file("dir/näme.txt".as_bytes());
    let all = fixture.search(&query, &SearchFrom::default(), 100);
    assert_eq!(subjects(&all), ["Edit new", "Rename", "Edit old", "Create"]);
    assert_eq!(
        all.commits[1].path.as_deref(),
        Some("dir/näme.txt".as_bytes())
    );
    assert_eq!(
        all.commits[1].old_path.as_deref(),
        Some(&b"old name.txt"[..])
    );
    assert_eq!(all.commits[2].path.as_deref(), Some(&b"old name.txt"[..]));
    assert_eq!(all.commits[2].old_path, None);

    // With the name from the last page, and without it.
    for keep_name in [true, false] {
        let mut from = SearchFrom::default();
        let mut found = Vec::new();
        loop {
            let page = fixture.search(&query, &from, 1);
            found.extend(subjects(&page));
            let Some(offset) = page.next_offset else {
                break;
            };
            from = SearchFrom {
                tip: page.tip,
                offset,
                path: page.next_path.filter(|_| keep_name),
            };
        }
        assert_eq!(found, ["Edit new", "Rename", "Edit old", "Create"]);
    }

    let both = HistoryQuery {
        text: Some("edit".into()),
        ..query
    };
    assert_eq!(fixture.found(&both), ["Edit new", "Edit old"]);
}

#[test]
fn a_deleted_file_has_a_history() {
    let fixture = Fixture::new();
    // Its name is a pattern for Git, and matches the other file.
    fixture.commit("a[b].txt", "one\n", "Create");
    fixture.commit("ab.txt", "two\n", "Decoy");
    fixture.run(&["rm", "-q", "--", ":(literal)a[b].txt"]);
    fixture.commit_all("Delete");
    assert_eq!(fixture.found(&file(b"a[b].txt")), ["Delete", "Create"]);
    assert_eq!(fixture.found(&file(b"never.txt")), Vec::<String>::new());
}

#[test]
fn a_path_that_is_not_unicode_has_a_history() {
    let fixture = Fixture::new();
    let mut stream = Vec::new();
    for (content, subject) in [("a\n", "Create"), ("b\n", "Edit")] {
        stream.extend_from_slice(
            format!(
                "commit refs/heads/main\ncommitter Fixture <f@example.invalid> 1700000000 +0000\ndata {}\n{subject}\n",
                subject.len()
            )
            .as_bytes(),
        );
        stream.extend_from_slice(b"M 100644 inline \"caf\\351.txt\"\n");
        stream.extend_from_slice(format!("data {}\n{content}\n", content.len()).as_bytes());
    }
    fixture.run_with(&["fast-import", "--quiet"], &stream);
    assert_eq!(fixture.found(&file(b"caf\xe9.txt")), ["Edit", "Create"]);
    assert_eq!(fixture.found(&file(b"cafe.txt")), Vec::<String>::new());
}

#[test]
fn rows_have_the_message_after_the_subject() {
    let fixture = Fixture::new();
    fixture.commit_all("Only a subject");
    fixture.commit_all("Subject\n\n\nFirst line.\n\n  Second.\n\n");
    fixture.commit_all(&format!("Long\n\n{}", "é".repeat(10_000)));
    let page = fixture.git.history(&fixture.root, b"HEAD", 0, 10).unwrap();
    let bodies: Vec<&str> = page
        .commits
        .iter()
        .map(|commit| commit.body.as_str())
        .collect();
    assert_eq!(bodies[1], "First line.\n\n  Second.");
    assert_eq!(bodies[2], "");
    assert!(bodies[0].starts_with("éé"));
    assert!((8000..=8200).contains(&bodies[0].len()));

    let details = fixture
        .git
        .commit_details(&fixture.root, &page.commits[0].oid, &[])
        .unwrap();
    assert_eq!(details.body, "é".repeat(10_000));
}

#[test]
fn details_say_where_a_commit_is() {
    let fixture = Fixture::new();
    let first = fixture.commit_all("First");
    let second = fixture.commit_all("Second\n\nWhy.");
    fixture.run(&["tag", "v1", &first]);
    fixture.run(&["tag", "-a", "-m", "note", "v2", &first]);
    fixture.run(&["branch", "feature/x", &first]);
    fixture.run(&[
        "remote",
        "add",
        "origin",
        "https://user:secret@github.com/owner/repo.git",
    ]);
    fixture.track("origin/main", &first);
    fixture.run(&[
        "symbolic-ref",
        "refs/remotes/origin/HEAD",
        "refs/remotes/origin/main",
    ]);

    let details = |oid: &str| fixture.git.commit_details(&fixture.root, oid, &[]).unwrap();
    let old = details(&first);
    assert_eq!(old.refs, ["feature/x", "origin/main", "v1", "v2"]);
    assert!(old.published && !old.is_head);
    assert!(old.parents.is_empty());
    assert_eq!(old.committer_name, "Fixture");
    assert!(old.committed_at > 1_700_000_000);
    assert_eq!(
        old.web_url,
        Some(format!("https://github.com/owner/repo/commit/{first}"))
    );
    let new = details(&second);
    assert_eq!(new.refs, ["main"]);
    assert_eq!(new.body, "Why.");
    assert_eq!(new.parents, [first]);
    assert!(!new.published && new.is_head);
    assert_eq!(new.web_url, None);

    for wrong in ["HEAD", "--all", &"0".repeat(40)] {
        assert!(
            fixture
                .git
                .commit_details(&fixture.root, wrong, &[])
                .is_err()
        );
    }
}

#[test]
fn unpushed_counts_commits_no_remote_has() {
    let fixture = Fixture::new();
    let first = fixture.commit_all("First");
    fixture.commit_all("Second");
    fixture.commit_all("Third");
    assert_eq!(fixture.git.unpushed(&fixture.root, 100).unwrap(), 3);
    fixture.track("origin/main", &first);
    assert_eq!(fixture.git.unpushed(&fixture.root, 100).unwrap(), 2);
    assert_eq!(fixture.git.unpushed(&fixture.root, 1).unwrap(), 1);
}

#[test]
fn revert_uses_gits_message_and_runs_hooks() {
    let fixture = Fixture::new();
    fixture.commit("a.txt", "one\n", "First");
    let second = fixture.commit("a.txt", "two\n", "Second");
    fixture.commit("b.txt", "b\n", "Third");
    fixture.hook("pre-commit", "echo ran > hook-ran");
    fixture.write("notes.txt", "mine");
    fs::create_dir_all(fixture.root.join(".git/info")).unwrap();
    fs::write(fixture.root.join(".git/info/exclude"), "hook-ran\n").unwrap();

    assert_eq!(fixture.revert(&second).unwrap(), RevertState::Done);
    assert_eq!(fixture.read("a.txt"), "one\n");
    assert_eq!(fixture.read("notes.txt"), "mine");
    assert_eq!(
        fixture.run(&["log", "-1", "--format=%B"]),
        format!("Revert \"Second\"\n\nThis reverts commit {second}.")
    );
    assert!(fixture.root.join("hook-ran").exists());

    assert!(message(fixture.revert(&second)).contains("Nothing to revert"));
}

#[test]
fn the_first_commit_can_be_reverted() {
    let fixture = Fixture::new();
    let first = fixture.commit("a.txt", "one\n", "First");
    fixture.commit("b.txt", "two\n", "Second");
    assert_eq!(fixture.revert(&first).unwrap(), RevertState::Done);
    assert!(!fixture.root.join("a.txt").exists());
    assert!(fixture.root.join("b.txt").exists());
}

#[test]
fn a_failing_hook_leaves_everything_as_it_was() {
    let fixture = Fixture::new();
    fixture.commit("a.txt", "one\n", "First");
    let second = fixture.commit("a.txt", "two\n", "Second");
    fixture.write("notes.txt", "mine");
    fixture.hook("pre-commit", "echo no way >&2; exit 1");
    let shown = message(fixture.revert(&second));
    assert!(shown.contains("no way"), "{shown}");
    assert_eq!(fixture.head(), second);
    assert_eq!(fixture.read("a.txt"), "two\n");
    assert_eq!(fixture.read("notes.txt"), "mine");
    fs::remove_file(fixture.root.join("notes.txt")).unwrap();
    assert!(fixture.clean());

    fixture.hook("pre-commit", "exit 1");
    let shown = message(fixture.revert(&second));
    assert!(
        shown.contains("a hook stopped it without saying why"),
        "{shown}"
    );
    assert_eq!(fixture.head(), second);
    assert!(fixture.clean());

    // A commit without a signature is no way around signing.
    fs::remove_file(fixture.root.join(".git/hooks/pre-commit")).unwrap();
    fixture.run(&["config", "commit.gpgsign", "true"]);
    fixture.run(&["config", "gpg.program", "no-such-program"]);
    assert!(fixture.revert(&second).is_err());
    assert_eq!(fixture.head(), second);
    assert!(fixture.clean());
}

#[test]
fn conflicts_are_found_before_anything_changes() {
    let fixture = Fixture::new();
    fixture.commit("a.txt", "one\n", "First");
    let second = fixture.commit("a.txt", "two\n", "Second");
    let third = fixture.commit("a.txt", "three\n", "Third");
    let Err(RevertError::Conflicts { files }) = fixture.revert(&second) else {
        panic!("expected conflicts");
    };
    assert_eq!(files, ["a.txt"]);
    assert_eq!(fixture.read("a.txt"), "three\n");
    assert!(fixture.clean());

    let reverted = fixture
        .git
        .revert_commit(&fixture.state(), &second, true)
        .unwrap();
    assert_eq!(reverted.state, RevertState::Conflicts);
    assert_eq!(reverted.head, third);
    assert!(fixture.root.join(".git/REVERT_HEAD").exists());
    assert!(fixture.read("a.txt").contains("<<<<<<<"));

    // A second one has to wait for the first.
    assert!(fixture.revert(&third).is_err());
}

#[test]
fn a_merge_commit_is_refused() {
    let fixture = Fixture::new();
    fixture.commit("a.txt", "one\n", "First");
    fixture.run(&["checkout", "-q", "-b", "side"]);
    fixture.commit("b.txt", "b\n", "Side");
    fixture.run(&["checkout", "-q", "main"]);
    fixture.commit("c.txt", "c\n", "Main");
    fixture.run(&["merge", "-q", "--no-edit", "side"]);
    let merge = fixture.head();
    assert!(message(fixture.revert(&merge)).contains("merge commit"));
    assert_eq!(fixture.head(), merge);
}

#[test]
fn uncommitted_work_is_never_overwritten() {
    let fixture = Fixture::new();
    fixture.commit("a.txt", "one\n", "First");
    fixture.commit("b.txt", "b\n", "Other");
    let second = fixture.commit("a.txt", "two\n", "Second");

    fixture.write("a.txt", "mine\n");
    let blocked = fixture.revert(&second).unwrap_err();
    assert_eq!(
        blocked,
        RevertError::Blocked {
            files: vec!["a.txt".into()]
        }
    );
    assert_eq!(fixture.read("a.txt"), "mine\n");

    // An edit elsewhere is not in the way, but a staged one is for Git.
    fixture.write("a.txt", "two\n");
    fixture.write("b.txt", "mine\n");
    fixture.run(&["add", "b.txt"]);
    assert!(matches!(
        fixture.revert(&second),
        Err(RevertError::Blocked { .. })
    ));
    fixture.run(&["reset", "-q"]);
    assert_eq!(fixture.revert(&second).unwrap(), RevertState::Done);
    assert_eq!(fixture.read("b.txt"), "mine\n");
}

#[test]
fn an_ignored_file_is_never_overwritten() {
    let fixture = Fixture::new();
    fixture.commit("local.env", "tracked\n", "First");
    fixture.run(&["rm", "-q", "local.env"]);
    fixture.write(".gitignore", "local.env\n");
    fixture.run(&["add", ".gitignore"]);
    let second = fixture.commit_all("Untrack");
    fixture.write("local.env", "secret\n");
    assert!(message(fixture.revert(&second)).contains("Git ignores"));
    assert_eq!(fixture.read("local.env"), "secret\n");
    assert_eq!(fixture.head(), second);
}

#[test]
fn only_commits_of_the_shown_branch_are_reverted() {
    let fixture = Fixture::new();
    let first = fixture.commit("a.txt", "one\n", "First");
    fixture.run(&["checkout", "-q", "-b", "side"]);
    let side = fixture.commit("b.txt", "b\n", "Side");
    fixture.run(&["checkout", "-q", "main"]);
    assert!(message(fixture.revert(&side)).contains("not on the current branch"));
    assert!(message(fixture.revert(&"0".repeat(40))).contains("not in the repository"));
    assert!(message(fixture.revert("--abort")).contains("not in the repository"));

    let seen = fixture.state();
    fixture.commit("c.txt", "c\n", "Newer");
    assert_eq!(
        fixture.git.revert_commit(&seen, &first, false),
        Err(WriteError::CheckoutChanged.into())
    );

    fixture.run(&["checkout", "-q", "--detach"]);
    assert_eq!(
        fixture.git.revert_commit(&fixture.state(), &first, false),
        Err(WriteError::DetachedHead.into())
    );
}

#[test]
fn links_go_to_the_remote_the_branch_is_pushed_to() {
    let fixture = Fixture::new();
    let first = fixture.commit("src/a b#.rs", "one\n", "First");
    let links = || fixture.git.web_links(&fixture.root, &[]).unwrap();
    assert_eq!(links().repository, None);

    // A short address of the user's own is resolved like Git does it.
    fixture.run(&["config", "url.https://gitlab.com/.insteadOf", "lab:"]);
    fixture.run(&["remote", "add", "origin", "lab:group/sub/repo.git"]);
    let page = "https://gitlab.com/group/sub/repo";
    assert_eq!(links().repository.as_deref(), Some(page));
    assert_eq!(links().branch, None);
    let url = |target: WebTarget| fixture.git.web_url(&fixture.root, &target, &[]);
    assert!(matches!(url(WebTarget::Branch), Err(WebError::Refused(_))));
    let commit = |oid: &str| WebTarget::Commit { oid: oid.into() };
    assert!(matches!(url(commit(&first)), Err(WebError::Refused(_))));

    fixture.track("origin/main", &first);
    let second = fixture.commit("new.rs", "new\n", "Second");
    assert_eq!(links().branch, Some(format!("{page}/-/tree/main")));
    assert_eq!(
        url(commit(&first)).unwrap(),
        format!("{page}/-/commit/{first}")
    );
    assert!(matches!(url(commit(&second)), Err(WebError::Refused(_))));
    let file = |path: &str| WebTarget::File {
        path: path.into(),
        line: Some(3),
    };
    assert_eq!(
        url(file("src/a b#.rs")).unwrap(),
        format!("{page}/-/blob/{first}/src/a%20b%23.rs#L3")
    );
    assert!(matches!(url(file("new.rs")), Err(WebError::Refused(_))));

    // The branch is pushed to a fork.
    fixture.run(&["remote", "add", "fork", "git@github.com:me/repo.git"]);
    fixture.run(&["config", "branch.main.pushRemote", "fork"]);
    assert_eq!(
        links().repository.as_deref(),
        Some("https://github.com/me/repo")
    );
    assert_eq!(links().branch, None);

    fixture.run(&["remote", "set-url", "fork", "work-alias:me/repo.git"]);
    assert_eq!(links().repository, None);
}

#[test]
fn links_open_from_a_folder_with_an_odd_name() {
    let fixture = Fixture::new();
    fixture.commit("a.txt", "one\n", "First");
    let nested: &Path = &fixture.root.join("näme");
    fs::create_dir(nested).unwrap();
    assert_eq!(fixture.git.web_links(nested, &[]).unwrap().repository, None);
}

#[test]
fn a_revert_keeps_an_ignored_file_where_a_folder_was() {
    let fixture = Fixture::new();
    fixture.commit("build/a.txt", "a\n", "add");
    fs::remove_dir_all(fixture.root.join("build")).unwrap();
    let removed = fixture.commit(".gitignore", "/build\n", "remove");
    fixture.write("build", "mine\n");
    let message = message(fixture.revert(&removed));
    assert!(message.contains("build"), "{message}");
    assert_eq!(fixture.read("build"), "mine\n");
    assert!(fixture.clean());
}

#[test]
#[cfg(windows)]
fn a_file_another_program_has_open_stops_the_revert_first() {
    use std::os::windows::fs::OpenOptionsExt;
    let fixture = Fixture::new();
    for content in ["1\n", "2\n"] {
        fixture.write("a.txt", content);
        fixture.write("z.txt", content);
        fixture.commit("m.txt", content, "change");
    }
    let head = fixture.head();
    let open = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(fixture.root.join("m.txt"))
        .unwrap();
    let error = fixture.revert(&head).unwrap_err().to_string();
    assert!(error.contains("has m.txt open"), "{error}");
    assert!(fixture.clean());
    drop(open);
    fixture.revert(&head).unwrap();
}
