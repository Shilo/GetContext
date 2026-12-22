//! Pull requests through the user's `gh`: which repository they belong to,
//! which one belongs to a branch, and opening one, also from a fork.
//!
//! `gh` decides on its own which remote it means, and it can't ask without a
//! terminal, so for a fork it would pick the fork. The app therefore reads
//! the repository first and names it in every command after that (`-R`).

use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Output;
use std::sync::{LazyLock, Mutex};

use getcontext_core::git::sync::{HostedRepository, Hosting};
use serde::{Deserialize, Serialize};

use super::next_step::{
    GH_READ_TIMEOUT, GH_WRITE_TIMEOUT, GhPullRequest, PR_FIELDS, PullRequest, PullRequestState,
    gh_failure, parse_pull_request, run_gh,
};

pub const INSTALL: &str =
    "Install GitHub CLI (gh) and sign in with “gh auth login” to open pull requests from here.";
const SIGN_IN: &str = "Sign in to GitHub CLI with “gh auth login” to open pull requests from here.";
const NO_GITHUB: &str = "None of this repository’s remotes is on GitHub, so there is nowhere to open a pull request. Push the branch instead.";
/// The longest link Windows hands to a browser is 2083 characters.
const MAX_LINK: usize = 2000;

/// Why `gh` gave no answer.
#[derive(Debug, PartialEq, Eq)]
pub enum Trouble {
    SignedOut,
    /// No remote points to a GitHub host.
    NoGitHub,
    Failed(String),
}

impl Trouble {
    pub fn text(self) -> String {
        match self {
            Self::SignedOut => SIGN_IN.into(),
            Self::NoGitHub => NO_GITHUB.into(),
            Self::Failed(reason) => reason,
        }
    }
}

/// The repository pull requests go to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    host: String,
    owner: String,
    name: String,
}

impl Target {
    /// `gh`'s `[HOST/]OWNER/REPO`.
    fn selector(&self) -> String {
        format!("{}/{}/{}", self.host, self.owner, self.name)
    }

    fn is(&self, repository: &HostedRepository) -> bool {
        // The host can be an SSH alias, so only the repository's name counts.
        self.owner.eq_ignore_ascii_case(&repository.owner)
            && self.name.eq_ignore_ascii_case(&repository.name)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GhRepository {
    name: String,
    owner: GhOwner,
    url: String,
    #[serde(default)]
    is_fork: bool,
    #[serde(default)]
    parent: Option<GhParent>,
    #[serde(default)]
    is_in_organization: bool,
}

#[derive(Deserialize)]
struct GhOwner {
    #[serde(default)]
    login: String,
}

#[derive(Deserialize)]
struct GhParent {
    name: String,
    owner: GhOwner,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GhListed {
    #[serde(flatten)]
    pull_request: GhPullRequest,
    #[serde(default)]
    is_cross_repository: bool,
    #[serde(default)]
    head_repository_owner: Option<GhOwner>,
}

/// One `gh` in one checkout.
pub struct Gh<'a> {
    pub path: &'a Path,
    pub cwd: &'a Path,
    pub hosting: &'a Hosting,
}

/// What the remotes said, and the repository `gh` named for them.
type Known = (Hosting, Target);
/// Where each checkout's pull requests go, so opening a checkout again asks
/// GitHub once. Different remotes ask again, and so does opening a request.
static TARGETS: LazyLock<Mutex<HashMap<PathBuf, Known>>> = LazyLock::new(Mutex::default);

impl Gh<'_> {
    /// Runs one command. `gh` exits with 4 when it needs a sign-in, so no
    /// separate `gh auth status` is asked first: that one fails when any of
    /// several accounts has a problem.
    fn run(
        &self,
        args: &[&str],
        input: Option<&[u8]>,
        timeout: std::time::Duration,
        doing: &str,
    ) -> Result<Vec<u8>, Trouble> {
        let args: Vec<&OsStr> = args.iter().map(OsStr::new).collect();
        let output = run_gh(self.path, self.cwd, &args, input, timeout).map_err(Trouble::Failed)?;
        if output.status.success() {
            return Ok(output.stdout);
        }
        Err(self.trouble(&output, doing))
    }

    fn trouble(&self, output: &Output, doing: &str) -> Trouble {
        let text = String::from_utf8_lossy(&output.stderr).to_ascii_lowercase();
        let unknown_host = text.contains("point to a known github host")
            || text.contains("no git remotes found")
            || text.contains("could not find any host configurations");
        let signed_out = output.status.code() == Some(4) || text.contains("http 401");
        if !unknown_host && !signed_out {
            Trouble::Failed(gh_failure(output, doing))
        } else if self
            .hosting
            .remotes
            .iter()
            .any(HostedRepository::looks_like_github)
        {
            Trouble::SignedOut
        } else {
            Trouble::NoGitHub
        }
    }

    fn view_repository(&self, repository: Option<&str>) -> Result<GhRepository, Trouble> {
        let mut args = vec!["repo", "view"];
        args.extend(repository);
        args.extend(["--json", "name,owner,url,isFork,parent,isInOrganization"]);
        let stdout = self.run(&args, None, GH_READ_TIMEOUT, "read this repository")?;
        serde_json::from_slice(&stdout).map_err(|_| {
            Trouble::Failed(
                "gh answered in a form the app doesn’t know. Update GitHub CLI and try again."
                    .into(),
            )
        })
    }

    /// Asks GitHub which repository this is, and where its pull requests go:
    /// the one the user's fork came from, unless they picked another with
    /// `gh repo set-default`. With an `upstream` remote `gh` already names that
    /// one, which can be a fork of yet another project.
    fn read_target(&self) -> Result<(Target, GhRepository), Trouble> {
        if self.hosting.remotes.is_empty() {
            return Err(Trouble::NoGitHub);
        }
        let found = self.view_repository(None)?;
        let host = found
            .url
            .strip_prefix("https://")
            .and_then(|rest| rest.split('/').next())
            .unwrap_or("github.com")
            .to_owned();
        let pushed_to = self.hosting.push.as_ref().is_none_or(|push| {
            push.owner.eq_ignore_ascii_case(&found.owner.login)
                && push.name.eq_ignore_ascii_case(&found.name)
        });
        let (owner, name) = match &found.parent {
            Some(parent) if found.is_fork && pushed_to && !self.hosting.chosen => {
                (parent.owner.login.clone(), parent.name.clone())
            }
            _ => (found.owner.login.clone(), found.name.clone()),
        };
        let target = Target { host, owner, name };
        TARGETS
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .insert(self.cwd.to_owned(), (self.hosting.clone(), target.clone()));
        Ok((target, found))
    }

    fn target(&self) -> Result<Target, Trouble> {
        let known = TARGETS
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .get(self.cwd)
            .filter(|(hosting, _)| hosting == self.hosting)
            .map(|(_, target)| target.clone());
        match known {
            Some(target) => Ok(target),
            None => Ok(self.read_target()?.0),
        }
    }

    /// The branch's pull request. `gh pr view <branch>` finds only one opened
    /// from the same repository, so the list is read, with closed ones.
    fn find(&self, branch: &str, head: Option<&str>) -> Result<Option<PullRequest>, Trouble> {
        let repository = self.target()?.selector();
        let fields = format!("{PR_FIELDS},isCrossRepository,headRepositoryOwner");
        let stdout = self.run(
            &[
                "pr",
                "list",
                "-R",
                &repository,
                "--head",
                branch,
                "--state",
                "all",
                "--limit",
                "20",
                "--json",
                &fields,
            ],
            None,
            GH_READ_TIMEOUT,
            "read the pull request",
        )?;
        let listed: Vec<GhListed> = serde_json::from_slice(&stdout).map_err(|_| {
            Trouble::Failed(
                "gh answered in a form the app doesn’t know. Update GitHub CLI and try again."
                    .into(),
            )
        })?;
        Ok(pick(listed, self.hosting.push.as_ref(), head))
    }

    /// One pull request by its number, as it is on GitHub now.
    pub fn read(&self, number: u64) -> Result<PullRequest, Trouble> {
        let repository = self.target()?.selector();
        self.view(&["pr", "view", &number.to_string(), "-R", &repository])
    }

    fn view(&self, selector: &[&str]) -> Result<PullRequest, Trouble> {
        let mut args = selector.to_vec();
        args.extend(["--json", PR_FIELDS]);
        let stdout = self.run(&args, None, GH_READ_TIMEOUT, "read the pull request")?;
        parse_pull_request(&stdout).map_err(Trouble::Failed)
    }

    pub fn edit(&self, number: u64, title: &str, body: &str) -> Result<PullRequest, Trouble> {
        let repository = self.target()?.selector();
        self.run(
            &[
                "pr",
                "edit",
                &number.to_string(),
                "-R",
                &repository,
                "--title",
                title.trim(),
                "--body-file",
                "-",
            ],
            Some(body.as_bytes()),
            GH_WRITE_TIMEOUT,
            "change the pull request",
        )?;
        self.read(number)
    }

    pub fn open_in_browser(&self, number: u64) -> Result<(), Trouble> {
        let repository = self.target()?.selector();
        self.run(
            &[
                "pr",
                "view",
                &number.to_string(),
                "-R",
                &repository,
                "--web",
            ],
            None,
            GH_READ_TIMEOUT,
            "open the pull request",
        )
        .map(|_| ())
    }

    /// Opens a pull request for a branch, pushing it with `push` once GitHub
    /// has answered which repository it goes to.
    pub fn create(
        &self,
        new: &NewPullRequest<'_>,
        push: impl FnOnce() -> Result<(), String>,
        browse: impl FnOnce(&str) -> Result<(), String>,
    ) -> Result<Created, String> {
        let (target, found) = self.read_target().map_err(Trouble::text)?;
        let fork = self.hosting.push.as_ref().filter(|push| !target.is(push));
        let by_organization = match fork {
            None => false,
            Some(fork) if found.owner.login.eq_ignore_ascii_case(&fork.owner) => {
                found.is_in_organization
            }
            Some(fork) => {
                let name = format!("{}/{}/{}", target.host, fork.owner, fork.name);
                let head = self.view_repository(Some(&name)).map_err(Trouble::text)?;
                head.is_in_organization
            }
        };
        push()?;
        let head = match fork {
            Some(fork) => format!("{}:{}", fork.owner, new.branch),
            None => new.branch.to_owned(),
        };
        if by_organization {
            // `gh pr create --head` takes a person's fork, not an
            // organization's (its own help says so). GitHub's page does both.
            let (link, complete) = compare_link(&target, &head, new);
            browse(&link).map_err(|reason| format!("The branch was pushed. {reason}"))?;
            return Ok(Created::InBrowser { complete });
        }
        let repository = target.selector();
        let mut args = vec![
            "pr",
            "create",
            "-R",
            &repository,
            "--head",
            &head,
            "--base",
            new.base,
            "--title",
            new.title.trim(),
            "--body-file",
            "-",
        ];
        if new.draft {
            args.push("--draft");
        }
        let stdout = self
            .run(
                &args,
                Some(new.body.as_bytes()),
                GH_WRITE_TIMEOUT,
                "open the pull request",
            )
            .map_err(|trouble| format!("The branch was pushed. {}", trouble.text()))?;
        let text = String::from_utf8_lossy(&stdout);
        let url = text
            .lines()
            .map(str::trim)
            .rfind(|line| line.starts_with("https://"))
            .ok_or("The branch was pushed, but gh didn’t say which pull request it opened. Refresh to see it.")?;
        self.view(&["pr", "view", url])
            .map(Created::Opened)
            .map_err(|_| {
                format!("The pull request was opened at {url}, but gh couldn’t read it back. Refresh to see it.")
            })
    }
}

pub struct NewPullRequest<'a> {
    pub branch: &'a str,
    pub base: &'a str,
    pub title: &'a str,
    pub body: &'a str,
    pub draft: bool,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(untagged)]
pub enum Created {
    Opened(PullRequest),
    /// The branch was pushed and GitHub's page to open the pull request is in
    /// the browser. `complete` when the title and description are filled in.
    #[serde(rename_all = "camelCase")]
    InBrowser {
        complete: bool,
    },
}

pub fn state(
    gh: Option<&Path>,
    cwd: &Path,
    branch: Option<&str>,
    head: Option<&str>,
    hosting: &Hosting,
) -> PullRequestState {
    let Some(path) = gh else {
        let on_github = hosting
            .remotes
            .iter()
            .any(HostedRepository::looks_like_github);
        return if on_github {
            PullRequestState::Missing
        } else {
            PullRequestState::NoGitHub
        };
    };
    let gh = Gh { path, cwd, hosting };
    let found = match branch {
        Some(branch) => gh.find(branch, head),
        None => gh.target().map(|_| None),
    };
    match found {
        Ok(pull_request) => PullRequestState::Ready { pull_request },
        Err(Trouble::SignedOut) => PullRequestState::SignedOut,
        Err(Trouble::NoGitHub) => PullRequestState::NoGitHub,
        Err(Trouble::Failed(reason)) => PullRequestState::Unavailable { reason },
    }
}

/// The pull request this branch belongs to. Forks reuse branch names, so one
/// counts only when it comes from the repository the branch is pushed to or
/// ends at this very commit. An open one wins, then the same commit, then
/// the newest.
fn pick(
    listed: Vec<GhListed>,
    push: Option<&HostedRepository>,
    head: Option<&str>,
) -> Option<PullRequest> {
    listed
        .into_iter()
        .filter_map(|item| {
            let owner = item
                .head_repository_owner
                .as_ref()
                .map(|owner| &owner.login);
            let ours = match (push, owner) {
                (Some(push), Some(owner)) => push.owner.eq_ignore_ascii_case(owner),
                _ => !item.is_cross_repository,
            };
            let found = PullRequest::from(item.pull_request);
            let same_commit = head.is_some() && found.head.as_deref() == head;
            (ours || same_commit).then_some((same_commit, found))
        })
        .max_by_key(|(same_commit, found)| (found.state == "OPEN", *same_commit, found.number))
        .map(|(_, found)| found)
}

/// GitHub's page for opening a pull request from `head`, with the text
/// filled in when the link stays short enough to open. Not complete means the
/// description was left out.
fn compare_link(target: &Target, head: &str, new: &NewPullRequest<'_>) -> (String, bool) {
    let base = format!(
        "https://{}/{}/{}/compare/{}...{}?expand=1&title={}",
        target.host,
        target.owner,
        target.name,
        encoded(new.base),
        // The colon between the owner and the branch stays readable to GitHub.
        encoded(head).replacen("%3A", ":", 1),
        encoded(new.title.trim()),
    );
    let full = format!("{base}&body={}", encoded(new.body));
    if full.len() <= MAX_LINK {
        (full, true)
    } else {
        (base, false)
    }
}

/// Everything but unreserved characters and `/`, so no part can end the link
/// or add an argument.
fn encoded(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                (byte as char).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// A folder with a fake `gh` that logs its arguments and answers from
    /// files. Nothing here ever reaches the real gh.
    struct Fake(PathBuf);

    impl Fake {
        fn new() -> Self {
            static COUNT: AtomicU32 = AtomicU32::new(0);
            let folder = std::env::temp_dir().join(format!(
                "getcontext-gh-{}-{}",
                std::process::id(),
                COUNT.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&folder).unwrap();
            // `<first>-<second>.out`, `.err` and `.code` hold the answer.
            std::fs::write(
                folder.join("gh.cmd"),
                "@echo off\r\nset d=%~dp0\r\necho %*>>\"%d%log.txt\"\r\necho gh_repo=%GH_REPO% %GIT_CONFIG_KEY_0%=%GIT_CONFIG_VALUE_0%>>\"%d%env.txt\"\r\nset k=%1-%2\r\nif exist \"%d%%k%.err\" type \"%d%%k%.err\" 1>&2\r\nif exist \"%d%%k%.out\" type \"%d%%k%.out\"\r\nif exist \"%d%%k%.code\" for /f %%c in (%d%%k%.code) do exit /b %%c\r\nexit /b 0\r\n",
            )
            .unwrap();
            Self(folder)
        }

        fn answer(&self, command: &str, stdout: &str) -> &Self {
            std::fs::write(self.0.join(format!("{command}.out")), stdout).unwrap();
            self
        }

        fn fail(&self, command: &str, code: u32, stderr: &str) -> &Self {
            std::fs::write(self.0.join(format!("{command}.err")), stderr).unwrap();
            std::fs::write(self.0.join(format!("{command}.code")), code.to_string()).unwrap();
            self
        }

        fn log(&self) -> String {
            std::fs::read_to_string(self.0.join("log.txt")).unwrap_or_default()
        }

        fn state(&self, branch: &str, head: &str, hosting: &Hosting) -> serde_json::Value {
            let gh = self.0.join("gh.cmd");
            serde_json::to_value(state(Some(&gh), &self.0, Some(branch), Some(head), hosting))
                .unwrap()
        }
    }

    impl Drop for Fake {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn hosting(remotes: &[&str]) -> Hosting {
        let remotes: Vec<_> = remotes
            .iter()
            .filter_map(|url| HostedRepository::from_url(url))
            .collect();
        Hosting {
            push: remotes.first().cloned(),
            remotes,
            chosen: false,
        }
    }

    const SHOP: &str = r#"{"name":"shop","owner":{"login":"octo"},"url":"https://github.com/octo/shop","isFork":false,"parent":null,"isInOrganization":true}"#;

    fn fork(owner: &str, organization: bool) -> String {
        format!(
            r#"{{"name":"shop","owner":{{"login":"{owner}"}},"url":"https://github.com/{owner}/shop","isFork":true,"parent":{{"name":"shop","owner":{{"login":"octo"}}}},"isInOrganization":{organization}}}"#
        )
    }

    fn listed(number: u32, state: &str, owner: &str, head: &str) -> String {
        format!(
            r#"{{"number":{number},"title":"T{number}","url":"https://github.com/octo/shop/pull/{number}","state":"{state}","headRefOid":"{head}","isCrossRepository":{},"headRepositoryOwner":{{"login":"{owner}"}}}}"#,
            owner != "octo"
        )
    }

    #[test]
    fn a_repository_without_github_never_offers_a_pull_request() {
        let gitlab = hosting(&["https://gitlab.com/octo/shop.git"]);
        assert!(matches!(
            state(None, Path::new("."), Some("feat"), None, &gitlab),
            PullRequestState::NoGitHub
        ));
        assert!(matches!(
            state(
                None,
                Path::new("."),
                Some("feat"),
                None,
                &hosting(&["git@github.com:octo/shop.git"])
            ),
            PullRequestState::Missing
        ));
        // Without any web remote gh isn't even asked.
        let fake = Fake::new();
        assert_eq!(fake.state("feat", "a", &hosting(&[]))["gh"], "noGitHub");
        assert_eq!(fake.log(), "");
        for (code, text) in [
            (
                1,
                "none of the git remotes configured for this repository point to a known GitHub host. To tell gh about a new GitHub host, please use `gh auth login`",
            ),
            (
                4,
                "To get started with GitHub CLI, please run:  gh auth login",
            ),
        ] {
            let fake = Fake::new();
            fake.fail("repo-view", code, text);
            assert_eq!(fake.state("feat", "a", &gitlab)["gh"], "noGitHub", "{text}");
            // The same answers for a remote on GitHub mean a missing sign-in.
            let github = hosting(&["https://github.com/octo/shop"]);
            assert_eq!(
                fake.state("feat", "a", &github)["gh"],
                "signedOut",
                "{text}"
            );
        }
    }

    #[test]
    fn other_failures_keep_their_reason() {
        let fake = Fake::new();
        fake.fail(
            "repo-view",
            1,
            "error connecting to api.github.com\ncheck your internet connection",
        );
        let state = fake.state("feat", "a", &hosting(&["https://github.com/octo/shop"]));
        assert_eq!(state["gh"], "unavailable");
        assert_eq!(
            state["reason"],
            "gh couldn’t read this repository: error connecting to api.github.com"
        );
        assert!(!fake.log().contains("auth status"));
    }

    #[test]
    fn picks_the_open_pull_request_of_this_branch_not_a_strangers() {
        let fake = Fake::new();
        fake.answer("repo-view", SHOP);
        let github = hosting(&["https://github.com/octo/shop"]);
        let list = |items: &[String]| {
            fake.answer("pr-list", &format!("[{}]", items.join(",")));
            fake.state("feat", "aaa", &github)["pullRequest"]["number"].clone()
        };
        assert_eq!(list(&[]), serde_json::Value::Null);
        assert_eq!(
            list(&[listed(9, "OPEN", "stranger", "bbb")]),
            serde_json::Value::Null
        );
        assert_eq!(
            list(&[
                listed(9, "OPEN", "stranger", "bbb"),
                listed(7, "MERGED", "octo", "aaa"),
                listed(5, "OPEN", "octo", "ccc"),
            ]),
            5
        );
        // No open one: the commit decides, then the newest.
        assert_eq!(
            list(&[
                listed(8, "CLOSED", "octo", "ccc"),
                listed(7, "MERGED", "octo", "aaa"),
            ]),
            7
        );
        // Checked out from someone's fork: the same commit is enough.
        assert_eq!(list(&[listed(9, "OPEN", "stranger", "aaa")]), 9);
        let log = fake.log();
        assert!(log.contains("pr list -R github.com/octo/shop --head feat --state all"));
        assert_eq!(
            log.matches("repo view").count(),
            1,
            "the repository is read once"
        );
        let env = std::fs::read_to_string(fake.0.join("env.txt")).unwrap();
        assert!(
            env.lines()
                .all(|line| line.trim() == "gh_repo= core.fsmonitor=false")
        );
    }

    fn new_pull_request<'a>(body: &'a str, draft: bool) -> NewPullRequest<'a> {
        NewPullRequest {
            branch: "feat",
            base: "main",
            title: " Add it ",
            body,
            draft,
        }
    }

    /// Runs `create` and returns its answer, whether it pushed after gh read
    /// the repository, and the link it opened.
    fn create(
        fake: &Fake,
        hosting: &Hosting,
        new: &NewPullRequest<'_>,
    ) -> (Result<Created, String>, bool, Option<String>) {
        let path = fake.0.join("gh.cmd");
        let gh = Gh {
            path: &path,
            cwd: &fake.0,
            hosting,
        };
        let pushed = RefCell::new(false);
        let link = RefCell::new(None);
        let created = gh.create(
            new,
            || {
                assert!(fake.log().contains("repo view") && !fake.log().contains("pr create"));
                *pushed.borrow_mut() = true;
                Ok(())
            },
            |url| {
                *link.borrow_mut() = Some(url.to_owned());
                Ok(())
            },
        );
        (created, pushed.into_inner(), link.into_inner())
    }

    #[test]
    fn nothing_is_pushed_before_github_has_read_the_repository() {
        let fake = Fake::new();
        fake.fail("repo-view", 1, "HTTP 404: Not Found");
        let github = hosting(&["https://github.com/octo/shop"]);
        let (created, pushed, _) = create(&fake, &github, &new_pull_request("", false));
        assert_eq!(
            created.unwrap_err(),
            "gh couldn’t read this repository: HTTP 404: Not Found"
        );
        assert!(!pushed);
    }

    #[test]
    fn opens_from_the_same_repository_and_from_a_persons_fork() {
        for (remote, repository, head) in [
            (
                "https://github.com/octo/shop",
                SHOP.to_owned(),
                "--head feat ",
            ),
            (
                "git@github.com:me/shop.git",
                fork("me", false),
                "--head me:feat ",
            ),
        ] {
            let fake = Fake::new();
            fake.answer("repo-view", &repository)
                .answer("pr-create", "https://github.com/octo/shop/pull/12\n")
                .answer("pr-view", &listed(12, "OPEN", "me", "a"));
            let (created, pushed, link) =
                create(&fake, &hosting(&[remote]), &new_pull_request("Body", true));
            assert!(matches!(created, Ok(Created::Opened(found)) if found.number == 12));
            assert!(pushed && link.is_none());
            let log = fake.log();
            assert!(log.contains("pr create -R github.com/octo/shop "), "{log}");
            assert!(log.contains(head) && log.contains("--draft"), "{log}");
        }
    }

    #[test]
    fn a_fork_owned_by_an_organization_continues_in_the_browser() {
        let fake = Fake::new();
        fake.answer("repo-view", &fork("acme", true));
        let github = hosting(&["https://github.com/acme/shop"]);
        let (created, pushed, link) =
            create(&fake, &github, &new_pull_request("Why & how, 100%", false));
        assert_eq!(created, Ok(Created::InBrowser { complete: true }));
        assert!(pushed && !fake.log().contains("pr create"));
        assert_eq!(
            link.unwrap(),
            "https://github.com/octo/shop/compare/main...acme:feat?expand=1&title=Add%20it&body=Why%20%26%20how%2C%20100%25"
        );
        let long = "x".repeat(3000);
        let (created, _, link) = create(&fake, &github, &new_pull_request(&long, false));
        assert_eq!(created, Ok(Created::InBrowser { complete: false }));
        assert!(link.unwrap().ends_with("&title=Add%20it"));
    }

    #[test]
    fn a_fork_the_user_picked_with_gh_stays_the_target() {
        let fake = Fake::new();
        fake.answer("repo-view", &fork("me", false))
            .answer("pr-list", "[]");
        let mut github = hosting(&["https://github.com/me/shop"]);
        assert_eq!(fake.state("feat", "a", &github)["gh"], "ready");
        assert!(fake.log().contains("-R github.com/octo/shop"));
        github.chosen = true;
        assert_eq!(fake.state("feat", "a", &github)["gh"], "ready");
        assert!(fake.log().contains("-R github.com/me/shop"));
    }

    #[test]
    fn a_project_that_is_a_fork_itself_stays_the_target_of_its_forks() {
        // With an `upstream` remote, the real gh names that one, not `origin`.
        let fake = Fake::new();
        fake.answer("repo-view", &fork("acme", false))
            .answer("pr-list", "[]")
            .answer("pr-create", "https://github.com/acme/shop/pull/12\n")
            .answer("pr-view", &listed(12, "OPEN", "me", "a"));
        let github = hosting(&["https://github.com/me/shop", "https://github.com/acme/shop"]);
        assert_eq!(fake.state("feat", "a", &github)["gh"], "ready");
        let (created, _, _) = create(&fake, &github, &new_pull_request("", false));
        assert!(matches!(created, Ok(Created::Opened(_))));
        let log = fake.log();
        assert!(log.contains("pr list -R github.com/acme/shop"), "{log}");
        assert!(
            log.contains("pr create -R github.com/acme/shop --head me:feat"),
            "{log}"
        );
    }
}
