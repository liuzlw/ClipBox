pub mod cleanup;
pub mod model;
pub mod repo;

use rusqlite::Connection;
use std::path::{Path, PathBuf};

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS item (
  id           INTEGER PRIMARY KEY AUTOINCREMENT,
  kind         TEXT NOT NULL CHECK (kind IN ('text','image')),
  content      TEXT,
  image_path   TEXT,
  thumb_path   TEXT,
  hash         TEXT NOT NULL UNIQUE,
  source_app   TEXT,
  source_title TEXT,
  width        INTEGER,
  height       INTEGER,
  size_bytes   INTEGER,
  pinned       INTEGER NOT NULL DEFAULT 0,
  topped       INTEGER NOT NULL DEFAULT 0,
  created_at   INTEGER NOT NULL,
  updated_at   INTEGER NOT NULL,
  html         BLOB,
  rtf          BLOB
);
CREATE INDEX IF NOT EXISTS idx_item_order  ON item(pinned DESC, topped DESC, updated_at DESC);
CREATE INDEX IF NOT EXISTS idx_item_kind   ON item(kind);
CREATE INDEX IF NOT EXISTS idx_item_source ON item(source_app);
"#;

pub fn open(path: &Path) -> rusqlite::Result<Connection> {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut conn = Connection::open(path)?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    migrate(&mut conn)?;
    Ok(conn)
}

fn migrate(conn: &mut Connection) -> rusqlite::Result<()> {
    let version: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if version >= 3 {
        return Ok(());
    }
    let tx = conn.transaction()?;
    if version < 1 {
        tx.execute_batch(SCHEMA)?;
    } else {
        if version < 2 {
            tx.execute_batch(
                "ALTER TABLE item ADD COLUMN html BLOB;
                 ALTER TABLE item ADD COLUMN rtf BLOB;",
            )?;
        }
        if version < 3 {
            tx.execute_batch(
                "ALTER TABLE item ADD COLUMN topped INTEGER NOT NULL DEFAULT 0;
                 DROP INDEX IF EXISTS idx_item_order;
                 CREATE INDEX idx_item_order ON item(pinned DESC, topped DESC, updated_at DESC);",
            )?;
        }
    }
    tx.pragma_update(None, "user_version", 3)?;
    tx.commit()?;
    Ok(())
}

pub fn open_with_recovery(path: &Path) -> Result<(Connection, bool), rusqlite::Error> {
    let err = match open(path) {
        Ok(conn) => return Ok((conn, false)),
        Err(err) if !is_corruption(&err) => return Err(err),
        Err(err) => err,
    };

    let backup = backup_path(path);
    crate::logging::line(&format!(
        "database open failed: {err}; backing up {} to {}",
        path.display(),
        backup.display()
    ));

    if let Err(rename_err) = std::fs::rename(path, &backup) {
        crate::logging::line(&format!(
            "failed to back up database {} to {}: {rename_err}",
            path.display(),
            backup.display()
        ));
        return Err(err);
    }

    let _ = std::fs::remove_file(wal_path(path));
    let _ = std::fs::remove_file(shm_path(path));
    open(path).map(|conn| (conn, true))
}

fn is_corruption(err: &rusqlite::Error) -> bool {
    matches!(
        err,
        rusqlite::Error::SqliteFailure(inner, _)
            if matches!(
                inner.code,
                rusqlite::ErrorCode::DatabaseCorrupt | rusqlite::ErrorCode::NotADatabase
            )
    )
}

fn backup_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".bak");
    let plain = PathBuf::from(name);
    if !plain.exists() {
        return plain;
    }
    let mut name = path.as_os_str().to_owned();
    name.push(format!(".bak.{}", crate::now_ms()));
    PathBuf::from(name)
}

fn wal_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push("-wal");
    PathBuf::from(name)
}

fn shm_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push("-shm");
    PathBuf::from(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_v1_database_and_keeps_rows() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("old.db");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE item (
                   id INTEGER PRIMARY KEY AUTOINCREMENT,
                   kind TEXT NOT NULL CHECK (kind IN ('text','image')),
                   content TEXT, image_path TEXT, thumb_path TEXT,
                   hash TEXT NOT NULL UNIQUE, source_app TEXT, source_title TEXT,
                   width INTEGER, height INTEGER, size_bytes INTEGER,
                   pinned INTEGER NOT NULL DEFAULT 0,
                   created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
                 INSERT INTO item (kind, content, hash, created_at, updated_at)
                   VALUES ('text','old','h-old',1,1);
                 PRAGMA user_version = 1;",
            )
            .unwrap();
        }

        let conn = open(&path).unwrap();
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, 3);
        let (content, html, rtf, topped): (String, Option<Vec<u8>>, Option<Vec<u8>>, i64) = conn
            .query_row(
                "SELECT content, html, rtf, topped FROM item WHERE hash='h-old'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .unwrap();
        assert_eq!(content, "old");
        assert!(html.is_none() && rtf.is_none());
        assert_eq!(topped, 0);
    }

    #[test]
    fn migrates_v2_database_adding_topped() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("v2.db");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE item (
                   id INTEGER PRIMARY KEY AUTOINCREMENT,
                   kind TEXT NOT NULL CHECK (kind IN ('text','image')),
                   content TEXT, image_path TEXT, thumb_path TEXT,
                   hash TEXT NOT NULL UNIQUE, source_app TEXT, source_title TEXT,
                   width INTEGER, height INTEGER, size_bytes INTEGER,
                   pinned INTEGER NOT NULL DEFAULT 0,
                   created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL,
                   html BLOB, rtf BLOB);
                 INSERT INTO item (kind, content, hash, pinned, created_at, updated_at)
                   VALUES ('text','kept','h-kept',1,1,1);
                 PRAGMA user_version = 2;",
            )
            .unwrap();
        }

        let conn = open(&path).unwrap();
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, 3);
        let (content, pinned, topped): (String, i64, i64) = conn
            .query_row(
                "SELECT content, pinned, topped FROM item WHERE hash='h-kept'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!((content.as_str(), pinned, topped), ("kept", 1, 0));
        let index: String = conn
            .query_row(
                "SELECT sql FROM sqlite_master WHERE type='index' AND name='idx_item_order'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(index.contains("topped"));
    }

    #[test]
    fn creates_schema_and_sets_version() {
        let dir = tempfile::tempdir().unwrap();
        let conn = open(&dir.path().join("test.db")).unwrap();
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, 3);
        let table: String = conn
            .query_row(
                "SELECT name FROM sqlite_master WHERE type='table' AND name='item'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(table, "item");
    }

    #[test]
    fn reopening_keeps_data() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.db");
        {
            let conn = open(&path).unwrap();
            conn.execute(
                "INSERT INTO item (kind, content, hash, created_at, updated_at) VALUES ('text','hi','h1',1,1)",
                [],
            )
            .unwrap();
        }
        let conn = open(&path).unwrap();
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM item", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 1);
    }

    #[test]
    fn migration_is_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.db");
        drop(open(&path).unwrap());

        let conn = open(&path).unwrap();
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, 3);
        let tables: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='item'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(tables, 1);
    }

    #[test]
    fn corrupt_file_is_backed_up_and_recovered() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.db");
        std::fs::write(&path, b"not a sqlite database").unwrap();

        let (conn, recovered) = open_with_recovery(&path).unwrap();
        assert!(recovered);
        assert!(dir.path().join("test.db.bak").exists());
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, 3);
        let table: String = conn
            .query_row(
                "SELECT name FROM sqlite_master WHERE type='table' AND name='item'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(table, "item");
    }

    #[test]
    fn second_corruption_preserves_previous_backup() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.db");

        std::fs::write(&path, b"first corrupt database").unwrap();
        let (conn, recovered) = open_with_recovery(&path).unwrap();
        assert!(recovered);
        drop(conn);
        let first_backup = dir.path().join("test.db.bak");
        assert!(first_backup.exists());

        std::fs::write(&path, b"second corrupt database").unwrap();
        let (conn, recovered) = open_with_recovery(&path).unwrap();
        assert!(recovered);
        drop(conn);
        assert!(first_backup.exists());

        let timestamped = std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .find(|name| name.starts_with("test.db.bak."));
        assert!(timestamped.is_some(), "timestamped backup was not created");
    }

    #[test]
    fn non_corruption_error_is_propagated_without_backup() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("not-a-database");
        std::fs::create_dir(&path).unwrap();

        let result = open_with_recovery(&path);
        assert!(result.is_err());
        assert!(!dir.path().join("not-a-database.bak").exists());
    }

    #[test]
    fn rejects_unknown_kind() {
        let dir = tempfile::tempdir().unwrap();
        let conn = open(&dir.path().join("test.db")).unwrap();
        let err = conn
            .execute(
                "INSERT INTO item (kind, content, hash, created_at, updated_at) VALUES ('video','hi','h1',1,1)",
                [],
            )
            .unwrap_err();
        assert!(matches!(
            err,
            rusqlite::Error::SqliteFailure(inner, _)
                if inner.code == rusqlite::ErrorCode::ConstraintViolation
        ));
    }

    #[test]
    fn rejects_duplicate_hash() {
        let dir = tempfile::tempdir().unwrap();
        let conn = open(&dir.path().join("test.db")).unwrap();
        conn.execute(
            "INSERT INTO item (kind, content, hash, created_at, updated_at) VALUES ('text','a','dup',1,1)",
            [],
        )
        .unwrap();
        let err = conn
            .execute(
                "INSERT INTO item (kind, content, hash, created_at, updated_at) VALUES ('text','b','dup',1,1)",
                [],
            )
            .unwrap_err();
        assert!(matches!(
            err,
            rusqlite::Error::SqliteFailure(inner, _)
                if inner.code == rusqlite::ErrorCode::ConstraintViolation
        ));
    }
}
