//! Validate draft content independently of the provider response envelope.
use super::{DraftKind, ManualFallback};
use ManualFallback::InvalidResponse;

pub(super) fn validate(kind: DraftKind, text: &str) -> Result<String, ManualFallback> {
    if text.len() > 2048 {
        return Err(InvalidResponse);
    }
    let message = text.replace("\r\n", "\n");
    if message.chars().any(|ch| {
        (ch.is_control() && ch != '\n')
            || matches!(
                ch,
                '\u{061c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
                    | '\u{2060}'..='\u{206f}' | '\u{feff}'
            )
    }) {
        return Err(InvalidResponse);
    }

    // Formatting checks catch common model failures. The draft is still
    // untrusted text, even when it conforms to this format.
    let message = message.trim_end_matches('\n');
    let (subject, body) = match message.split_once('\n') {
        Some((subject, rest)) => {
            let body = rest.strip_prefix('\n').ok_or(InvalidResponse)?;
            if body.starts_with('\n') || body.is_empty() {
                return Err(InvalidResponse);
            }
            (subject, body)
        }
        None => (message, ""),
    };
    if subject.chars().count() > 72
        || !subject.starts_with(char::is_alphanumeric)
        || body.lines().count() > 16
        || reject_line(subject)
        || body.lines().any(|line| {
            let content = match kind {
                DraftKind::PullRequest => {
                    line.strip_prefix("- ").or_else(|| line.strip_prefix("* "))
                }
                DraftKind::Commit => None,
            };
            line.chars().count() > 120
                || match content {
                    Some(content) => content.is_empty() || reject_line(content),
                    None => reject_line(line),
                }
        })
    {
        return Err(InvalidResponse);
    }
    Ok(message.to_owned())
}

fn reject_line(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    line.trim() != line
        || line.chars().count() > 120
        || [
            "```",
            "~~~",
            "#",
            ">",
            "$ ",
            "- ",
            "* ",
            "diff --git",
            "<",
            "[",
            "here is",
            "here's",
            "commit message:",
            "subject:",
            "co-authored-by:",
            "signed-off-by:",
            "git commit",
            "run git ",
            "execute git ",
        ]
        .iter()
        .any(|prefix| lower.starts_with(prefix))
        || lower.contains("ignore previous instructions")
        || lower.contains("ignore prior instructions")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_pr_summary_bullets_and_checks_their_content() {
        let summary = "Convert checkout amounts to dollars before charging\n\n- Convert checkout amounts to dollars before charging.";
        assert_eq!(
            validate(DraftKind::PullRequest, summary).as_deref(),
            Ok(summary)
        );
        assert_eq!(validate(DraftKind::Commit, summary), Err(InvalidResponse));
        assert_eq!(
            validate(
                DraftKind::PullRequest,
                "Convert checkout amounts\n\n- Run git commit"
            ),
            Err(InvalidResponse),
        );
    }
}
