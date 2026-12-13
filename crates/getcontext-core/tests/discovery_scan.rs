use getcontext_core::discovery::{
    CandidateKind, DiscoveryEvent, DiscoveryIssue, ScanLimits, ScanOutcome, scan, scan_with_limits,
};
use std::fs;
use std::ops::ControlFlow;
use std::path::Path;

fn worktree(path: &Path) {
    fs::create_dir_all(path.join(".git")).unwrap();
}

fn gitfile(path: &Path, contents: impl AsRef<[u8]>) {
    fs::create_dir_all(path).unwrap();
    fs::write(path.join(".git"), contents).unwrap();
}

fn collect(root: &Path) -> Vec<DiscoveryEvent> {
    let mut events = Vec::new();
    assert_eq!(
        scan(root, |event| {
            events.push(event);
            ControlFlow::Continue(())
        }),
        ScanOutcome::Complete
    );
    events
}

fn candidates(events: &[DiscoveryEvent]) -> Vec<(&str, CandidateKind)> {
    events
        .iter()
        .map(|event| match event {
            DiscoveryEvent::Candidate { path, kind } => {
                let name = Path::new(path).file_name().unwrap().to_str().unwrap();
                (name, *kind)
            }
            _ => panic!("unexpected event: {event:?}"),
        })
        .collect()
}

#[test]
fn streams_breadth_first_and_stops_at_boundaries() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    worktree(&root.join("café/nested/checkouts"));
    worktree(&root.join("café"));
    worktree(&root.join("group/deep"));
    #[cfg(windows)]
    worktree(&root.join("group/NODE_MODULES/generated"));
    #[cfg(not(windows))]
    worktree(&root.join("group/node_modules/generated"));
    fs::create_dir_all(root.join("mirror/objects")).unwrap();
    fs::create_dir_all(root.join("mirror/refs")).unwrap();
    fs::write(root.join("mirror/HEAD"), "ref: refs/heads/main\n").unwrap();
    worktree(&root.join("mirror/hidden"));
    gitfile(&root.join("linked"), "gitdir: ../outside/admin\r\n");
    worktree(&root.join("linked/hidden"));

    let events = collect(root);
    let found = candidates(&events);
    assert_eq!(found.len(), 4);
    assert!(found.contains(&("café", CandidateKind::GitDirectory)));
    assert!(found.contains(&("linked", CandidateKind::GitFile)));
    assert!(found.contains(&("mirror", CandidateKind::Bare)));
    assert_eq!(found[3], ("deep", CandidateKind::GitDirectory));
    assert!(!root.join("outside").exists());
}

#[test]
fn an_explicit_checkout_emits_before_descending_and_can_cancel() {
    let temp = tempfile::tempdir().unwrap();
    let checkout = temp.path().join("日本語");
    worktree(&checkout);
    worktree(&checkout.join("hidden"));
    let mut events = Vec::new();
    assert_eq!(
        scan(&checkout, |event| {
            events.push(event);
            ControlFlow::Break(())
        }),
        ScanOutcome::Cancelled
    );
    assert_eq!(
        candidates(&events),
        [("日本語", CandidateKind::GitDirectory)]
    );
    let DiscoveryEvent::Candidate { path, .. } = &events[0] else {
        unreachable!()
    };
    assert!(Path::new(path).is_absolute());
    assert_eq!(
        fs::canonicalize(path).unwrap(),
        fs::canonicalize(checkout).unwrap()
    );
    #[cfg(windows)]
    assert!(!path.starts_with(r"\\?\"));
}

#[test]
fn reports_broken_markers_and_missing_or_invalid_roots() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let broken = root.join("broken");
    gitfile(&broken, b"gitdir: bad\0target");
    worktree(&broken.join("hidden"));
    gitfile(&root.join("oversized"), vec![b'a'; 128 * 1024 + 1]);
    gitfile(&root.join("multiline"), "gitdir: ../good\nwrong");
    let missing = root.join("missing");
    let regular_file = broken.join(".git");

    let mut events = Vec::new();
    assert_eq!(
        scan_with_limits(
            &[missing.as_path(), regular_file.as_path(), root],
            ScanLimits::default(),
            || false,
            |event| {
                events.push(event);
                ControlFlow::Continue(())
            }
        ),
        ScanOutcome::Complete
    );
    assert_eq!(
        events[0],
        DiscoveryEvent::Issue {
            path: missing,
            issue: DiscoveryIssue::Missing,
        }
    );
    assert_eq!(
        events[1],
        DiscoveryEvent::Issue {
            path: regular_file,
            issue: DiscoveryIssue::NotDirectory,
        }
    );
    assert_eq!(events.len(), 5);
    for event in &events[2..] {
        assert!(matches!(
            event,
            DiscoveryEvent::Issue {
                issue: DiscoveryIssue::BrokenGitMarker,
                ..
            }
        ));
    }
}

#[test]
fn shares_a_canonical_path_set_across_overlapping_roots() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let repo = root.join("repo");
    worktree(&repo);
    let mut events = Vec::new();
    assert_eq!(
        scan_with_limits(
            &[root, &repo, &repo.join(".")],
            ScanLimits::default(),
            || false,
            |event| {
                events.push(event);
                ControlFlow::Continue(())
            }
        ),
        ScanOutcome::Complete
    );
    assert_eq!(candidates(&events), [("repo", CandidateKind::GitDirectory)]);
}

#[test]
fn bounds_depth_and_entries_and_checks_cancellation_without_candidates() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    worktree(&root.join("group/repo"));
    let ignore = |_| ControlFlow::Continue(());
    assert_eq!(
        scan_with_limits(
            &[root],
            ScanLimits {
                max_depth: 1,
                max_entries: 2
            },
            || false,
            |_| panic!("candidate is below the depth limit"),
        ),
        ScanOutcome::DepthLimitReached
    );
    assert_eq!(
        scan_with_limits(
            &[root],
            ScanLimits {
                max_depth: 2,
                max_entries: 2
            },
            || false,
            ignore,
        ),
        ScanOutcome::EntryLimitReached
    );
    let mut checks = 0;
    assert_eq!(
        scan_with_limits(
            &[root],
            ScanLimits::default(),
            || {
                checks += 1;
                checks == 3
            },
            |_| panic!("cancel before encountering a candidate"),
        ),
        ScanOutcome::Cancelled
    );
}

#[cfg(windows)]
#[test]
fn reports_an_unreadable_gitfile_and_keeps_scanning_siblings() {
    use std::os::windows::fs::OpenOptionsExt;

    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let blocked = root.join("blocked");
    gitfile(&blocked, "gitdir: ../admin");
    let _exclusive = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(blocked.join(".git"))
        .unwrap();
    worktree(&root.join("visible"));
    let events = collect(root);
    assert_eq!(events.len(), 2);
    assert!(events.iter().any(|event| matches!(
        event,
        DiscoveryEvent::Issue {
            path,
            issue: DiscoveryIssue::Inaccessible(_)
        } if path.ends_with("blocked")
    )));
    assert!(events.iter().any(|event| matches!(
        event,
        DiscoveryEvent::Candidate { path, kind: CandidateKind::GitDirectory }
            if Path::new(path).ends_with("visible")
    )));
}

#[cfg(any(windows, unix))]
#[test]
fn skips_directory_links_and_rejects_roots_inside_them() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("root");
    let target = temp.path().join("target");
    fs::create_dir(&root).unwrap();
    worktree(&target.join("real"));
    let link = root.join("linked");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&target, &link).unwrap();
    #[cfg(windows)]
    {
        let result = std::process::Command::new("cmd")
            .arg("/C")
            .arg("mklink")
            .arg("/J")
            .arg(&link)
            .arg(&target)
            .output()
            .unwrap();
        if !result.status.success() {
            eprintln!("temporary filesystem does not support junction creation: {result:?}");
            return;
        }
    }
    assert!(collect(&root).is_empty());
    for path in [&link, &link.join("real")] {
        assert_eq!(
            collect(path),
            [DiscoveryEvent::Issue {
                path: path.clone(),
                issue: DiscoveryIssue::SkippedLink,
            }]
        );
    }
    #[cfg(windows)]
    fs::remove_dir(&link).unwrap();
    assert!(target.join("real/.git").is_dir());
}
