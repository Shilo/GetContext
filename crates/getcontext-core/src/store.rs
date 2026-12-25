use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::{Connection, OptionalExtension, Result, params};
use serde::{Deserialize, Serialize};

pub struct Store {
    db: Connection,
}

#[derive(Debug)]
pub enum OpenError {
    Database(rusqlite::Error),
    UnsupportedSchema(i64),
    UnexpectedJournalMode(String),
}

/// What the user can do about a state database that does not open.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OpenProblem {
    /// Not a readable database. It can be set aside.
    Corrupt,
    /// Written by a newer version of the app.
    Newer,
    /// In use by another program right now.
    Locked,
    /// The folder or file can't be read or written.
    Unavailable,
}

impl OpenError {
    pub fn problem(&self) -> OpenProblem {
        use rusqlite::ErrorCode::*;
        match self {
            Self::UnsupportedSchema(version) if *version > 0 => OpenProblem::Newer,
            Self::UnsupportedSchema(_) => OpenProblem::Corrupt,
            Self::UnexpectedJournalMode(_) => OpenProblem::Unavailable,
            Self::Database(error) => match error.sqlite_error_code() {
                Some(DatabaseBusy | DatabaseLocked | FileLockingProtocolFailed) => {
                    OpenProblem::Locked
                }
                Some(
                    CannotOpen | PermissionDenied | ReadOnly | SystemIoFailure | DiskFull
                    | OutOfMemory | NoLargeFileSupport,
                ) => OpenProblem::Unavailable,
                // Everything else means that the contents are not what the app wrote.
                _ => OpenProblem::Corrupt,
            },
        }
    }
}

impl fmt::Display for OpenError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Database(error) => write!(formatter, "Cannot open app state: {error}"),
            Self::UnsupportedSchema(version) => {
                write!(
                    formatter,
                    "App state uses unsupported schema version {version}"
                )
            }
            Self::UnexpectedJournalMode(mode) => {
                write!(
                    formatter,
                    "App state could not enable WAL (journal mode: {mode})"
                )
            }
        }
    }
}

impl std::error::Error for OpenError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Database(error) => Some(error),
            _ => None,
        }
    }
}

impl From<rusqlite::Error> for OpenError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Database(error)
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Root {
    pub id: i64,
    pub path: String,
    pub checkout_only: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CachedRepository {
    pub root_id: i64,
    pub common_dir: String,
    /// Serialized evidence about where this root matched the repository.
    pub metadata: String,
    /// Repository-wide inventory from the most recent confirmation.
    pub latest_inventory: String,
    pub available: bool,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ReviewState {
    Unseen,
    Seen,
    ChangedSinceSeen,
}

/// Which side of a diff a note's line number counts on: the new file, or
/// the old one for a removed line.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum NoteSide {
    Additions,
    Deletions,
}

impl NoteSide {
    fn as_str(self) -> &'static str {
        match self {
            Self::Additions => "additions",
            Self::Deletions => "deletions",
        }
    }
}

/// Who wrote a note: the reader, or a finding from Claude's review that the
/// reader kept.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum NoteFrom {
    Claude,
}

/// A note the reader left on a line of a checkout's diff, for the agent.
/// The file, the line, its side and the note: never the code itself.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewNote {
    pub id: i64,
    pub path: String,
    pub side: NoteSide,
    pub line: i64,
    pub text: String,
    /// Set when the note is a kept finding; none for the reader's own.
    pub from: Option<NoteFrom>,
    /// A hash of the line's text, to find the line again after edits. Notes
    /// from before version 9, and notes on blank lines, have none.
    pub hash: Option<String>,
}

#[derive(Clone, Debug)]
pub struct BlobReview<'a> {
    pub path: &'a str,
    pub oid: &'a str,
}

/// One version to mark, with what is known about it.
#[derive(Clone, Debug)]
pub struct SeenMark {
    pub path: String,
    pub oid: String,
    /// The blob that was read, to compare a later version with.
    pub reviewed: Option<String>,
    /// The file on disk, when the version is not committed.
    pub stamp: Option<String>,
}

impl SeenMark {
    fn insert(&self, db: &Connection, repo: &str, batch: i64) -> Result<()> {
        db.prepare_cached(
            "INSERT INTO seen_blobs (repo, path, oid, reviewed, marked, stamp)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT (repo, path, oid) DO UPDATE SET stamp = coalesce(excluded.stamp, stamp)",
        )?
        .execute(params![
            repo,
            self.path,
            self.oid,
            self.reviewed,
            batch,
            self.stamp
        ])
        .map(|_| ())
    }
}

/// Renames an unreadable database and its journal files so a fresh one can be
/// created. Nothing is deleted. Returns the new path of the database.
pub fn set_aside(path: &Path, stamp: &str) -> io::Result<PathBuf> {
    let beside = |suffix: &str| {
        let mut name = path.as_os_str().to_owned();
        name.push(suffix);
        PathBuf::from(name)
    };
    let target = format!(".corrupt-{stamp}");
    // The journals go first: SQLite could replay one into a new database.
    let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
    for suffix in ["-wal", "-shm", ""] {
        let from = beside(suffix);
        let to = beside(&format!("{target}{suffix}"));
        let result = match to.try_exists() {
            Ok(false) => fs::rename(&from, &to),
            Ok(true) => Err(io::ErrorKind::AlreadyExists.into()),
            Err(error) => Err(error),
        };
        match result {
            Ok(()) => moved.push((from, to)),
            Err(error) if error.kind() == io::ErrorKind::NotFound && !suffix.is_empty() => {}
            Err(error) => {
                for (from, to) in moved.iter().rev() {
                    let _ = fs::rename(to, from);
                }
                return Err(error);
            }
        }
    }
    Ok(beside(&target))
}

impl Store {
    /// Open a database in app-owned storage. The caller creates the parent directory.
    pub fn open(path: &Path) -> std::result::Result<Self, OpenError> {
        let mut db = Connection::open(path)?;
        db.busy_timeout(Duration::from_secs(3))?;
        db.pragma_update(None, "foreign_keys", true)?;
        let migration = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let version: i64 = migration.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        if !(0..=10).contains(&version) {
            return Err(OpenError::UnsupportedSchema(version));
        }
        if version == 0 {
            migration.execute_batch(
                "CREATE TABLE roots (
                     id INTEGER PRIMARY KEY AUTOINCREMENT,
                     path TEXT NOT NULL UNIQUE
                 );
                 CREATE TABLE settings (
                     key TEXT PRIMARY KEY,
                     value TEXT NOT NULL
                 ) WITHOUT ROWID;
                 CREATE TABLE seen_blobs (
                     repo TEXT NOT NULL,
                     path TEXT NOT NULL,
                     oid TEXT NOT NULL,
                     PRIMARY KEY (repo, path, oid)
                 ) WITHOUT ROWID;",
            )?;
        }
        if version < 2 {
            migration.execute_batch(
                "CREATE TABLE repository_cache (
                     root_id INTEGER NOT NULL REFERENCES roots(id) ON DELETE CASCADE,
                     common_dir TEXT NOT NULL,
                     metadata TEXT NOT NULL,
                     available INTEGER NOT NULL CHECK (available IN (0, 1)),
                     PRIMARY KEY (root_id, common_dir)
                 ) WITHOUT ROWID;
                 CREATE TABLE hidden_repositories (
                     common_dir TEXT PRIMARY KEY
                 ) WITHOUT ROWID;",
            )?;
        }
        if version < 3 {
            migration.execute_batch(
                "ALTER TABLE repository_cache ADD COLUMN observed INTEGER NOT NULL DEFAULT 0;
                 CREATE INDEX repository_observation ON repository_cache (observed);
                 CREATE INDEX repository_membership ON repository_cache (common_dir);
                 CREATE TABLE repository_inventory (
                     common_dir TEXT PRIMARY KEY,
                     metadata TEXT NOT NULL
                 ) WITHOUT ROWID;
                 INSERT INTO repository_inventory (common_dir, metadata)
                 SELECT common_dir, metadata FROM repository_cache AS candidate
                 WHERE root_id = (
                     SELECT root_id FROM repository_cache AS member
                     WHERE member.common_dir = candidate.common_dir
                     ORDER BY available DESC, root_id LIMIT 1
                 );
                 CREATE TRIGGER remove_unused_repository_inventory
                 AFTER DELETE ON repository_cache
                 WHEN NOT EXISTS (SELECT 1 FROM repository_cache WHERE common_dir = OLD.common_dir)
                 BEGIN
                     DELETE FROM repository_inventory WHERE common_dir = OLD.common_dir;
                 END;
                 PRAGMA user_version = 3;",
            )?;
        }
        if version < 4 {
            migration.execute_batch(
                "ALTER TABLE roots ADD COLUMN checkout_only INTEGER NOT NULL DEFAULT 0;
                 PRAGMA user_version = 4;",
            )?;
        }
        if version < 5 {
            // The blob a review mark was made on, so a later version can be
            // compared with it. An object ID only, never the contents.
            migration.execute_batch(
                "CREATE TABLE IF NOT EXISTS seen_blobs (
                     repo TEXT NOT NULL,
                     path TEXT NOT NULL,
                     oid TEXT NOT NULL,
                     PRIMARY KEY (repo, path, oid)
                 ) WITHOUT ROWID;
                 ALTER TABLE seen_blobs ADD COLUMN reviewed TEXT;
                 ALTER TABLE seen_blobs ADD COLUMN marked INTEGER NOT NULL DEFAULT 0;
                 PRAGMA user_version = 5;",
            )?;
        }
        if version < 6 {
            // Notes on lines, kept per checkout until they are sent. The
            // file, line, side and note only: no code is stored.
            migration.execute_batch(
                "CREATE TABLE review_notes (
                     id INTEGER PRIMARY KEY AUTOINCREMENT,
                     checkout TEXT NOT NULL,
                     path TEXT NOT NULL,
                     side TEXT NOT NULL CHECK (side IN ('additions', 'deletions')),
                     line INTEGER NOT NULL CHECK (line > 0),
                     text TEXT NOT NULL
                 );
                 CREATE INDEX review_notes_checkout ON review_notes (checkout);
                 PRAGMA user_version = 6;",
            )?;
        }
        if version < 7 {
            // A note kept from Claude's review says so. Still no code.
            migration.execute_batch(
                "ALTER TABLE review_notes ADD COLUMN source TEXT CHECK (source IS NULL OR source = 'claude');
                 PRAGMA user_version = 7;",
            )?;
        }
        if version < 8 {
            migration.execute_batch(
                "CREATE TABLE cleanup_log (
                     id TEXT NOT NULL UNIQUE,
                     metadata TEXT NOT NULL
                 );
                 PRAGMA user_version = 8;",
            )?;
        }
        if version < 9 {
            // A hash of the noted line, so the note can follow it. No code.
            migration.execute_batch(
                "ALTER TABLE review_notes ADD COLUMN line_hash TEXT;
                 PRAGMA user_version = 9;",
            )?;
        }
        if version < 10 {
            // The file on disk a mark was made on: its folder, size and write
            // time. While they are the same, no contents need comparing.
            migration.execute_batch(
                "ALTER TABLE seen_blobs ADD COLUMN stamp TEXT;
                 PRAGMA user_version = 10;",
            )?;
        }
        migration.commit()?;
        let mode: String = db.query_row("PRAGMA journal_mode = WAL", [], |row| row.get(0))?;
        if !mode.eq_ignore_ascii_case("wal") {
            return Err(OpenError::UnexpectedJournalMode(mode));
        }
        Ok(Self { db })
    }

    /// Persist a canonical path supplied by the discovery boundary.
    pub fn add_root(&self, path: &str) -> Result<Root> {
        let id = self.db.query_row(
            "INSERT INTO roots (path) VALUES (?1)
             ON CONFLICT (path) DO UPDATE SET checkout_only = 0 RETURNING id",
            [path],
            |row| row.get(0),
        )?;
        Ok(Root {
            id,
            path: path.into(),
            checkout_only: false,
        })
    }

    pub fn roots(&self) -> Result<Vec<Root>> {
        let mut stmt = self
            .db
            .prepare("SELECT id, path, checkout_only FROM roots ORDER BY id")?;
        stmt.query_map([], |row| {
            Ok(Root {
                id: row.get(0)?,
                path: row.get(1)?,
                checkout_only: row.get(2)?,
            })
        })?
        .collect()
    }

    pub fn remove_root(&self, id: i64) -> Result<bool> {
        Ok(self.db.execute("DELETE FROM roots WHERE id = ?1", [id])? != 0)
    }

    pub fn cached_repositories(&self) -> Result<Vec<CachedRepository>> {
        self.repository_rows("", [])
    }

    pub fn cached_repository(&self, common_dir: &str) -> Result<Vec<CachedRepository>> {
        self.repository_rows("WHERE repository_cache.common_dir = ?1", [common_dir])
    }

    pub fn cached_root(&self, root_id: i64) -> Result<Vec<CachedRepository>> {
        self.repository_rows("WHERE root_id = ?1", [root_id])
    }

    fn repository_rows(
        &self,
        filter: &str,
        args: impl rusqlite::Params,
    ) -> Result<Vec<CachedRepository>> {
        let mut stmt = self.db.prepare(&format!(
            "SELECT root_id, repository_cache.common_dir, repository_cache.metadata,
                        available, repository_inventory.metadata
                 FROM repository_cache
                 INNER JOIN repository_inventory USING (common_dir)
                      {filter} ORDER BY available DESC, observed DESC, root_id"
        ))?;
        stmt.query_map(args, |row| {
            Ok(CachedRepository {
                root_id: row.get(0)?,
                common_dir: row.get(1)?,
                metadata: row.get(2)?,
                available: row.get(3)?,
                latest_inventory: row.get(4)?,
            })
        })?
        .collect()
    }

    /// Record a confirmed inventory once, when it is streamed. Scan completion
    /// only changes membership availability and cannot reorder observations.
    pub fn cache_repository(
        &mut self,
        root_id: i64,
        common_dir: &str,
        inventory: &str,
        metadata: &str,
    ) -> Result<()> {
        let tx = self.db.transaction()?;
        Self::cache_in_transaction(&tx, root_id, common_dir, inventory, metadata)?;
        tx.commit()
    }

    /// Save only the explicit checkout and its confirmed inventory, together.
    pub fn register_clone(
        &mut self,
        path: &str,
        common_dir: &str,
        inventory: &str,
        metadata: &str,
    ) -> Result<Root> {
        let tx = self.db.transaction()?;
        let (id, checkout_only) = tx.query_row(
            "INSERT INTO roots (path, checkout_only) VALUES (?1, 1)
             ON CONFLICT (path) DO UPDATE SET path = excluded.path RETURNING id, checkout_only",
            [path],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        Self::cache_in_transaction(&tx, id, common_dir, inventory, metadata)?;
        tx.execute(
            "DELETE FROM hidden_repositories WHERE common_dir = ?1",
            [common_dir],
        )?;
        tx.commit()?;
        Ok(Root {
            id,
            path: path.into(),
            checkout_only,
        })
    }

    fn cache_in_transaction(
        tx: &rusqlite::Transaction<'_>,
        root_id: i64,
        common_dir: &str,
        inventory: &str,
        metadata: &str,
    ) -> Result<()> {
        tx.execute(
            "INSERT INTO repository_cache (root_id, common_dir, metadata, available, observed)
             VALUES (?1, ?2, ?3, 1, (SELECT coalesce(max(observed), 0) + 1 FROM repository_cache))
             ON CONFLICT (root_id, common_dir)
             DO UPDATE SET metadata = excluded.metadata, available = 1, observed = excluded.observed",
            params![root_id, common_dir, metadata],
        )?;
        tx.execute(
            "INSERT INTO repository_inventory (common_dir, metadata) VALUES (?1, ?2)
             ON CONFLICT (common_dir) DO UPDATE SET metadata = excluded.metadata",
            params![common_dir, inventory],
        )?;
        Ok(())
    }

    /// Reconcile a root after traversal. A missing entry has no replacement
    /// metadata. A surviving entry can drop old discovery paths without
    /// becoming a newer observation.
    pub fn reconcile_repositories(
        &mut self,
        root_id: i64,
        entries: &[(String, Option<String>)],
    ) -> Result<()> {
        let tx = self.db.transaction()?;
        {
            let mut stmt = tx.prepare(
                "UPDATE repository_cache SET available = ?3 IS NOT NULL,
                     metadata = coalesce(?3, metadata)
                 WHERE root_id = ?1 AND common_dir = ?2",
            )?;
            for (common_dir, metadata) in entries {
                stmt.execute(params![root_id, common_dir, metadata])?;
            }
        }
        tx.commit()
    }

    pub fn set_repository_hidden(&self, common_dir: &str, hidden: bool) -> Result<()> {
        let sql = if hidden {
            "INSERT OR IGNORE INTO hidden_repositories (common_dir) VALUES (?1)"
        } else {
            "DELETE FROM hidden_repositories WHERE common_dir = ?1"
        };
        self.db.execute(sql, [common_dir])?;
        Ok(())
    }

    pub fn hidden_repositories(&self) -> Result<Vec<String>> {
        let mut stmt = self
            .db
            .prepare("SELECT common_dir FROM hidden_repositories")?;
        stmt.query_map([], |row| row.get(0))?.collect()
    }

    pub fn is_repository_hidden(&self, common_dir: &str) -> Result<bool> {
        self.db.query_row(
            "SELECT EXISTS (SELECT 1 FROM hidden_repositories WHERE common_dir = ?1)",
            [common_dir],
            |row| row.get(0),
        )
    }

    /// Drops a repository that no folder holds any more, with its review marks,
    /// notes and hidden state. A clone's own folder entry goes with it.
    pub fn forget_missing_repository(&self, common_dir: &str) -> Result<bool> {
        let tx = self.db.unchecked_transaction()?;
        let folders = tx
            .prepare(
                "SELECT id FROM roots INNER JOIN repository_cache ON root_id = id
                 WHERE checkout_only = 1 AND common_dir = ?1",
            )?
            .query_map([common_dir], |row| row.get::<_, i64>(0))?
            .collect::<Result<Vec<_>>>()?;
        let changed = tx.execute(
            "DELETE FROM repository_cache AS cached
             WHERE common_dir = ?1 AND NOT EXISTS (
                 SELECT 1 FROM repository_cache AS source
                 WHERE source.common_dir = cached.common_dir AND source.available = 1
             )",
            [common_dir],
        )?;
        if changed != 0 {
            for id in folders {
                tx.execute(
                    "DELETE FROM roots WHERE id = ?1
                     AND NOT EXISTS (SELECT 1 FROM repository_cache WHERE root_id = ?1)",
                    [id],
                )?;
            }
            tx.execute("DELETE FROM seen_blobs WHERE repo = ?1", [common_dir])?;
            tx.execute(
                "DELETE FROM hidden_repositories WHERE common_dir = ?1",
                [common_dir],
            )?;
            // A checkout's identity is a JSON list that starts with its repository.
            tx.execute(
                "DELETE FROM review_notes WHERE CASE WHEN json_valid(checkout)
                     THEN json_extract(checkout, '$[0]') = ?1 ELSE 0 END",
                [common_dir],
            )?;
        }
        tx.commit()?;
        Ok(changed != 0)
    }

    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        self.db
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |row| {
                row.get(0)
            })
            .optional()
    }

    /// Recovery metadata only. Record the intent before touching Git, so a
    /// crash between the change and its receipt cannot erase the branch tip.
    pub fn save_cleanup(&self, id: &str, metadata: &str) -> Result<()> {
        self.db.execute(
            "INSERT INTO cleanup_log (id,metadata) VALUES (?1,?2)
             ON CONFLICT(id) DO UPDATE SET metadata=excluded.metadata",
            params![id, metadata],
        )?;
        Ok(())
    }

    pub fn cleanup_entry(&self, id: &str) -> Result<String> {
        self.db.query_row(
            "SELECT metadata FROM cleanup_log WHERE id=?1",
            [id],
            |row| row.get(0),
        )
    }

    pub fn cleanup_history(&self, offset: u32) -> Result<Vec<String>> {
        self.db
            .prepare("SELECT metadata FROM cleanup_log ORDER BY rowid DESC LIMIT 50 OFFSET ?1")?
            .query_map([offset], |row| row.get(0))?
            .collect()
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.db.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    /// `repo` is the common Git directory identity, shared by all its checkouts.
    pub fn review_state(&self, repo: &str, blob: &BlobReview<'_>) -> Result<ReviewState> {
        self.db.query_row(
            "SELECT CASE
                 WHEN EXISTS (SELECT 1 FROM seen_blobs WHERE repo = ?1 AND path = ?2 AND oid = ?3) THEN 2
                 WHEN EXISTS (SELECT 1 FROM seen_blobs WHERE repo = ?1 AND path = ?2) THEN 1
                 ELSE 0 END",
            params![repo, blob.path, blob.oid],
            |row| match row.get::<_, i64>(0)? {
                2 => Ok(ReviewState::Seen),
                1 => Ok(ReviewState::ChangedSinceSeen),
                _ => Ok(ReviewState::Unseen),
            },
        )
    }

    pub fn mark_seen(&mut self, repo: &str, blobs: &[BlobReview<'_>]) -> Result<()> {
        let tx = self.db.transaction()?;
        {
            let mut stmt = tx.prepare_cached(
                "INSERT INTO seen_blobs (repo, path, oid) VALUES (?1, ?2, ?3)
                 ON CONFLICT (repo, path, oid) DO NOTHING",
            )?;
            for blob in blobs {
                stmt.execute(params![repo, blob.path, blob.oid])?;
            }
        }
        tx.commit()
    }

    /// Marks one version and remembers the blob it was read at, when that is
    /// known. `marked` orders the marks of one path.
    pub fn mark_seen_at(
        &mut self,
        repo: &str,
        blob: &BlobReview<'_>,
        reviewed: Option<&str>,
        marked: i64,
    ) -> Result<()> {
        self.db.execute(
            "INSERT INTO seen_blobs (repo, path, oid, reviewed, marked) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (repo, path, oid) DO UPDATE SET reviewed = excluded.reviewed, marked = excluded.marked",
            params![repo, blob.path, blob.oid, reviewed, marked],
        )?;
        Ok(())
    }

    /// Marks many versions in one step. `batch` is when: it orders them like
    /// `marked` does, and names them for `undo_marks`. A version that was
    /// marked before keeps that mark, which the undo then leaves alone.
    pub fn mark_all_seen(&mut self, repo: &str, marks: &[SeenMark], batch: i64) -> Result<()> {
        let tx = self.db.transaction()?;
        for mark in marks {
            mark.insert(&tx, repo, batch)?;
        }
        tx.commit()
    }

    /// Puts the version Git knows a file by in place of the object ID its mark
    /// was made with. A mark that was taken back since then stays away.
    pub fn name_marks(
        &mut self,
        repo: &str,
        named: &[(SeenMark, String)],
        batch: i64,
    ) -> Result<()> {
        let tx = self.db.transaction()?;
        for (mark, oid) in named {
            let taken = tx
                .prepare_cached(
                    "DELETE FROM seen_blobs WHERE repo = ?1 AND path = ?2 AND oid = ?3 AND marked = ?4",
                )?
                .execute(params![repo, mark.path, oid, batch])?;
            if taken > 0 {
                mark.insert(&tx, repo, batch)?;
            }
        }
        tx.commit()
    }

    /// Takes back what one `mark_all_seen` added. A file marked again since
    /// stays marked.
    pub fn undo_marks(&self, batch: i64) -> Result<usize> {
        self.db
            .execute("DELETE FROM seen_blobs WHERE marked = ?1", [batch])
    }

    /// Whether the path was marked while the file on disk had this stamp.
    pub fn seen_stamp(&self, repo: &str, path: &str, stamp: &str) -> Result<bool> {
        self.db
            .prepare_cached(
                "SELECT EXISTS (SELECT 1 FROM seen_blobs WHERE repo = ?1 AND path = ?2 AND stamp = ?3)",
            )?
            .query_row(params![repo, path, stamp], |row| row.get(0))
    }

    /// The blob of the path's most recent review mark, if one was recorded.
    pub fn reviewed_blob(&self, repo: &str, path: &str) -> Result<Option<String>> {
        self.db
            .query_row(
                "SELECT reviewed FROM seen_blobs WHERE repo = ?1 AND path = ?2 AND reviewed IS NOT NULL
                 ORDER BY marked DESC LIMIT 1",
                params![repo, path],
                |row| row.get(0),
            )
            .optional()
    }

    /// Cleanup only needs checkout identities. Never load note text into a scan.
    pub fn checkouts_with_notes(&self) -> Result<Vec<String>> {
        self.db
            .prepare_cached("SELECT DISTINCT checkout FROM review_notes ORDER BY checkout")?
            .query_map([], |row| row.get(0))?
            .collect()
    }

    /// Count pending feedback without reading its text into the work list.
    pub fn note_count(&self, checkout: &str) -> Result<i64> {
        self.db
            .prepare_cached("SELECT count(*) FROM review_notes WHERE checkout = ?1")?
            .query_row([checkout], |row| row.get(0))
    }

    /// A checkout's notes, oldest first.
    pub fn notes(&self, checkout: &str) -> Result<Vec<ReviewNote>> {
        let mut stmt = self.db.prepare_cached(
            "SELECT id, path, side, line, text, source, line_hash FROM review_notes WHERE checkout = ?1 ORDER BY id",
        )?;
        stmt.query_map([checkout], |row| {
            Ok(ReviewNote {
                id: row.get(0)?,
                path: row.get(1)?,
                side: if row.get::<_, String>(2)? == "deletions" {
                    NoteSide::Deletions
                } else {
                    NoteSide::Additions
                },
                line: row.get(3)?,
                text: row.get(4)?,
                from: (row.get::<_, Option<String>>(5)?.as_deref() == Some("claude"))
                    .then_some(NoteFrom::Claude),
                hash: row.get(6)?,
            })
        })?
        .collect()
    }

    pub fn add_note(
        &self,
        checkout: &str,
        path: &str,
        side: NoteSide,
        line: i64,
        text: &str,
    ) -> Result<ReviewNote> {
        self.add_note_from(checkout, path, side, line, text, None, None)
    }

    /// A note, or a finding the reader kept, which remembers it came from
    /// Claude. `hash` is of the noted line's text.
    #[allow(clippy::too_many_arguments)]
    pub fn add_note_from(
        &self,
        checkout: &str,
        path: &str,
        side: NoteSide,
        line: i64,
        text: &str,
        from: Option<NoteFrom>,
        hash: Option<&str>,
    ) -> Result<ReviewNote> {
        self.db.execute(
            "INSERT INTO review_notes (checkout, path, side, line, text, source, line_hash) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![checkout, path, side.as_str(), line, text, from.map(|_| "claude"), hash],
        )?;
        Ok(ReviewNote {
            id: self.db.last_insert_rowid(),
            path: path.into(),
            side,
            line,
            text: text.into(),
            from,
            hash: hash.map(str::to_owned),
        })
    }

    pub fn remove_note(&self, checkout: &str, id: i64) -> Result<bool> {
        let changed = self.db.execute(
            "DELETE FROM review_notes WHERE checkout = ?1 AND id = ?2",
            params![checkout, id],
        )?;
        Ok(changed != 0)
    }

    /// Removes the notes that were sent. A note added while sending stays.
    pub fn clear_notes(&mut self, checkout: &str, ids: &[i64]) -> Result<usize> {
        let tx = self.db.transaction()?;
        let mut removed = 0;
        {
            let mut stmt =
                tx.prepare_cached("DELETE FROM review_notes WHERE checkout = ?1 AND id = ?2")?;
            for id in ids {
                removed += stmt.execute(params![checkout, id])?;
            }
        }
        tx.commit()?;
        Ok(removed)
    }

    /// `stamp` is the file on disk, whose mark may name another version.
    pub fn mark_unseen(
        &self,
        repo: &str,
        blob: &BlobReview<'_>,
        stamp: Option<&str>,
    ) -> Result<()> {
        self.db.execute(
            "DELETE FROM seen_blobs WHERE repo = ?1 AND path = ?2 AND (oid = ?3 OR stamp = ?4)",
            params![repo, blob.path, blob.oid, stamp],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roots_and_settings_survive_reopen() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("state.db");
        let store = Store::open(&path)?;
        let root = store.add_root("test/projects")?;
        assert_eq!(store.add_root("test/projects")?, root);
        store.set_setting("theme", "light")?;
        store.set_setting("theme", "dark")?;
        drop(store);

        let store = Store::open(&path)?;
        assert_eq!(store.roots()?.as_slice(), std::slice::from_ref(&root));
        assert_eq!(store.setting("theme")?.as_deref(), Some("dark"));
        assert!(store.remove_root(root.id)?);
        assert!(!store.remove_root(root.id)?);
        assert_ne!(store.add_root(&root.path)?.id, root.id);
        Ok(())
    }

    #[test]
    fn review_distinguishes_paths_repos_and_content()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("state.db");
        let mut store = Store::open(&path)?;
        let reviewed = BlobReview {
            path: "é/source.txt",
            oid: "first",
        };
        let changed = BlobReview {
            oid: "second",
            ..reviewed.clone()
        };
        let other = BlobReview {
            path: "other.txt",
            ..reviewed.clone()
        };
        assert_eq!(store.review_state("repo", &reviewed)?, ReviewState::Unseen);
        store.mark_seen("repo", &[reviewed.clone(), reviewed.clone()])?;
        drop(store);

        let store = Store::open(&path)?;
        assert_eq!(store.review_state("repo", &reviewed)?, ReviewState::Seen);
        assert_eq!(
            store.review_state("repo", &changed)?,
            ReviewState::ChangedSinceSeen
        );
        assert_eq!(store.review_state("repo", &other)?, ReviewState::Unseen);
        assert_eq!(
            store.review_state("other-repo", &reviewed)?,
            ReviewState::Unseen
        );
        store.mark_unseen("repo", &reviewed, None)?;
        assert_eq!(store.review_state("repo", &reviewed)?, ReviewState::Unseen);
        Ok(())
    }

    #[test]
    fn the_latest_reviewed_blob_is_remembered() -> Result<()> {
        let temp = tempfile::tempdir().unwrap();
        let mut store = Store::open(&temp.path().join("state.db")).unwrap();
        let first = BlobReview {
            path: "p",
            oid: "one",
        };
        let second = BlobReview {
            path: "p",
            oid: "two",
        };
        assert_eq!(store.reviewed_blob("repo", "p")?, None);
        store.mark_seen_at("repo", &first, Some("aaaa"), 1)?;
        store.mark_seen_at("repo", &second, None, 2)?;
        assert_eq!(store.reviewed_blob("repo", "p")?.as_deref(), Some("aaaa"));
        store.mark_seen_at("repo", &second, Some("bbbb"), 3)?;
        assert_eq!(store.reviewed_blob("repo", "p")?.as_deref(), Some("bbbb"));
        assert_eq!(store.review_state("repo", &first)?, ReviewState::Seen);
        assert_eq!(store.reviewed_blob("other", "p")?, None);
        Ok(())
    }

    #[test]
    fn a_batch_of_marks_is_undone_without_the_ones_made_before_or_after() -> Result<()> {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("state.db");
        let mut store = Store::open(&path).unwrap();
        // A mark from before stamps, in the table as version 9 left it.
        let blob = |path, oid| BlobReview { path, oid };
        store.mark_seen_at("repo", &blob("old", "one"), None, 1)?;
        store
            .db
            .execute_batch("ALTER TABLE seen_blobs DROP COLUMN stamp; PRAGMA user_version = 9;")?;
        drop(store);
        let mut store = Store::open(&path).unwrap();
        assert!(!store.seen_stamp("repo", "old", "x:1@1")?);

        let mark = |path: &str, oid: &str| SeenMark {
            path: path.into(),
            oid: oid.into(),
            reviewed: Some("aaaa".into()),
            stamp: Some(format!("x:{path}")),
        };
        let marks = [mark("old", "one"), mark("old", "two"), mark("new", "one")];
        store.mark_all_seen("repo", &marks, 5)?;
        store.mark_all_seen("other", &[mark("new", "one")], 6)?;
        assert_eq!(
            store.review_state("repo", &blob("new", "one"))?,
            ReviewState::Seen
        );
        assert!(store.seen_stamp("repo", "new", "x:new")?);
        assert!(!store.seen_stamp("repo", "new", "y:new")?);
        assert!(store.seen_stamp("repo", "old", "x:old")?);

        // Marked again by hand, so it is no longer the batch's.
        store.mark_seen_at("repo", &blob("old", "two"), None, 7)?;
        assert_eq!(store.undo_marks(5)?, 1);
        let state = |repo, path, oid| store.review_state(repo, &blob(path, oid));
        assert_eq!(state("repo", "new", "one")?, ReviewState::Unseen);
        assert_eq!(state("repo", "old", "one")?, ReviewState::Seen);
        assert_eq!(state("repo", "old", "two")?, ReviewState::Seen);
        assert_eq!(state("other", "new", "one")?, ReviewState::Seen);

        // Git's name for a file takes the place of the one its mark began with,
        // unless the mark is gone by then.
        store.mark_all_seen("repo", &[mark("late", "disk"), mark("undone", "disk")], 8)?;
        store.mark_unseen("repo", &blob("undone", "disk"), None)?;
        let named = [
            (mark("late", "git"), "disk".to_owned()),
            (mark("undone", "git"), "disk".to_owned()),
        ];
        store.name_marks("repo", &named, 8)?;
        let state = |repo, path, oid| store.review_state(repo, &blob(path, oid));
        assert_eq!(state("repo", "late", "git")?, ReviewState::Seen);
        assert_eq!(
            state("repo", "late", "disk")?,
            ReviewState::ChangedSinceSeen
        );
        assert_eq!(state("repo", "undone", "git")?, ReviewState::Unseen);
        assert_eq!(store.undo_marks(8)?, 1);

        // Unmarking the file on disk drops its mark under any version.
        store.mark_unseen("other", &blob("new", "changed"), Some("x:new"))?;
        assert_eq!(state("other", "new", "one")?, ReviewState::Unseen);
        Ok(())
    }

    #[test]
    fn notes_belong_to_their_checkout_and_survive_reopen() -> Result<()> {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("state.db");
        let store = Store::open(&path).unwrap();
        let first = store.add_note("one", "src/a.ts", NoteSide::Additions, 12, "Rename this")?;
        let second = store.add_note("one", "src/b.ts", NoteSide::Deletions, 3, "Keep it")?;
        let other = store.add_note("two", "src/a.ts", NoteSide::Additions, 12, "Elsewhere")?;
        drop(store);

        let mut store = Store::open(&path).unwrap();
        assert_eq!(store.note_count("one")?, 2);
        assert_eq!(store.note_count("two")?, 1);
        assert_eq!(store.checkouts_with_notes()?, ["one", "two"]);
        assert_eq!(store.note_count("empty")?, 0);
        assert_eq!(store.notes("one")?, vec![first.clone(), second.clone()]);
        assert_eq!(store.notes("two")?, vec![other.clone()]);
        // A note is removed only from its own checkout.
        assert!(!store.remove_note("two", first.id)?);
        assert!(store.remove_note("one", first.id)?);
        // Sending clears the sent notes, not one added meanwhile.
        let late = store.add_note("one", "src/c.ts", NoteSide::Additions, 1, "Later")?;
        assert_eq!(store.clear_notes("one", &[second.id, other.id])?, 1);
        assert_eq!(store.note_count("one")?, 1);
        assert_eq!(store.notes("one")?, vec![late]);
        assert_eq!(store.notes("two")?, vec![other]);
        // Only the file, line, side and note are stored, with a hash of the line.
        let columns: Vec<String> = store
            .db
            .prepare("SELECT name FROM pragma_table_info('review_notes')")?
            .query_map([], |row| row.get(0))?
            .collect::<Result<_>>()?;
        assert_eq!(
            columns,
            [
                "id",
                "checkout",
                "path",
                "side",
                "line",
                "text",
                "source",
                "line_hash"
            ]
        );
        // A kept finding says it came from Claude, and reads back that way.
        let kept = store.add_note_from(
            "one",
            "src/d.ts",
            NoteSide::Additions,
            4,
            "Off by one",
            Some(NoteFrom::Claude),
            Some("1a2b3c"),
        )?;
        assert_eq!(store.notes("one")?.last(), Some(&kept));
        assert_eq!(kept.from, Some(NoteFrom::Claude));
        assert_eq!(kept.hash.as_deref(), Some("1a2b3c"));
        Ok(())
    }

    #[test]
    fn notes_from_before_line_hashes_keep_working() -> Result<()> {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("notes.db");
        let store = Store::open(&path).unwrap();
        store.add_note("one", "src/a.ts", NoteSide::Additions, 12, "Rename this")?;
        // The table as version 8 left it.
        store.db.execute_batch(
            "ALTER TABLE review_notes DROP COLUMN line_hash;
             ALTER TABLE seen_blobs DROP COLUMN stamp;
             PRAGMA user_version = 8;",
        )?;
        drop(store);
        let store = Store::open(&path).unwrap();
        let notes = store.notes("one")?;
        assert_eq!((notes.len(), notes[0].line), (1, 12));
        assert_eq!(notes[0].hash, None);
        Ok(())
    }

    #[test]
    fn cleanup_history_survives_restart_and_keeps_attempt_order() -> Result<()> {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("history.db");
        {
            let store = Store::open(&path).unwrap();
            for id in 0..51 {
                store.save_cleanup(&id.to_string(), &format!("pending {id}"))?;
            }
            store.save_cleanup("0", "restored")?;
        }
        let store = Store::open(&path).unwrap();
        let latest = store.cleanup_history(0)?;
        assert_eq!(latest.len(), 50);
        assert_eq!(latest[0], "pending 50");
        assert_eq!(store.cleanup_history(50)?, ["restored"]);
        assert_eq!(store.cleanup_entry("0")?, "restored");
        assert!(store.cleanup_entry("missing").is_err());
        Ok(())
    }

    #[test]
    fn future_schema_keeps_original_journal_mode() -> Result<()> {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("state.db");
        let db = Connection::open(&path)?;
        db.pragma_update(None, "user_version", 99)?;
        assert!(matches!(
            Store::open(&path),
            Err(OpenError::UnsupportedSchema(99))
        ));
        let mode: String = db.pragma_query_value(None, "journal_mode", |row| row.get(0))?;
        assert_eq!(mode, "delete");
        Ok(())
    }

    #[test]
    fn a_damaged_database_is_set_aside_with_its_journals_and_replaced() -> Result<()> {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("state.db");
        let file = |name: &str| temp.path().join(name);
        fs::write(
            &path,
            "not a database, but long enough to be read as one".repeat(40),
        )
        .unwrap();
        let error = Store::open(&path).err().unwrap();
        assert_eq!(error.problem(), OpenProblem::Corrupt);
        fs::write(file("state.db-wal"), "journal").unwrap();

        let aside = set_aside(&path, "20261222-101500").unwrap();
        assert_eq!(aside, file("state.db.corrupt-20261222-101500"));
        assert!(fs::read(&aside).unwrap().starts_with(b"not a database"));
        assert_eq!(
            fs::read(file("state.db.corrupt-20261222-101500-wal")).unwrap(),
            b"journal"
        );
        assert!(!path.exists() && !file("state.db-wal").exists());
        let store = Store::open(&path).unwrap();
        assert!(store.roots()?.is_empty());
        drop(store);

        // A name that is taken changes nothing.
        assert!(set_aside(&path, "20261222-101500").is_err());
        assert!(path.exists());
        Ok(())
    }

    #[test]
    fn a_locked_newer_or_unreachable_database_is_told_apart() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("state.db");
        drop(Store::open(&path).unwrap());
        let other = Connection::open(&path).unwrap();
        other.execute_batch("BEGIN EXCLUSIVE").unwrap();
        let locked = Store::open(&path).err().unwrap();
        assert_eq!(locked.problem(), OpenProblem::Locked);
        other
            .execute_batch("COMMIT; PRAGMA user_version = 99")
            .unwrap();
        let newer = Store::open(&path).err().unwrap();
        assert_eq!(newer.problem(), OpenProblem::Newer);
        // A folder where the file should be.
        let folder = temp.path().join("folder.db");
        fs::create_dir(&folder).unwrap();
        let unavailable = Store::open(&folder).err().unwrap();
        assert_eq!(unavailable.problem(), OpenProblem::Unavailable);
    }

    #[test]
    fn forgetting_a_repository_drops_what_was_kept_for_it() -> Result<()> {
        let temp = tempfile::tempdir().unwrap();
        let mut store = Store::open(&temp.path().join("state.db")).unwrap();
        let (gone, kept) = (r"C:\clone\.git", r"C:\kept\.git");
        let checkout = |repo: &str| serde_json::to_string(&(repo, "path", Some("admin"))).unwrap();
        let clone = store.register_clone(r"C:\clone", gone, "inventory", "scopes")?;
        let parent = store.add_root(r"C:\projects")?;
        store.cache_repository(parent.id, kept, "inventory", "scopes")?;
        for repo in [gone, kept] {
            let blob = BlobReview {
                path: "a",
                oid: "1",
            };
            store.mark_seen(repo, &[blob])?;
            store.add_note(&checkout(repo), "a", NoteSide::Additions, 1, "note")?;
            store.set_repository_hidden(repo, true)?;
        }
        store.add_note("not json", "a", NoteSide::Additions, 1, "note")?;

        assert!(!store.forget_missing_repository(gone)?);
        store.reconcile_repositories(clone.id, &[(gone.into(), None)])?;
        assert!(store.forget_missing_repository(gone)?);
        assert_eq!(store.roots()?, [parent]);
        assert_eq!(store.hidden_repositories()?, [kept]);
        assert_eq!(
            store.checkouts_with_notes()?,
            [checkout(kept), "not json".into()]
        );
        let marks: i64 = store
            .db
            .query_row("SELECT count(*) FROM seen_blobs", [], |row| row.get(0))?;
        assert_eq!(marks, 1);
        Ok(())
    }

    #[test]
    fn newest_observation_survives_reconciliation_and_overlap_changes()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let temp = tempfile::tempdir()?;
        let path = temp.path().join("state.db");
        let mut store = Store::open(&path)?;
        let parent = store.add_root("parent")?;
        let overlapping = store.add_root("parent/more")?;
        let key = "main/.git";
        store.cache_repository(parent.id, key, "old inventory", "old scopes")?;
        store.cache_repository(overlapping.id, key, "new inventory", "new scopes")?;
        store
            .reconcile_repositories(parent.id, &[(key.into(), Some("old scopes pruned".into()))])?;
        let merged = store.cached_repository(key)?;
        assert_eq!(merged[0].root_id, overlapping.id);
        assert_eq!(merged[0].metadata, "new scopes");
        assert_eq!(merged[0].latest_inventory, "new inventory");
        assert_eq!(merged[1].root_id, parent.id);
        assert_eq!(merged[1].metadata, "old scopes pruned");
        assert!(
            store
                .cached_repositories()?
                .iter()
                .all(|repo| repo.available)
        );

        store.reconcile_repositories(parent.id, &[(key.into(), None)])?;
        assert!(store.cached_repositories()?[0].available);
        assert!(!store.cached_repositories()?[1].available);
        assert!(!store.forget_missing_repository("main/.git")?);
        store.set_repository_hidden("main/.git", true)?;
        drop(store);

        let store = Store::open(&path)?;
        assert_eq!(store.hidden_repositories()?, ["main/.git"]);
        store.remove_root(overlapping.id)?;
        assert_eq!(
            store.cached_repository(key)?[0].latest_inventory,
            "new inventory"
        );
        assert!(store.forget_missing_repository("main/.git")?);
        assert!(store.cached_repositories()?.is_empty());
        Ok(())
    }

    #[test]
    fn schema_two_cache_migrates_to_shared_inventory()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let temp = tempfile::tempdir()?;
        let path = temp.path().join("state.db");
        let db = Connection::open(&path)?;
        db.execute_batch(
            "CREATE TABLE roots (id INTEGER PRIMARY KEY, path TEXT NOT NULL UNIQUE);
             CREATE TABLE repository_cache (
                 root_id INTEGER NOT NULL REFERENCES roots(id) ON DELETE CASCADE,
                 common_dir TEXT NOT NULL,
                 metadata TEXT NOT NULL,
                 available INTEGER NOT NULL,
                 PRIMARY KEY (root_id, common_dir)
             ) WITHOUT ROWID;
             INSERT INTO roots VALUES (1, 'outer'), (2, 'outer/inner');
             INSERT INTO repository_cache VALUES
                 (1, '.git', 'unavailable old metadata', 0),
                 (2, '.git', 'available old metadata', 1);
             PRAGMA user_version = 2;",
        )?;
        drop(db);
        let store = Store::open(&path)?;
        let rows = store.cached_repository(".git")?;
        assert_eq!(rows.len(), 2);
        assert!(rows[0].available);
        assert_eq!(rows[1].metadata, "unavailable old metadata");
        assert_eq!(rows[1].latest_inventory, "available old metadata");
        Ok(())
    }
}
