//! Which web repositories a checkout's remotes point to, from local settings
//! only. Nothing here asks a server.

use super::*;

/// A repository on a web host, as its remote URL names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostedRepository {
    pub host: String,
    pub owner: String,
    pub name: String,
}

/// What the app needs to know about the remotes before it asks GitHub.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hosting {
    /// Every remote's repository that a URL names, in Git's order.
    pub remotes: Vec<HostedRepository>,
    /// Where a push of the branch goes.
    pub push: Option<HostedRepository>,
    /// `gh repo set-default` was used here, so its answer is the user's.
    pub chosen: bool,
}

impl HostedRepository {
    /// `https://host/owner/name.git`, `ssh://git@host:22/owner/name` or
    /// `git@host:owner/name.git`. A path on this computer is none.
    pub fn from_url(url: &str) -> Option<Self> {
        let (host, path) = match url.split_once("://") {
            Some((scheme, rest)) => {
                if !["https", "http", "ssh", "git"].contains(&scheme.to_ascii_lowercase().as_str())
                {
                    return None;
                }
                let (authority, path) = rest.split_once('/')?;
                let host = authority.rsplit('@').next()?;
                (host.split(':').next()?, path)
            }
            // `C:\work` is a drive, not a host.
            None => {
                let (authority, path) = url.split_once(':')?;
                let host = authority.rsplit('@').next()?;
                if host.len() < 2 || host.contains(['/', '\\']) {
                    return None;
                }
                (host, path)
            }
        };
        let path = path.trim_matches('/');
        let path = path.strip_suffix(".git").unwrap_or(path);
        let (owner, name) = path.split_once('/')?;
        let word = |text: &str| {
            !text.is_empty()
                && !text.starts_with('-')
                && text
                    .chars()
                    .all(|ch| ch.is_alphanumeric() || matches!(ch, '-' | '_' | '.'))
        };
        (word(host) && word(owner) && word(name)).then(|| Self {
            host: host.to_ascii_lowercase(),
            owner: owner.to_owned(),
            name: name.to_owned(),
        })
    }

    /// Whether the host is GitHub by name. A GitHub server with a name of
    /// its own isn't recognized; only `gh` knows those.
    pub fn looks_like_github(&self) -> bool {
        self.host.contains("github") || self.host.ends_with(".ghe.com")
    }
}

impl Git {
    /// The remotes of the checkout at `root` and where `branch` would be
    /// pushed. `url.*.insteadOf` rewrites are applied, as Git and gh do.
    pub fn hosting(&self, root: &Path, branch: Option<&str>) -> Result<Hosting, SyncError> {
        let config = self.remote_config(root)?;
        let output = self
            .write_query(root, ["remote", "-v"], Instant::now())?
            .unwrap_or_default();
        let text = String::from_utf8_lossy(&output);
        // `origin TAB url (push)`; a partial clone adds ` [filter]` to fetch lines.
        let rows: Vec<(&str, &str, &str)> = text
            .lines()
            .filter_map(|line| {
                let (name, rest) = line.split_once('\t')?;
                let (url, kind) = rest.split_once(" (")?;
                Some((name, url, kind))
            })
            .collect();
        let find = |remote: &str| {
            rows.iter()
                .find(|(name, _, kind)| *name == remote && kind.starts_with("push"))
                .and_then(|(_, url, _)| HostedRepository::from_url(url))
        };
        let push = branch.and_then(|branch| {
            let branch = branch.as_bytes();
            let remote = config
                .push_remote(branch)
                .or_else(|| config.followed_remote(branch))
                .or_else(|| config.default_remote().ok())?;
            find(&String::from_utf8_lossy(remote))
        });
        Ok(Hosting {
            remotes: rows
                .iter()
                .filter(|(_, _, kind)| kind.starts_with("fetch"))
                .filter_map(|(_, url, _)| HostedRepository::from_url(url))
                .collect(),
            push,
            chosen: config
                .0
                .iter()
                .any(|(key, _)| key.starts_with(b"remote.") && key.ends_with(b".gh-resolved")),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_the_repository_behind_each_kind_of_url() {
        let named = |url: &str| {
            HostedRepository::from_url(url)
                .map(|repo| format!("{} {} {}", repo.host, repo.owner, repo.name))
        };
        for url in [
            "https://github.com/octo/shop.git",
            "https://token@github.com/octo/shop",
            "ssh://git@GitHub.com:22/octo/shop.git",
            "git@github.com:octo/shop.git",
            "github.com:octo/shop",
        ] {
            assert_eq!(named(url).as_deref(), Some("github.com octo shop"), "{url}");
        }
        for url in [
            r"C:\work\remote.git",
            "../remote.git",
            "/srv/git/shop.git",
            "file:///C:/work/shop.git",
            "https://gitlab.com/group/sub/shop.git",
            "https://github.com/--repo/x",
        ] {
            assert_eq!(named(url), None, "{url}");
        }
        let github = |url| HostedRepository::from_url(url).unwrap().looks_like_github();
        assert!(github("git@github.com-work:octo/shop.git"));
        assert!(github("https://acme.ghe.com/octo/shop"));
        assert!(!github("https://gitlab.com/octo/shop"));
    }

    #[test]
    fn reads_where_a_branch_is_pushed_from_the_repositorys_settings() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let git = Git::detect().unwrap();
        let run = |args: &[&str]| {
            let mut command = Command::new(git.executable());
            for (name, _) in std::env::vars_os() {
                if name.to_string_lossy().to_uppercase().starts_with("GIT_") {
                    command.env_remove(name);
                }
            }
            let output = command.current_dir(root).args(args).output().unwrap();
            assert!(output.status.success(), "{args:?}: {output:?}");
        };
        run(&["init", "-q"]);
        assert_eq!(git.hosting(root, Some("feat")).unwrap(), Hosting::default());
        run(&["remote", "add", "origin", "git@github.com:me/shop.git"]);
        run(&["remote", "add", "upstream", "https://github.com/octo/shop"]);
        let hosting = git.hosting(root, Some("feat")).unwrap();
        assert_eq!(hosting.remotes.len(), 2);
        assert_eq!(hosting.push.unwrap().owner, "me");
        assert!(!hosting.chosen);
        run(&["config", "branch.feat.pushRemote", "upstream"]);
        run(&["config", "remote.upstream.gh-resolved", "base"]);
        let hosting = git.hosting(root, Some("feat")).unwrap();
        assert_eq!(hosting.push.unwrap().owner, "octo");
        assert!(hosting.chosen);
    }
}
