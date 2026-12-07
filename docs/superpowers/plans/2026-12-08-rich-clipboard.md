# 富文本剪贴板（HTML + RTF + 纯文本）实现计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 让文本类剪贴板条目同时保存并回放纯文本、原始 CF_HTML 与 RTF，使 Word/WPS 等富文本目标恢复排版与内嵌图片。

**Architecture:** 新增 Windows 专用的 `clip::rich` 模块，在一次 `OpenClipboard` 会话里读取/写入三种格式；`item` 表增加 `html`/`rtf` BLOB 列并迁移到 `user_version=2`；入库去重仍用纯文本 hash，自有写入抑制改用覆盖三种格式的 `hash_rich`；粘贴通过 `Prepared::Rich` 一次写回全部格式。

**Tech Stack:** Rust（windows 0.62、arboard 3.7、rusqlite、sha2）+ Tauri 2；前端不变。

**Spec:** `docs/superpowers/specs/2026-12-07-rich-clipboard-design.md`

**Context:** 当前分支 `feat/rich-clipboard` 已包含上一轮批量复制修复（`c527453`）。本计划在其之上实现；发布（v0.2.5 草稿 Release）在整条分支审查通过后另行执行。

## Global Constraints

- 目标平台 Windows；不引入网络请求、遥测、账号或云同步。
- 产品文案与错误信息用中文；代码标识符、提交信息用英文。
- 保持 serde `camelCase` 契约；前端类型不变。
- 不削弱敏感内容过滤、自有写入抑制、焦点校验等安全机制。
- 文本上限保持 1 MB；富格式（HTML + RTF 规范化后合计）上限 `16 * 1024 * 1024` 字节，超限回退纯文本并写日志。
- 数据库迁移必须保留已有数据：`user_version` 1 → 2，`ALTER TABLE item ADD COLUMN html BLOB; ADD COLUMN rtf BLOB;`。
- Windows 专属行为以本机实机与 GitHub Actions `windows-latest` 为准；macOS 开发环境只要求编译通过并降级为纯文本。
- 提交信息结尾加 `Co-Authored-By: Claude Code <noreply@anthropic.com>`。

## Review Focus

- 富格式超过 16 MiB 时：条目必须仍以纯文本入库，不能整条丢失 → Task 3 的 `text_content_falls_back_when_rich_too_large` 覆盖。
- 同一段文字先纯文本、后带格式复制：历史中只能有一条，且富格式被升级、纯文本复制不能清掉它 → Task 2 的 `upsert_upgrades_rich_formats_without_clearing` 覆盖。
- 剪贴板给到的 HTML/RTF 可能带尾部 NUL 或分配填充：规范化必须稳定，否则自有写入 hash 不匹配、每次粘贴都会产生重复条目 → Task 3 的规范化测试覆盖。
- 富文本写入后再被监听器回读：`hash_rich` 必须一致，粘贴自己的条目不能重复入库 → Task 4 的 `prepare_rich_text_uses_hash_rich` 与 Task 3 规范化测试覆盖。
- 列表/详情/批量合并/收藏切换不能因新 BLOB 列变慢：轻量访问器不得读取 html/rtf → Task 2 的 `get_text`/`pinned` 测试与代码检查覆盖。
- 富格式读取失败（剪贴板被占用）时必须回退纯文本而不是丢掉事件 → 平台代码，Task 3 实现后在 Windows 实机验收。

---

### Task 1: 富文本 hash

**Files:**
- Modify: `src-tauri/src/clip/hash.rs`

**Interfaces:**
- Consumes: `sha2::{Digest, Sha256}`（现有 `hash_text`/`hash_image` 同模块）。
- Produces: `pub fn hash_rich(text: &str, html: Option<&[u8]>, rtf: Option<&[u8]>) -> String`；域前缀 `clipbox:rich\0`，对每个部分先写 1 字节存在标记、再写 u64 小端长度、再写字节。

- [ ] **Step 1: 写失败测试**

在 `src-tauri/src/clip/hash.rs` 的 `mod tests` 中追加：

```rust
#[test]
fn rich_hash_is_deterministic_and_format_sensitive() {
    let html = b"<b>x</b>";
    let rtf = b"{\\rtf1 x}";
    let base = hash_rich("hello", Some(html), Some(rtf));

    assert_eq!(base, hash_rich("hello", Some(html), Some(rtf)));
    assert_ne!(base, hash_rich("hello", Some(b"<b>y</b>"), Some(rtf)));
    assert_ne!(base, hash_rich("hello", Some(html), None));
    assert_ne!(hash_rich("hello", None, None), hash_rich("hello", Some(b""), None));
    assert_ne!(hash_rich("a", None, None), hash_rich("b", None, None));
}
```

- [ ] **Step 2: 运行测试确认失败**

Run（`src-tauri` 下）：`cargo test rich_hash_is_deterministic`
Expected: 编译失败，`hash_rich` 未定义。

- [ ] **Step 3: 实现 `hash_rich`**

在 `hash.rs` 中实现：`Sha256` 先 update `b"clipbox:rich\0"`；对 `text`、`html`、`rtf` 依次调用私有 `part` 辅助函数——`None` 写 `[0u8]`，`Some(bytes)` 写 `[1u8]` + `(len as u64).to_le_bytes()` + bytes；最后复用现有 `hex`。

- [ ] **Step 4: 运行测试确认通过**

Run: `cargo test rich_hash_is_deterministic`
Expected: PASS。

- [ ] **Step 5: 提交**

```bash
git add src-tauri/src/clip/hash.rs
git commit -m "feat: add rich clipboard hash

Co-Authored-By: Claude Code <noreply@anthropic.com>"
```

---

### Task 2: 数据库迁移与轻量访问器

**Files:**
- Modify: `src-tauri/src/db/model.rs`
- Modify: `src-tauri/src/db/mod.rs`
- Modify: `src-tauri/src/db/repo.rs`
- Modify: `src-tauri/src/clip/watcher.rs`（仅补 `NewItem` 新字段为 `None`）
- Modify: `src-tauri/src/commands.rs`（`store_merged_text` 补 `None`）

**Interfaces:**
- Consumes: 现有 `NewItem`、`ItemDetail`、`repo::upsert`、`repo::get`。
- Produces:
  - `model::ItemRich { pub html: Option<Vec<u8>>, pub rtf: Option<Vec<u8>> }`（derive `Debug, Clone, Default, PartialEq`）
  - `NewItem` 增加 `pub html: Option<Vec<u8>>`、`pub rtf: Option<Vec<u8>>`
  - `repo::get_with_rich(conn: &Connection, id: i64) -> rusqlite::Result<Option<(ItemDetail, ItemRich)>>`
  - `repo::get_text(conn: &Connection, id: i64) -> rusqlite::Result<Option<(String, Option<String>)>>`（`(kind, content)`）
  - `repo::pinned(conn: &Connection, id: i64) -> rusqlite::Result<Option<bool>>`

- [ ] **Step 1: 写迁移与访问器测试**

在 `src-tauri/src/db/mod.rs` 的 `mod tests` 中加入：

```rust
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
    assert_eq!(version, 2);
    let (content, html, rtf): (String, Option<Vec<u8>>, Option<Vec<u8>>) = conn
        .query_row("SELECT content, html, rtf FROM item WHERE hash='h-old'", [], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })
        .unwrap();
    assert_eq!(content, "old");
    assert!(html.is_none() && rtf.is_none());
}
```

在 `src-tauri/src/db/repo.rs` 的 `mod tests` 中追加：

```rust
#[test]
fn get_with_rich_returns_formats_and_upsert_keeps_them() {
    let (_dir, conn) = setup();
    let mut item = text_item("h1", "hello");
    item.html = Some(b"<b>hello</b>".to_vec());
    item.rtf = Some(b"{\\rtf1 hello}".to_vec());
    item.size_bytes = Some(item.content.as_ref().unwrap().len() as i64 + 6 + 13);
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
```

- [ ] **Step 2: 运行测试确认失败**

Run: `cargo test migrates_v1_database_and_keeps_rows`、`cargo test get_with_rich_returns_formats_and_upsert_keeps_them`
Expected: 编译失败（`ItemRich`、`html`/`rtf` 字段、`get_with_rich` 等未定义）。

- [ ] **Step 3: 实现模型、迁移与访问器**

- `model.rs`：新增 `ItemRich`；`NewItem` 增加 `html`、`rtf` 字段。
- `db/mod.rs`：`SCHEMA` 的 `item` 表末尾增加 `html BLOB, rtf BLOB`；新库创建后直接把 `user_version` 置 2。`migrate` 改为：
  ```rust
  if version < 1 {
      // 建表（SCHEMA 已含 html/rtf），user_version = 2
  } else if version < 2 {
      // 事务内 ALTER TABLE item ADD COLUMN html BLOB; ADD COLUMN rtf BLOB; user_version = 2
  }
  ```
- `repo.rs`：
  - `upsert` 的 INSERT 在 `updated_at` 后追加 `html, rtf` 两列与参数；`ON CONFLICT(hash) DO UPDATE SET` 追加
    `html = COALESCE(excluded.html, item.html)`、`rtf = COALESCE(excluded.rtf, item.rtf)`，并把 `size_bytes` 改为
    `CASE WHEN excluded.html IS NULL AND excluded.rtf IS NULL THEN item.size_bytes ELSE excluded.size_bytes END`。
  - `get_with_rich`：`SELECT {PREVIEW_COLUMNS}, content, image_path, html, rtf FROM item WHERE id = ?1`，用 `optional()`，返回 `(ItemDetail, ItemRich)`。
  - `get_text`：`SELECT kind, content FROM item WHERE id = ?1`。
  - `pinned`：`SELECT pinned FROM item WHERE id = ?1`，`i64 != 0`。
  - 更新测试辅助 `text_item`/`image_item` 补 `html: None, rtf: None`。
- `watcher.rs` 的 `NewItem` 构造补 `html: None, rtf: None`；`commands.rs` 的 `store_merged_text` 同样补 `None`。

- [ ] **Step 4: 运行测试确认通过**

Run: `cargo test migrates_v1_database_and_keeps_rows`、`cargo test get_with_rich_returns_formats_and_upsert_keeps_them`、`cargo test get_text_and_pinned_do_not_require_rich_columns`、`cargo test --locked`
Expected: 全部 PASS（现有测试不得回归）。

- [ ] **Step 5: 提交**

```bash
git add src-tauri/src/db/model.rs src-tauri/src/db/mod.rs src-tauri/src/db/repo.rs src-tauri/src/clip/watcher.rs src-tauri/src/commands.rs
git commit -m "feat: store rich clipboard formats with schema migration

Co-Authored-By: Claude Code <noreply@anthropic.com>"
```

---

### Task 3: Windows 富格式采集与规范化

**Files:**
- Create: `src-tauri/src/clip/rich.rs`
- Modify: `src-tauri/src/clip/mod.rs`
- Modify: `src-tauri/src/clip/read.rs`
- Modify: `src-tauri/src/clip/watcher.rs`

**Interfaces:**
- Consumes: `windows` 0.62 的 `DataExchange`/`Memory`/`Foundation`；现有 `hash_text`、`hash_rich`（Task 1）、`Content`/`Payload`。
- Produces:
  - `rich::canonical_html(raw: &[u8]) -> Vec<u8>`
  - `rich::canonical_rtf(raw: &[u8]) -> Vec<u8>`
  - `rich::RichSnapshot { pub text: Option<String>, pub html: Option<Vec<u8>>, pub rtf: Option<Vec<u8>> }`
  - `rich::read() -> Result<RichSnapshot, String>`（Windows；非 Windows 返回仅文本快照）
  - `rich::write(text: &str, html: Option<&[u8]>, rtf: Option<&[u8]>) -> Result<(), String>`（Windows；非 Windows 写纯文本）
  - `read::Content::Rich { text: String, html: Option<Vec<u8>>, rtf: Option<Vec<u8>> }`
  - `read::Payload { content: Content, dedupe_hash: String, own_write_hash: String }`
  - `read::text_content(text: String, html: Option<Vec<u8>>, rtf: Option<Vec<u8>>) -> Content`（应用 16 MiB 上限）
  - `watcher::process` 对 `Content::Rich` 按纯文本入库、按 `hash_rich` 做自有写入抑制。

- [ ] **Step 1: 写规范化与内容选择测试**

在 `src-tauri/src/clip/rich.rs` 的 `mod tests` 中：

```rust
fn patch_number(data: &mut [u8], key: &str, value: usize) {
    let text = String::from_utf8_lossy(data).to_string();
    let start = text.find(&format!("{key}:")).unwrap() + key.len() + 1;
    data[start..start + 10].copy_from_slice(format!("{value:010}").as_bytes());
}

#[test]
fn canonical_html_uses_endhtml_and_drops_padding() {
    let fragment = "<html><body><b>x</b></body></html>";
    let mut raw = Vec::new();
    raw.extend_from_slice(
        b"Version:0.9\r\nStartHTML:0000000000\r\nEndHTML:0000000000\r\nStartFragment:0000000000\r\nEndFragment:0000000000\r\n",
    );
    let frag_start = raw.len();
    raw.extend_from_slice(fragment.as_bytes());
    let end = raw.len();
    raw.push(0);
    raw.extend_from_slice(b"padding");
    patch_number(&mut raw, "StartHTML", 0);
    patch_number(&mut raw, "EndHTML", end);
    patch_number(&mut raw, "StartFragment", frag_start);
    patch_number(&mut raw, "EndFragment", end);

    let canonical = canonical_html(&raw);

    assert_eq!(canonical, &raw[..end]);
    assert!(canonical.len() < raw.len());
}

#[test]
fn canonical_html_falls_back_to_first_nul() {
    let raw = b"no-header<b>x</b>\0padding";
    assert_eq!(canonical_html(raw), b"no-header<b>x</b>");
}

#[test]
fn canonical_rtf_stops_at_first_nul() {
    assert_eq!(canonical_rtf(b"{\\rtf1 x}\0\0"), b"{\\rtf1 x}");
    assert_eq!(canonical_rtf(b"{\\rtf1 x}"), b"{\\rtf1 x}");
}
```

在 `src-tauri/src/clip/read.rs` 的 `mod tests` 中：

```rust
#[test]
fn text_content_uses_rich_within_limit() {
    let content = text_content(
        "hello".into(),
        Some(b"<b>hello</b>".to_vec()),
        Some(b"{\\rtf1 hello}".to_vec()),
    );
    assert!(matches!(content, Content::Rich { .. }));
}

#[test]
fn text_content_falls_back_when_rich_too_large() {
    let content = text_content(
        "hello".into(),
        Some(vec![0u8; 16 * 1024 * 1024]),
        Some(vec![0u8; 1]),
    );
    assert!(matches!(content, Content::Text(text) if text == "hello"));
}

#[test]
fn text_content_stays_plain_without_rich_formats() {
    assert!(matches!(text_content("hello".into(), None, None), Content::Text(_)));
}
```

- [ ] **Step 2: 运行测试确认失败**

Run: `cargo test canonical_`、`cargo test text_content_`
Expected: 编译失败（`canonical_*`、`text_content`、`Content::Rich` 未定义）。

- [ ] **Step 3: 实现 `clip/rich.rs` 与规范化**

- `clip/mod.rs` 增加 `pub mod rich;`（模块本身跨平台；`read`/`write` 的 Windows 实现放在 `#[cfg(windows)]` 块内，非 Windows 提供纯文本降级，`canonical_*` 与测试在所有平台编译运行）。
- `canonical_rtf`：截到首个 NUL。
- `canonical_html`：在原始字节前部解析 `EndHTML:` 数值；`8 <= end <= raw.len()` 时返回 `raw[..end]`；否则截到首个 NUL；都没有则返回全部。
- `RichSnapshot` 与 `read`（Windows）：按 `dibv5.rs` 的模式，`OpenClipboard(None)` 重试 5 × 20ms；`CF_UNICODETEXT` 用 `GlobalLock`/UTF-16LE 转 `String`；`RegisterClipboardFormatW(w!("HTML Format"))`/`w!("Rich Text Format")` + `GetClipboardData`/`GlobalSize`/`GlobalLock` 取字节后调用 `canonical_*`。始终 `CloseClipboard`。
- `write`（Windows）：对文本编码 UTF-16LE + NUL；HTML/RTF 各追加一个 NUL；用 `GlobalAlloc(GMEM_MOVEABLE, len)` 分配、`GlobalLock` 拷贝、`GlobalUnlock`；全部准备好后 `OpenClipboard`→`EmptyClipboard`→`SetClipboardData(CF_UNICODETEXT.0 as u32, ...)` 等；失败时用 `GlobalFree` 释放尚未移交的句柄并返回中文错误。
- 非 Windows：`read` 返回 `RichSnapshot { text: None, html: None, rtf: None }`；`write` 用 `arboard::Clipboard::set_text`。
- `read.rs`：
  - `Payload` 改为 `dedupe_hash`/`own_write_hash`；新增 `text_content`（上限 `MAX_RICH_BYTES = 16 * 1024 * 1024`）。
  - Windows 分支：先调 `rich::read()`；成功且文本非空 → 按文本大小检查后 `payload_for(text_content(...))`；成功但文本为空 → 走图片路径；`Err` → `logging::line` 后回退 arboard `get_text`。
  - 非 Windows：现有 arboard 文本路径，`dedupe_hash == own_write_hash == hash_text`。
  - 新增私有 `payload_for(content: Content) -> Result<Payload, ...>`：`Text` 两个 hash 都是 `hash_text`；`Rich` 的 `dedupe_hash=hash_text(text)`、`own_write_hash=hash_rich(...)`；`Image` 两个都是 `hash_image`。
- `watcher.rs`：`Content::Rich` 的 `kind="text"`、`content=Some(text.clone())`、`size_bytes` 为三段字节数之和；`NewItem.html/rtf` 取对应值；`take_ignore(&payload.own_write_hash)`，`NewItem.hash = payload.dedupe_hash.clone()`；`stored_detail` 输出 `kind=rich text_bytes=… html_bytes=… rtf_bytes=…`。更新测试里 `Payload` 字面量与 `Content::Text` 匹配。

- [ ] **Step 4: 运行测试与编译检查**

Run: `cargo test canonical_`、`cargo test text_content_`、`cargo test --locked`、`cargo check --locked`
Expected: 全部通过；Windows 剪贴板读写无法单元测试，留给 Task 6 的实机验收。

- [ ] **Step 5: 提交**

```bash
git add src-tauri/src/clip/rich.rs src-tauri/src/clip/mod.rs src-tauri/src/clip/read.rs src-tauri/src/clip/watcher.rs
git commit -m "feat: capture and replay rich clipboard formats

Co-Authored-By: Claude Code <noreply@anthropic.com>"
```

---

### Task 4: 粘贴路径与命令接入

**Files:**
- Modify: `src-tauri/src/paste.rs`
- Modify: `src-tauri/src/commands.rs`

**Interfaces:**
- Consumes: `ItemRich`、`repo::get_with_rich`、`repo::get_text`、`repo::pinned`（Task 2）、`hash_rich`（Task 1）、`rich::write`（Task 3）。
- Produces:
  - `paste::Prepared::Rich { text: String, html: Option<Vec<u8>>, rtf: Option<Vec<u8>> }`
  - `paste::prepare(data_dir: &Path, detail: &ItemDetail, rich: &ItemRich) -> Result<PreparedClipboard, String>`
  - `commands::merge_text_rows(rows: &[Option<(String, Option<String>)>]) -> Result<(String, usize), String>`
  - `commands::copy_item`/`paste_item` 使用 `repo::get_with_rich`；`toggle_pin` 使用 `repo::pinned`；`copy_items` 使用 `repo::get_text`。

- [ ] **Step 1: 写粘贴与合并测试**

`paste.rs` 的 `mod tests`：

```rust
#[test]
fn prepare_rich_text_uses_hash_rich() {
    let dir = tempfile::tempdir().unwrap();
    let detail = detail("text", Some("hello"), None);
    let html = b"<b>hello</b>".to_vec();
    let rtf = b"{\\rtf1 hello}".to_vec();
    let rich = ItemRich {
        html: Some(html.clone()),
        rtf: Some(rtf.clone()),
    };

    let prepared = prepare(dir.path(), &detail, &rich).unwrap();

    match &prepared.payload {
        Prepared::Rich { text, html: h, rtf: r } => {
            assert_eq!(text, "hello");
            assert_eq!(h.as_ref(), Some(&html));
            assert_eq!(r.as_ref(), Some(&rtf));
        }
        _ => panic!("expected rich payload"),
    }
    assert_eq!(prepared.hash, hash_rich("hello", Some(&html), Some(&rtf)));
}

#[test]
fn prepare_plain_text_without_rich_formats_keeps_text_hash() {
    let dir = tempfile::tempdir().unwrap();
    let prepared =
        prepare(dir.path(), &detail("text", Some("hello"), None), &ItemRich::default()).unwrap();
    assert!(matches!(prepared.payload, Prepared::Text(_)));
    assert_eq!(prepared.hash, hash_text("hello"));
}
```

`commands.rs` 的 `mod tests`：把现有 `merge_text_details_*` 测试改为 `merge_text_rows`，并新增：

```rust
fn text_row(kind: &str, content: Option<&str>) -> Option<(String, Option<String>)> {
    Some((kind.to_string(), content.map(str::to_string)))
}

#[test]
fn merge_text_rows_keeps_selection_order() {
    let rows = vec![text_row("text", Some("C")), text_row("text", Some("A"))];
    assert_eq!(merge_text_rows(&rows).unwrap(), ("C\nA".to_string(), 2));
}

#[test]
fn merge_text_rows_skips_images_missing_and_empty() {
    let rows = vec![
        text_row("text", Some("A")),
        text_row("image", None),
        None,
        text_row("text", Some("")),
        text_row("text", Some("B")),
    ];
    assert_eq!(merge_text_rows(&rows).unwrap(), ("A\nB".to_string(), 2));
}

#[test]
fn merge_text_rows_rejects_empty_selection() {
    assert_eq!(
        merge_text_rows(&[None, text_row("image", None)]).unwrap_err(),
        "没有可合并的文本内容"
    );
}
```

- [ ] **Step 2: 运行测试确认失败**

Run: `cargo test prepare_rich_text_uses_hash_rich`、`cargo test merge_text_rows_`
Expected: 编译失败（`Prepared::Rich`、新 `prepare` 签名、`merge_text_rows` 未定义）。

- [ ] **Step 3: 实现粘贴与命令接入**

- `paste.rs`：新增 `Prepared::Rich`；`prepare` 增加 `rich: &ItemRich` 参数——文本条目在 `rich.html.is_some() || rich.rtf.is_some()` 时返回 `Rich` 且 `hash = hash_rich(text, ...)`，否则维持 `Text` + `hash_text`；`write` 的 `Rich` 分支 Windows 调 `crate::clip::rich::write`，其他平台 `set_text(text)`。`prepare_text` 不变。
- `commands.rs`：
  - `copy_item`/`paste_item`：锁内用 `repo::get_with_rich` 取 `(detail, rich)`（不存在则「条目不存在」），调用新 `prepare`。
  - `toggle_pin`：锁内 `repo::pinned` → `None` 报「条目不存在」，否则 `set_pinned(id, !current)`。
  - `copy_items`：锁内对每个 id 调 `repo::get_text`，得到 `Vec<Option<(String, Option<String>)>>`；`merge_text_rows` 合并；其余（写剪贴板、记录合并结果、事件）不变。
  - 删除 `merge_text_details` 及仅供其使用的 `detail` 测试构造器。
  - `store_merged_text` 的 `NewItem` 增加 `html: None, rtf: None`（若 Task 2 已补则确认）。
- 现有 `paste.rs` 测试调用 `prepare` 的地方补 `&ItemRich::default()`。

- [ ] **Step 4: 运行测试确认通过**

Run: `cargo test prepare_rich_text`、`cargo test merge_text_rows_`、`cargo test --locked`、`cargo fmt --check`
Expected: 全部 PASS。

- [ ] **Step 5: 提交**

```bash
git add src-tauri/src/paste.rs src-tauri/src/commands.rs
git commit -m "feat: paste rich clipboard formats and use lightweight accessors

Co-Authored-By: Claude Code <noreply@anthropic.com>"
```

---

### Task 5: 规格与文档同步

**Files:**
- Modify: `docs/superpowers/specs/2026-11-29-clipbox-design.md`
- Modify: `docs/superpowers/specs/2026-12-07-rich-clipboard-design.md`（状态改为已确认）

**Interfaces:**
- Consumes: 无。
- Produces: 产品规格与实现一致。

- [ ] **Step 1: 更新记录与粘贴规格**

- F1「自动记录」补充：文本条目如果剪贴板同时提供 HTML/RTF，会一并保存（规范化后合计 ≤16 MiB，超出只保留纯文本）。
- F12「自动粘贴」补充：富文本条目写回时同时设置纯文本 + HTML + RTF。
- 「已知边界」补充：聊天框通常只取纯文本，图片不保证；Word/WPS 等读 RTF 的目标可恢复排版与内嵌图片。
- 把 `2026-12-07-rich-clipboard-design.md` 的状态改为「已确认（2026-12-08）」。

- [ ] **Step 2: 提交**

```bash
git add docs/superpowers/specs/2026-11-29-clipbox-design.md docs/superpowers/specs/2026-12-07-rich-clipboard-design.md
git commit -m "docs: document rich clipboard capture and limits

Co-Authored-By: Claude Code <noreply@anthropic.com>"
```

---

## 验证与发布（审查通过后执行）

1. 全量验证：`npm run typecheck`、`npm test`、`npm run build`、`cargo test --locked`、`cargo fmt --check`、`cargo check --locked`。
2. Windows 实机验收：
   - 从 Word 复制带格式与图片的段落 → 条目入库；粘回 Word/WPS 格式与图片恢复。
   - 多行纯文本粘贴后不产生重复条目（自有写入命中）。
   - 图片复制行为不变。
   - 大图选择超过 16 MiB 时回退纯文本并写日志。
3. 草稿发布（用户已授权）：版本升到 `v0.2.5`（同步 `package.json`、`package-lock.json`、`src-tauri/Cargo.toml`、`Cargo.lock` 的 clipbox 包、`src-tauri/tauri.conf.json`）→ 提交 `chore: release v0.2.5` → 合并到 `main` → 推送 `main` 与 `v0.2.5` 标签（使用 `git -c http.proxy=http://127.0.0.1:7897 push ...`）→ 确认 GitHub Actions 成功且草稿 Release 已创建。
