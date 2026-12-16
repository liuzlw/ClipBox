# 富文本剪贴板（HTML + RTF + 纯文本）设计

日期：2026-12-07
状态：已确认（2026-12-08）

> 注：后续版本在主设计文档中新增了独立的「置顶」状态，数据库 `user_version` 因此在 v2 之后继续迁移到 v3（`item` 增加 `topped` 列）；本文描述的富文本 schema 与逻辑仍然有效。

## 1. 意图与原因

从 Word、WPS、网页复制内容时，系统剪贴板同时提供纯文本、HTML 和 RTF 等格式。ClipBox 目前只读取并保存纯文本，写回时也只设置纯文本，导致：

- 粘回 Word/WPS 时丢失加粗、颜色、表格、图片等格式；
- 图文混排内容只剩文字，图片丢失。

本设计让 ClipBox 按原样保存并回放 `HTML`、`RTF`、`纯文本` 三种格式。复制来源是 Word/网页时，粘回真正支持这些格式的编辑器（Word、WPS、Outlook 等）可以恢复排版；聊天框通常只取纯文本，**本方案不保证聊天框出现图片**（见 §7 已知限制）。

## 2. 目标

- 文本类剪贴板事件同时采集：纯文本（现有 1MB 上限）、原始 CF_HTML、原始 RTF。
- 三种格式随条目持久化，数据库迁移后旧数据不受影响。
- 粘贴/复制富文本条目时，在**同一次** Windows 剪贴板写入中设置纯文本 + HTML + RTF。
- 自有写入抑制的 hash 覆盖三种格式，粘贴自己的条目不会被再次记录。
- 仅纯文本、仅图片、批量合并的现有行为保持不变。
- 富文本数据超限时回退为纯文本记录，不丢整条内容。

## 3. 非目标

- 不保证文字与图片在聊天框的一次粘贴中同时出现；聊天软件通常只取一种格式。
- 不采集/重写位图、EMF、CF_HDROP 等图片或文件格式；不把 Word HTML 里的 `file://` 图片引用改成 base64。
- 不在 ClipBox 界面里渲染 HTML；列表与详情继续展示纯文本。
- 不做富文本的批量合并（批量复制仍按勾选顺序拼接纯文本）。
- 不追求 macOS 开发环境的富文本能力（仅编译降级为纯文本）。

## 4. 方案与取舍

- **A. 原始 HTML + RTF + 纯文本快照（选定）**：直接保存 Windows 剪贴板中 `HTML Format` 与 `Rich Text Format` 的原始字节，粘贴时原样写回。改动集中在采集、存储、写回三处；能解决 Word/网页格式丢失，不依赖解析 HTML/RTF。
- B. A + 位图/EMF 采集：能进一步覆盖"图片本身"和其他应用对图片格式的偏好，但仍不能保证聊天框一次粘贴同时收下文字与图片；存储和实现显著变大。留作后续。
- C. 两步粘贴（先文字后图片）：能强制聊天框出现两者，但需要两次模拟 `Ctrl+V`、时序和兼容性风险高，不属于本设计。

选 A 的原因：用户已确认先按该方案实现；它以最小新增能力解决 Word/网页格式丢失，并为后续 B/C 留出位置。

## 5. 技术设计

### 5.1 采集（`src-tauri/src/clip/`）

- 新增 `cfg(windows)` 的 `rich` 模块，**在一次 `OpenClipboard` 会话里读完纯文本与富格式**，避免文本与 HTML/RTF 来自两次不同的剪贴板快照：
  - `read() -> Result<RichSnapshot, String>`，`RichSnapshot { text: Option<String>, html: Option<Vec<u8>>, rtf: Option<Vec<u8>> }`：
    - 纯文本：`CF_UNICODETEXT` → UTF-16LE（到 NUL 为止），不做换行转换。
    - HTML：`RegisterClipboardFormatW("HTML Format")` → `GetClipboardData`；按 CF_HTML 头的 `EndHTML` 截取规范字节，头缺失/偏移非法时退化为“到首个 NUL 为止”。
    - RTF：`RegisterClipboardFormatW("Rich Text Format")` → 截到首个 NUL。
    - `OpenClipboard` 失败时短重试（约 5 × 20ms）；仍失败返回错误。
  - `write(text: &str, html: Option<&[u8]>, rtf: Option<&[u8]>) -> Result<(), String>`：先分配好所有 HGLOBAL，再 `OpenClipboard` → `EmptyClipboard` → 依次 `SetClipboardData` `CF_UNICODETEXT` / `HTML Format` / `Rich Text Format`；HTML/RTF 负载末尾补单个 NUL，保证下次读回的规范字节不变。
  - 非 Windows：`read` 返回仅含文本的快照，`write` 降级为 `arboard::set_text`。
- `read.rs`（Windows）：先调 `rich::read()`；成功且文本非空时：
  - 有富格式且规范字节合计 ≤ 上限 → `Content::Rich { text, html, rtf }`。
  - 无富格式或超限 → `Content::Text(text)`（超限写日志 `rich_too_large`）。
  - 文本为空 → 继续用现有 arboard/`dibv5` 图片路径。
  - `rich::read()` 出错（剪贴板被占用）→ 记录日志后回退到 arboard 读纯文本，不丢整条记录。
- 非 Windows：沿用 arboard 读文本，无富格式。
- 上限：`MAX_RICH_BYTES = 16 MiB`，作用于规范化后的 HTML + RTF 合计字节。

### 5.2 存储与迁移（`src-tauri/src/db/`）

- `item` 表新增两列：`html BLOB`、`rtf BLOB`（都可空）。`kind` 仍为 `text`/`image`，富文本条目按 `text` 统计与筛选。
- 迁移：新库的 `SCHEMA` 直接含新列并置 `user_version=2`；`user_version=1` 的旧库在事务内 `ALTER TABLE item ADD COLUMN html BLOB; ADD COLUMN rtf BLOB;` 后置 2。
- 访问器分层，避免列表/前端/批量路径加载大 BLOB：
  - `repo::get` 与 `ItemDetail` 保持现状（纯文本 + 图片路径）；`get_item`、列表、详情不变。
  - 新增 `model::ItemRich { html: Option<Vec<u8>>, rtf: Option<Vec<u8>> }` 与 `repo::get_with_rich(conn, id) -> Option<(ItemDetail, ItemRich)>`，仅 `paste::prepare`、`copy_item`、`paste_item` 使用。
  - 新增轻量查询：`repo::get_text(conn, id) -> Option<(String kind, Option<String> content)>` 供批量合并；`repo::pinned(conn, id) -> Option<bool>` 供 `toggle_pin`。
- `size_bytes` 记为纯文本 + HTML + RTF 的总字节数；保留清理与「清除全部」无需改动（随行删除）。
- `upsert` 冲突更新用 `COALESCE(excluded.html, item.html)` / `COALESCE(excluded.rtf, item.rtf)`：同文本的纯文本复制不会清掉已有富格式，新的富格式会升级旧行。

### 5.3 Hash 与自有写入抑制

- **去重键**仍按纯文本：文本/富文本行 `hash = hash_text(text)`，图片行 `hash = hash_image(...)`。同样的文字再次从 Word 复制时命中原行（`upsert` 用 COALESCE 更新 html/rtf），不会因 Word 每次变化的 HTML 头和临时路径产生重复条目。
- **自有写入键**用 `hash_rich(text, html, rtf)`（域前缀 `clipbox:rich\0`，各部分长度前缀分隔）；纯文本仍用 `hash_text`。`Payload` 同时携带 `dedupe_hash`（入库）与 `own_write_hash`（`remember_own_write`/`take_ignore`）；`PreparedClipboard.hash` 保持为自有写入键。
- 写入的规范化字节与采集时保存的字节一致，且写回后补 NUL 的规范化结果不变，因此回读的 `hash_rich` 能命中。

### 5.4 写回（`src-tauri/src/paste.rs`）

- `Prepared` 增加 `Rich { text: String, html: Option<Vec<u8>>, rtf: Option<Vec<u8>> }`。
- `prepare(data_dir, detail: &ItemDetail, rich: &ItemRich)`：文本条目有 HTML/RTF 时生成 `Rich` 且 `hash = hash_rich`；否则维持 `Text` + `hash_text`；图片分支不变。
- `write` 处理 `Rich`：Windows 调 `rich::write`；其他平台 `arboard::set_text`。
- `copy_item` / `paste_item` 改用 `repo::get_with_rich` 取详情，流程其余不变。

### 5.5 监听与显示

- `watcher::process` 对 `Content::Rich`：`kind = "text"`、`content = Some(text)`、入库 hash 用 `dedupe_hash = hash_text(text)`、自有写入用 `own_write_hash = hash_rich(...)`，日志记录 `kind=rich text_bytes=… html_bytes=… rtf_bytes=…`。
- `take_ignore` 用 `own_write_hash`；`NewItem.hash` 用 `dedupe_hash`。
- 列表摘要、搜索、详情继续使用纯文本；不新增 UI 元素。
- 批量合并（`merge_text_details`）继续只取纯文本；`copy_items` 改用 `repo::get_text` 取内容，不加载富 BLOB。

## 6. 验收

- 从 Word 复制带加粗/颜色/表格/图片的段落（图片在 16 MiB 预算内）→ ClipBox 出现一条文本记录；粘回 Word/WPS 后排版与图片恢复。
- 同一条文字先以纯文本复制、再以富格式复制，历史中仍只有一条记录，且格式被更新为最近的富格式。
- 从网页复制带格式的文字 → 粘回 Word/WPS 保留基础格式。
- 纯文本复制仍走旧路径（无 HTML/RTF 列占用），行为与体积不变。
- 仅图片复制行为不变。
- 富格式合计超过 16 MiB 时记录纯文本并写日志（大图选择会出现此退化）。
- 旧 v1 数据库升级后历史条目仍可见、可粘贴。
- 粘贴一条富文本历史记录后不会因自有写入产生重复条目。
- `cargo test --locked`、`cargo fmt --check`、`cargo check --locked`、`npm run typecheck`、`npm test`、`npm run build` 通过；Windows 实机手工验收。

## 7. 已知限制

- Word 的 CF_HTML 图片通常引用 `file:///…/msohtmlclip1/…` 临时文件而不是内嵌数据；HTML 型聊天框可能不加载或稍后破图。RTF 自带图片数据，所以 Word/WPS 目标可靠。
- 聊天框大多不读 RTF，且只接受位图/文件形式的图片；本方案只写 HTML/RTF/纯文本，**聊天框里通常只会有文字**。若需要聊天框也出现图片，需要追加位图采集（方案 B）或两步粘贴（方案 C）。
- 不采集 Word 的 EMF/位图格式；对依赖这些格式的应用，行为与系统剪贴板不完全一致。
- 富文本按纯文本去重：同一段文字再次复制时只保留一条记录，格式以最近一次带富格式的复制为准；两段文字相同但格式不同的内容不会各自成条。

## 8. 发布

实现与验证通过后：版本升到 `v0.2.5`（同步 5 处版本号），推送 `main` 与 `v0.2.5` 标签，由 GitHub Actions 创建草稿 Release。
