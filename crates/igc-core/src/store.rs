use std::fmt;
use std::path::Path;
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
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CachedRepository {
    pub root_id: i64,
    pub common_dir: String,
    /// Serialized repository and checkout metadata. File contents belong in Git.
    pub metadata: String,
    pub available: bool,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ReviewState {
    Unseen,
    Seen,
    ChangedSinceSeen,
}

#[derive(Clone, Debug)]
pub struct BlobReview<'a> {
    pub path: &'a str,
    pub oid: &'a str,
}

impl Store {
    /// Open a database in app-owned storage. The caller creates the parent directory.
    pub fn open(path: &Path) -> std::result::Result<Self, OpenError> {
        let mut db = Connection::open(path)?;
        db.busy_timeout(Duration::from_secs(3))?;
        db.pragma_update(None, "foreign_keys", true)?;
        let migration = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let version: i64 = migration.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        if !(0..=2).contains(&version) {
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
                 ) WITHOUT ROWID;
                 PRAGMA user_version = 2;",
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
             ON CONFLICT (path) DO UPDATE SET path = excluded.path RETURNING id",
            [path],
            |row| row.get(0),
        )?;
        Ok(Root {
            id,
            path: path.into(),
        })
    }

    pub fn roots(&self) -> Result<Vec<Root>> {
        let mut stmt = self.db.prepare("SELECT id, path FROM roots ORDER BY id")?;
        stmt.query_map([], |row| {
            Ok(Root {
                id: row.get(0)?,
                path: row.get(1)?,
            })
        })?
        .collect()
    }

    pub fn remove_root(&self, id: i64) -> Result<bool> {
        Ok(self.db.execute("DELETE FROM roots WHERE id = ?1", [id])? != 0)
    }

    pub fn cached_repositories(&self) -> Result<Vec<CachedRepository>> {
        let mut stmt = self.db.prepare(
            "SELECT root_id, common_dir, metadata, available
             FROM repository_cache ORDER BY root_id, common_dir",
        )?;
        stmt.query_map([], |row| {
            Ok(CachedRepository {
                root_id: row.get(0)?,
                common_dir: row.get(1)?,
                metadata: row.get(2)?,
                available: row.get(3)?,
            })
        })?
        .collect()
    }

    /// Apply a scan atomically. A complete scan can mark entries as missing. A scan
    /// cancelled or limited partway through preserves the last known state of entries it missed.
    pub fn apply_scan(
        &mut self,
        root_id: i64,
        repositories: &[(String, String)],
        complete: bool,
    ) -> Result<()> {
        let tx = self.db.transaction()?;
        if complete {
            tx.execute(
                "UPDATE repository_cache SET available = 0 WHERE root_id = ?1",
                [root_id],
            )?;
        }
        {
            let mut stmt = tx.prepare(
                "INSERT INTO repository_cache (root_id, common_dir, metadata, available)
                 VALUES (?1, ?2, ?3, 1)
                 ON CONFLICT (root_id, common_dir)
                 DO UPDATE SET metadata = excluded.metadata, available = 1",
            )?;
            for (common_dir, metadata) in repositories {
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

    pub fn forget_missing_repository(&self, common_dir: &str) -> Result<bool> {
        let changed = self.db.execute(
            "DELETE FROM repository_cache AS cached
             WHERE common_dir = ?1 AND NOT EXISTS (
                 SELECT 1 FROM repository_cache AS source
                 WHERE source.common_dir = cached.common_dir AND source.available = 1
             )",
            [common_dir],
        )?;
        Ok(changed != 0)
    }

    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        self.db
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |row| {
                row.get(0)
            })
            .optional()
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

    pub fn mark_unseen(&self, repo: &str, blob: &BlobReview<'_>) -> Result<()> {
        self.db.execute(
            "DELETE FROM seen_blobs WHERE repo = ?1 AND path = ?2 AND oid = ?3",
            params![repo, blob.path, blob.oid],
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
        store.mark_unseen("repo", &reviewed)?;
        assert_eq!(store.review_state("repo", &reviewed)?, ReviewState::Unseen);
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
    fn incomplete_scans_keep_cache_and_overlaps_keep_repos_available()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let temp = tempfile::tempdir()?;
        let path = temp.path().join("state.db");
        let mut store = Store::open(&path)?;
        let parent = store.add_root("parent")?;
        let overlapping = store.add_root("parent/more")?;
        let entries = [("main/.git".into(), "checkout metadata".into())];
        store.apply_scan(parent.id, &entries, true)?;
        store.apply_scan(overlapping.id, &entries, true)?;
        store.apply_scan(parent.id, &[], false)?;
        assert!(
            store
                .cached_repositories()?
                .iter()
                .all(|repo| repo.available)
        );

        store.apply_scan(parent.id, &[], true)?;
        assert!(!store.cached_repositories()?[0].available);
        assert!(store.cached_repositories()?[1].available);
        assert!(!store.forget_missing_repository("main/.git")?);
        store.set_repository_hidden("main/.git", true)?;
        drop(store);

        let store = Store::open(&path)?;
        assert_eq!(store.hidden_repositories()?, ["main/.git"]);
        store.remove_root(overlapping.id)?;
        assert!(store.forget_missing_repository("main/.git")?);
        assert!(store.cached_repositories()?.is_empty());
        Ok(())
    }
}
