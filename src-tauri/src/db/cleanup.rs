use super::model::DeletedFiles;
use rusqlite::{Connection, Row, params};

const MS_PER_DAY: i64 = 86_400_000;

fn row_to_deleted_files(row: &Row<'_>) -> rusqlite::Result<(i64, DeletedFiles)> {
    Ok((
        row.get(0)?,
        DeletedFiles {
            image_path: row.get(1)?,
            thumb_path: row.get(2)?,
        },
    ))
}

pub fn cleanup(
    conn: &Connection,
    now_ms: i64,
    max_items: i64,
    max_days: i64,
) -> rusqlite::Result<Vec<DeletedFiles>> {
    let tx = conn.unchecked_transaction()?;
    let mut deleted = Vec::new();

    if max_days > 0 {
        let cutoff = now_ms.saturating_sub(max_days.saturating_mul(MS_PER_DAY));
        let rows = {
            let mut stmt = tx.prepare(
                "SELECT id, image_path, thumb_path FROM item
                 WHERE pinned = 0 AND updated_at < ?1",
            )?;
            let mapped = stmt.query_map([cutoff], row_to_deleted_files)?;
            mapped.collect::<rusqlite::Result<Vec<_>>>()?
        };
        for (id, files) in rows {
            tx.execute("DELETE FROM item WHERE id = ?1", [id])?;
            deleted.push(files);
        }
    }

    let max_items = max_items.max(0);
    let non_pinned: i64 =
        tx.query_row("SELECT COUNT(*) FROM item WHERE pinned = 0", [], |row| {
            row.get(0)
        })?;
    if non_pinned > max_items {
        let excess = non_pinned - max_items;
        let rows = {
            let mut stmt = tx.prepare(
                "SELECT id, image_path, thumb_path FROM item
                 WHERE pinned = 0
                 ORDER BY updated_at DESC, id DESC
                 LIMIT ?1 OFFSET ?2",
            )?;
            let mapped = stmt.query_map(params![excess, max_items], row_to_deleted_files)?;
            mapped.collect::<rusqlite::Result<Vec<_>>>()?
        };
        for (id, files) in rows {
            tx.execute("DELETE FROM item WHERE id = ?1", [id])?;
            deleted.push(files);
        }
    }

    tx.commit()?;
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
            html: None,
            rtf: None,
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
    fn topped_items_are_still_cleaned_by_age_and_limit() {
        let (_dir, conn) = setup();
        let day = 86_400_000i64;
        let now = 40 * day;
        let old = repo::upsert(&conn, &item("topped-old", 0), 0).unwrap();
        repo::set_topped(&conn, old, true).unwrap();
        repo::upsert(&conn, &item("fresh", now), now).unwrap();

        let deleted = cleanup(&conn, now, 500, 30).unwrap();
        assert_eq!(deleted.len(), 1);

        let page = repo::list(&conn, &ListFilter::default(), 0, 10).unwrap();
        assert_eq!(page.total, 1);
        assert_eq!(page.items[0].preview, "fresh");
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

    #[test]
    fn empty_table_returns_no_deleted_files() {
        let (_dir, conn) = setup();
        let deleted = cleanup(&conn, 1_000_000, 10, 30).unwrap();
        assert!(deleted.is_empty());
    }

    #[test]
    fn age_rule_returns_image_paths() {
        let (_dir, conn) = setup();
        let now = 40 * MS_PER_DAY;
        let mut image = item("img", 0);
        image.kind = "image".into();
        image.content = None;
        image.image_path = Some("images/old.png".into());
        image.thumb_path = Some("thumbs/old.png".into());
        repo::upsert(&conn, &image, 0).unwrap();

        let deleted = cleanup(&conn, now, 500, 30).unwrap();
        assert_eq!(deleted.len(), 1);
        assert_eq!(deleted[0].image_path.as_deref(), Some("images/old.png"));
        assert_eq!(deleted[0].thumb_path.as_deref(), Some("thumbs/old.png"));
        let page = repo::list(&conn, &ListFilter::default(), 0, 10).unwrap();
        assert_eq!(page.total, 0);
    }

    #[test]
    fn age_and_limit_rules_apply_together() {
        let (_dir, conn) = setup();
        let now = 40 * MS_PER_DAY;
        repo::upsert(&conn, &item("old", 0), 0).unwrap();
        for (hash, ts) in [
            ("r1", now - 100),
            ("r2", now - 200),
            ("r3", now - 300),
            ("r4", now - 400),
        ] {
            repo::upsert(&conn, &item(hash, ts), ts).unwrap();
        }

        let deleted = cleanup(&conn, now, 2, 30).unwrap();
        // "old" is removed by age, then the two oldest recent rows by the limit.
        assert_eq!(deleted.len(), 3);

        let page = repo::list(&conn, &ListFilter::default(), 0, 10).unwrap();
        assert_eq!(page.total, 5 - deleted.len() as i64);
        assert_eq!(page.total, 2);
        let previews: Vec<&str> = page.items.iter().map(|i| i.preview.as_str()).collect();
        assert_eq!(previews, vec!["r1", "r2"]);
    }

    #[test]
    fn boundary_rules_are_strict() {
        let (_dir, conn) = setup();
        repo::upsert(&conn, &item("a", 1000), 1000).unwrap();
        repo::upsert(&conn, &item("b", 2000), 2000).unwrap();
        assert!(cleanup(&conn, 3000, 2, 0).unwrap().is_empty());

        let (_boundary_dir, boundary_conn) = setup();
        let now = 40 * MS_PER_DAY;
        let cutoff = now - 30 * MS_PER_DAY;
        repo::upsert(&boundary_conn, &item("boundary", cutoff), cutoff).unwrap();
        repo::upsert(&boundary_conn, &item("fresh", now), now).unwrap();

        let deleted = cleanup(&boundary_conn, now, 500, 30).unwrap();
        assert!(deleted.is_empty());
        let page = repo::list(&boundary_conn, &ListFilter::default(), 0, 10).unwrap();
        assert_eq!(page.total, 2);
        assert!(page.items.iter().any(|i| i.preview == "boundary"));
    }
}
