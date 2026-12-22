//! Links to a repository's website, built from its remote's address.
//!
//! Only addresses whose website is certain get one. An SSH host can be an
//! alias from `~/.ssh/config`, which says nothing about the website, so an
//! unknown host has no link. User names, passwords and tokens in a remote's
//! address never reach a link.

use super::Git;
use super::branches::lossy;
use super::review::ReviewError;
use super::write::{HeadState, WriteError, git_line, git_lines};
use serde::{Deserialize, Serialize};
use std::ffi::OsStr;
use std::fmt;
use std::path::Path;
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Host {
    /// github.com and GitHub Enterprise.
    GitHub,
    GitLab,
    Bitbucket,
    AzureDevOps,
}

/// One repository on a hosting site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Website {
    host: Host,
    /// The repository's page, percent-encoded and without a trailing slash.
    page: String,
}

/// The remote whose website stands for a checkout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebRemote {
    pub remote: String,
    pub site: Website,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WebLinks {
    pub repository: Option<String>,
    /// Null when the current branch is not on the remote under its own name.
    pub branch: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WebTarget {
    Repository,
    Branch,
    Commit { oid: String },
    File { path: String, line: Option<u32> },
}

/// Why there is no link. `Display` is the finished sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WebError {
    Write(WriteError),
    Review(ReviewError),
    Refused(&'static str),
}

impl fmt::Display for WebError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Write(error) => error.fmt(f),
            Self::Review(error) => error.fmt(f),
            Self::Refused(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for WebError {}

impl From<WriteError> for WebError {
    fn from(error: WriteError) -> Self {
        Self::Write(error)
    }
}

impl From<ReviewError> for WebError {
    fn from(error: ReviewError) -> Self {
        Self::Review(error)
    }
}

type Result<T> = std::result::Result<T, WebError>;

impl Website {
    /// Reads a remote's address: https, ssh, git, or `git@host:owner/repo`.
    /// `gh_hosts` are the GitHub hosts besides github.com.
    pub fn parse(address: &str, gh_hosts: &[String]) -> Option<Self> {
        if address
            .chars()
            .any(|ch| ch.is_control() || ch.is_whitespace())
        {
            return None;
        }
        let (scheme, authority, path) = match address.split_once("://") {
            Some((scheme, rest)) => {
                let (authority, path) = rest.split_once('/')?;
                (scheme.to_ascii_lowercase(), authority, path)
            }
            None => {
                // A drive letter or a slash first makes it a local path.
                let (authority, path) = address.split_once(':')?;
                if authority.contains(['/', '\\'])
                    || (authority.len() == 1 && !address.contains('@'))
                {
                    return None;
                }
                ("ssh".into(), authority, path)
            }
        };
        let server = authority
            .rsplit_once('@')
            .map_or(authority, |(_, server)| server);
        let (name, port) = match server.split_once(':') {
            Some((name, port)) => (name, Some(port.parse::<u16>().ok()?)),
            None => (server, None),
        };
        let name = name.to_ascii_lowercase();
        if !is_host(&name) {
            return None;
        }
        // Only a web address says which port and protocol the website has.
        let (protocol, port) = match scheme.as_str() {
            "https" => ("https", port.filter(|port| *port != 443)),
            "http" => ("http", port.filter(|port| *port != 80)),
            "ssh" | "git+ssh" | "ssh+git" | "git" => ("https", None),
            _ => return None,
        };
        let path = path.split(['?', '#']).next().unwrap_or_default();
        let mut parts = path
            .split('/')
            .filter(|part| !part.is_empty())
            .map(decoded)
            .collect::<Option<Vec<String>>>()?;
        if parts.iter().any(|part| {
            part == "."
                || part == ".."
                || part.contains(['/', '\\'])
                || part.contains(char::is_control)
        }) {
            return None;
        }
        if let Some(last) = parts.last_mut()
            && let Some(short) = last.strip_suffix(".git")
        {
            *last = short.to_owned();
        }
        if parts.iter().any(String::is_empty) {
            return None;
        }

        let azure = |parts: &[String], origin: String| {
            let at = parts.iter().position(|part| part == "_git")?;
            (at > 0 && at + 2 == parts.len()).then(|| Self {
                host: Host::AzureDevOps,
                page: format!("{origin}/{}", encoded_path(parts)),
            })
        };
        match name.as_str() {
            "ssh.dev.azure.com" | "vs-ssh.visualstudio.com" => {
                let [version, organization, project, repository] = parts.as_slice() else {
                    return None;
                };
                let parts = [organization, project, "_git", repository].map(ToOwned::to_owned);
                return if version == "v3" {
                    azure(&parts, "https://dev.azure.com".into())
                } else {
                    None
                };
            }
            "dev.azure.com" => return azure(&parts, "https://dev.azure.com".into()),
            _ if name.ends_with(".visualstudio.com") => {
                return azure(&parts, format!("https://{name}"));
            }
            _ => {}
        }
        // The hosts' own names for SSH over port 443.
        let name = match name.as_str() {
            "ssh.github.com" | "www.github.com" => "github.com",
            "altssh.gitlab.com" => "gitlab.com",
            "altssh.bitbucket.org" => "bitbucket.org",
            name => name,
        };
        let host = match name {
            "github.com" => Host::GitHub,
            "gitlab.com" => Host::GitLab,
            "bitbucket.org" => Host::Bitbucket,
            _ if gh_hosts.iter().any(|host| host.eq_ignore_ascii_case(name)) => Host::GitHub,
            // The usual name of a company's own server. "gitlab" alone or
            // "gitlab.com-work" is an SSH alias.
            _ if name.starts_with("gitlab.") && is_public(name) => Host::GitLab,
            _ => return None,
        };
        let fits = match host {
            Host::GitLab => parts.len() >= 2,
            _ => parts.len() == 2,
        };
        let known = matches!(name, "github.com" | "gitlab.com" | "bitbucket.org");
        let origin = match port {
            Some(port) if !known => format!("{protocol}://{name}:{port}"),
            _ if known => format!("https://{name}"),
            _ => format!("{protocol}://{name}"),
        };
        fits.then(|| Self {
            host,
            page: format!("{origin}/{}", encoded_path(&parts)),
        })
    }

    pub fn repository(&self) -> String {
        self.page.clone()
    }

    pub fn branch(&self, name: &str) -> String {
        let page = &self.page;
        match self.host {
            Host::GitHub => format!("{page}/tree/{}", encoded(name, true)),
            Host::GitLab => format!("{page}/-/tree/{}", encoded(name, true)),
            Host::Bitbucket => format!("{page}/branch/{}", encoded(name, true)),
            Host::AzureDevOps => format!("{page}?version=GB{}", encoded(name, false)),
        }
    }

    pub fn commit(&self, oid: &str) -> String {
        let page = &self.page;
        match self.host {
            Host::GitHub | Host::AzureDevOps => format!("{page}/commit/{oid}"),
            Host::GitLab => format!("{page}/-/commit/{oid}"),
            Host::Bitbucket => format!("{page}/commits/{oid}"),
        }
    }

    /// The file as `oid` has it, so the line stays the right one.
    pub fn file(&self, oid: &str, path: &str, line: Option<u32>) -> String {
        let page = &self.page;
        let line = line.filter(|line| *line > 0);
        let shown = encoded(path, true);
        if self.host == Host::AzureDevOps {
            let lines = line.map_or(String::new(), |line| {
                format!(
                    "&line={line}&lineEnd={}&lineStartColumn=1&lineEndColumn=1&lineStyle=plain",
                    line.saturating_add(1)
                )
            });
            return format!(
                "{page}?path={}&version=GC{oid}{lines}",
                encoded(&format!("/{path}"), false)
            );
        }
        let anchor = match (self.host, line) {
            (_, None) => String::new(),
            (Host::Bitbucket, Some(line)) => format!("#lines-{line}"),
            // A rendered document has no lines to jump to.
            (_, Some(line)) if is_rendered(path) => format!("?plain=1#L{line}"),
            (_, Some(line)) => format!("#L{line}"),
        };
        match self.host {
            Host::GitLab => format!("{page}/-/blob/{oid}/{shown}{anchor}"),
            Host::Bitbucket => format!("{page}/src/{oid}/{shown}{anchor}"),
            _ => format!("{page}/blob/{oid}/{shown}{anchor}"),
        }
    }
}

impl Git {
    /// The remote the current branch is pushed to, else `origin`, else the
    /// only one. None when its website is not known.
    pub fn web_remote(&self, cwd: &Path, gh_hosts: &[String]) -> Result<Option<WebRemote>> {
        let config = self.remote_config(cwd)?;
        let branch = self.write_query(cwd, ["symbolic-ref", "-q", "HEAD"], Instant::now())?;
        let branch = branch.as_deref().map(git_line).unwrap_or_default();
        let branch = branch.strip_prefix(b"refs/heads/").unwrap_or(branch);
        let remotes = config.remotes();
        let Some(remote) = config
            .push_remote(branch)
            .or_else(|| config.followed_remote(branch))
            .filter(|remote| remotes.contains(remote))
            .or_else(|| config.default_remote().ok())
        else {
            return Ok(None);
        };
        let remote = lossy(remote);
        // `get-url` applies `insteadOf`, so a short address is a whole one here.
        let address =
            self.write_query(cwd, ["remote", "get-url", "--", &remote], Instant::now())?;
        let address = address.as_deref().and_then(|urls| git_lines(urls).next());
        Ok(address
            .and_then(|address| Website::parse(std::str::from_utf8(address).ok()?, gh_hosts))
            .map(|site| WebRemote { remote, site }))
    }

    pub fn web_links(&self, cwd: &Path, gh_hosts: &[String]) -> Result<WebLinks> {
        let Some(WebRemote { remote, site }) = self.web_remote(cwd, gh_hosts)? else {
            return Ok(WebLinks {
                repository: None,
                branch: None,
            });
        };
        let branch = self.branch_on(cwd, &remote)?;
        Ok(WebLinks {
            repository: Some(site.repository()),
            branch: branch.map(|(name, _)| site.branch(&name)),
        })
    }

    /// The address of one thing on the remote's website.
    pub fn web_url(&self, cwd: &Path, target: &WebTarget, gh_hosts: &[String]) -> Result<String> {
        let Some(WebRemote { remote, site }) = self.web_remote(cwd, gh_hosts)? else {
            return Err(WebError::Refused(
                "The app does not know the website of this repository's remote. It opens GitHub, GitLab, Bitbucket and Azure DevOps.",
            ));
        };
        match target {
            WebTarget::Repository => Ok(site.repository()),
            WebTarget::Branch => match self.branch_on(cwd, &remote)? {
                Some((name, _)) => Ok(site.branch(&name)),
                None => Err(WebError::Refused(
                    "This branch is not on the remote yet. Publish it first.",
                )),
            },
            WebTarget::Commit { oid } => {
                let commit = self
                    .resolve_review_ref(cwd, oid.as_bytes())?
                    .ok_or(ReviewError::MissingRevision)?;
                if self.on_remote(cwd, &commit, Some(&remote))? != Some(true) {
                    return Err(WebError::Refused(
                        "This commit is not on the remote yet. Push it first.",
                    ));
                }
                Ok(site.commit(&commit))
            }
            WebTarget::File { path, line } => {
                let head = match self.checkout_state(cwd)?.head {
                    HeadState::Branch { oid, .. } | HeadState::Detached { oid } => oid,
                    HeadState::Unborn { .. } => return Err(WriteError::UnbornBranch.into()),
                };
                let commit = if self.on_remote(cwd, &head, Some(&remote))? == Some(true) {
                    head
                } else {
                    let Some((_, oid)) = self.branch_on(cwd, &remote)? else {
                        return Err(WebError::Refused(
                            "This branch is not on the remote yet. Publish it first.",
                        ));
                    };
                    oid
                };
                let object = format!("{commit}:{path}");
                let there = !path.is_empty()
                    && self
                        .write_query(
                            cwd,
                            ["rev-parse", "--verify", "-q", "--end-of-options", &object],
                            Instant::now(),
                        )?
                        .is_some();
                if !there {
                    return Err(WebError::Refused(
                        "This file is not on the remote yet. Commit and push it first.",
                    ));
                }
                Ok(site.file(&commit, path, *line))
            }
        }
    }

    /// The current branch's name and commit on `remote`, under the same name.
    /// The app publishes branches only that way, and a link to another one,
    /// such as the base branch, would show something else.
    fn branch_on(&self, cwd: &Path, remote: &str) -> Result<Option<(String, String)>> {
        let query = |args: [&OsStr; 5]| self.write_query(cwd, args, Instant::now());
        let head = self.write_query(cwd, ["symbolic-ref", "-q", "HEAD"], Instant::now())?;
        let Some(head) = head else { return Ok(None) };
        let Some(name) = std::str::from_utf8(git_line(&head))
            .ok()
            .and_then(|head| head.strip_prefix("refs/heads/"))
        else {
            return Ok(None);
        };
        let tracking = format!("refs/remotes/{remote}/{name}^{{commit}}");
        let oid = query([
            "rev-parse".as_ref(),
            "--verify".as_ref(),
            "-q".as_ref(),
            "--end-of-options".as_ref(),
            tracking.as_ref(),
        ])?;
        Ok(oid.map(|oid| (name.to_owned(), lossy(git_line(&oid)))))
    }
}

fn is_host(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with(['-', '.'])
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_'))
}

/// Ends in what can be a top-level domain.
fn is_public(name: &str) -> bool {
    name.rsplit('.').next().is_some_and(|last| {
        last.len() > 1
            && (last.starts_with("xn--") || last.bytes().all(|b| b.is_ascii_alphabetic()))
    })
}

fn is_rendered(path: &str) -> bool {
    let extension = path.rsplit_once('.').map_or("", |(_, extension)| extension);
    [
        "md", "markdown", "mdown", "mkd", "mkdn", "rst", "adoc", "asciidoc", "org", "textile",
        "rdoc", "ipynb", "csv", "tsv", "svg",
    ]
    .iter()
    .any(|known| extension.eq_ignore_ascii_case(known))
}

/// Percent-encodes everything but unreserved characters.
fn encoded(text: &str, keep_slashes: bool) -> String {
    let mut shown = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric()
            || matches!(byte, b'-' | b'.' | b'_' | b'~')
            || (keep_slashes && byte == b'/')
        {
            shown.push(byte as char);
        } else {
            shown.push_str(&format!("%{byte:02X}"));
        }
    }
    shown
}

fn encoded_path(parts: &[String]) -> String {
    parts
        .iter()
        .map(|part| encoded(part, false))
        .collect::<Vec<_>>()
        .join("/")
}

/// None when the text is not valid percent-encoding of UTF-8.
fn decoded(part: &str) -> Option<String> {
    let bytes = part.as_bytes();
    let mut plain = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' {
            let digits = std::str::from_utf8(bytes.get(at + 1..at + 3)?).ok()?;
            if digits.starts_with('+') {
                return None;
            }
            plain.push(u8::from_str_radix(digits, 16).ok()?);
            at += 3;
        } else {
            plain.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8(plain).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const OID: &str = "0123456789012345678901234567890123456789";

    fn page(address: &str) -> Option<String> {
        Website::parse(address, &["git.corp.example".into()]).map(|site| site.repository())
    }

    #[test]
    fn finds_the_website_of_every_form_of_address() {
        for (address, expected) in [
            ("https://github.com/o/r.git", "https://github.com/o/r"),
            ("https://github.com/o/r/", "https://github.com/o/r"),
            (
                "https://me:ghp_secret@github.com/o/r.git",
                "https://github.com/o/r",
            ),
            ("http://github.com:80/o/r", "https://github.com/o/r"),
            ("git://github.com/o/r.git", "https://github.com/o/r"),
            ("git@github.com:o/r.git", "https://github.com/o/r"),
            ("github.com:o/r", "https://github.com/o/r"),
            ("git@GitHub.com:/o/r.git", "https://github.com/o/r"),
            ("ssh://git@github.com/o/r.git", "https://github.com/o/r"),
            (
                "ssh://git@ssh.github.com:443/o/r.git",
                "https://github.com/o/r",
            ),
            (
                "ssh://git@git.corp.example:2222/o/r.git",
                "https://git.corp.example/o/r",
            ),
            (
                "https://git.corp.example:8443/o/r.git",
                "https://git.corp.example:8443/o/r",
            ),
            (
                "https://gitlab.com/group/sub/r.git",
                "https://gitlab.com/group/sub/r",
            ),
            (
                "git@gitlab.corp.example:group/r.git",
                "https://gitlab.corp.example/group/r",
            ),
            (
                "http://gitlab.corp.example:8080/g/r",
                "http://gitlab.corp.example:8080/g/r",
            ),
            (
                "https://user@bitbucket.org/team/r.git",
                "https://bitbucket.org/team/r",
            ),
            (
                "https://org@dev.azure.com/org/My%20Project/_git/My%20Repo",
                "https://dev.azure.com/org/My%20Project/_git/My%20Repo",
            ),
            (
                "git@ssh.dev.azure.com:v3/org/My%20Project/repo",
                "https://dev.azure.com/org/My%20Project/_git/repo",
            ),
            (
                "https://org.visualstudio.com/DefaultCollection/project/_git/repo",
                "https://org.visualstudio.com/DefaultCollection/project/_git/repo",
            ),
            ("https://github.com/o/r%23x", "https://github.com/o/r%23x"),
        ] {
            assert_eq!(page(address).as_deref(), Some(expected), "{address}");
        }
        for unknown in [
            "",
            "github.com",
            "C:/work/github.com/r.git",
            "C:\\work\\r.git",
            "/srv/git/r.git",
            "../github.com:o/r",
            "file:///C:/work/r.git",
            "https://example.com/o/r.git",
            "https://github.com/o",
            "https://github.com/o/r/extra",
            "https://github.com/o/..",
            "https://github.com/o/%2e%2e",
            "https://github.com/o/a%2Fb",
            "https://github.com/o/%zz",
            "https://github.com.evil.example/o/r",
            "https://github.com@evil.example/o/r",
            "javascript://github.com/o/r",
            // Names from ~/.ssh/config.
            "git@github-work:o/r.git",
            "git@github.com-work:o/r.git",
            "git@gitlab:o/r.git",
            "git@gitlab.com-work:o/r.git",
            "git@work:o/r.git",
            "https://dev.azure.com/org/project/repo",
        ] {
            assert_eq!(page(unknown), None, "{unknown}");
        }
    }

    #[test]
    fn encodes_names_and_marks_lines_as_each_host_expects() {
        let site = |address| Website::parse(address, &[]).unwrap();
        let hub = site("https://github.com/o/r");
        let lab = site("https://gitlab.com/g/r");
        let bucket = site("https://bitbucket.org/t/r");
        let azure = site("https://dev.azure.com/o/p/_git/r");
        let branch = "feat/ü #1?";
        let shown = "feat/%C3%BC%20%231%3F";
        assert_eq!(
            hub.branch(branch),
            format!("https://github.com/o/r/tree/{shown}")
        );
        assert_eq!(
            lab.branch(branch),
            format!("https://gitlab.com/g/r/-/tree/{shown}")
        );
        assert_eq!(
            bucket.branch(branch),
            format!("https://bitbucket.org/t/r/branch/{shown}")
        );
        assert_eq!(
            azure.branch("a/b&c"),
            "https://dev.azure.com/o/p/_git/r?version=GBa%2Fb%26c"
        );
        assert_eq!(
            hub.commit(OID),
            format!("https://github.com/o/r/commit/{OID}")
        );
        assert_eq!(
            lab.commit(OID),
            format!("https://gitlab.com/g/r/-/commit/{OID}")
        );
        assert_eq!(
            bucket.commit(OID),
            format!("https://bitbucket.org/t/r/commits/{OID}")
        );
        assert_eq!(
            azure.commit(OID),
            format!("https://dev.azure.com/o/p/_git/r/commit/{OID}")
        );
        let path = "src/a b,100%.rs";
        let file = "src/a%20b%2C100%25.rs";
        assert_eq!(
            hub.file(OID, path, Some(7)),
            format!("https://github.com/o/r/blob/{OID}/{file}#L7")
        );
        assert_eq!(
            hub.file(OID, "README.md", Some(7)),
            format!("https://github.com/o/r/blob/{OID}/README.md?plain=1#L7")
        );
        assert_eq!(
            hub.file(OID, "README.md", None),
            format!("https://github.com/o/r/blob/{OID}/README.md")
        );
        assert_eq!(
            lab.file(OID, path, Some(7)),
            format!("https://gitlab.com/g/r/-/blob/{OID}/{file}#L7")
        );
        assert_eq!(
            bucket.file(OID, path, Some(7)),
            format!("https://bitbucket.org/t/r/src/{OID}/{file}#lines-7")
        );
        assert_eq!(
            azure.file(OID, "a&b.rs", Some(7)),
            format!(
                "https://dev.azure.com/o/p/_git/r?path=%2Fa%26b.rs&version=GC{OID}&line=7&lineEnd=8&lineStartColumn=1&lineEndColumn=1&lineStyle=plain"
            )
        );
    }
}
