//! The OpenCode sessions this app started and still has to delete.
//!
//! OpenCode stores a session for every run, and the app deletes its own after
//! each one. A crash or a failed delete used to leave the session in the
//! user's list for good. So the app writes the ID down before the run and
//! crosses it out after the delete, and the next run retries what is left.
//! Only an ID written here is ever deleted: the app never asks OpenCode for a
//! list of sessions, because a list also holds the user's own.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};

pub(super) const PREFIX: &str = "ses_getcontext";
/// After this many failed deletes the app stops trying: the session is
/// probably gone, or OpenCode can't delete it.
const ATTEMPTS: u32 = 5;
/// How many old sessions one run retries, so an answer isn't held up.
const RETRIES: usize = 2;
const MAX_ENTRIES: usize = 100;

static LOG: OnceLock<PathBuf> = OnceLock::new();
/// Sessions of runs in progress, which another run must not delete.
static RUNNING: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

/// Keep the list in `file`. The app calls this once when it starts.
pub fn remember_sessions_in(file: PathBuf) {
    let _ = LOG.set(file);
}

/// One run's session, written down until it is deleted.
pub(super) struct Session<'a> {
    pub id: String,
    log: Option<&'a Path>,
}

impl Session<'static> {
    pub fn start(id: String) -> Self {
        Session::start_in(id, LOG.get().map(PathBuf::as_path))
    }
}

impl<'a> Session<'a> {
    fn start_in(id: String, log: Option<&'a Path>) -> Self {
        let mut running = lock();
        running.insert(id.clone());
        if let Some(log) = log {
            let mut entries = read(log);
            entries.push((id.clone(), 0));
            write(log, &entries);
        }
        Self { id, log }
    }

    /// Delete this session, then a few that an earlier run left behind.
    /// `delete` says whether OpenCode confirmed it.
    pub fn delete(self, mut delete: impl FnMut(&str) -> bool) {
        let deleted = delete(&self.id);
        self.settle(&self.id, deleted);
        lock().remove(&self.id);
        // A tool that just failed would only fail again and hold up the answer.
        let Some(log) = self.log.filter(|_| deleted) else {
            return;
        };
        let left: Vec<String> = {
            let running = lock();
            read(log)
                .into_iter()
                .map(|(id, _)| id)
                .filter(|id| !running.contains(id))
                .take(RETRIES)
                .collect()
        };
        for id in left {
            let deleted = delete(&id);
            self.settle(&id, deleted);
        }
    }

    fn settle(&self, id: &str, deleted: bool) {
        let Some(log) = self.log else { return };
        let _running = lock();
        let mut entries = read(log);
        if !deleted && let Some(entry) = entries.iter_mut().find(|entry| entry.0 == id) {
            entry.1 += 1;
        }
        entries.retain(|entry| entry.1 < ATTEMPTS && !(deleted && entry.0 == id));
        write(log, &entries);
    }
}

fn lock() -> MutexGuard<'static, BTreeSet<String>> {
    RUNNING.lock().unwrap_or_else(|poison| poison.into_inner())
}

/// Whether the app made this ID. Anything else in the file is ignored, so an
/// edited or damaged file can't name one of the user's sessions.
fn made_here(id: &str) -> bool {
    id.len() <= 80
        && id.strip_prefix(PREFIX).is_some_and(|rest| {
            !rest.is_empty()
                && rest
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || byte.is_ascii_lowercase())
        })
}

fn read(log: &Path) -> Vec<(String, u32)> {
    let text = std::fs::read_to_string(log).unwrap_or_default();
    text.lines()
        .filter_map(|line| line.split_once(' '))
        .filter(|(id, _)| made_here(id))
        .filter_map(|(id, tries)| Some((id.to_owned(), tries.trim().parse().ok()?)))
        .collect()
}

/// Best effort: a session that can't be written down is still deleted by its run.
fn write(log: &Path, entries: &[(String, u32)]) {
    let from = entries.len().saturating_sub(MAX_ENTRIES);
    let text: String = entries[from..]
        .iter()
        .map(|(id, tries)| format!("{id} {tries}\n"))
        .collect();
    let _ = std::fs::write(log, text);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_that_was_not_deleted_is_retried_by_the_next_run() {
        let folder = tempfile::tempdir().unwrap();
        let log = folder.path().join("sessions.txt");
        let first = Session::start_in("ses_getcontextaaa1".into(), Some(&log));
        assert_eq!(
            read(&log),
            [("ses_getcontextaaa1".into(), 0)],
            "written before the run"
        );
        first.delete(|_| false);
        assert_eq!(read(&log), [("ses_getcontextaaa1".into(), 1)]);

        let mut asked = Vec::new();
        Session::start_in("ses_getcontextaaa2".into(), Some(&log)).delete(|id| {
            asked.push(id.to_owned());
            true
        });
        assert_eq!(asked, ["ses_getcontextaaa2", "ses_getcontextaaa1"]);
        assert!(read(&log).is_empty());
    }

    #[test]
    fn only_ids_the_app_made_are_ever_deleted_and_never_one_in_use() {
        let folder = tempfile::tempdir().unwrap();
        let log = folder.path().join("sessions.txt");
        std::fs::write(
            &log,
            "ses_1a2b3c 0\nses_getcontext 0\nses_getcontext../x 0\n--all 0\nses_getcontextbbb1 0\ngarbage\n",
        )
        .unwrap();
        let running = Session::start_in("ses_getcontextbbb2".into(), Some(&log));
        let mut asked = Vec::new();
        Session::start_in("ses_getcontextbbb3".into(), Some(&log)).delete(|id| {
            asked.push(id.to_owned());
            true
        });
        assert_eq!(asked, ["ses_getcontextbbb3", "ses_getcontextbbb1"]);
        assert_eq!(read(&log), [("ses_getcontextbbb2".into(), 0)]);
        running.delete(|_| true);
        assert!(read(&log).is_empty());
    }

    #[test]
    fn a_session_that_can_never_be_deleted_is_given_up() {
        let folder = tempfile::tempdir().unwrap();
        let log = folder.path().join("sessions.txt");
        std::fs::write(&log, format!("ses_getcontextccc1 {}\n", ATTEMPTS - 1)).unwrap();
        Session::start_in("ses_getcontextccc2".into(), Some(&log))
            .delete(|id| id == "ses_getcontextccc2");
        assert!(read(&log).is_empty());
    }
}
