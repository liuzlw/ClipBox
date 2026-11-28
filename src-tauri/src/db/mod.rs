pub mod model;
pub mod repo;

use rusqlite::Connection;
use std::path::{Path, PathBuf};

const SCHEMA: &str = r#"
CREATE TABLE item (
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
  created_at   INTEGER NOT NULL,
  updated_at   INTEGER NOT NULL
);
CREATE INDEX idx_item_order  ON item(pinned DESC, updated_at DESC);
CREATE INDEX idx_item_kind   ON item(kind);
CREATE INDEX idx_item_source ON item(source_app);
"#;

pub fn open(path: &Path) -> rusqlite::Result<Connection> {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let conn = Connection::open(path)?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    migrate(&conn)?;
    Ok(conn)
}

fn migrate(conn: &Connection) -> rusqlite::Result<()> {
    let version: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if version < 1 {
        conn.execute_batch(SCHEMA)?;
        conn.pragma_update(None, "user_version", 1)?;
    }
    Ok(())
}

pub fn open_with_recovery(path: &Path) -> Result<(Connection, bool), rusqlite::Error> {
    if let Ok(conn) = open(path) {
        return Ok((conn, false));
    }
    let _ = std::fs::rename(path, backup_path(path));
    let _ = std::fs::remove_file(wal_path(path));
    let _ = std::fs::remove_file(shm_path(path));
    open(path).map(|conn| (conn, true))
}

fn backup_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".bak");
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
    fn creates_schema_and_sets_version() {
        let dir = tempfile::tempdir().unwrap();
        let conn = open(&dir.path().join("test.db")).unwrap();
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, 1);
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
}
