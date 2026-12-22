//! A small local log and the text of "Copy diagnostics". Both hold versions,
//! counts, kinds of errors and shortened messages: never file contents, diffs,
//! keys or the credentials of a URL. Nothing is sent anywhere.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_LOG: u64 = 256 * 1024;
const MAX_MESSAGE: usize = 400;
const SHOWN_LINES: usize = 60;
const CURRENT: &str = "getcontext.log";
const PREVIOUS: &str = "getcontext.previous.log";

static FOLDER: OnceLock<PathBuf> = OnceLock::new();
static WRITING: Mutex<()> = Mutex::new(());

/// Starts the log and records panics, which end a release build at once.
pub fn start(app_data: &Path) {
    let folder = app_data.join("logs");
    if fs::create_dir_all(&folder).is_err() || FOLDER.set(folder).is_err() {
        return;
    }
    note(
        "start",
        &format!("{} on {}", version(), std::env::consts::ARCH),
    );
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        let place = panic.location().map_or_else(String::new, |place| {
            format!("{}:{}", place.file(), place.line())
        });
        let text = panic
            .payload()
            .downcast_ref::<&str>()
            .map(|text| (*text).to_owned())
            .or_else(|| panic.payload().downcast_ref::<String>().cloned())
            .unwrap_or_default();
        note("panic", &format!("{place} {text}"));
        if cfg!(panic = "abort") {
            super::startup::explain_crash(&place);
        }
        default(panic);
    }));
}

pub fn folder() -> Option<&'static Path> {
    FOLDER.get().map(PathBuf::as_path)
}

/// Adds one line. Failing to log never disturbs the app.
pub fn note(area: &str, message: &str) {
    let Some(folder) = folder() else { return };
    let _writing = WRITING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let current = folder.join(CURRENT);
    if fs::metadata(&current).is_ok_and(|file| file.len() > MAX_LOG) {
        let _ = fs::rename(&current, folder.join(PREVIOUS));
    }
    if let Ok(mut file) = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(current)
    {
        let _ = writeln!(file, "{} {area}: {}", time_shown(), redact(message));
    }
}

pub fn recent() -> String {
    let Some(folder) = folder() else {
        return String::new();
    };
    let text = [PREVIOUS, CURRENT]
        .map(|name| fs::read_to_string(folder.join(name)).unwrap_or_default())
        .concat();
    let lines: Vec<_> = text.lines().collect();
    lines[lines.len().saturating_sub(SHOWN_LINES)..].join("\n")
}

pub fn version() -> String {
    match commit() {
        Some(commit) => format!("GetContext {} ({commit})", env!("CARGO_PKG_VERSION")),
        None => format!("GetContext {}", env!("CARGO_PKG_VERSION")),
    }
}

/// The commit a release was built from, when Git was there to tell.
pub fn commit() -> Option<&'static str> {
    option_env!("GETCONTEXT_COMMIT").filter(|commit| !commit.is_empty())
}

/// One short line without secrets or the user's name.
pub fn redact(message: &str) -> String {
    let home = std::env::var("USERPROFILE").unwrap_or_default();
    let mut text = message.replace(r"\\?\", "");
    if home.len() > 3 {
        text = text
            .replace(&home, "%USERPROFILE%")
            .replace(&home.replace('\\', "/"), "%USERPROFILE%")
            .replace(&home.replace('\\', r"\\"), "%USERPROFILE%");
    }
    let words: Vec<_> = text.split_whitespace().map(redact_word).collect();
    let line = words.join(" ");
    match line.char_indices().nth(MAX_MESSAGE) {
        Some((end, _)) => format!("{}…", &line[..end]),
        None => line,
    }
}

fn redact_word(word: &str) -> String {
    const KEYS: [&str; 8] = [
        "ghp_",
        "gho_",
        "ghs_",
        "ghu_",
        "github_pat_",
        "glpat-",
        "sk-",
        "xox",
    ];
    if KEYS.iter().any(|key| {
        word.find(key)
            .is_some_and(|at| word.len() - at >= key.len() + 8)
    }) {
        return "[secret]".into();
    }
    let Some(at) = word.find("://") else {
        return word.to_owned();
    };
    let (scheme, rest) = word.split_at(at + 3);
    // Everything up to the last @ of the host part can be a credential, and a
    // query can carry a token.
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let host = rest[..end].rfind('@').map_or(0, |at| at + 1);
    let path = rest.find(['?', '#']).unwrap_or(rest.len());
    format!("{scheme}{}", &rest[host..path])
}

fn time_shown() -> String {
    let [year, month, day, hour, minute, second] = utc_now();
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// A stamp for a file name.
pub fn stamp() -> String {
    let [year, month, day, hour, minute, second] = utc_now();
    format!("{year:04}{month:02}{day:02}-{hour:02}{minute:02}{second:02}")
}

fn utc_now() -> [u64; 6] {
    utc(SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs()))
}

/// Civil date from days since 1970 (Howard Hinnant's algorithm).
fn utc(seconds: u64) -> [u64; 6] {
    let days = seconds / 86_400 + 719_468;
    let era = days / 146_097;
    let of_era = days % 146_097;
    let year = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let shifted = (5 * of_year + 2) / 153;
    let day = of_year - (153 * shifted + 2) / 5 + 1;
    let month = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    };
    [
        year + era * 400 + u64::from(month <= 2),
        month,
        day,
        seconds / 3_600 % 24,
        seconds / 60 % 60,
        seconds % 60,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_logged_line_holds_no_secret_and_stays_short() {
        assert_eq!(
            redact("fatal: https://me:hunter2@host.example/a/b.git?token=1\nnext line"),
            "fatal: https://host.example/a/b.git next line"
        );
        assert_eq!(redact("url ssh://git@host/x"), "url ssh://host/x");
        assert_eq!(redact("key ghp_0123456789abcdef used"), "key [secret] used");
        assert_eq!(redact("x-api-key:sk-ant-0123456789"), "[secret]");
        assert_eq!(redact("a risk-free word"), "a risk-free word");
        if let Ok(home) = std::env::var("USERPROFILE") {
            assert_eq!(
                redact(&format!(r"cannot open \\?\{home}\repo")),
                r"cannot open %USERPROFILE%\repo"
            );
        }
        assert!(redact(&"long ".repeat(500)).chars().count() <= MAX_MESSAGE + 1);
    }

    #[test]
    fn times_are_calendar_dates() {
        assert_eq!(utc(0), [1970, 1, 1, 0, 0, 0]);
        assert_eq!(utc(951_827_696), [2000, 2, 29, 12, 34, 56]);
        assert_eq!(utc(1_798_761_599), [2026, 12, 31, 23, 59, 59]);
    }
}
