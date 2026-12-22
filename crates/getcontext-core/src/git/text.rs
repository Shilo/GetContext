//! Turns raw Git, hook and server output into text the app may show: no
//! credentials, no control characters, bounded in length.

const MAX_LINES: usize = 20;
const MAX_LINE: usize = 400;
const MAX_TEXT: usize = 4000;
const HIDDEN: &str = "***";
const TOKEN_PREFIXES: [&str; 13] = [
    "ghp_",
    "gho_",
    "ghu_",
    "ghs_",
    "ghr_",
    "github_pat_",
    "glpat-",
    "gldt-",
    "xoxb-",
    "xoxp-",
    "sk-",
    "npm_",
    "eyJ",
];

/// The last lines of `raw`, safe to show. Empty when nothing is left.
pub fn shown_output(raw: &str) -> String {
    shown_lines(raw, MAX_LINES)
}

/// [`shown_output`] with room for `limit` lines, such as a hook's report.
pub(super) fn shown_lines(raw: &str, limit: usize) -> String {
    let lines: Vec<String> = raw
        .split(['\n', '\r'])
        // GnuPG's status lines are for programs. It says the same in words.
        .filter(|line| !line.starts_with("[GNUPG:] "))
        .map(|line| redact(strip_controls(line).trim_end()))
        .collect();
    let lines: Vec<&String> = lines
        .iter()
        .skip_while(|line| line.is_empty())
        .collect::<Vec<_>>();
    let end = lines
        .iter()
        .rposition(|line| !line.is_empty())
        .map_or(0, |index| index + 1);
    let mut kept = Vec::new();
    let mut size = 0;
    for line in lines[..end].iter().rev().take(limit) {
        let mut line: String = if line.chars().count() > MAX_LINE {
            line.chars().take(MAX_LINE).chain(['…']).collect()
        } else {
            (*line).clone()
        };
        size += line.len() + 1;
        if size > MAX_TEXT {
            break;
        }
        line.shrink_to_fit();
        kept.push(line);
    }
    kept.reverse();
    kept.join("\n").trim_matches('\n').to_owned()
}

fn strip_controls(line: &str) -> String {
    let mut shown = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\t' => shown.push_str("  "),
            '\u{1b}' => match chars.next() {
                // CSI: parameters, then one final byte.
                Some('[') => {
                    for next in chars.by_ref() {
                        if ('@'..='~').contains(&next) {
                            break;
                        }
                    }
                }
                // OSC (such as terminal links): up to BEL or ESC \.
                Some(']') => {
                    while let Some(next) = chars.next() {
                        if next == '\u{7}' {
                            break;
                        }
                        if next == '\u{1b}' {
                            chars.next_if_eq(&'\\');
                            break;
                        }
                    }
                }
                _ => {}
            },
            // Bidirectional overrides can make a line read as something else.
            '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => {}
            ch if ch.is_control() => {}
            ch => shown.push(ch),
        }
    }
    shown
}

/// Hides credentials in one line: URL user info, secret-looking parameters,
/// authorization headers and well-known token formats.
fn redact(line: &str) -> String {
    let lower = line.to_ascii_lowercase();
    if let Some(at) = lower.find("authorization:") {
        return format!("{}authorization: {HIDDEN}", redact(&line[..at]));
    }
    let mut shown = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(at) = rest.find("://") {
        let (before, after) = rest.split_at(at + 3);
        shown.push_str(before);
        let end = after
            .find(|ch: char| ch.is_whitespace() || matches!(ch, '/' | '\'' | '"' | '<' | '>'))
            .unwrap_or(after.len());
        rest = after;
        if let Some(user) = after[..end].rfind('@')
            && &after[..user] != "git"
        {
            shown.push_str(HIDDEN);
            rest = &after[user..];
        }
    }
    shown.push_str(rest);
    redact_words(&shown)
}

fn redact_words(line: &str) -> String {
    let mut shown = String::with_capacity(line.len());
    let mut word = String::new();
    // The name before `=` when it says that its value is a secret.
    let mut secret_value = false;
    for ch in line.chars().map(Some).chain([None]) {
        if let Some(ch) = ch
            && (ch.is_alphanumeric() || matches!(ch, '_' | '-' | '.' | '%' | '+' | '*'))
        {
            word.push(ch);
            continue;
        }
        if !word.is_empty() && (secret_value || looks_secret(&word)) {
            shown.push_str(HIDDEN);
        } else {
            shown.push_str(&word);
        }
        let name = std::mem::take(&mut word).to_ascii_lowercase();
        secret_value = match ch {
            Some('=') => [
                "token",
                "secret",
                "passw",
                "apikey",
                "api_key",
                "signature",
                "credential",
            ]
            .iter()
            .any(|marker| name.contains(marker)),
            // Base64 values keep going through these.
            Some('/') => secret_value,
            _ => false,
        };
        shown.extend(ch);
    }
    shown
}

/// Whether a word has the form of an access token.
pub(super) fn looks_secret(word: &str) -> bool {
    word.len() >= 20 && TOKEN_PREFIXES.iter().any(|prefix| word.starts_with(prefix))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hides_credentials_and_keeps_the_rest() {
        for (raw, shown) in [
            (
                "fatal: unable to access 'https://user:pa%40ss@example.com/o/r.git/': 403",
                "fatal: unable to access 'https://***@example.com/o/r.git/': 403",
            ),
            (
                "https://ghp_0123456789abcdef0123@github.com/o/r and https://a:b@c/d",
                "https://***@github.com/o/r and https://***@c/d",
            ),
            ("ssh://git@example.com/r.git", "ssh://git@example.com/r.git"),
            ("using github_pat_0123456789abcdef0123 now", "using *** now"),
            (
                "GET https://e.com/x?access_token=abc/def&page=2",
                "GET https://e.com/x?access_token=***/***&page=2",
            ),
            (
                "> Authorization: Basic dXNlcjpwYXNz",
                "> authorization: ***",
            ),
            (
                "See https://github.com/o/r/pull/new/feat?a=b",
                "See https://github.com/o/r/pull/new/feat?a=b",
            ),
        ] {
            assert_eq!(shown_output(raw), shown);
        }
    }

    #[test]
    fn strips_controls_and_keeps_the_last_lines() {
        assert_eq!(
            shown_output(
                "error: gpg failed to sign the data:\n[GNUPG:] BEGIN_SIGNING H10\ngpg: signing failed: No secret key\n[GNUPG:] FAILURE sign 17\n"
            ),
            "error: gpg failed to sign the data:\ngpg: signing failed: No secret key"
        );
        assert_eq!(
            shown_output("\n\u{1b}[31mred\u{1b}[0m\u{7}\n\u{1b}]8;;https://x\u{7}link\u{202e}\n\n"),
            "red\nlink"
        );
        let long = (0..100)
            .map(|line| format!("line {line} {}", "x".repeat(1000)))
            .collect::<Vec<_>>()
            .join("\n");
        let shown = shown_output(&long);
        assert!(shown.len() <= MAX_TEXT && shown.contains("line 99"));
        assert!(!shown.contains("line 50 "));
    }
}
