use super::model::DeletedFiles;
use rusqlite::{Connection, params};

pub fn cleanup(
    conn: &Connection,
    now_ms: i64,
    max_items: i64,
    max_days: i64,
) -> rusqlite::Result<Vec<DeletedFiles>> {
    let mut deleted = Vec::new();

    if max_days > 0 {
        let cutoff = now_ms - max_days * 86_400_000;
        let rows = {
            let mut stmt = conn.prepare(
                "SELECT id, image_path, thumb_path FROM item
                 WHERE pinned = 0 AND updated_at < ?1",
            )?;
            let mapped = stmt.query_map([cutoff], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    DeletedFiles {
                        image_path: row.get(1)?,
                        thumb_path: row.get(2)?,
                    },
                ))
            })?;
            mapped.collect::<rusqlite::Result<Vec<_>>>()?
        };
        for (id, files) in rows {
            conn.execute("DELETE FROM item WHERE id = ?1", [id])?;
            deleted.push(files);
        }
    }

    let non_pinned: i64 =
        conn.query_row("SELECT COUNT(*) FROM item WHERE pinned = 0", [], |row| {
            row.get(0)
        })?;
    if non_pinned > max_items {
        let excess = non_pinned - max_items;
        let rows = {
            let mut stmt = conn.prepare(
                "SELECT id, image_path, thumb_path FROM item
                 WHERE pinned = 0
                 ORDER BY updated_at DESC, id DESC
                 LIMIT ?1 OFFSET ?2",
            )?;
            let mapped = stmt.query_map(params![excess, max_items], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    DeletedFiles {
                        image_path: row.get(1)?,
                        thumb_path: row.get(2)?,
                    },
                ))
            })?;
            mapped.collect::<rusqlite::Result<Vec<_>>>()?
        };
        for (id, files) in rows {
            conn.execute("DELETE FROM item WHERE id = ?1", [id])?;
            deleted.push(files);
        }
    }

    Ok(deleted)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::model::{ListFilter, NewItem};
    use crate::db::repo;

    fn setup() -> (tempfile::TempDir, Connection) {
        let dir = tempfile::tempdir().unwrap();
        let conn = crate::db::open(&dir.path().join("test.db")).unwrap();
        (dir, conn)
    }

    fn item(hash: &str, _ts: i64) -> NewItem {
        NewItem {
            kind: "text".into(),
            content: Some(hash.into()),
            image_path: None,
            thumb_path: None,
            hash: hash.into(),
            source_app: None,
            source_title: None,
            width: None,
            height: None,
            size_bytes: None,
        }
    }

    #[test]
    fn removes_oldest_beyond_item_limit() {
        let (_dir, conn) = setup();
        for (hash, ts) in [("a", 1000), ("b", 2000), ("c", 3000), ("d", 4000)] {
            repo::upsert(&conn, &item(hash, ts), ts).unwrap();
        }
        let deleted = cleanup(&conn, 10_000, 2, 0).unwrap();
        assert_eq!(deleted.len(), 2);
        let page = repo::list(&conn, &ListFilter::default(), 0, 10).unwrap();
        assert_eq!(page.total, 2);
        assert_eq!(page.items[0].preview, "d");
        assert_eq!(page.items[1].preview, "c");
    }

    #[test]
    fn pinned_items_are_exempt_from_item_limit() {
        let (_dir, conn) = setup();
        let pinned = repo::upsert(&conn, &item("p", 1000), 1000).unwrap();
        repo::set_pinned(&conn, pinned, true).unwrap();
        repo::upsert(&conn, &item("a", 2000), 2000).unwrap();
        repo::upsert(&conn, &item("b", 3000), 3000).unwrap();

        let deleted = cleanup(&conn, 1_000_000, 1, 0).unwrap();
        assert_eq!(deleted.len(), 1);
        let page = repo::list(&conn, &ListFilter::default(), 0, 10).unwrap();
        assert_eq!(page.total, 2);
        assert!(page.items.iter().any(|i| i.pinned));
    }

    #[test]
    fn pinned_old_items_survive_age_rule() {
        let (_dir, conn) = setup();
        let day = 86_400_000i64;
        let now = 40 * day;
        let pinned = repo::upsert(&conn, &item("p", 0), 0).unwrap();
        repo::set_pinned(&conn, pinned, true).unwrap();
        repo::upsert(&conn, &item("old", 0), 0).unwrap();
        repo::upsert(&conn, &item("fresh", now), now).unwrap();

        let deleted = cleanup(&conn, now, 500, 30).unwrap();
        assert_eq!(deleted.len(), 1);

        let page = repo::list(&conn, &ListFilter::default(), 0, 10).unwrap();
        assert_eq!(page.total, 2);
        let previews: Vec<&str> = page.items.iter().map(|i| i.preview.as_str()).collect();
        assert!(previews.contains(&"p"));
        assert!(previews.contains(&"fresh"));
        assert!(!previews.contains(&"old"));

        let pinned_item = repo::get(&conn, pinned)
            .unwrap()
            .expect("pinned item survives");
        assert!(pinned_item.base.pinned);
    }

    #[test]
    fn removes_items_older_than_max_days() {
        let (_dir, conn) = setup();
        let day = 86_400_000i64;
        repo::upsert(&conn, &item("old", 0), 0).unwrap();
        let now = 40 * day;
        repo::upsert(&conn, &item("fresh", now), now).unwrap();
        let deleted = cleanup(&conn, now, 500, 30).unwrap();
        assert_eq!(deleted.len(), 1);
        let page = repo::list(&conn, &ListFilter::default(), 0, 10).unwrap();
        assert_eq!(page.items[0].preview, "fresh");
    }

    #[test]
    fn zero_days_means_unlimited_age() {
        let (_dir, conn) = setup();
        repo::upsert(&conn, &item("old", 0), 0).unwrap();
        let deleted = cleanup(&conn, 40 * 86_400_000, 500, 0).unwrap();
        assert!(deleted.is_empty());
    }
}
