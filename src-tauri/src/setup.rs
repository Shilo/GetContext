//! Create a repository in a folder, and publish one that has no remote to the
//! user's GitHub account through their `gh`. Publishing takes three steps:
//! create the empty repository, add it as `origin`, push the branch. Each one
//! is checked, so a failure says what exists by then and can be tried again.

use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Output;
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::Duration;

use getcontext_core::git::Git;
use getcontext_core::git::branches::Seen;
use getcontext_core::git::setup::{FolderKind, repository_name_problem, suggested_repository_name};
use getcontext_core::git::sync::Transfer;
use getcontext_core::git::write::HeadState;
use getcontext_core::repositories::CheckoutIdentity;
use getcontext_core::store::Root;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use super::actions::with_transfer;
use super::catalog::{self, Catalog, Repository, for_checkout, for_checkout_write, shown_path};
use super::history::is_host;
use super::live;
use super::next_step::{GH_READ_TIMEOUT, GH_WRITE_TIMEOUT, find_gh, gh_failure, push, run_gh};
use super::review::{blocking, string_error};

const INSTALL: &str =
    "Install GitHub CLI (gh) and sign in with “gh auth login” to publish a repository from here.";
const SIGN_IN: &str =
    "Sign in to GitHub CLI with “gh auth login” to publish a repository from here.";
/// GitHub's limit.
const MAX_DESCRIPTION: usize = 350;

#[tauri::command]
pub async fn folder_kind(app: AppHandle, path: String) -> Result<FolderKind, String> {
    blocking(move || {
        let git = app.state::<Catalog>().git().map_err(string_error)?;
        git.folder_kind(Path::new(&path)).map_err(string_error)
    })
    .await
}

#[derive(Serialize)]
pub struct Created {
    root: Root,
    repository: Repository,
}

#[tauri::command]
pub async fn create_repository(
    app: AppHandle,
    path: String,
    name: Option<String>,
) -> Result<Created, String> {
    blocking(move || {
        let git = app.state::<Catalog>().git().map_err(string_error)?;
        let folder = git
            .create_repository(Path::new(&path), name.as_deref())
            .map_err(string_error)?;
        let (root, repository) =
            catalog::register_clone(&app, &git, &folder).map_err(|reason| {
                format!(
                    "The repository was created in {}, but it could not be added to the list. Add that folder yourself.\n\n{reason}",
                    shown_path(&folder)
                )
            })?;
        live::refresh_plan(&app);
        Ok(Created { root, repository })
    })
    .await
}

/// Where a repository would be published.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PublishTarget {
    account: String,
    host: String,
    suggested_name: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Visibility {
    #[default]
    Private,
    Public,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Published {
    url: String,
}

struct Request {
    name: String,
    visibility: Visibility,
    description: String,
}

/// A repository this app created on GitHub whose branch is not there yet.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Remote {
    name: String,
    url: String,
    /// The address `origin` gets.
    address: String,
}

/// The account the user saw, by checkout, and what was created for a
/// repository, by its Git folder.
static SHOWN: LazyLock<Mutex<HashMap<String, (String, String)>>> = LazyLock::new(Mutex::default);
static CREATED: LazyLock<Mutex<HashMap<PathBuf, Remote>>> = LazyLock::new(Mutex::default);

fn held<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn gh_run(gh: &Path, cwd: &Path, args: &[&str], timeout: Duration) -> Result<Output, String> {
    let args: Vec<&OsStr> = args.iter().map(OsStr::new).collect();
    run_gh(gh, cwd, &args, None, timeout)
}

/// The account that `gh` uses, and its host.
fn account(gh: &Path, cwd: &Path) -> Result<(String, String), String> {
    #[derive(Deserialize)]
    struct User {
        login: String,
        html_url: String,
    }
    let output = gh_run(gh, cwd, &["api", "user"], GH_READ_TIMEOUT)?;
    // `gh` exits with 4 when it needs a sign-in.
    if output.status.code() == Some(4) {
        return Err(SIGN_IN.into());
    }
    if !output.status.success() {
        return Err(gh_failure(&output, "read your account"));
    }
    let unknown = "gh answered in a form the app doesn’t know.";
    let user: User = serde_json::from_slice(&output.stdout).map_err(|_| unknown)?;
    let host = user
        .html_url
        .strip_prefix("https://")
        .and_then(|rest| rest.split('/').next())
        .filter(|host| is_host(host))
        .ok_or(unknown)?;
    // The login goes into a command and an address.
    if user.login.is_empty()
        || user.login.starts_with('-')
        || !user
            .login
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        return Err(unknown.into());
    }
    Ok((user.login, host.to_owned()))
}

/// The main folder's name also in a linked worktree, whose own folder is
/// often named after a task.
fn suggested_name(checkout: &CheckoutIdentity) -> String {
    let main = checkout
        .common_dir
        .file_name()
        .filter(|name| *name == ".git")
        .and_then(|_| checkout.common_dir.parent())
        .unwrap_or(&checkout.root);
    suggested_repository_name(&main.file_name().unwrap_or_default().to_string_lossy())
}

#[tauri::command]
pub async fn publish_target(app: AppHandle, checkout_id: String) -> Result<PublishTarget, String> {
    blocking(move || {
        let checkout = for_checkout(&app, &checkout_id, |_, checkout| Ok(checkout.clone()))?;
        let gh = find_gh(std::env::var_os("PATH")).ok_or(INSTALL)?;
        let (account, host) = account(&gh, &checkout.root)?;
        held(&SHOWN).insert(checkout_id, (account.clone(), host.clone()));
        Ok(PublishTarget {
            account,
            host,
            suggested_name: suggested_name(&checkout),
        })
    })
    .await
}

#[tauri::command]
pub async fn publish_repository(
    app: AppHandle,
    checkout_id: String,
    seen: Seen,
    name: String,
    visibility: Option<Visibility>,
    description: Option<String>,
) -> Result<Published, String> {
    blocking(move || {
        let request = Request {
            name,
            visibility: visibility.unwrap_or_default(),
            description: description.unwrap_or_default().trim().to_owned(),
        };
        check_request(&request)?;
        for_checkout_write(&app, &checkout_id, |git, checkout| {
            let gh = find_gh(std::env::var_os("PATH")).ok_or(INSTALL)?;
            let shown = held(&SHOWN).get(&checkout_id).cloned();
            with_transfer(&checkout_id, None, |transfer| {
                publish(git, checkout, &gh, &seen, &request, shown, transfer)
            })
        })
    })
    .await
}

fn check_request(request: &Request) -> Result<(), String> {
    if let Some(problem) = repository_name_problem(&request.name) {
        return Err(problem.into());
    }
    if request.description.chars().any(char::is_control) {
        return Err("The description must be one line.".into());
    }
    if request.description.chars().count() > MAX_DESCRIPTION {
        return Err(format!(
            "The description is too long. GitHub allows {MAX_DESCRIPTION} characters."
        ));
    }
    Ok(())
}

fn publish(
    git: &Git,
    checkout: &CheckoutIdentity,
    gh: &Path,
    seen: &Seen,
    request: &Request,
    shown: Option<(String, String)>,
    transfer: &Transfer,
) -> Result<Published, String> {
    let root = &checkout.root;
    let state = git.seen_state(root, seen).map_err(string_error)?;
    let (Some(branch), HeadState::Branch { oid: head, .. }) = (&seen.branch, &state.head) else {
        return Err(match state.head {
            HeadState::Unborn { .. } => {
                "There is nothing to publish yet. Make the first commit, then try again."
            }
            _ => "No branch is checked out here. Switch to a branch, then try again.",
        }
        .into());
    };
    let earlier = held(&CREATED).get(&checkout.common_dir).cloned();
    let connected = git.has_remotes(root).map_err(string_error)?;
    if connected {
        let origin = git.origin_url(root).map_err(string_error)?;
        if earlier.as_ref().map(|remote| &remote.address) != origin.as_ref() || origin.is_none() {
            return Err("This repository already has a remote. Publish the branch instead.".into());
        }
    }
    let remote = match earlier {
        Some(remote) if remote.name != request.name => {
            return Err(format!(
                "{} was already created for this repository, but the branch is not there yet. Use the name {} to go on.",
                remote.url, remote.name
            ));
        }
        Some(remote) => remote,
        None => {
            let remote = create_remote(gh, root, request, shown)?;
            held(&CREATED).insert(checkout.common_dir.clone(), remote.clone());
            remote
        }
    };
    let halfway = |reason: String| {
        format!(
            "{} was created, but the branch was not pushed. Try again to push it.\n\n{reason}",
            remote.url
        )
    };
    if !connected {
        git.add_origin(&state, &remote.address)
            .map_err(|error| halfway(error.to_string()))?;
    }
    push(git, checkout, head, branch, true, transfer).map_err(halfway)?;
    held(&CREATED).remove(&checkout.common_dir);
    Ok(Published { url: remote.url })
}

fn create_remote(
    gh: &Path,
    cwd: &Path,
    request: &Request,
    shown: Option<(String, String)>,
) -> Result<Remote, String> {
    let now = account(gh, cwd)?;
    if shown.is_some_and(|shown| shown != now) {
        return Err(format!(
            "GitHub CLI now uses the account {} on {}. Nothing was published. Check the account, then try again.",
            now.0, now.1
        ));
    }
    let (account, host) = now;
    let name = &request.name;
    // gh's own choice between the two, which it makes by host.
    let protocol = gh_run(
        gh,
        cwd,
        &["config", "get", "git_protocol", "--host", &host],
        GH_READ_TIMEOUT,
    )?;
    let ssh = protocol.status.success() && protocol.stdout.trim_ascii() == b"ssh";
    let full = format!("{host}/{account}/{name}");
    let visibility = match request.visibility {
        Visibility::Private => "--private",
        Visibility::Public => "--public",
    };
    let mut args = vec!["repo", "create", &full, visibility];
    if !request.description.is_empty() {
        args.extend(["--description", &request.description]);
    }
    let output = gh_run(gh, cwd, &args, GH_WRITE_TIMEOUT).map_err(|reason| {
        format!(
            "{reason} The repository may exist by now. Look at https://{full} before you try again."
        )
    })?;
    if !output.status.success() {
        let taken = String::from_utf8_lossy(&output.stderr)
            .to_ascii_lowercase()
            .contains("name already exists");
        return Err(if taken {
            format!("{account} already has a repository named {name}. Choose another name.")
        } else {
            gh_failure(&output, "create the repository")
        });
    }
    Ok(Remote {
        name: name.clone(),
        url: format!("https://{full}"),
        address: if ssh {
            format!("git@{host}:{account}/{name}.git")
        } else {
            format!("https://{full}.git")
        },
    })
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::fs;
    use std::process::Command;

    /// A checkout with one commit, and a `gh` that only writes down what it
    /// was asked. Pushes to github.com end in a folder.
    struct Fixture {
        git: Git,
        temp: PathBuf,
        gh: PathBuf,
        checkout: CheckoutIdentity,
        seen: Seen,
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.temp);
        }
    }

    impl Fixture {
        fn new(name: &str) -> Self {
            let temp = std::env::temp_dir()
                .join(format!("getcontext-publish-{name}-{}", std::process::id()));
            let root = temp.join("My project");
            fs::create_dir_all(&root).unwrap();
            let git = Git::detect().unwrap();
            let gh = temp.join("gh.cmd");
            fs::write(
                &gh,
                "@echo off\r\n\
                 echo %*>>\"%~dp0calls.txt\"\r\n\
                 if \"%1\"==\"api\" type \"%~dp0user.json\" & exit /b 0\r\n\
                 if \"%1\"==\"config\" type \"%~dp0protocol.txt\" & exit /b 0\r\n\
                 if exist \"%~dp0taken\" echo GraphQL: Name already exists on this account (createRepository) 1>&2 & exit /b 1\r\n\
                 if exist \"%~dp0broken\" echo HTTP 500 1>&2 & exit /b 1\r\n\
                 echo https://github.com/tester/created\r\n",
            )
            .unwrap();
            fs::write(
                temp.join("user.json"),
                r#"{"login":"tester","html_url":"https://github.com/tester"}"#,
            )
            .unwrap();
            fs::write(temp.join("protocol.txt"), "https\n").unwrap();
            run(&git, &root, &["init", "--initial-branch=main"]);
            for (key, value) in [
                ("user.name", "Fixture"),
                ("user.email", "fixture@example.invalid"),
                ("commit.gpgsign", "false"),
            ] {
                run(&git, &root, &["config", key, value]);
            }
            let hosted = format!(
                "url.{}/.insteadOf",
                temp.join("hosted").to_string_lossy().replace('\\', "/")
            );
            for address in ["https://github.com/tester/", "git@github.com:tester/"] {
                run(&git, &root, &["config", "--add", &hosted, address]);
            }
            run(&git, &root, &["commit", "--allow-empty", "-m", "First"]);
            let state = git.checkout_state(&root).unwrap();
            let seen = Seen {
                head: state.head.oid().map(str::to_owned),
                branch: Some("main".into()),
            };
            Self {
                checkout: CheckoutIdentity {
                    root: state.root,
                    common_dir: state.common_dir,
                    git_dir: state.git_dir,
                    bare: false,
                },
                git,
                temp,
                gh,
                seen,
            }
        }

        fn run(&self, args: &[&str]) -> String {
            run(&self.git, &self.checkout.root, args)
        }

        /// The repository GitHub would have after `gh repo create`.
        fn host(&self, name: &str) -> PathBuf {
            let path = self.temp.join("hosted").join(format!("{name}.git"));
            fs::create_dir_all(&path).unwrap();
            run(&self.git, &path, &["init", "--bare"]);
            path
        }

        fn publish(&self, name: &str, visibility: Visibility) -> Result<Published, String> {
            let request = Request {
                name: name.into(),
                visibility,
                description: "A \"small\" test".into(),
            };
            check_request(&request).unwrap();
            publish(
                &self.git,
                &self.checkout,
                &self.gh,
                &self.seen,
                &request,
                Some(("tester".into(), "github.com".into())),
                &Transfer::default(),
            )
        }

        fn creations(&self) -> Vec<String> {
            fs::read_to_string(self.temp.join("calls.txt"))
                .unwrap_or_default()
                .lines()
                .filter(|line| line.starts_with("repo create"))
                .map(str::to_owned)
                .collect()
        }

        fn remotes(&self) -> String {
            self.run(&["remote"])
        }
    }

    fn run(git: &Git, cwd: &Path, args: &[&str]) -> String {
        let mut command = Command::new(git.executable());
        for (name, _) in std::env::vars_os() {
            if name.to_string_lossy().to_uppercase().starts_with("GIT_") {
                command.env_remove(name);
            }
        }
        let output = command.current_dir(cwd).args(args).output().unwrap();
        assert!(output.status.success(), "{args:?}: {output:?}");
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    }

    #[test]
    fn publishes_a_private_repository() {
        let fixture = Fixture::new("private");
        let hosted = fixture.host("app");
        let published = fixture.publish("app", Visibility::default()).unwrap();
        assert_eq!(published.url, "https://github.com/tester/app");
        let calls = fixture.creations();
        assert_eq!(calls.len(), 1);
        assert!(calls[0].starts_with("repo create github.com/tester/app --private --description"));
        assert_eq!(
            fixture.run(&["config", "remote.origin.url"]),
            "https://github.com/tester/app.git"
        );
        assert_eq!(
            fixture.run(&["rev-parse", "--abbrev-ref", "main@{upstream}"]),
            "origin/main"
        );
        assert_eq!(
            Some(run(&fixture.git, &hosted, &["rev-parse", "main"])),
            fixture.seen.head
        );
        // Now it has a remote, so there is nothing left to create.
        let again = fixture.publish("app", Visibility::Private).unwrap_err();
        assert!(again.contains("already has a remote"), "{again}");
        assert_eq!(fixture.creations().len(), 1);
    }

    #[test]
    fn a_failed_push_is_told_and_can_be_tried_again() {
        let fixture = Fixture::new("retry");
        fs::write(fixture.temp.join("protocol.txt"), "ssh\n").unwrap();
        let error = fixture.publish("app", Visibility::Public).unwrap_err();
        assert!(
            error.starts_with("https://github.com/tester/app was created, but the branch"),
            "{error}"
        );
        assert!(fixture.creations()[0].contains(" --public "));
        assert_eq!(
            fixture.run(&["config", "remote.origin.url"]),
            "git@github.com:tester/app.git"
        );
        let other = fixture.publish("other", Visibility::Public).unwrap_err();
        assert!(other.contains("Use the name app"), "{other}");

        let hosted = fixture.host("app");
        fixture.publish("app", Visibility::Public).unwrap();
        assert_eq!(fixture.creations().len(), 1);
        assert_eq!(
            Some(run(&fixture.git, &hosted, &["rev-parse", "main"])),
            fixture.seen.head
        );
    }

    #[test]
    fn nothing_changes_when_github_refuses() {
        let fixture = Fixture::new("refused");
        fs::write(fixture.temp.join("taken"), "").unwrap();
        let taken = fixture.publish("app", Visibility::Private).unwrap_err();
        assert!(taken.contains("already has a repository named app"));
        fs::remove_file(fixture.temp.join("taken")).unwrap();
        fs::write(fixture.temp.join("broken"), "").unwrap();
        let broken = fixture.publish("app", Visibility::Private).unwrap_err();
        assert_eq!(broken, "gh couldn’t create the repository: HTTP 500");
        assert_eq!(fixture.remotes(), "");
    }

    #[test]
    fn another_account_than_the_one_shown_gets_nothing() {
        let fixture = Fixture::new("account");
        fs::write(
            fixture.temp.join("user.json"),
            r#"{"login":"employer","html_url":"https://github.com/employer"}"#,
        )
        .unwrap();
        let error = fixture.publish("app", Visibility::Private).unwrap_err();
        assert!(error.contains("the account employer"), "{error}");
        assert!(fixture.creations().is_empty());
        assert_eq!(fixture.remotes(), "");
    }

    #[test]
    fn refuses_what_cannot_be_published_before_asking_github() {
        let mut fixture = Fixture::new("refusals");
        fixture.run(&[
            "remote",
            "add",
            "upstream",
            "https://github.com/other/app.git",
        ]);
        let remote = fixture.publish("app", Visibility::Private).unwrap_err();
        assert!(remote.contains("already has a remote"), "{remote}");
        fixture.run(&["remote", "remove", "upstream"]);

        fixture.run(&["commit", "--allow-empty", "-m", "Unseen"]);
        assert!(fixture.publish("app", Visibility::Private).is_err());

        fixture.run(&["checkout", "-q", "--orphan", "empty"]);
        fixture.seen = Seen {
            head: None,
            branch: Some("empty".into()),
        };
        let empty = fixture.publish("app", Visibility::Private).unwrap_err();
        assert!(empty.contains("first commit"), "{empty}");

        fixture.run(&["checkout", "-q", "--detach", "main"]);
        fixture.seen = Seen {
            head: Some(fixture.run(&["rev-parse", "HEAD"])),
            branch: None,
        };
        let detached = fixture.publish("app", Visibility::Private).unwrap_err();
        assert!(detached.contains("No branch"), "{detached}");
        assert!(fixture.creations().is_empty());
    }

    #[test]
    fn names_and_descriptions_are_checked() {
        let check = |name: &str, description: &str| {
            check_request(&Request {
                name: name.into(),
                visibility: Visibility::Private,
                description: description.into(),
            })
        };
        assert!(check("my.app_1-x", "Fine").is_ok());
        assert!(check("my app", "").is_err());
        assert!(check("app", "two\nlines").is_err());
        assert!(check("app", &"é".repeat(350)).is_ok());
        assert!(check("app", &"é".repeat(351)).is_err());
        assert_eq!(
            serde_json::from_str::<Visibility>("\"public\"").unwrap(),
            Visibility::Public
        );
    }

    #[test]
    fn suggests_the_name_of_the_main_folder() {
        let fixture = Fixture::new("suggest");
        assert_eq!(suggested_name(&fixture.checkout), "My-project");
        let linked = CheckoutIdentity {
            root: fixture.temp.join("t3-task"),
            ..fixture.checkout.clone()
        };
        assert_eq!(suggested_name(&linked), "My-project");
    }
}
