//! What a pull request's text is written from: the branch's commit messages,
//! the files it changes with line counts, and the repository's own template.

use super::*;
use crate::secrets::looks_secret;

/// GitHub's folders for a template, in the order it looks.
const TEMPLATE_FOLDERS: [&[u8]; 3] = [b".github", b"", b"docs"];
const TEMPLATE_LIMIT: usize = 16 * 1024;
/// The share of the input the file list may take.
const FILES_SHARE: usize = 2;

impl Git {
    /// The input for a drafted pull request, at most `limit` bytes. No file's
    /// contents are in it, and a file that usually holds a secret is marked.
    pub fn pull_request_input(&self, cwd: &Path, work: &WorkBase, limit: usize) -> Result<String> {
        let Some(head) = &work.head else {
            return Ok(String::new());
        };
        let review = Review::new(self, cwd)?;
        let files = review.line_counts(work.before.as_deref(), head)?;
        let mut list = format!("Files changed ({}):\n", files.len());
        for (nth, file) in files.iter().enumerate() {
            if list.len() + file.len() + 40 > limit / FILES_SHARE {
                list.push_str(&format!("- and {} more files\n", files.len() - nth));
                break;
            }
            list.push_str(file);
        }
        let mut input = String::from("Commits on this branch, newest first:\n");
        for message in review.messages(work)? {
            let entry = format!("- {}\n", message.replace('\n', "\n  "));
            if input.len() + entry.len() + list.len() + 1 > limit {
                break;
            }
            input.push_str(&entry);
        }
        input.push('\n');
        input.push_str(&list);
        Ok(input)
    }

    /// The repository's pull request template at `head`. With several to
    /// choose from in a folder there is no single one, so none is returned.
    pub fn pull_request_template(&self, cwd: &Path, head: &str) -> Result<Option<String>> {
        for folder in TEMPLATE_FOLDERS {
            let tree = match self.review_tree(cwd, head.as_bytes(), folder) {
                Ok(tree) => tree,
                Err(ReviewError::MissingPath | ReviewError::NotFile) => continue,
                Err(error) => return Err(error),
            };
            let Some(entry) = tree.entries.iter().find(|entry| {
                let name = entry.name.to_ascii_lowercase();
                matches!(
                    name.as_slice(),
                    b"pull_request_template.md" | b"pull_request_template.txt"
                )
            }) else {
                continue;
            };
            let file = Review::new(self, cwd)?.blob(&entry.oid)?;
            if file.metadata.too_large || file.bytes.len() > TEMPLATE_LIMIT {
                return Ok(None);
            }
            let text = String::from_utf8(file.bytes).unwrap_or_default();
            let text = text.replace("\r\n", "\n").trim().to_owned();
            return Ok((!text.is_empty()).then_some(text));
        }
        Ok(None)
    }
}

impl Review<'_> {
    fn messages(&self, work: &WorkBase) -> Result<Vec<String>> {
        let Some(head) = work.head.as_deref().filter(|_| !work.commits.is_empty()) else {
            return Ok(Vec::new());
        };
        oid(head.as_bytes()).map_err(|_| ReviewError::InvalidRevision)?;
        let count = format!("--max-count={}", work.commits.len());
        let mut args = vec![
            "log",
            "--no-show-signature",
            "--no-notes",
            "--no-decorate",
            "--encoding=UTF-8",
            "-z",
            "--format=%B",
            &count,
            head,
        ];
        let without = work.before.as_ref().map(|before| format!("^{before}"));
        args.extend(without.as_deref());
        args.push("--");
        let bytes = self.query(&args, LIST_LIMIT)?;
        Ok(bytes
            .split(|byte| *byte == 0)
            .map(message)
            .filter(|message| !message.is_empty())
            .collect())
    }

    /// One line for each file between the two commits.
    fn line_counts(&self, before: Option<&str>, head: &str) -> Result<Vec<String>> {
        let mut command = self.command();
        command.args([
            "diff-tree",
            "-r",
            "--no-commit-id",
            "--numstat",
            "-z",
            "--find-renames=50%",
            "-l1000",
            "--no-ext-diff",
            "--no-textconv",
            "--no-color",
            "--no-relative",
            "-O/dev/null",
        ]);
        for revision in before.into_iter().chain([head]) {
            oid(revision.as_bytes()).map_err(|_| ReviewError::InvalidRevision)?;
        }
        match before {
            Some(before) => command.arg(before),
            None => command.arg(self.empty_tree()?),
        };
        command.args([head, "--"]);
        let bytes = self.output(&mut command, "diff-tree", LIST_LIMIT)?;
        file_lines(&bytes)
    }
}

/// `added TAB removed TAB path NUL`, or for a rename
/// `added TAB removed TAB NUL old NUL new NUL`. Binary files count as `-`.
fn file_lines(bytes: &[u8]) -> Result<Vec<String>> {
    let unexpected = || ReviewError::UnexpectedOutput("diff-tree");
    let name = |path: &[u8]| String::from_utf8_lossy(path).replace(|c: char| c.is_control(), " ");
    let mut fields = records(bytes, b'\0', "diff-tree")?.into_iter();
    let mut files = Vec::new();
    while let Some(field) = fields.next() {
        let mut parts = field.splitn(3, |byte| *byte == b'\t');
        let mut part = || parts.next().ok_or_else(unexpected);
        let (added, removed, path) = (part()?, part()?, part()?);
        let (path, old) = if path.is_empty() {
            let old = fields.next().ok_or_else(unexpected)?;
            (fields.next().ok_or_else(unexpected)?, Some(old))
        } else {
            (path, None)
        };
        let amount = if looks_secret(path) || old.is_some_and(looks_secret) {
            "contents withheld".into()
        } else if added == b"-" {
            "binary".into()
        } else {
            format!("+{} -{}", name(added), name(removed))
        };
        let from = old
            .map(|old| format!(" from {}", name(old)))
            .unwrap_or_default();
        files.push(format!("- {}{from} ({amount})\n", name(path)));
    }
    Ok(files)
}

/// One commit's message without the trailers that name people, and without
/// control characters.
fn message(raw: &[u8]) -> String {
    let text = String::from_utf8_lossy(raw);
    let lines: Vec<String> = text
        .lines()
        .filter(|line| {
            let lower = line.to_ascii_lowercase();
            !["co-authored-by:", "signed-off-by:"]
                .iter()
                .any(|trailer| lower.starts_with(trailer))
        })
        .map(|line| line.replace(|c: char| c.is_control(), " "))
        .collect();
    lines.join("\n").trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_lines_name_renames_binaries_and_withheld_files() {
        let bytes = b"3\t1\tsrc/a.ts\x000\t0\t\0old name.ts\0new name.ts\0-\t-\tlogo.png\x001\t0\tapi/.env\0";
        assert_eq!(
            file_lines(bytes).unwrap(),
            [
                "- src/a.ts (+3 -1)\n",
                "- new name.ts from old name.ts (+0 -0)\n",
                "- logo.png (binary)\n",
                "- api/.env (contents withheld)\n",
            ]
        );
        assert!(file_lines(b"3\t1\0").is_err());
    }

    #[test]
    fn a_message_keeps_its_body_but_not_the_peoples_addresses() {
        assert_eq!(
            message(b"Fix it\n\nWhy.\n\nCo-authored-by: A <a@example.invalid>\n"),
            "Fix it\n\nWhy."
        );
    }
}
