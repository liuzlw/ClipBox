// 条目仓库（Task 5 实现）

use super::model::{ItemDetail, ItemPage, ItemPreview, ListFilter, NewItem};
use rusqlite::{Connection, OptionalExtension, Row, params};

const PREVIEW_COLUMNS: &str = "id, kind, CASE WHEN kind='text' THEN substr(content,1,200) ELSE COALESCE(source_app,'图片') END, thumb_path, source_app, source_title, width, height, size_bytes, pinned, created_at, updated_at";

const FILTER_SQL: &str = "(?1 IS NULL OR content LIKE '%' || ?1 || '%') AND (?2 IS NULL OR kind = ?2) AND (?3 IS NULL OR source_app = ?3) AND (?4 = 0 OR pinned = 1)";

fn row_to_preview(row: &Row<'_>) -> rusqlite::Result<ItemPreview> {
    Ok(ItemPreview {
        id: row.get(0)?,
        kind: row.get(1)?,
        preview: row.get(2)?,
        thumb_path: row.get(3)?,
        source_app: row.get(4)?,
        source_title: row.get(5)?,
        width: row.get(6)?,
        height: row.get(7)?,
        size_bytes: row.get(8)?,
        pinned: row.get::<_, i64>(9)? != 0,
        created_at: row.get(10)?,
        updated_at: row.get(11)?,
    })
}

pub fn upsert(conn: &Connection, item: &NewItem, now: i64) -> rusqlite::Result<i64> {
    conn.query_row(
        "INSERT INTO item (kind, content, image_path, thumb_path, hash, source_app, source_title, width, height, size_bytes, pinned, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 0, ?11, ?11)
         ON CONFLICT(hash) DO UPDATE SET
           updated_at = excluded.updated_at,
           source_app = excluded.source_app,
           source_title = excluded.source_title,
           size_bytes = excluded.size_bytes
         RETURNING id",
        params![
            &item.kind,
            item.content.as_deref(),
            item.image_path.as_deref(),
            item.thumb_path.as_deref(),
            &item.hash,
            item.source_app.as_deref(),
            item.source_title.as_deref(),
            item.width,
            item.height,
            item.size_bytes,
            now
        ],
        |row| row.get(0),
    )
}

pub fn list(
    conn: &Connection,
    filter: &ListFilter,
    offset: i64,
    limit: i64,
) -> rusqlite::Result<ItemPage> {
    let query = filter.query.as_deref();
    let kind = filter.kind.as_deref();
    let source = filter.source.as_deref();
    let pinned_only = if filter.pinned_only { 1i64 } else { 0i64 };

    let sql = format!(
        "SELECT {PREVIEW_COLUMNS} FROM item WHERE {FILTER_SQL} ORDER BY pinned DESC, updated_at DESC, id DESC LIMIT ?5 OFFSET ?6"
    );
    let mut stmt = conn.prepare(&sql)?;
    let items = stmt
        .query_map(
            params![query, kind, source, pinned_only, limit, offset],
            row_to_preview,
        )?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    let total: i64 = conn.query_row(
        &format!("SELECT COUNT(*) FROM item WHERE {FILTER_SQL}"),
        params![query, kind, source, pinned_only],
        |row| row.get(0),
    )?;

    Ok(ItemPage { items, total })
}

pub fn get(conn: &Connection, id: i64) -> rusqlite::Result<Option<ItemDetail>> {
    conn.query_row(
        &format!("SELECT {PREVIEW_COLUMNS}, content, image_path FROM item WHERE id = ?1"),
        [id],
        |row| {
            Ok(ItemDetail {
                base: row_to_preview(row)?,
                content: row.get(12)?,
                image_path: row.get(13)?,
            })
        },
    )
    .optional()
}

pub fn set_pinned(conn: &Connection, id: i64, pinned: bool) -> rusqlite::Result<bool> {
    let changed = conn.execute(
        "UPDATE item SET pinned = ?2 WHERE id = ?1",
        params![id, if pinned { 1i64 } else { 0i64 }],
    )?;
    Ok(changed > 0)
}

#[cfg(test)]
fn setup() -> (tempfile::TempDir, Connection) {
    let dir = tempfile::tempdir().unwrap();
    let conn = super::open(&dir.path().join("test.db")).unwrap();
    (dir, conn)
}

#[cfg(test)]
fn text_item(hash: &str, content: &str) -> NewItem {
    NewItem {
        kind: "text".into(),
        content: Some(content.into()),
        image_path: None,
        thumb_path: None,
        hash: hash.into(),
        source_app: Some("chrome.exe".into()),
        source_title: Some("Inbox".into()),
        width: None,
        height: None,
        size_bytes: Some(content.len() as i64),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upsert_dedupes_and_updates_time() {
        let (_dir, conn) = setup();
        let id1 = upsert(&conn, &text_item("h1", "hello"), 1000).unwrap();
        let mut second = text_item("h1", "hello");
        second.source_app = Some("code.exe".into());
        let id2 = upsert(&conn, &second, 2000).unwrap();
        assert_eq!(id1, id2);
        let page = list(&conn, &ListFilter::default(), 0, 10).unwrap();
        assert_eq!(page.total, 1);
        assert_eq!(page.items[0].updated_at, 2000);
        assert_eq!(page.items[0].source_app.as_deref(), Some("code.exe"));
    }

    #[test]
    fn upsert_keeps_pinned_state() {
        let (_dir, conn) = setup();
        let id = upsert(&conn, &text_item("h1", "hello"), 1000).unwrap();
        set_pinned(&conn, id, true).unwrap();
        upsert(&conn, &text_item("h1", "hello"), 2000).unwrap();
        let item = get(&conn, id).unwrap().unwrap();
        assert!(item.base.pinned);
    }

    #[test]
    fn list_filters_and_orders() {
        let (_dir, conn) = setup();
        upsert(&conn, &text_item("h1", "alpha"), 1000).unwrap();
        upsert(&conn, &text_item("h2", "beta"), 2000).unwrap();
        upsert(&conn, &text_item("h3", "alphabet"), 3000).unwrap();

        let filtered = ListFilter {
            query: Some("alpha".into()),
            ..Default::default()
        };
        let page = list(&conn, &filtered, 0, 10).unwrap();
        assert_eq!(page.total, 2);
        assert_eq!(page.items[0].preview, "alphabet");

        let page = list(&conn, &ListFilter::default(), 0, 2).unwrap();
        assert_eq!(page.items.len(), 2);
        assert_eq!(page.total, 3);
        let page2 = list(&conn, &ListFilter::default(), 2, 2).unwrap();
        assert_eq!(page2.items.len(), 1);
    }

    #[test]
    fn get_returns_full_content() {
        let (_dir, conn) = setup();
        let id = upsert(&conn, &text_item("h1", "hello world"), 1000).unwrap();
        let detail = get(&conn, id).unwrap().unwrap();
        assert_eq!(detail.content.as_deref(), Some("hello world"));
        assert!(detail.image_path.is_none());
    }
}
