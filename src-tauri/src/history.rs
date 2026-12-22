//! Search the history, look at one commit, revert it, and open the
//! repository's website. Links are built by the core from the remote's
//! address; the UI only says what to open.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

use getcontext_core::git::branches::Seen;
use getcontext_core::git::history_actions::{
    CommitDetails, HistoryQuery, HistorySearch, RevertError, Reverted, SearchFrom, SearchLimits,
};
use getcontext_core::git::web::{WebLinks, WebTarget};
use serde::Serialize;
use tauri::AppHandle;

use super::catalog::{for_checkout, for_checkout_write};
use super::review::{blocking, string_error};

/// Per checkout: the search running now, and where the last page of a file's
/// history ended.
static SEARCHES: LazyLock<Mutex<HashMap<String, Search>>> = LazyLock::new(Mutex::default);

#[derive(Default)]
struct Search {
    cancel: Arc<AtomicBool>,
    last: Option<Continued>,
}

/// The file's name at `offset`. It spares the next page from following the
/// renames again.
struct Continued {
    file: Vec<u8>,
    tip: String,
    offset: usize,
    name: Vec<u8>,
}

fn searches() -> MutexGuard<'static, HashMap<String, Search>> {
    SEARCHES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Ends the checkout's earlier search and starts a new one.
fn begin(
    checkout_id: &str,
    file: Option<&[u8]>,
    tip: Option<String>,
    offset: usize,
) -> (Arc<AtomicBool>, SearchFrom) {
    let mut searches = searches();
    let search = searches.entry(checkout_id.to_owned()).or_default();
    search.cancel.store(true, Ordering::Release);
    search.cancel = Arc::default();
    let path = search
        .last
        .as_ref()
        .filter(|last| {
            Some(&last.file[..]) == file && Some(&last.tip) == tip.as_ref() && last.offset == offset
        })
        .map(|last| last.name.clone());
    (search.cancel.clone(), SearchFrom { tip, offset, path })
}

fn remember(checkout_id: &str, file: Option<Vec<u8>>, page: &HistorySearch) {
    if let (Some(file), Some(tip), Some(offset), Some(name)) =
        (file, &page.tip, page.next_offset, &page.next_path)
        && let Some(search) = searches().get_mut(checkout_id)
    {
        search.last = Some(Continued {
            file,
            tip: tip.clone(),
            offset,
            name: name.clone(),
        });
    }
}

/// One page of matches. A newer search in the same checkout ends this one.
#[tauri::command]
pub async fn search_history(
    app: AppHandle,
    checkout_id: String,
    query: HistoryQuery,
    tip: Option<String>,
    offset: Option<usize>,
) -> Result<HistorySearch, String> {
    let (cancel, from) = begin(
        &checkout_id,
        query.path.as_deref(),
        tip,
        offset.unwrap_or_default(),
    );
    blocking(move || {
        let page = for_checkout(&app, &checkout_id, |git, checkout| {
            git.search_history(
                &checkout.root,
                &query,
                &from,
                SearchLimits::default(),
                &cancel,
            )
            .map_err(string_error)
        })?;
        remember(&checkout_id, query.path, &page);
        Ok(page)
    })
    .await
}

#[tauri::command]
pub async fn commit_details(
    app: AppHandle,
    checkout_id: String,
    oid: String,
) -> Result<CommitDetails, String> {
    blocking(move || {
        for_checkout(&app, &checkout_id, |git, checkout| {
            git.commit_details(&checkout.root, &oid, &gh_hosts())
                .map_err(string_error)
        })
    })
    .await
}

/// The sentence for the user. Two problems carry a prefix and JSON, because
/// the UI offers a way on: `blocked:` and `conflicts:`.
fn revert_error(error: RevertError) -> String {
    #[derive(Serialize)]
    struct Detail {
        message: String,
        files: Vec<String>,
    }
    let message = error.to_string();
    let (prefix, files) = match error {
        RevertError::Blocked { files } => ("blocked", files),
        RevertError::Conflicts { files } => ("conflicts", files),
        _ => return message,
    };
    let detail = serde_json::to_string(&Detail { message, files });
    format!("{prefix}:{}", detail.expect("Revert problems serialize"))
}

#[tauri::command]
pub async fn revert_commit(
    app: AppHandle,
    checkout_id: String,
    seen: Seen,
    oid: String,
    allow_conflicts: Option<bool>,
) -> Result<Reverted, String> {
    blocking(move || {
        for_checkout_write(&app, &checkout_id, |git, checkout| {
            let state = git
                .seen_state(&checkout.root, &seen)
                .map_err(string_error)?;
            git.revert_commit(&state, &oid, allow_conflicts.unwrap_or_default())
                .map_err(revert_error)
        })
    })
    .await
}

#[tauri::command]
pub async fn web_links(app: AppHandle, checkout_id: String) -> Result<WebLinks, String> {
    blocking(move || {
        for_checkout(&app, &checkout_id, |git, checkout| {
            git.web_links(&checkout.root, &gh_hosts())
                .map_err(string_error)
        })
    })
    .await
}

#[tauri::command]
pub async fn open_web(
    app: AppHandle,
    checkout_id: String,
    target: WebTarget,
) -> Result<(), String> {
    blocking(move || {
        let url = for_checkout(&app, &checkout_id, |git, checkout| {
            git.web_url(&checkout.root, &target, &gh_hosts())
                .map_err(string_error)
        })?;
        open_browser(&url)
    })
    .await
}

pub(super) fn open_browser(url: &str) -> Result<(), String> {
    browser_command(url)?
        .spawn()
        .map(|_| ())
        .map_err(|_| "The browser could not be opened.".to_owned())
}

/// Opens a web address in the default browser. Nothing else can be opened:
/// Windows would start a program for another kind of address.
fn browser_command(url: &str) -> Result<Command, String> {
    let web = url.starts_with("https://") || url.starts_with("http://");
    if !web || !url.bytes().all(|byte| byte.is_ascii_graphic()) || url.contains(['"', '\\']) {
        return Err("This is not a web address.".into());
    }
    let system = std::env::var_os("SystemRoot").ok_or("Opening links is available on Windows.")?;
    // Explorer opens a folder instead when an address has a query.
    let mut command = Command::new(Path::new(&system).join("System32").join("rundll32.exe"));
    command.args(["url.dll,FileProtocolHandler", url]);
    Ok(command)
}

/// The GitHub hosts the user's `gh` knows. Only their names are read: the
/// file can also hold tokens.
pub(super) fn gh_hosts() -> Vec<String> {
    let folder = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let config = folder("GH_CONFIG_DIR")
        .or_else(|| folder("XDG_CONFIG_HOME").map(|path| path.join("gh")))
        .or_else(|| folder("AppData").map(|path| path.join("GitHub CLI")))
        .or_else(|| folder("HOME").map(|path| path.join(".config").join("gh")));
    let mut hosts = config
        .and_then(|path| std::fs::read_to_string(path.join("hosts.yml")).ok())
        .map(|text| host_names(&text))
        .unwrap_or_default();
    hosts.extend(std::env::var("GH_HOST").ok().filter(|host| is_host(host)));
    hosts
}

/// The top-level keys of gh's `hosts.yml`.
fn host_names(text: &str) -> Vec<String> {
    text.lines()
        .filter(|line| !line.starts_with(char::is_whitespace))
        .filter_map(|line| line.trim_end().strip_suffix(':'))
        .map(|name| name.trim_matches(['"', '\'']).to_owned())
        .filter(|name| is_host(name))
        .collect()
}

pub(super) fn is_host(name: &str) -> bool {
    name.contains('.')
        && !name.starts_with(['.', '-'])
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_addresses_reach_the_browser() {
        let url = "https://github.com/o/r/blob/abc/a%20b.md?plain=1#L3";
        let command = browser_command(url).unwrap();
        assert!(Path::new(command.get_program()).ends_with("rundll32.exe"));
        let args: Vec<_> = command.get_args().collect();
        assert_eq!(args, ["url.dll,FileProtocolHandler", url]);
        for wrong in [
            "file:///C:/Windows/System32/calc.exe",
            r"C:\Windows\System32\calc.exe",
            "javascript:alert(1)",
            "https://github.com/a b",
            "https://github.com/\"&calc",
            "",
        ] {
            assert!(browser_command(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn a_newer_search_ends_the_one_before() {
        let (first, _) = begin("newer-search", None, None, 0);
        let (other, _) = begin("another-checkout", None, None, 0);
        let (second, _) = begin("newer-search", None, None, 0);
        assert!(first.load(Ordering::Acquire));
        assert!(!second.load(Ordering::Acquire) && !other.load(Ordering::Acquire));
    }

    #[test]
    fn the_next_page_knows_the_name_of_the_file() {
        let id = "file-history";
        let tip = Some("abc".to_owned());
        begin(id, Some(b"new"), None, 0);
        let page = HistorySearch {
            tip: tip.clone(),
            commits: Vec::new(),
            next_offset: Some(7),
            cut: true,
            searched: 7,
            next_path: Some(b"old".to_vec()),
        };
        remember(id, Some(b"new".to_vec()), &page);
        let name = |file: &[u8], offset| begin(id, Some(file), tip.clone(), offset).1.path;
        assert_eq!(name(b"new", 7).as_deref(), Some(&b"old"[..]));
        assert_eq!(name(b"new", 8), None);
        assert_eq!(name(b"other", 7), None);
        assert_eq!(begin(id, Some(b"new"), None, 7).1.path, None);
    }

    #[test]
    fn reads_only_the_names_of_gh_hosts() {
        let text = "github.com:\n    user: someone\n    oauth_token: secret\n\"git.example.com\":\n    users:\n        someone:\n# note:\nbad host:\n";
        assert_eq!(host_names(text), ["github.com", "git.example.com"]);
    }

    #[test]
    fn revert_problems_with_a_way_on_carry_their_files() {
        for (error, prefix) in [
            (
                RevertError::Blocked {
                    files: vec!["a".into()],
                },
                "blocked:",
            ),
            (
                RevertError::Conflicts {
                    files: vec!["a".into()],
                },
                "conflicts:",
            ),
        ] {
            let shown = revert_error(error);
            let json: serde_json::Value =
                serde_json::from_str(shown.strip_prefix(prefix).unwrap()).unwrap();
            assert_eq!(json["files"][0], "a");
            assert!(json["message"].as_str().unwrap().ends_with('.'));
        }
        assert_eq!(revert_error(RevertError::Refused("No.".into())), "No.");
    }

    /// The names the UI reads.
    #[test]
    fn answers_have_the_agreed_names() {
        let page = serde_json::to_value(HistorySearch {
            tip: None,
            commits: Vec::new(),
            next_offset: None,
            cut: false,
            searched: 0,
            next_path: None,
        })
        .unwrap();
        assert!(page.get("next_offset").is_some() && page.get("next_path").is_none());
        let query: HistoryQuery = serde_json::from_str(r#"{"text":null,"path":[97,255]}"#).unwrap();
        assert_eq!(query.path.as_deref(), Some(&b"a\xff"[..]));
        let target = |json| serde_json::from_str::<WebTarget>(json).unwrap();
        assert_eq!(target(r#"{"kind":"branch"}"#), WebTarget::Branch);
        assert_eq!(
            target(r#"{"kind":"file","path":"a","line":null}"#),
            WebTarget::File {
                path: "a".into(),
                line: None
            }
        );
    }
}
