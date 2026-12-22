//! Finds conflict markers that are still in a file.

use std::collections::HashMap;

/// Files larger than this are not searched and count as binary.
pub(super) const SEARCH_LIMIT: u64 = 32 * 1024 * 1024;
/// How far Git itself looks for a zero byte.
const BINARY_PREFIX: usize = 8000;

pub(super) fn binary(content: &[u8]) -> bool {
    !utf16(content) && content[..content.len().min(BINARY_PREFIX)].contains(&0)
}

fn utf16(content: &[u8]) -> bool {
    content.starts_with(b"\xff\xfe") || content.starts_with(b"\xfe\xff")
}

/// Lines that look like a marker of `size` characters: its line number and
/// text. A lone `=======` does not count: it underlines headings, and Git
/// never leaves one without the others.
pub(super) fn candidates(content: &[u8], size: usize) -> Vec<(usize, Vec<u8>)> {
    let plain: Vec<u8>;
    let content = if utf16(content) {
        // Markers are ASCII, so dropping the zero bytes is enough to see them.
        plain = content[2..]
            .iter()
            .copied()
            .filter(|byte| *byte != 0)
            .collect();
        &plain
    } else {
        content
    };
    content
        .split(|byte| *byte == b'\n')
        .enumerate()
        .filter_map(|(index, line)| {
            let line = line.strip_suffix(b"\r").unwrap_or(line);
            let first = *line.first()?;
            let run = line.iter().take_while(|byte| **byte == first).count();
            let marker = matches!(first, b'<' | b'>' | b'|')
                && run == size
                && matches!(line.get(size), None | Some(b' '));
            marker.then(|| (index + 1, line.to_vec()))
        })
        .collect()
}

/// The first marker line that a merge left in `content`. Text that looks like
/// a marker but was committed that way, as in a guide about Git, is in one of
/// the `sides` as often as in the file.
pub(super) fn first_left(content: &[u8], sides: &[Vec<u8>], size: usize) -> Option<usize> {
    let found = candidates(content, size);
    if found.is_empty() {
        return None;
    }
    let mut known: HashMap<Vec<u8>, usize> = HashMap::new();
    for side in sides {
        let mut counts: HashMap<Vec<u8>, usize> = HashMap::new();
        for (_, line) in candidates(side, size) {
            *counts.entry(line).or_default() += 1;
        }
        for (line, count) in counts {
            let most = known.entry(line).or_default();
            *most = count.max(*most);
        }
    }
    found.into_iter().find_map(|(number, line)| {
        let left = known.entry(line).or_default();
        if *left == 0 {
            return Some(number);
        }
        *left -= 1;
        None
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_markers_in_every_style_and_line_ending() {
        let first = |text: &str| first_left(text.as_bytes(), &[], 7);
        assert_eq!(
            first("a\n<<<<<<< HEAD\nx\n=======\ny\n>>>>>>> b\n"),
            Some(2)
        );
        assert_eq!(first("a\r\n<<<<<<< HEAD\r\nx\r\n"), Some(2));
        assert_eq!(first("x\n||||||| base\n"), Some(2));
        // A leftover end counts, a heading does not.
        assert_eq!(first("x\n>>>>>>> feature"), Some(2));
        assert_eq!(first("Title\n=======\n\n<<<<<<<< eight\n<<<<<<<x\n"), None);
        assert_eq!(
            first_left(b"<<<<<<<<<< HEAD\n<<<<<<< text\n", &[], 10),
            Some(1)
        );
        let wide: Vec<u8> = [0xff, 0xfe]
            .into_iter()
            .chain(
                "a\r\n<<<<<<< HEAD\r\n"
                    .encode_utf16()
                    .flat_map(u16::to_le_bytes),
            )
            .collect();
        assert_eq!(first_left(&wide, &[], 7), Some(2));
        assert!(!binary(&wide) && binary(b"a\0b"));
    }

    #[test]
    fn text_that_was_committed_is_no_marker() {
        let guide = b"Look:\n<<<<<<< HEAD\nmine\n=======\n>>>>>>> topic\n".to_vec();
        let sides = [guide.clone(), guide.clone()];
        assert_eq!(first_left(&guide, &sides, 7), None);
        let merged = [&guide[..], b"<<<<<<< HEAD\nreal\n=======\n>>>>>>> topic\n"].concat();
        assert_eq!(first_left(&merged, &sides, 7), Some(6));
    }
}
