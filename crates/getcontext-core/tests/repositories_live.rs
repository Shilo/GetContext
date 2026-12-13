use std::collections::HashSet;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use getcontext_core::repositories::{
    AgentTool, RepositoryError, ToolSignatures, inspect, read_submodules,
};
use tempfile::{TempDir, tempdir};

struct Fixture {
    _temp: TempDir,
    root: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let temp = tempdir().unwrap();
        let root = fs::canonicalize(temp.path()).unwrap();
        Self { _temp: temp, root }
    }

    fn command(&self, cwd: &Path) -> Command {
        assert!(fs::canonicalize(cwd).unwrap().starts_with(&self.root));
        let mut command = Command::new("git");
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
            .stdin(Stdio::null())
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", self.root.join("unused-gitconfig"))
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_OPTIONAL_LOCKS", "0")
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
                "user.name=Fixture",
                "-c",
                "user.email=fixture@example.invalid",
                "-c",
                "commit.gpgsign=false",
            ]);
        command
    }

    fn read(&self, cwd: &Path, args: &[&OsStr]) -> Result<Vec<u8>, String> {
        let output = self.command(cwd).args(args).output().unwrap();
        if output.status.success() {
            Ok(output.stdout)
        } else {
            Err(String::from_utf8_lossy(&output.stderr).into_owned())
        }
    }

    fn git(&self, cwd: &Path, args: &[&str]) -> Vec<u8> {
        self.read(cwd, &args.iter().map(OsStr::new).collect::<Vec<_>>())
            .unwrap()
    }

    fn init(&self, path: &Path) {
        fs::create_dir_all(path).unwrap();
        self.git(
            path,
            &["init", "-q", "--template=", "--initial-branch=main"],
        );
        self.git(path, &["commit", "-qm", "seed", "--allow-empty"]);
    }

    fn worktree(&self, main: &Path, path: &Path, branch: Option<&str>) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut args = vec!["worktree", "add", "-q"];
        match branch {
            Some(branch) => args.extend(["-b", branch]),
            None => args.push("--detach"),
        }
        args.extend([git_path(path), "HEAD"]);
        self.git(main, &args);
    }
}

// Test fixture directories are ordinary local drive paths. Git for Windows
// accepts a verbatim cwd, but worktree add expects ordinary path arguments.
fn git_path(path: &Path) -> &str {
    let path = path.to_str().unwrap();
    #[cfg(windows)]
    let path = path.strip_prefix(r"\\?\").unwrap_or(path);
    path
}

#[test]
fn linked_and_main_discovery_share_identity_but_keep_the_exact_selected_root() {
    let fixture = Fixture::new();
    let main = fixture.root.join("source-répo");
    let claude = main.join(".claude/worktrees/山");
    let codex_root = fixture.root.join("custom-codex-home/worktrees");
    let codex = codex_root.join("a123/répo with spaces");
    let t3 = fixture.root.join("home/.t3/worktrees/répo/t3-a123-b456");
    let missing = fixture.root.join("old worktree");
    fixture.init(&main);
    fixture.worktree(&main, &claude, Some("claude/session"));
    fixture.worktree(&main, &codex, None);
    fixture.worktree(&main, &t3, Some("t3/session"));
    fixture.worktree(&main, &missing, Some("retired"));
    fixture.git(
        &main,
        &[
            "worktree",
            "lock",
            "--reason",
            "agent running",
            git_path(&claude),
        ],
    );
    fs::rename(&missing, fixture.root.join("moved worktree")).unwrap();

    let read = |path: &Path, args: &[&OsStr]| fixture.read(path, args);
    let from_main = inspect(&main, read).unwrap();
    let from_linked = inspect(&codex, read).unwrap();
    assert_eq!(
        from_main.selected.common_dir,
        from_linked.selected.common_dir
    );
    assert_eq!(from_linked.selected.root, fs::canonicalize(&codex).unwrap());
    assert_eq!(from_main.worktrees, from_linked.worktrees);
    let with_duplicate_records = inspect(&codex, |path, args| {
        let mut output = read(path, args)?;
        if args.first() == Some(&OsStr::new("worktree")) {
            output.extend_from_within(..);
        }
        Ok::<_, String>(output)
    })
    .unwrap();
    assert_eq!(with_duplicate_records, from_linked);
    let worktrees = &from_linked.worktrees;
    assert_eq!(worktrees.len(), 5);
    assert_eq!(
        worktrees
            .iter()
            .map(|tree| &tree.path)
            .collect::<HashSet<_>>()
            .len(),
        5
    );
    assert!(worktrees[0].is_main);
    assert_eq!(worktrees[0].path, fs::canonicalize(&main).unwrap());
    let tools = ToolSignatures {
        worktree_roots: vec![(codex_root, AgentTool::Codex)],
        ..ToolSignatures::default()
    };
    let codex_tree = worktrees
        .iter()
        .find(|tree| tree.path == from_linked.selected.root)
        .unwrap();
    assert!(codex_tree.detached && codex_tree.branch.is_none());
    assert_eq!(tools.label(codex_tree), Some(AgentTool::Codex));
    let locked = worktrees.iter().find(|tree| tree.locked).unwrap();
    assert_eq!(locked.lock_reason.as_deref(), Some("agent running"));
    assert_eq!(tools.label(locked), Some(AgentTool::Claude));
    assert!(from_main.resolve_checkout(&locked.path, read).is_ok());
    let t3_tree = worktrees
        .iter()
        .find(|tree| tree.branch.as_deref() == Some("t3/session"))
        .unwrap();
    assert_eq!(tools.label(t3_tree), Some(AgentTool::T3Code));
    let prunable = worktrees.iter().find(|tree| tree.prunable).unwrap();
    assert!(prunable.prune_reason.is_some());
    assert!(matches!(
        from_linked.resolve_checkout(&prunable.path, read),
        Err(RepositoryError::UnavailableCheckout)
    ));

    #[cfg(windows)]
    {
        let alias = main.with_file_name("SOURCE-RÉPO");
        let from_alias = inspect(&alias, read).unwrap();
        assert_eq!(from_alias, from_main);
    }
    #[cfg(unix)]
    {
        let alias = fixture.root.join("alias");
        std::os::unix::fs::symlink(&main, &alias).unwrap();
        assert_eq!(inspect(&alias, read).unwrap(), from_main);
    }
}

#[test]
fn status_resolution_rejects_unknown_paths_and_replaced_checkouts() {
    let fixture = Fixture::new();
    let main = fixture.root.join("main");
    let linked = main.join("linked");
    let unknown = fixture.root.join("unknown");
    fixture.init(&main);
    fixture.worktree(&main, &linked, None);
    fixture.init(&unknown);
    let read = |path: &Path, args: &[&OsStr]| fixture.read(path, args);
    let repo = inspect(&main, read).unwrap();
    fs::write(linked.join("linked-only.txt"), "linked\n").unwrap();
    let checkout = repo.resolve_checkout(&linked, read).unwrap();
    let status = fixture.git(&checkout.root, &["status", "--porcelain=v1", "-z"]);
    assert_eq!(status, b"?? linked-only.txt\0");
    assert!(matches!(
        repo.resolve_checkout(&unknown, |_, _| -> Result<Vec<u8>, String> {
            panic!("unknown checkout must be rejected before invoking Git")
        }),
        Err(RepositoryError::UnknownCheckout)
    ));
    assert!(matches!(
        inspect(&main.join(".git/objects"), read),
        Err(RepositoryError::NotCheckoutRoot)
    ));

    fs::rename(&linked, fixture.root.join("relocated")).unwrap();
    #[cfg(windows)]
    {
        let link = Command::new("cmd")
            .args(["/C", "mklink", "/J", git_path(&linked), git_path(&main)])
            .output()
            .unwrap();
        assert!(link.status.success(), "{link:?}");
        assert!(matches!(
            repo.resolve_checkout(&linked, read),
            Err(RepositoryError::RepositoryChanged)
        ));
        fs::remove_dir(&linked).unwrap();
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&main, &linked).unwrap();
        assert!(matches!(
            repo.resolve_checkout(&linked, read),
            Err(RepositoryError::RepositoryChanged)
        ));
        fs::remove_file(&linked).unwrap();
    }
    fs::create_dir(&linked).unwrap();
    assert!(matches!(
        inspect(&linked, read),
        Err(RepositoryError::NotCheckoutRoot)
    ));
    assert!(matches!(
        repo.resolve_checkout(&linked, read),
        Err(RepositoryError::NotCheckoutRoot)
    ));
    fixture.init(&linked);
    assert!(matches!(
        repo.resolve_checkout(&linked, read),
        Err(RepositoryError::RepositoryChanged)
    ));
    assert_ne!(
        inspect(&linked, read).unwrap().selected.common_dir,
        repo.selected.common_dir
    );
}

#[test]
fn locked_worktree_without_its_marker_keeps_its_registration_but_is_unavailable() {
    let fixture = Fixture::new();
    let main = fixture.root.join("main");
    let linked = fixture.root.join("linked");
    fixture.init(&main);
    fixture.worktree(&main, &linked, Some("agent"));
    fixture.git(&main, &["worktree", "lock", git_path(&linked)]);
    let read = |path: &Path, args: &[&OsStr]| fixture.read(path, args);
    let original = inspect(&main, read).unwrap();
    let tree = &original.worktrees[1];
    assert!(tree.available());

    fs::remove_file(linked.join(".git")).unwrap();
    let next = inspect(&main, read).unwrap();
    let missing = &next.worktrees[1];
    assert_eq!(missing.path, tree.path);
    assert_eq!(missing.git_dir, tree.git_dir);
    assert!(missing.locked && !missing.prunable && !missing.available());
    assert!(matches!(
        next.resolve_checkout(&missing.path, read),
        Err(RepositoryError::UnavailableCheckout)
    ));
}

#[test]
fn separate_git_dir_and_swapped_worktree_marker_require_exact_admin_identity() {
    let fixture = Fixture::new();
    let main = fixture.root.join("main");
    let admin = fixture.root.join("administrative-dir");
    let first = fixture.root.join("first");
    let second = fixture.root.join("second");
    fs::create_dir(&main).unwrap();
    fixture.git(
        &main,
        &[
            "init",
            "-q",
            "--template=",
            "-b",
            "main",
            "--separate-git-dir",
            git_path(&admin),
        ],
    );
    fixture.git(&main, &["commit", "-qm", "seed", "--allow-empty"]);
    fixture.worktree(&main, &first, None);
    fixture.worktree(&main, &second, None);
    let read = |path: &Path, args: &[&OsStr]| fixture.read(path, args);

    let from_main = inspect(&main, read).unwrap();
    assert_eq!(from_main.worktrees[0].path, main);
    assert!(from_main.worktrees[0].available());
    let linked = inspect(&first, read).unwrap();
    let main_record = &linked.worktrees[0];
    if main_record.path != main {
        assert_eq!(main_record.path, admin);
        assert!(!main_record.available());
    }
    assert!(linked.resolve_checkout(&first, read).is_ok());
    fs::copy(second.join(".git"), first.join(".git")).unwrap();
    assert!(matches!(
        linked.resolve_checkout(&first, read),
        Err(RepositoryError::RepositoryChanged)
    ));
}

#[test]
fn reads_live_gitmodules_without_following_includes_or_opening_declared_paths() {
    let fixture = Fixture::new();
    let repo = fixture.root.join("repo");
    let dependency = fixture.root.join("dependency");
    fixture.init(&repo);
    fixture.init(&dependency);
    let read = |path: &Path, args: &[&OsStr]| fixture.read(path, args);
    let identity = inspect(&repo, read).unwrap().selected;
    assert!(read_submodules(&identity, read).unwrap().is_empty());
    fixture.git(
        &repo,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            "--name",
            "actual-module",
            git_path(&dependency),
            "deps/actual",
        ],
    );
    let actual = read_submodules(&identity, read).unwrap();
    assert_eq!(actual[0].name, "actual-module");
    let module_path = repo.join(&actual[0].path);
    let module_repo = inspect(&module_path, read).unwrap_or_else(|error| {
        panic!(
            "{error} ({})",
            String::from_utf8_lossy(
                &fixture.git(&module_path, &["worktree", "list", "--porcelain"])
            )
        )
    });
    assert_ne!(module_repo.selected.common_dir, identity.common_dir);
    fs::write(
        repo.join("extra"),
        "[submodule \"extra\"]\npath = never-visible\n",
    )
    .unwrap();
    fs::write(
        repo.join(".gitmodules"),
        concat!(
            "[include]\npath = extra\n",
            "[SUBMODULE \"Game.Engine\"]\nPATH = \"deps/世界 with spaces\"\n",
            "url = https://example.invalid/fixture\n",
            "[submodule \"inactive\"]\nurl = ../inactive\n",
        ),
    )
    .unwrap();
    let modules = read_submodules(&identity, read).unwrap();
    assert_eq!(modules.len(), 1);
    assert_eq!(modules[0].name, "Game.Engine");
    assert_eq!(modules[0].path, Path::new("deps/世界 with spaces"));
    assert!(!repo.join(&modules[0].path).exists());
}

#[test]
fn bare_and_unborn_inventory_and_safe_directory_failure() {
    let fixture = Fixture::new();
    let bare = fixture.root.join("bare.git");
    let unborn = fixture.root.join("unborn");
    for path in [&bare, &unborn] {
        fs::create_dir(path).unwrap();
    }
    fixture.git(&bare, &["init", "-q", "--template=", "--bare"]);
    fixture.git(
        &unborn,
        &["init", "-q", "--template=", "--initial-branch=main"],
    );
    let read = |path: &Path, args: &[&OsStr]| fixture.read(path, args);
    let inventory = inspect(&bare, read).unwrap();
    assert!(inventory.selected.bare && inventory.worktrees[0].bare);
    assert!(matches!(
        inventory.resolve_checkout(&bare, read),
        Err(RepositoryError::UnavailableCheckout)
    ));
    assert!(
        read_submodules(&inventory.selected, read)
            .unwrap()
            .is_empty()
    );

    let inventory = inspect(&unborn, read).unwrap();
    assert_eq!(
        inventory.worktrees[0].head.as_deref(),
        Some("0000000000000000000000000000000000000000")
    );
    let untrusted = |path: &Path, args: &[&OsStr]| {
        let output = fixture
            .command(path)
            .env("GIT_TEST_ASSUME_DIFFERENT_OWNER", "1")
            .args(args)
            .output()
            .unwrap();
        assert!(!output.status.success());
        Err(String::from_utf8_lossy(&output.stderr).into_owned())
    };
    assert!(
        matches!(inspect(&unborn, untrusted), Err(RepositoryError::Git(err)) if err.contains("dubious ownership"))
    );
    assert!(
        matches!(inventory.resolve_checkout(&unborn, untrusted), Err(RepositoryError::Git(err)) if err.contains("dubious ownership"))
    );
}
