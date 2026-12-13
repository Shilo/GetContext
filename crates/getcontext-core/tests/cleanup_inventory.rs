use getcontext_core::cleanup::*;
use getcontext_core::git::{BranchHead, BranchOid, Git, StatusEntry, parse_status};
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::Duration;
use tempfile::TempDir;

struct Fixture {
    git: Git,
    temp: TempDir,
    main: PathBuf,
    linked: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let temp = TempDir::new().unwrap();
        let main = temp.path().join("main");
        let linked = temp.path().join("linked checkout");
        fs::create_dir(&main).unwrap();
        let fixture = Self {
            git: Git::detect().unwrap(),
            temp,
            main,
            linked,
        };
        fixture.run(&fixture.main, &["init", "--initial-branch=main"]);
        for (name, content) in [
            (".gitignore", "/node_modules/\n/target/\n/build/\n/.env\n"),
            ("package.json", "{}\n"),
            ("package-lock.json", "{}\n"),
            ("source.txt", "original data\n"),
        ] {
            fs::write(fixture.main.join(name), content).unwrap();
        }
        fixture.run(&fixture.main, &["add", "-A"]);
        fixture.run(&fixture.main, &["commit", "-m", "initial"]);
        fixture.run(
            &fixture.main,
            &[
                "worktree",
                "add",
                "-b",
                "topic",
                fixture.linked.to_str().unwrap(),
            ],
        );
        fixture
    }

    fn command(&self, cwd: &Path, args: &[&str]) -> Output {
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
        command
            .current_dir(cwd)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", self.temp.path().join("absent"))
            .env("GIT_OPTIONAL_LOCKS", "0")
            .env("GIT_TERMINAL_PROMPT", "0")
            .args([
                "--no-optional-locks",
                "-c",
                "gc.auto=0",
                "-c",
                "maintenance.auto=false",
                "-c",
                "core.fsmonitor=false",
                "-c",
                "core.quotepath=off",
                "-c",
                "core.autocrlf=false",
                "-c",
                "commit.gpgsign=false",
                "-c",
                "user.name=Fixture",
                "-c",
                "user.email=fixture@example.invalid",
            ])
            .args(args)
            .output()
            .unwrap()
    }

    fn run(&self, cwd: &Path, args: &[&str]) -> Vec<u8> {
        let output = self.command(cwd, args);
        assert!(
            output.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        output.stdout
    }

    fn registration_bytes(&self) -> Vec<u8> {
        self.git
            .read(
                &self.main,
                &["worktree", "list", "--porcelain", "-z"].map(OsStr::new),
            )
            .unwrap()
    }

    fn evidence(
        &self,
        cwd: &Path,
        generated_files: BTreeMap<PathBuf, FileStamp>,
    ) -> CheckoutEvidence {
        // Fixture-only adapter. Every repository and checkout here is created
        // by this test. Production callers supply identity and activity checks.
        let ls_files = self.run(cwd, &["ls-files", "-z"]);
        let paths = ls_files
            .split(|byte| *byte == 0)
            .filter(|entry| !entry.is_empty())
            .map(|path| (git_path(path), GitPath::Tracked))
            .collect();
        let options = [
            "status",
            "--porcelain=v2",
            "-z",
            "--branch",
            "--no-renames",
            "--untracked-files=all",
            "--ignored=traditional",
        ];
        let status = parse_status(&self.git.read(cwd, &options.map(OsStr::new)).unwrap()).unwrap();
        let Some(BranchOid::Commit(head)) = status.branch.oid else {
            panic!("missing HEAD")
        };
        let branch = match status.branch.head {
            Some(BranchHead::Named(name)) => Some([b"refs/heads/", name.as_slice()].concat()),
            Some(BranchHead::Detached) => None,
            None => panic!("missing HEAD state"),
        };
        let base_ref = "refs/heads/main".to_owned();
        let base_oid = String::from_utf8(self.run(cwd, &["rev-parse", &base_ref]))
            .unwrap()
            .trim()
            .to_owned();
        let ancestry = match self
            .command(cwd, &["merge-base", "--is-ancestor", &head, &base_oid])
            .status
            .code()
        {
            Some(0) => Ancestry::Merged { base_ref, base_oid },
            Some(1) => Ancestry::Unmerged { base_ref, base_oid },
            code => panic!("unexpected ancestry exit code {code:?}"),
        };
        let mut evidence = CheckoutEvidence {
            head,
            branch,
            ancestry,
            operation: Operation::Clear,
            activity: Activity::Inactive,
            external_removal_supported: true,
            paths,
            changed_paths: Default::default(),
            manifests: vec![BuildManifest {
                kind: BuildKind::Npm,
                generated_files,
            }],
        };
        for entry in status.entries {
            let path = git_path(entry.path());
            match entry {
                StatusEntry::Untracked { .. } => {
                    evidence.paths.insert(path, GitPath::Untracked);
                }
                StatusEntry::Ignored { .. } => {
                    evidence.paths.insert(path, GitPath::Ignored);
                }
                _ => {
                    evidence.changed_paths.insert(path);
                }
            }
        }
        evidence
    }
}

fn git_path(raw: &[u8]) -> PathBuf {
    PathBuf::from(std::str::from_utf8(raw).unwrap())
}

fn collect(
    fixture: &Fixture,
    tool_roots: &[ToolRoot],
    protected_paths: &[PathBuf],
    limits: ScanLimits,
    mut evidence: impl FnMut(&Path) -> Option<CheckoutEvidence>,
) -> (ScanOutcome, Vec<Checkout>, Vec<FilesystemIssue>) {
    let registrations = parse_registrations(&fixture.registration_bytes()).unwrap();
    let mut checkouts = Vec::new();
    let mut issues = Vec::new();
    let outcome = scan(
        ScanRequest {
            registrations: &registrations,
            tool_roots,
            protected_paths,
        },
        limits,
        || false,
        |_, path, _| evidence(path),
        |event| {
            match event {
                ScanEvent::Checkout(checkout) => checkouts.push(*checkout),
                ScanEvent::RootIssue { issue, .. } => issues.push(issue),
            }
            ControlFlow::Continue(())
        },
    );
    (outcome, checkouts, issues)
}

fn recent_fixture_limits() -> ScanLimits {
    ScanLimits {
        quiet_period: Duration::ZERO,
        ..ScanLimits::default()
    }
}

#[test]
fn real_worktree_list_and_ignore_evidence_protect_unique_data() {
    let fixture = Fixture::new();
    const GENERATED: &str = "node_modules/pkg/generated.js";
    fs::create_dir_all(fixture.linked.join("node_modules/pkg")).unwrap();
    fs::write(fixture.linked.join(GENERATED), "generated payload").unwrap();
    // A shared inode is deliberately counted as logical bytes only.
    fs::hard_link(
        fixture.linked.join(GENERATED),
        fixture.temp.path().join("peer"),
    )
    .unwrap();
    let registrations = fixture.registration_bytes();
    let index = fixture.run(
        &fixture.linked,
        &["rev-parse", "--path-format=absolute", "--git-path", "index"],
    );
    let index = PathBuf::from(std::str::from_utf8(&index).unwrap().trim());
    let index_before = fs::read(&index).unwrap();
    let observed = fs::metadata(fixture.linked.join(GENERATED)).unwrap();
    let modified = observed.modified().unwrap();
    let read = || {
        collect(&fixture, &[], &[], recent_fixture_limits(), |path| {
            Some(fixture.evidence(
                path,
                BTreeMap::from([(
                    PathBuf::from(GENERATED),
                    FileStamp {
                        logical_bytes: observed.len(),
                        modified,
                    },
                )]),
            ))
        })
    };

    let (outcome, rows, issues) = read();
    assert_eq!(outcome, ScanOutcome::Complete);
    assert!(issues.is_empty());
    assert_eq!(rows[0].tier, Tier::Kept);
    assert!(rows[0].reasons.contains(&Reason::MainCheckout));
    assert!(!rows[0].size.complete);
    assert_eq!(rows[1].tier, Tier::Finished, "{:?}", rows[1]);
    assert_eq!(rows[1].artifacts[0].size.logical_bytes, 17);
    assert!(rows[1].artifacts[0].eligible);
    assert_eq!(rows[1].size.reclaimable_bytes, None);
    assert_eq!(rows[1].artifacts[0].size.reclaimable_bytes, None);

    fs::write(fixture.linked.join(GENERATED), "same length edits").unwrap();
    let edited_at = modified.checked_sub(Duration::from_secs(60)).unwrap();
    let artifact = fs::OpenOptions::new()
        .write(true)
        .open(fixture.linked.join(GENERATED))
        .unwrap();
    artifact.set_modified(edited_at).unwrap();
    let (_, rows, _) = read();
    assert!(!rows[1].artifacts[0].eligible);
    assert!(
        rows[1].artifacts[0]
            .reasons
            .contains(&Reason::BuildManifestUnverified)
    );
    fs::write(fixture.linked.join(GENERATED), "generated payload").unwrap();
    artifact.set_modified(modified).unwrap();
    drop(artifact);

    fs::write(
        fixture.linked.join(".env"),
        "ignored private fixture contents",
    )
    .unwrap();
    fs::write(fixture.linked.join("source.txt"), "dirty tracked edits").unwrap();
    fs::write(
        fixture.linked.join("scratch.txt"),
        "unique untracked content",
    )
    .unwrap();
    let (_, rows, _) = read();
    assert_eq!(rows[1].tier, Tier::Review);
    assert_eq!(rows[1].unverified_ignored_paths, 1);
    for reason in [
        Reason::Dirty,
        Reason::Untracked,
        Reason::IgnoredDataUnverified,
    ] {
        assert!(rows[1].reasons.contains(&reason));
    }
    assert!(rows[1].artifacts[0].eligible);

    fs::write(
        fixture.linked.join("node_modules/pkg/unique.js"),
        "new data",
    )
    .unwrap();
    let (_, rows, _) = read();
    assert!(!rows[1].artifacts[0].eligible);
    assert!(
        rows[1].artifacts[0]
            .reasons
            .contains(&Reason::ArtifactPathsUnverified)
    );
    assert_eq!(rows[1].unverified_ignored_paths, 3);
    assert_eq!(fs::read(&index).unwrap(), index_before);
    assert_eq!(fixture.registration_bytes(), registrations);
    assert_eq!(
        fs::read_to_string(fixture.linked.join(".env")).unwrap(),
        "ignored private fixture contents"
    );
    assert_eq!(
        fs::read_to_string(fixture.temp.path().join("peer")).unwrap(),
        "generated payload"
    );
    let summary = format!("{:?}", rows[1]);
    assert!(!summary.contains("ignored private fixture contents"));
    assert!(!summary.contains("new data"));
}

#[test]
fn review_and_kept_reasons_cover_ancestry_activity_quiet_and_protection() {
    let fixture = Fixture::new();
    fs::write(
        fixture.linked.join("committed.txt"),
        "checkout-only commit\n",
    )
    .unwrap();
    fixture.run(&fixture.linked, &["add", "-A"]);
    fixture.run(&fixture.linked, &["commit", "-m", "topic-only"]);
    let (_, rows, _) = collect(&fixture, &[], &[], ScanLimits::default(), |path| {
        let mut evidence = fixture.evidence(path, BTreeMap::new());
        evidence.operation = Operation::InProgress;
        evidence.activity = Activity::Active;
        Some(evidence)
    });
    assert_eq!(rows[1].tier, Tier::Kept);
    for reason in [
        Reason::Unmerged,
        Reason::InProgress,
        Reason::Active,
        Reason::RecentChanges,
    ] {
        assert!(rows[1].reasons.contains(&reason), "{:?}", rows[1]);
    }

    let (_, rows, _) = collect(
        &fixture,
        &[],
        std::slice::from_ref(&fixture.linked),
        recent_fixture_limits(),
        |_| panic!("protected checkout must not query Git"),
    );
    assert!(rows[1].reasons.contains(&Reason::ProtectedPath));
    fixture.run(
        &fixture.main,
        &[
            "worktree",
            "lock",
            "--reason",
            "active fixture",
            fixture.linked.to_str().unwrap(),
        ],
    );
    let (_, rows, _) = collect(&fixture, &[], &[], recent_fixture_limits(), |path| {
        let mut evidence = fixture.evidence(path, BTreeMap::new());
        evidence.head = "0".repeat(40);
        Some(evidence)
    });
    assert_eq!(rows[1].tier, Tier::Kept);
    assert!(rows[1].reasons.contains(&Reason::Locked));
    assert!(rows[1].reasons.contains(&Reason::GitEvidenceMismatch));
}

#[test]
fn explicit_tool_roots_skip_links_and_report_unmatched_checkouts() {
    let fixture = Fixture::new();
    let tool_path = fixture.temp.path().join(".t3/worktrees");
    let grouping = tool_path.join("repo");
    let orphan = grouping.join("orphan");
    fs::create_dir_all(&orphan).unwrap();
    fs::write(orphan.join("orphan.txt"), "keep me").unwrap();
    let target = fixture.temp.path().join("precious");
    fs::create_dir(&target).unwrap();
    fs::write(
        target.join("sentinel"),
        "must never be sized through the link",
    )
    .unwrap();
    link_directory(&target, &orphan.join("inside-link"));
    link_directory(&target, &grouping.join("checkout-link"));
    link_directory(&target, &fixture.linked.join("junction"));
    let tool_roots = [ToolRoot {
        path: tool_path,
        tool: Tool::T3,
    }];
    let (outcome, rows, issues) =
        collect(&fixture, &tool_roots, &[], recent_fixture_limits(), |_| {
            None
        });
    assert_eq!(outcome, ScanOutcome::Complete);
    assert_eq!(issues, [FilesystemIssue::ReparsePoint]);
    assert_eq!(rows.len(), 3);
    assert!(rows[1].size.issues.contains(&FilesystemIssue::ReparsePoint));
    let report = &rows[2];
    assert_eq!(report.tool, Some(Tool::T3));
    assert_eq!(report.tier, Tier::Review);
    assert!(report.reasons.contains(&Reason::UnmatchedToolFolder));
    assert!(report.size.issues.contains(&FilesystemIssue::ReparsePoint));
    assert_eq!(report.size.logical_bytes, 7);
    assert!(target.join("sentinel").is_file());
}

#[test]
fn scan_bounds_and_cancellation_leave_no_eligible_partial_rows() {
    let fixture = Fixture::new();
    fs::create_dir(fixture.linked.join("node_modules")).unwrap();
    fs::write(fixture.linked.join("node_modules/file"), "data").unwrap();
    let (outcome, rows, _) = collect(
        &fixture,
        &[],
        &[],
        ScanLimits {
            max_entries: 3,
            ..recent_fixture_limits()
        },
        |_| None,
    );
    assert_eq!(outcome, ScanOutcome::EntryLimit);
    assert_eq!(rows[1].tier, Tier::Review);
    assert!(rows[1].size.issues.contains(&FilesystemIssue::Interrupted));
    let (outcome, rows, _) = collect(
        &fixture,
        &[],
        &[],
        ScanLimits {
            max_depth: 1,
            ..recent_fixture_limits()
        },
        |_| None,
    );
    assert_eq!(outcome, ScanOutcome::Complete);
    assert!(rows[1].size.issues.contains(&FilesystemIssue::DepthLimit));
    assert!(!rows[1].artifacts[0].eligible);
    let request = ScanRequest {
        registrations: &[],
        tool_roots: &[],
        protected_paths: &[],
    };
    assert_eq!(
        scan(
            request,
            ScanLimits::default(),
            || true,
            |_, _, _| unreachable!(),
            |_| unreachable!()
        ),
        ScanOutcome::Cancelled
    );
}

#[test]
fn worktree_list_rejects_missing_terminator() {
    let fixture = Fixture::new();
    let mut bytes = fixture.registration_bytes();
    bytes.pop();
    assert!(parse_registrations(&bytes).is_err());
}

#[test]
fn codex_checkout_is_review_only_and_missing_checkout_keeps_its_registration() {
    let fixture = Fixture::new();
    let root = fixture.temp.path().join(".codex/worktrees");
    let codex = root.join("a1b2/project");
    let missing = root.join("dead/project");
    fs::create_dir_all(codex.parent().unwrap()).unwrap();
    fs::create_dir_all(missing.parent().unwrap()).unwrap();
    fixture.run(
        &fixture.main,
        &["worktree", "add", "--detach", codex.to_str().unwrap()],
    );
    fixture.run(
        &fixture.main,
        &[
            "worktree",
            "add",
            "--detach",
            "--no-checkout",
            missing.to_str().unwrap(),
        ],
    );
    fs::remove_file(missing.join(".git")).unwrap();
    fs::remove_dir(&missing).unwrap();

    let tool_roots = [ToolRoot {
        path: root,
        tool: Tool::Codex,
    }];
    let (outcome, rows, issues) = collect(
        &fixture,
        &tool_roots,
        &[],
        recent_fixture_limits(),
        |path| Some(fixture.evidence(path, BTreeMap::new())),
    );
    assert_eq!(outcome, ScanOutcome::Complete);
    assert!(issues.is_empty());
    assert_eq!(rows.len(), 4);
    let active = rows
        .iter()
        .find(|row| row.path == fs::canonicalize(&codex).unwrap())
        .unwrap();
    assert_eq!(active.tool, Some(Tool::Codex));
    assert_eq!(active.tier, Tier::Review);
    assert!(active.reasons.contains(&Reason::ToolLifecycleUnverified));
    let stale = rows
        .iter()
        .find(|row| row.size.issues.contains(&FilesystemIssue::Missing))
        .unwrap();
    assert!(stale.registration.as_ref().unwrap().prunable);
    assert!(stale.reasons.contains(&Reason::PrunableRegistration));
}

#[cfg(windows)]
fn link_directory(target: &Path, link: &Path) {
    let output = Command::new("cmd.exe")
        .args(["/C", "mklink", "/J"])
        .arg(link.to_str().unwrap().replace('/', "\\"))
        .arg(target.to_str().unwrap().replace('/', "\\"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[cfg(unix)]
fn link_directory(target: &Path, link: &Path) {
    std::os::unix::fs::symlink(target, link).unwrap();
}
