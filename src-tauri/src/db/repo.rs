// 条目仓库（Task 5 实现）

use super::model::{
    DeletedFiles, ItemDetail, ItemPage, ItemPreview, ItemRich, ListFilter, NewItem, SourceCount,
};
use rusqlite::{Connection, OptionalExtension, Row, params};

const PREVIEW_COLUMNS: &str = "id, kind, CASE WHEN kind='text' THEN COALESCE(substr(content,1,200),'') ELSE COALESCE(source_app,'图片') END, thumb_path, source_app, source_title, width, height, size_bytes, pinned, created_at, updated_at, topped";

const FILTER_SQL: &str = r#"(?1 IS NULL OR content LIKE '%' || ?1 || '%' ESCAPE '\') AND (?2 IS NULL OR kind = ?2) AND (?3 IS NULL OR source_app = ?3) AND (?4 IS NULL OR pinned = ?4)"#;

fn escape_like(input: &str) -> String {
    input
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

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
        topped: row.get::<_, i64>(12)? != 0,
    })
}

// hash is content-derived, so kind/content/image geometry never change on conflict.
pub fn upsert(conn: &Connection, item: &NewItem, now: i64) -> rusqlite::Result<i64> {
    // Keep previous formats on plain copies. When only one format is new,
    // retain its counterpart only if both still fit the combined budget.
    conn.query_row(
        "INSERT INTO item (kind, content, image_path, thumb_path, hash, source_app, source_title, width, height, size_bytes, pinned, created_at, updated_at, html, rtf)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 0, ?11, ?11, ?12, ?13)
         ON CONFLICT(hash) DO UPDATE SET
           updated_at = excluded.updated_at,
           source_app = excluded.source_app,
           source_title = excluded.source_title,
           (html, rtf, size_bytes) = (
             SELECT
               CASE WHEN rich_bytes <= ?14 THEN COALESCE(excluded.html, item.html) ELSE excluded.html END,
               CASE WHEN rich_bytes <= ?14 THEN COALESCE(excluded.rtf, item.rtf) ELSE excluded.rtf END,
               CASE WHEN item.kind = 'image' THEN item.size_bytes
                    WHEN rich_bytes <= ?14 THEN length(CAST(item.content AS BLOB)) + rich_bytes
                    ELSE excluded.size_bytes END
             FROM (
               SELECT COALESCE(length(COALESCE(excluded.html, item.html)), 0)
                    + COALESCE(length(COALESCE(excluded.rtf, item.rtf)), 0) AS rich_bytes
             )
           )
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
            now,
            item.html.as_deref(),
            item.rtf.as_deref(),
            crate::clip::read::MAX_RICH_BYTES as i64
        ],
        |row| row.get(0),
    )
}

pub fn get_with_rich(
    conn: &Connection,
    id: i64,
) -> rusqlite::Result<Option<(ItemDetail, ItemRich)>> {
    conn.query_row(
        &format!(
            "SELECT {PREVIEW_COLUMNS}, content, image_path, html, rtf FROM item WHERE id = ?1"
        ),
        [id],
        |row| {
            Ok((
                ItemDetail {
                    base: row_to_preview(row)?,
                    content: row.get(13)?,
                    image_path: row.get(14)?,
                },
                ItemRich {
                    html: row.get(15)?,
                    rtf: row.get(16)?,
                },
            ))
        },
    )
    .optional()
}

/// Returns `(kind, content)` without loading the rich-format blobs.
pub fn get_text(conn: &Connection, id: i64) -> rusqlite::Result<Option<(String, Option<String>)>> {
    conn.query_row(
        "SELECT kind, content FROM item WHERE id = ?1",
        [id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
    .optional()
}

/// Returns the pinned flag without loading the rich-format blobs.
pub fn pinned(conn: &Connection, id: i64) -> rusqlite::Result<Option<bool>> {
    conn.query_row("SELECT pinned FROM item WHERE id = ?1", [id], |row| {
        Ok(row.get::<_, i64>(0)? != 0)
    })
    .optional()
}

/// Returns the top flag without loading the rich-format blobs.
pub fn topped(conn: &Connection, id: i64) -> rusqlite::Result<Option<bool>> {
    conn.query_row("SELECT topped FROM item WHERE id = ?1", [id], |row| {
        Ok(row.get::<_, i64>(0)? != 0)
    })
    .optional()
}

pub fn exists(conn: &Connection, hash: &str) -> rusqlite::Result<bool> {
    conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM item WHERE hash = ?1)",
        [hash],
        |row| row.get::<_, i64>(0),
    )
    .map(|value| value != 0)
}

pub fn list(
    conn: &Connection,
    filter: &ListFilter,
    offset: i64,
    limit: i64,
) -> rusqlite::Result<ItemPage> {
    let query = filter.query.as_deref().map(escape_like);
    let kind = filter.kind.as_deref();
    let source = filter.source.as_deref();
    let pinned = if filter.pinned_only {
        Some(true)
    } else if filter.exclude_pinned {
        Some(false)
    } else {
        None
    };

    let sql = format!(
        "SELECT {PREVIEW_COLUMNS} FROM item WHERE {FILTER_SQL} ORDER BY pinned DESC, topped DESC, updated_at DESC, id DESC LIMIT ?5 OFFSET ?6"
    );
    let mut stmt = conn.prepare(&sql)?;
    let items = stmt
        .query_map(
            params![query.as_deref(), kind, source, pinned, limit, offset],
            row_to_preview,
        )?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    let total: i64 = conn.query_row(
        &format!("SELECT COUNT(*) FROM item WHERE {FILTER_SQL}"),
        params![query.as_deref(), kind, source, pinned],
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
                content: row.get(13)?,
                image_path: row.get(14)?,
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

pub fn set_topped(conn: &Connection, id: i64, topped: bool) -> rusqlite::Result<bool> {
    let changed = conn.execute(
        "UPDATE item SET topped = ?2 WHERE id = ?1",
        params![id, if topped { 1i64 } else { 0i64 }],
    )?;
    Ok(changed > 0)
}

pub fn delete(conn: &Connection, id: i64) -> rusqlite::Result<Option<DeletedFiles>> {
    let files = conn
        .query_row(
            "SELECT image_path, thumb_path FROM item WHERE id = ?1",
            [id],
            |row| {
                Ok(DeletedFiles {
                    image_path: row.get(0)?,
                    thumb_path: row.get(1)?,
                })
            },
        )
        .optional()?;
    if files.is_some() {
        conn.execute("DELETE FROM item WHERE id = ?1", [id])?;
    }
    Ok(files)
}

pub fn clear(conn: &Connection) -> rusqlite::Result<Vec<DeletedFiles>> {
    let files = {
        let mut stmt = conn.prepare("SELECT image_path, thumb_path FROM item")?;
        let rows = stmt.query_map([], |row| {
            Ok(DeletedFiles {
                image_path: row.get(0)?,
                thumb_path: row.get(1)?,
            })
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };
    conn.execute("DELETE FROM item", [])?;
    Ok(files)
}

pub fn sources(conn: &Connection) -> rusqlite::Result<Vec<SourceCount>> {
    let mut stmt = conn.prepare(
        "SELECT source_app, COUNT(*) FROM item
         WHERE source_app IS NOT NULL AND source_app <> ''
         GROUP BY source_app
         ORDER BY COUNT(*) DESC, source_app ASC",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(SourceCount {
            source: row.get(0)?,
            count: row.get(1)?,
        })
    })?;
    rows.collect()
}

pub fn counts(conn: &Connection) -> rusqlite::Result<(i64, i64, i64, i64)> {
    conn.query_row(
        "SELECT COUNT(*),
                COALESCE(SUM(kind = 'text'), 0),
                COALESCE(SUM(kind = 'image'), 0),
                COALESCE(SUM(pinned = 1), 0)
         FROM item",
        [],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
    )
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
        html: None,
        rtf: None,
    }
}

#[cfg(test)]
fn image_item(hash: &str, source_app: Option<&str>) -> NewItem {
    NewItem {
        kind: "image".into(),
        content: None,
        image_path: Some(format!("/tmp/{hash}.png")),
        thumb_path: Some(format!("/tmp/{hash}_thumb.png")),
        hash: hash.into(),
        source_app: source_app.map(str::to_owned),
        source_title: None,
        width: Some(800),
        height: Some(600),
        size_bytes: Some(1024),
        html: None,
        rtf: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_page_excludes_favorites_before_applying_limit() {
        let (_dir, conn) = setup();
        for n in 0..100 {
            let id = upsert(&conn, &text_item(&n.to_string(), "favorite"), n).unwrap();
            set_pinned(&conn, id, true).unwrap();
        }
        let id = upsert(&conn, &text_item("latest", "new"), 101).unwrap();
        let filter: ListFilter = serde_json::from_str(r#"{"excludePinned":true}"#).unwrap();
        let page = list(&conn, &filter, 0, 100).unwrap();
        assert_eq!(page.total, 1);
        assert_eq!(page.items[0].id, id);
    }

    #[test]
    fn oversized_rich_merge_keeps_only_the_incoming_formats() {
        let (_dir, conn) = setup();
        let mut item = text_item("same", "abc");
        item.html = Some(vec![1; 9 * 1024 * 1024]);
        let id = upsert(&conn, &item, 1).unwrap();
        item.html = None;
        item.rtf = Some(vec![2; 9 * 1024 * 1024]);
        item.size_bytes = Some(9437187);
        upsert(&conn, &item, 2).unwrap();
        let (detail, rich) = get_with_rich(&conn, id).unwrap().unwrap();
        assert!(rich.html.is_none());
        assert_eq!(rich.rtf, item.rtf);
        assert_eq!(detail.base.size_bytes, Some(9437187));
    }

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
    fn list_orders_favorites_then_topped_then_recent() {
        let (_dir, conn) = setup();
        let recent = upsert(&conn, &text_item("h-recent", "recent"), 4000).unwrap();
        let topped_old = upsert(&conn, &text_item("h-topped-old", "topped old"), 2000).unwrap();
        let topped_new = upsert(&conn, &text_item("h-topped-new", "topped new"), 3000).unwrap();
        let favorite = upsert(&conn, &text_item("h-favorite", "favorite"), 2000).unwrap();
        set_topped(&conn, topped_old, true).unwrap();
        set_topped(&conn, topped_new, true).unwrap();
        set_pinned(&conn, favorite, true).unwrap();

        let page = list(&conn, &ListFilter::default(), 0, 10).unwrap();
        let ids: Vec<i64> = page.items.iter().map(|item| item.id).collect();
        assert_eq!(ids, vec![favorite, topped_new, topped_old, recent]);
        assert!(page.items[0].pinned);
        assert!(!page.items[0].topped);
        assert!(page.items[1].topped);
        assert!(!page.items[1].pinned);
        assert!(page.items[2].topped);
    }

    #[test]
    fn topping_is_independent_of_favorites_and_survives_upsert() {
        let (_dir, conn) = setup();
        let id = upsert(&conn, &text_item("h1", "hello"), 1000).unwrap();
        assert_eq!(topped(&conn, id).unwrap(), Some(false));
        set_topped(&conn, id, true).unwrap();
        assert_eq!(topped(&conn, id).unwrap(), Some(true));

        upsert(&conn, &text_item("h1", "hello"), 2000).unwrap();
        assert_eq!(topped(&conn, id).unwrap(), Some(true));
        assert_eq!(pinned(&conn, id).unwrap(), Some(false));

        set_pinned(&conn, id, true).unwrap();
        assert_eq!(topped(&conn, id).unwrap(), Some(true));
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

    #[test]
    fn search_escapes_like_wildcards() {
        let (_dir, conn) = setup();
        upsert(&conn, &text_item("h1", "100% done"), 1000).unwrap();
        upsert(&conn, &text_item("h2", "100x done"), 2000).unwrap();
        upsert(&conn, &text_item("h3", "a_b"), 3000).unwrap();
        upsert(&conn, &text_item("h4", "axb"), 4000).unwrap();

        let page = list(
            &conn,
            &ListFilter {
                query: Some("100%".into()),
                ..Default::default()
            },
            0,
            10,
        )
        .unwrap();
        assert_eq!(page.total, 1);
        assert_eq!(page.items[0].preview, "100% done");

        let page = list(
            &conn,
            &ListFilter {
                query: Some("a_b".into()),
                ..Default::default()
            },
            0,
            10,
        )
        .unwrap();
        assert_eq!(page.total, 1);
        assert_eq!(page.items[0].preview, "a_b");
    }

    #[test]
    fn list_filters_kind_source_and_pinned() {
        let (_dir, conn) = setup();
        let text_id = upsert(&conn, &text_item("h1", "hello"), 1000).unwrap();
        let image_id = upsert(&conn, &image_item("img1", Some("code.exe")), 2000).unwrap();
        set_pinned(&conn, text_id, true).unwrap();

        let page = list(
            &conn,
            &ListFilter {
                kind: Some("image".into()),
                ..Default::default()
            },
            0,
            10,
        )
        .unwrap();
        assert_eq!(page.total, 1);
        assert_eq!(page.items[0].id, image_id);

        let page = list(
            &conn,
            &ListFilter {
                source: Some("chrome.exe".into()),
                ..Default::default()
            },
            0,
            10,
        )
        .unwrap();
        assert_eq!(page.total, 1);
        assert_eq!(page.items[0].id, text_id);

        let page = list(
            &conn,
            &ListFilter {
                source: Some("code.exe".into()),
                ..Default::default()
            },
            0,
            10,
        )
        .unwrap();
        assert_eq!(page.total, 1);
        assert_eq!(page.items[0].id, image_id);

        let page = list(
            &conn,
            &ListFilter {
                pinned_only: true,
                ..Default::default()
            },
            0,
            10,
        )
        .unwrap();
        assert_eq!(page.total, 1);
        assert_eq!(page.items[0].id, text_id);
    }

    #[test]
    fn upsert_preserves_created_at() {
        let (_dir, conn) = setup();
        let id = upsert(&conn, &text_item("h1", "hello"), 1000).unwrap();
        upsert(&conn, &text_item("h1", "hello"), 2000).unwrap();
        let item = get(&conn, id).unwrap().unwrap();
        assert_eq!(item.base.created_at, 1000);
        assert_eq!(item.base.updated_at, 2000);
    }

    #[test]
    fn image_preview_falls_back_to_source_or_placeholder() {
        let (_dir, conn) = setup();
        let id1 = upsert(&conn, &image_item("img1", Some("code.exe")), 1000).unwrap();
        upsert(&conn, &image_item("img2", None), 2000).unwrap();

        let page = list(
            &conn,
            &ListFilter {
                kind: Some("image".into()),
                ..Default::default()
            },
            0,
            10,
        )
        .unwrap();
        assert_eq!(page.items.len(), 2);
        assert_eq!(page.items[0].preview, "图片");
        assert_eq!(page.items[1].preview, "code.exe");

        let detail = get(&conn, id1).unwrap().unwrap();
        assert!(detail.content.is_none());
        assert_eq!(detail.image_path.as_deref(), Some("/tmp/img1.png"));
    }

    #[test]
    fn exists_tracks_rows() {
        let (_dir, conn) = setup();
        assert!(!exists(&conn, "h1").unwrap());
        let id = upsert(&conn, &text_item("h1", "hello"), 1000).unwrap();
        assert!(exists(&conn, "h1").unwrap());
        delete(&conn, id).unwrap();
        assert!(!exists(&conn, "h1").unwrap());
    }

    #[test]
    fn missing_ids_return_none_and_false() {
        let (_dir, conn) = setup();
        assert!(get(&conn, 424242).unwrap().is_none());
        assert_eq!(topped(&conn, 424242).unwrap(), None);
        assert!(!set_pinned(&conn, 424242, true).unwrap());
        assert!(!set_topped(&conn, 424242, true).unwrap());
    }

    #[test]
    fn delete_returns_files_and_removes_row() {
        let (_dir, conn) = setup();
        let id = upsert(&conn, &text_item("h1", "hello"), 1000).unwrap();
        let files = delete(&conn, id).unwrap().unwrap();
        assert!(files.image_path.is_none());
        assert!(get(&conn, id).unwrap().is_none());
        assert!(delete(&conn, id).unwrap().is_none());
    }

    #[test]
    fn clear_returns_all_files() {
        let (_dir, conn) = setup();
        upsert(&conn, &text_item("h1", "a"), 1000).unwrap();
        upsert(&conn, &text_item("h2", "b"), 2000).unwrap();
        let files = clear(&conn).unwrap();
        assert_eq!(files.len(), 2);
        let page = list(&conn, &ListFilter::default(), 0, 10).unwrap();
        assert_eq!(page.total, 0);
    }

    #[test]
    fn sources_and_stats_count() {
        let (_dir, conn) = setup();
        let mut a = text_item("h1", "a");
        a.source_app = Some("chrome.exe".into());
        let mut b = text_item("h2", "b");
        b.source_app = Some("chrome.exe".into());
        let mut c = text_item("h3", "c");
        c.source_app = Some("code.exe".into());
        upsert(&conn, &a, 1000).unwrap();
        upsert(&conn, &b, 2000).unwrap();
        let id = upsert(&conn, &c, 3000).unwrap();
        set_pinned(&conn, id, true).unwrap();
        upsert(&conn, &image_item("img1", Some("code.exe")), 4000).unwrap();

        let sources = sources(&conn).unwrap();
        assert_eq!(sources.len(), 2);
        assert_eq!(sources[0].source, "chrome.exe");
        assert_eq!(sources[0].count, 2);
        assert_eq!(sources[1].source, "code.exe");
        assert_eq!(sources[1].count, 2);

        let (total, text_count, image_count, pinned_count) = counts(&conn).unwrap();
        assert_eq!((total, text_count, image_count, pinned_count), (4, 3, 1, 1));
    }

    #[test]
    fn sources_returns_every_app_without_a_limit() {
        let (_dir, conn) = setup();
        for index in 0..25 {
            let mut item = text_item(&format!("h{index}"), &format!("text {index}"));
            item.source_app = Some(format!("app{index}.exe"));
            upsert(&conn, &item, 1000 + index).unwrap();
        }

        assert_eq!(sources(&conn).unwrap().len(), 25);
    }

    #[test]
    fn delete_returns_image_paths() {
        let (_dir, conn) = setup();
        let mut item = image_item("h1", Some("code.exe"));
        item.image_path = Some("images/h.png".into());
        item.thumb_path = Some("thumbs/h.png".into());
        let id = upsert(&conn, &item, 1000).unwrap();

        let files = delete(&conn, id).unwrap().unwrap();
        assert_eq!(files.image_path.as_deref(), Some("images/h.png"));
        assert_eq!(files.thumb_path.as_deref(), Some("thumbs/h.png"));
        assert!(get(&conn, id).unwrap().is_none());
    }

    #[test]
    fn clear_returns_image_paths() {
        let (_dir, conn) = setup();
        upsert(&conn, &text_item("h1", "a"), 1000).unwrap();
        let mut item = image_item("h2", Some("code.exe"));
        item.image_path = Some("images/h.png".into());
        item.thumb_path = Some("thumbs/h.png".into());
        upsert(&conn, &item, 2000).unwrap();

        let files = clear(&conn).unwrap();
        assert_eq!(files.len(), 2);
        assert!(files.iter().any(|f| {
            f.image_path.as_deref() == Some("images/h.png")
                && f.thumb_path.as_deref() == Some("thumbs/h.png")
        }));
        let page = list(&conn, &ListFilter::default(), 0, 10).unwrap();
        assert_eq!(page.total, 0);
    }

    #[test]
    fn empty_table_counts_and_clear() {
        let (_dir, conn) = setup();
        assert!(clear(&conn).unwrap().is_empty());
        assert_eq!(counts(&conn).unwrap(), (0, 0, 0, 0));
        assert!(sources(&conn).unwrap().is_empty());
    }

    #[test]
    fn get_with_rich_returns_formats_and_upsert_keeps_them() {
        let (_dir, conn) = setup();
        let mut item = text_item("h1", "hello");
        item.html = Some(b"<b>hello</b>".to_vec());
        item.rtf = Some(b"{\\rtf1 hello}".to_vec());
        item.size_bytes = Some(
            (item.content.as_ref().unwrap().len()
                + item.html.as_ref().unwrap().len()
                + item.rtf.as_ref().unwrap().len()) as i64,
        );
        let id = upsert(&conn, &item, 1000).unwrap();

        let (_, rich) = get_with_rich(&conn, id).unwrap().unwrap();
        assert_eq!(rich.html.as_deref(), Some(&b"<b>hello</b>"[..]));
        assert_eq!(rich.rtf.as_deref(), Some(&b"{\\rtf1 hello}"[..]));

        // A later plain-text copy of the same text must not erase rich formats.
        let plain = text_item("h1", "hello");
        upsert(&conn, &plain, 2000).unwrap();
        let (detail, rich) = get_with_rich(&conn, id).unwrap().unwrap();
        assert_eq!(detail.content.as_deref(), Some("hello"));
        assert!(rich.html.is_some() && rich.rtf.is_some());
        assert_eq!(detail.base.size_bytes, item.size_bytes);
    }

    #[test]
    fn upsert_recomputes_size_from_the_merged_rich_formats() {
        let (_dir, conn) = setup();
        let text = "hello";
        let old_rtf = b"{\\rtf1 old}".to_vec();
        let mut first = text_item("h1", text);
        first.html = Some(b"<b>hello</b>".to_vec());
        first.rtf = Some(old_rtf.clone());
        first.size_bytes =
            Some((text.len() + first.html.as_ref().unwrap().len() + old_rtf.len()) as i64);
        let id = upsert(&conn, &first, 1000).unwrap();

        // A later copy of the same text provides HTML but no RTF; the old RTF
        // is kept by COALESCE, so the stored size must include it too.
        let new_html = b"<i>hello</i>".to_vec();
        let mut second = text_item("h1", text);
        second.html = Some(new_html.clone());
        second.size_bytes = Some((text.len() + new_html.len()) as i64);
        upsert(&conn, &second, 2000).unwrap();

        let detail = get(&conn, id).unwrap().unwrap();
        assert_eq!(
            detail.base.size_bytes,
            Some((text.len() + new_html.len() + old_rtf.len()) as i64)
        );
        let (_, rich) = get_with_rich(&conn, id).unwrap().unwrap();
        assert_eq!(rich.html.as_deref(), Some(&new_html[..]));
        assert_eq!(rich.rtf.as_deref(), Some(&old_rtf[..]));
    }

    #[test]
    fn get_text_and_pinned_do_not_require_rich_columns() {
        let (_dir, conn) = setup();
        let mut item = text_item("h1", "hello");
        item.html = Some(vec![0u8; 1024]);
        let id = upsert(&conn, &item, 1000).unwrap();
        set_pinned(&conn, id, true).unwrap();

        assert_eq!(
            get_text(&conn, id).unwrap(),
            Some(("text".to_string(), Some("hello".to_string())))
        );
        assert_eq!(pinned(&conn, id).unwrap(), Some(true));
        assert_eq!(get_text(&conn, 999).unwrap(), None);
        assert_eq!(pinned(&conn, 999).unwrap(), None);
    }
}
