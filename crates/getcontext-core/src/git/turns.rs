//! Lets background reads and writes of one repository take turns.
//!
//! Git for Windows keeps a file it reads open or mapped, and nothing can
//! replace or remove that file until it is done. A status that starts while a
//! stash clears the folder makes Git stop halfway. This is a courtesy, not a
//! lock: both sides go ahead after a while, so a slow hook never keeps a diff
//! from loading and a stuck read never keeps a click from working.

use super::write::canonicalize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// How long a write waits for reads that already run.
const FOR_READS: Duration = Duration::from_secs(4);
/// How long a write that is under way keeps new reads back.
const FOR_WRITE: Duration = Duration::from_secs(4);

#[derive(Default)]
struct Turn {
    reads: usize,
    /// When the write began to wait, and then to work. The app runs one at a
    /// time in each repository.
    write: Option<Instant>,
}

static TURNS: LazyLock<Mutex<HashMap<PathBuf, Turn>>> = LazyLock::new(Default::default);
static CHANGED: Condvar = Condvar::new();

fn turns() -> MutexGuard<'static, HashMap<PathBuf, Turn>> {
    TURNS.lock().unwrap_or_else(|error| error.into_inner())
}

/// Waits until `ready`, or until the time is up.
fn wait<'a>(
    mut turns: MutexGuard<'a, HashMap<PathBuf, Turn>>,
    ready: impl Fn(&HashMap<PathBuf, Turn>) -> Option<Duration>,
) -> MutexGuard<'a, HashMap<PathBuf, Turn>> {
    while let Some(left) = ready(&turns).filter(|left| !left.is_zero()) {
        turns = CHANGED
            .wait_timeout(turns, left)
            .unwrap_or_else(|error| error.into_inner())
            .0;
    }
    turns
}

fn leave(key: &Path, change: impl FnOnce(&mut Turn)) {
    let mut turns = turns();
    if let Some(turn) = turns.get_mut(key) {
        change(turn);
        if turn.reads == 0 && turn.write.is_none() {
            turns.remove(key);
        }
    }
    CHANGED.notify_all();
}

/// Held while Git reads a repository that a click may change.
pub struct Reading(Option<PathBuf>);

impl Drop for Reading {
    fn drop(&mut self) {
        if let Some(key) = &self.0 {
            leave(key, |turn| turn.reads -= 1);
        }
    }
}

/// Call before a read of files in a checkout, with its common directory.
/// `slot` takes the place among all reads, which other repositories need as
/// well: it is never held while this one waits for a write.
pub fn reading<S>(common_dir: &Path, slot: impl Fn() -> S) -> (Reading, S) {
    let Ok(key) = canonicalize(common_dir) else {
        return (Reading(None), slot());
    };
    let held_back = |turns: &HashMap<PathBuf, Turn>| {
        let write = turns.get(&key)?.write?;
        Some(FOR_WRITE.saturating_sub(write.elapsed())).filter(|left| !left.is_zero())
    };
    loop {
        drop(wait(turns(), held_back));
        let slot = slot();
        let mut turns = turns();
        // A write may have begun while this waited for its slot.
        if held_back(&turns).is_none() {
            turns.entry(key.clone()).or_default().reads += 1;
            return (Reading(Some(key.clone())), slot);
        }
    }
}

/// Held while a write may replace files.
#[derive(Debug)]
pub(super) struct Writing(PathBuf);

impl Drop for Writing {
    fn drop(&mut self) {
        leave(&self.0, |turn| turn.write = None);
    }
}

/// `key` is canonical already.
pub(super) fn writing(key: &Path) -> Writing {
    let started = Instant::now();
    let mut turns = turns();
    turns.entry(key.to_owned()).or_default().write = Some(started);
    let mut turns = wait(turns, |turns| {
        (turns.get(key)?.reads > 0).then(|| FOR_READS.saturating_sub(started.elapsed()))
    });
    // The work begins now, so the time that keeps reads back does too.
    turns.entry(key.to_owned()).or_default().write = Some(Instant::now());
    drop(turns);
    Writing(key.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::thread;

    #[test]
    fn a_read_and_a_write_take_turns_and_other_repositories_do_not_wait() {
        let folder = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let key = canonicalize(folder.path()).unwrap();
        let slot = || ();
        let first = reading(folder.path(), slot);
        // Reads do not wait for each other.
        drop(reading(folder.path(), slot));
        let (said, events) = mpsc::channel();
        thread::scope(|scope| {
            let writer = said.clone();
            let key = &key;
            scope.spawn(move || {
                let turn = writing(key);
                writer.send("write").unwrap();
                thread::sleep(Duration::from_millis(300));
                writer.send("written").unwrap();
                drop(turn);
            });
            thread::sleep(Duration::from_millis(200));
            assert!(events.try_recv().is_err());
            scope.spawn(move || {
                let _turn = reading(folder.path(), slot);
                said.send("read").unwrap();
            });
            thread::sleep(Duration::from_millis(100));
            drop(reading(other.path(), slot));
            assert!(events.try_recv().is_err());
            drop(first);
        });
        assert_eq!(
            events.iter().collect::<Vec<_>>(),
            ["write", "written", "read"]
        );
        assert!(!turns().contains_key(&key));
    }

    #[test]
    fn a_read_that_waits_for_a_write_holds_no_slot() {
        let folder = tempfile::tempdir().unwrap();
        let key = canonicalize(folder.path()).unwrap();
        let taken = std::sync::atomic::AtomicUsize::new(0);
        let slot = || taken.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let write = writing(&key);
        thread::scope(|scope| {
            let read = scope.spawn(|| drop(reading(folder.path(), slot)));
            thread::sleep(Duration::from_millis(100));
            assert_eq!(taken.load(std::sync::atomic::Ordering::SeqCst), 0);
            drop(write);
            read.join().unwrap();
        });
        assert_eq!(taken.load(std::sync::atomic::Ordering::SeqCst), 1);
    }

    #[test]
    fn a_write_keeps_reads_back_from_when_its_work_begins() {
        let folder = tempfile::tempdir().unwrap();
        let key = canonicalize(folder.path()).unwrap();
        let read = reading(folder.path(), || ());
        thread::scope(|scope| {
            let write = scope.spawn(|| writing(&key));
            thread::sleep(Duration::from_millis(400));
            drop(read);
            let turn = write.join().unwrap();
            let began = turns().get(&key).unwrap().write.unwrap();
            assert!(began.elapsed() < Duration::from_millis(300));
            drop(turn);
        });
    }
}
