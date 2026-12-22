use getcontext_core::git::Git;
use getcontext_core::git::setup::SetupError;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use tempfile::TempDir;

struct Fixture {
    git: Git,
    _sandbox: TempDir,
    folder: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let sandbox = TempDir::new().unwrap();
        let folder = sandbox.path().join("new projéct");
        fs::create_dir(&folder).unwrap();
        Self {
            git: Git::detect().unwrap(),
            _sandbox: sandbox,
            folder,
        }
    }

    fn run(&self, cwd: &Path, args: &[&str]) -> String {
        let mut command = Command::new(self.git.executable());
        for (key, _) in std::env::vars_os() {
            if key.to_string_lossy().to_uppercase().starts_with("GIT_") {
                command.env_remove(key);
            }
        }
        let output = command.current_dir(cwd).args(args).output().unwrap();
        assert!(
            output.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    }

    fn create(&self, folder: &Path, name: Option<&str>) -> PathBuf {
        self.git.create_repository(folder, name).unwrap()
    }

    fn refusal(&self, folder: &Path, name: Option<&str>) -> String {
        match self.git.create_repository(folder, name) {
            Err(SetupError::Refused(message)) => {
                assert!(!message.contains(r"\\?\"), "{message}");
                message
            }
            other => panic!("expected a refusal, got {other:?}"),
        }
    }
}

#[test]
fn creates_a_repository_in_an_empty_folder() {
    let fixture = Fixture::new();
    let kind = fixture.git.folder_kind(&fixture.folder).unwrap();
    assert!(kind.empty && !kind.repository);
    assert_eq!((kind.inside, kind.problem), (None, None));

    let created = fixture.create(&fixture.folder, None);
    let chosen = fixture.run(
        &created,
        &["config", "--default=main", "init.defaultBranch"],
    );
    assert_eq!(
        fixture.run(&created, &["symbolic-ref", "--short", "HEAD"]),
        chosen
    );

    let kind = fixture.git.folder_kind(&fixture.folder).unwrap();
    assert!(kind.repository && !kind.empty);
    assert_eq!(kind.inside, None);
    assert!(kind.problem.is_some());
}

#[test]
fn files_in_the_folder_stay_and_show_up_as_new() {
    let fixture = Fixture::new();
    fs::write(fixture.folder.join("work.txt"), "mine").unwrap();
    assert!(!fixture.git.folder_kind(&fixture.folder).unwrap().empty);
    let created = fixture.create(&fixture.folder, None);
    assert_eq!(fs::read(created.join("work.txt")).unwrap(), b"mine");
    assert_eq!(
        fixture.run(&created, &["status", "--porcelain"]),
        "?? work.txt"
    );
}

#[test]
fn creates_a_named_folder_but_never_reuses_one() {
    let fixture = Fixture::new();
    let created = fixture.create(&fixture.folder, Some("app"));
    assert!(created.ends_with("app"));
    assert!(created.join(".git").is_dir());

    fs::create_dir(fixture.folder.join("taken")).unwrap();
    assert!(
        fixture
            .refusal(&fixture.folder, Some("taken"))
            .contains("already exists")
    );
    for bad in ["", "..", "a/b", r"a\b", "nul", "x.", ".git", "a:b"] {
        fixture.refusal(&fixture.folder, Some(bad));
    }
    assert_eq!(fs::read_dir(&fixture.folder).unwrap().count(), 2);
}

#[test]
fn a_folder_inside_a_repository_is_refused() {
    let fixture = Fixture::new();
    fixture.create(&fixture.folder, None);
    assert!(
        fixture
            .refusal(&fixture.folder, None)
            .contains("already is a repository")
    );
    let nested = fixture.folder.join("src");
    fs::create_dir(&nested).unwrap();
    let message = fixture.refusal(&nested, None);
    assert!(message.contains("inside the repository"), "{message}");
    assert!(message.contains("new projéct"), "{message}");
    fixture.refusal(&nested, Some("app"));
    fixture.refusal(&fixture.folder.join(".git"), None);
    assert!(!nested.join(".git").exists());

    let kind = fixture.git.folder_kind(&nested).unwrap();
    assert!(!kind.repository && kind.empty);
    assert!(kind.inside.unwrap().ends_with("new projéct"));
}

#[test]
fn folders_that_cannot_hold_a_repository_are_refused() {
    let fixture = Fixture::new();
    let file = fixture.folder.join("file.txt");
    fs::write(&file, "x").unwrap();
    for wrong in [
        file.as_path(),
        &fixture.folder.join("missing"),
        Path::new("relative"),
        Path::new(""),
    ] {
        fixture.refusal(wrong, None);
        assert!(fixture.git.folder_kind(wrong).is_err());
    }
    let drive = fixture.folder.ancestors().last().unwrap();
    assert!(fixture.refusal(drive, None).contains("whole drive"));

    // A broken repository may hold work, so nothing is created over it.
    let broken = fixture.folder.join("broken");
    fs::create_dir(&broken).unwrap();
    fs::write(broken.join(".git"), "gitdir: nowhere").unwrap();
    assert!(fixture.refusal(&broken, None).contains(".git"));
    assert_eq!(fs::read(broken.join(".git")).unwrap(), b"gitdir: nowhere");
}

#[test]
fn origin_is_added_once() {
    let fixture = Fixture::new();
    let root = fixture.create(&fixture.folder, None);
    let state = fixture.git.checkout_state(&root).unwrap();
    assert!(!fixture.git.has_remotes(&root).unwrap());
    let url = "https://github.com/owner/repo.git";
    fixture.git.add_origin(&state, url).unwrap();
    assert_eq!(fixture.git.origin_url(&root).unwrap().as_deref(), Some(url));
    assert!(fixture.git.add_origin(&state, "https://other").is_err());
    assert_eq!(fixture.git.origin_url(&root).unwrap().as_deref(), Some(url));
}
