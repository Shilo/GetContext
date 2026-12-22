//! Notes on lines for the agent, kept per checkout in the app's own store
//! until they are sent. Only the file, line, side and note are stored, and a
//! hash of the line, so the note can follow it.

use std::sync::Mutex;

use getcontext_core::store::{NoteFrom, NoteSide, ReviewNote, Store};
use tauri::State;

use super::review::string_error;

const MAX_TEXT: usize = 4_000;
const MAX_PATH: usize = 4_096;
const MAX_CHECKOUT: usize = 8_192;

fn checked_checkout(checkout_id: &str) -> Result<(), String> {
    if checkout_id.is_empty() || checkout_id.len() > MAX_CHECKOUT {
        return Err("Refresh the repository list and choose this checkout again.".into());
    }
    Ok(())
}

/// What a note may hold, checked before it is stored.
fn checked_note(path: &str, line: i64, text: &str) -> Result<String, String> {
    if path.is_empty() || path.len() > MAX_PATH || path.contains('\0') {
        return Err("This file can’t take a note.".into());
    }
    if !(1..=100_000_000).contains(&line) {
        return Err("This line can’t take a note.".into());
    }
    let text = text.trim();
    if text.is_empty() {
        return Err("Type the note first.".into());
    }
    if text.chars().count() > MAX_TEXT {
        return Err(format!("A note can be at most {MAX_TEXT} characters."));
    }
    Ok(text.to_owned())
}

/// The interface's hash of a line: hexadecimal, and too short to hold code.
fn checked_hash(hash: Option<String>) -> Result<Option<String>, String> {
    match hash {
        Some(hash)
            if hash.is_empty()
                || hash.len() > 32
                || !hash.bytes().all(|byte| byte.is_ascii_hexdigit()) =>
        {
            Err("This line can’t take a note.".into())
        }
        hash => Ok(hash),
    }
}

#[tauri::command]
pub async fn review_notes(
    store: State<'_, Mutex<Store>>,
    checkout_id: String,
) -> Result<Vec<ReviewNote>, String> {
    checked_checkout(&checkout_id)?;
    let store = store.lock().map_err(|_| "App state is unavailable")?;
    store.notes(&checkout_id).map_err(string_error)
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn add_review_note(
    store: State<'_, Mutex<Store>>,
    checkout_id: String,
    path: String,
    side: NoteSide,
    line: i64,
    text: String,
    // Set when the reader keeps a finding from Claude's review.
    from: Option<NoteFrom>,
    hash: Option<String>,
) -> Result<ReviewNote, String> {
    checked_checkout(&checkout_id)?;
    let text = checked_note(&path, line, &text)?;
    let hash = checked_hash(hash)?;
    let store = store.lock().map_err(|_| "App state is unavailable")?;
    store
        .add_note_from(
            &checkout_id,
            &path,
            side,
            line,
            &text,
            from,
            hash.as_deref(),
        )
        .map_err(string_error)
}

#[tauri::command]
pub async fn remove_review_note(
    store: State<'_, Mutex<Store>>,
    checkout_id: String,
    id: i64,
) -> Result<(), String> {
    checked_checkout(&checkout_id)?;
    let store = store.lock().map_err(|_| "App state is unavailable")?;
    store
        .remove_note(&checkout_id, id)
        .map(|_| ())
        .map_err(string_error)
}

#[tauri::command]
pub async fn clear_review_notes(
    store: State<'_, Mutex<Store>>,
    checkout_id: String,
    ids: Vec<i64>,
) -> Result<(), String> {
    checked_checkout(&checkout_id)?;
    let mut store = store.lock().map_err(|_| "App state is unavailable")?;
    store
        .clear_notes(&checkout_id, &ids)
        .map(|_| ())
        .map_err(string_error)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_needs_a_file_a_line_and_text() {
        assert_eq!(
            checked_note("src/a.ts", 3, "  Rename this \n").as_deref(),
            Ok("Rename this")
        );
        assert!(checked_note("", 3, "x").is_err());
        assert!(checked_note("a\0b", 3, "x").is_err());
        assert!(checked_note("src/a.ts", 0, "x").is_err());
        assert!(checked_note("src/a.ts", 3, " \n ").is_err());
        assert!(checked_note("src/a.ts", 3, &"x".repeat(MAX_TEXT + 1)).is_err());
        assert!(checked_note("src/a.ts", 3, &"é".repeat(MAX_TEXT)).is_ok());
    }

    #[test]
    fn a_line_hash_can_not_carry_code() {
        assert_eq!(checked_hash(None), Ok(None));
        assert_eq!(checked_hash(Some("1f00a".into())), Ok(Some("1f00a".into())));
        assert!(checked_hash(Some("let x = 1".into())).is_err());
        assert!(checked_hash(Some("a".repeat(33))).is_err());
    }
}
