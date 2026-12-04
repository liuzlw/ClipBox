# 主窗口批量复制（换行拼接）实现计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 在主窗口用复选框多选文本条目，按勾选顺序用单个换行符拼接后写入剪贴板。

**Architecture:** 前端维护有序 id 数组（勾选顺序）；后端新增 `copy_items` 命令，一次读齐条目、跳过非文本/空内容/已删除条目、拼接、登记自有写入 hash 并写剪贴板。热键面板与 `paste_item` 不改动。

**Tech Stack:** React 19 + TypeScript + Vitest；Tauri 2 + Rust（rusqlite、arboard、sha2）。

**Spec:** `docs/superpowers/specs/2026-12-05-batch-copy-design.md`

## Global Constraints

- 目标平台 Windows；不引入网络请求、遥测、账号或云同步。
- 产品文案与错误信息用中文；代码标识符、提交信息用英文。
- 保持 serde `camelCase` 契约。
- 不削弱敏感过滤、自有写入抑制等安全机制；合并写入必须用 `hash_text(合并文本)` 登记自有写入。
- 批量复制只针对文本；图片条目前端不可勾选，后端也必须跳过。
- 热键面板、`paste_item`、单击即贴行为保持不变。
- 代码统一在本仓库当前分支上提交；提交信息结尾加 `Co-Authored-By: Claude Code <noreply@anthropic.com>`。

## Review Focus

- 勾选含图片时：UI 必须禁用，后端也不能把图片路径拼进文本 → Task 2 的 `merge_text_details_skips_images_and_empty_text` 覆盖。
- 勾选后条目被清理：复制不能整体失败，应跳过 → Task 2 的 `merge_text_details_skips_missing_items` 覆盖。
- 文本条目内容为空：不应产生多余换行 → 同一测试覆盖。
- 拼接顺序必须是勾选顺序而非列表顺序（先勾 C 再勾 A 得到 `C\nA`）→ Task 1 与 Task 2 的测试覆盖。
- 合并写入不能被监听器再记录成新条目：hash 必须基于合并后的文本 → Task 2 的 `prepare_text_hashes_the_merged_payload` 覆盖。

---

### Task 1: 有序勾选纯函数

**Files:**
- Create: `src/lib/selection.ts`
- Test: `src/lib/selection.test.ts`

**Interfaces:**
- Consumes: 无。
- Produces: `toggleOrdered(order: number[], id: number, checked: boolean): number[]`；勾选时把 id 追加到末尾，取消时移除，重复勾选不产生重复项。

- [ ] **Step 1: 写失败测试**

`src/lib/selection.test.ts`：

```ts
import { describe, expect, it } from "vitest";
import { toggleOrdered } from "./selection";

describe("toggleOrdered", () => {
  it("appends newly checked ids in check order", () => {
    expect(toggleOrdered([], 3, true)).toEqual([3]);
    expect(toggleOrdered([3], 1, true)).toEqual([3, 1]);
  });
  it("removes unchecked ids and keeps the rest in order", () => {
    expect(toggleOrdered([3, 1, 2], 1, false)).toEqual([3, 2]);
  });
  it("does not duplicate an already checked id", () => {
    expect(toggleOrdered([3, 1], 1, true)).toEqual([3, 1]);
  });
  it("moves an unchecked then re-checked id to the end", () => {
    const once = toggleOrdered([3, 1], 1, false);
    expect(toggleOrdered(once, 1, true)).toEqual([3, 1]);
  });
  it("unchecking an id that is not checked leaves order unchanged", () => {
    expect(toggleOrdered([3, 2], 9, false)).toEqual([3, 2]);
  });
});
```

- [ ] **Step 2: 运行测试确认失败**

Run: `npm test -- src/lib/selection.test.ts`
Expected: FAIL，报错找不到 `./selection`。

- [ ] **Step 3: 实现 `toggleOrdered`**

`src/lib/selection.ts`：

```ts
export function toggleOrdered(
  order: number[],
  id: number,
  checked: boolean,
): number[] {
  const rest = order.filter((entry) => entry !== id);
  return checked ? [...rest, id] : rest;
}
```

- [ ] **Step 4: 运行测试确认通过**

Run: `npm test -- src/lib/selection.test.ts`
Expected: PASS（5 个用例）。

- [ ] **Step 5: 提交**

```bash
git add src/lib/selection.ts src/lib/selection.test.ts
git commit -m "feat: add ordered selection helper

Co-Authored-By: Claude Code <noreply@anthropic.com>"
```

---

### Task 2: 后端 `copy_items` 命令与 IPC 封装

**Files:**
- Modify: `src-tauri/src/paste.rs`（新增 `prepare_text` 与测试）
- Modify: `src-tauri/src/commands.rs`（新增合并纯函数、`copy_items` 命令与测试）
- Modify: `src-tauri/src/lib.rs:203-205`（`generate_handler!` 注册）
- Modify: `src/lib/ipc.ts:31-33`（新增 `copyItems`）

**Interfaces:**
- Consumes: `db::repo::get(&Connection, i64) -> rusqlite::Result<Option<ItemDetail>>`、`ItemDetail { base: ItemPreview, content: Option<String>, image_path: Option<String> }`、`paste::{Prepared, PreparedClipboard, write}`、`clip::hash::hash_text(&str) -> String`、`AppState::remember_own_write(String)` / `forget_own_write(&str)`。
- Produces:
  - `paste::prepare_text(text: String) -> PreparedClipboard`
  - `fn merge_text_details(details: &[Option<ItemDetail>]) -> Result<(String, usize), String>`
  - Tauri 命令 `copy_items { ids: number[] } -> number`
  - 前端 `api.copyItems(ids: number[]): Promise<number>`

- [ ] **Step 1: 写 `prepare_text` 的失败测试**

在 `src-tauri/src/paste.rs` 的 `mod tests` 末尾加入：

```rust
#[test]
fn prepare_text_hashes_the_merged_payload() {
    let prepared = prepare_text("A\nB".to_string());
    match prepared.payload {
        Prepared::Text(text) => assert_eq!(text, "A\nB"),
        _ => panic!("expected text payload"),
    }
    assert_eq!(prepared.hash, hash_text("A\nB"));
}
```

- [ ] **Step 2: 运行测试确认失败**

Run（在 `src-tauri` 下）：`cargo test prepare_text_hashes_the_merged_payload`
Expected: 编译失败，`prepare_text` 未定义。

- [ ] **Step 3: 实现 `prepare_text`**

在 `src-tauri/src/paste.rs` 的 `prepare` 函数之后加入：

```rust
/// Builds a text payload whose hash is recorded for own-write suppression.
pub fn prepare_text(text: String) -> PreparedClipboard {
    let hash = hash_text(&text);
    PreparedClipboard {
        payload: Prepared::Text(text),
        hash,
    }
}
```

- [ ] **Step 4: 运行测试确认通过**

Run: `cargo test prepare_text_hashes_the_merged_payload`
Expected: PASS。

- [ ] **Step 5: 写合并纯函数的失败测试**

在 `src-tauri/src/commands.rs` 的 `mod tests` 中加入测试与构造器（`detail` 字段与 `paste.rs` 测试中的构造器一致）：

```rust
fn detail(id: i64, kind: &str, content: Option<&str>) -> ItemDetail {
    ItemDetail {
        base: crate::db::model::ItemPreview {
            id,
            kind: kind.to_string(),
            preview: String::new(),
            thumb_path: None,
            source_app: None,
            source_title: None,
            width: None,
            height: None,
            size_bytes: None,
            pinned: false,
            created_at: 0,
            updated_at: 0,
        },
        content: content.map(str::to_string),
        image_path: None,
    }
}

#[test]
fn merge_text_details_keeps_selection_order() {
    let details = vec![
        Some(detail(1, "text", Some("C"))),
        Some(detail(2, "text", Some("A"))),
    ];
    assert_eq!(merge_text_details(&details).unwrap(), ("C\nA".to_string(), 2));
}

#[test]
fn merge_text_details_skips_images_and_empty_text() {
    let details = vec![
        Some(detail(1, "text", Some("A"))),
        Some(detail(2, "image", None)),
        Some(detail(3, "text", Some(""))),
        Some(detail(4, "text", Some("B"))),
    ];
    assert_eq!(merge_text_details(&details).unwrap(), ("A\nB".to_string(), 2));
}

#[test]
fn merge_text_details_skips_missing_items() {
    let details = vec![None, Some(detail(1, "text", Some("A")))];
    assert_eq!(merge_text_details(&details).unwrap(), ("A".to_string(), 1));
}

#[test]
fn merge_text_details_rejects_empty_selection() {
    let details = vec![None, Some(detail(2, "image", None))];
    assert_eq!(
        merge_text_details(&details).unwrap_err(),
        "没有可合并的文本内容"
    );
}
```

- [ ] **Step 6: 运行测试确认失败**

Run: `cargo test merge_text_details`
Expected: 编译失败，`merge_text_details` 未定义。

- [ ] **Step 7: 实现合并函数与命令**

在 `src-tauri/src/commands.rs` 的 `copy_item` 之后加入：

```rust
fn merge_text_details(details: &[Option<ItemDetail>]) -> Result<(String, usize), String> {
    let mut texts = Vec::new();
    for detail in details.iter().flatten() {
        if detail.base.kind != "text" {
            continue;
        }
        if let Some(text) = detail.content.as_deref().filter(|text| !text.is_empty()) {
            texts.push(text);
        }
    }
    if texts.is_empty() {
        return Err("没有可合并的文本内容".to_string());
    }
    Ok((texts.join("\n"), texts.len()))
}

#[tauri::command]
pub fn copy_items(state: State<'_, AppState>, ids: Vec<i64>) -> Result<usize, String> {
    let details = {
        let connection = state
            .db
            .lock()
            .map_err(|_| "db lock poisoned".to_string())?;
        ids.iter()
            .map(|id| db::repo::get(&connection, *id).map_err(|e| e.to_string()))
            .collect::<Result<Vec<_>, String>>()?
    };
    let (text, count) = merge_text_details(&details)?;
    let prepared = paste::prepare_text(text);
    let hash = prepared.hash.clone();
    state.remember_own_write(hash.clone());
    if let Err(error) = paste::write(prepared) {
        state.forget_own_write(&hash);
        return Err(error);
    }
    Ok(count)
}
```

- [ ] **Step 8: 注册命令并添加前端封装**

`src-tauri/src/lib.rs` 的 `generate_handler!` 中，在 `commands::copy_item,` 后加一行 `commands::copy_items,`。

`src/lib/ipc.ts` 的 `api` 对象中，在 `copyItem` 后加：

```ts
  copyItems: (ids: number[]) => call<number>("copy_items", { ids }),
```

- [ ] **Step 9: 运行后端测试与格式检查**

Run（`src-tauri` 下）：`cargo test merge_text_details`、`cargo test prepare_text_hashes_the_merged_payload`、`cargo fmt --check`
Expected: 全部通过。

- [ ] **Step 10: 提交**

```bash
git add src-tauri/src/paste.rs src-tauri/src/commands.rs src-tauri/src/lib.rs src/lib/ipc.ts
git commit -m "feat: merge selected text items into the clipboard

Co-Authored-By: Claude Code <noreply@anthropic.com>"
```

---

### Task 3: 主窗口复选框与批量操作条

**Files:**
- Modify: `src/windows/main/ItemList.tsx`
- Modify: `src/windows/main/MainWindow.tsx`

**Interfaces:**
- Consumes: `toggleOrdered`（Task 1）、`api.copyItems`（Task 2）。
- Produces: `ItemList` 新增 props `checkedIds: number[]` 与 `onToggleCheck: (item: ItemPreview, checked: boolean) => void`。

- [ ] **Step 1: 给 `ItemList` 增加复选框**

新增 props 并解构：

```ts
checkedIds: number[];
onToggleCheck: (item: ItemPreview, checked: boolean) => void;
```

把当前每个 `<button>` 行改为"外层 div + 复选框 + 按钮"，避免在 `<button>` 内嵌 `<input>`，例如：

```tsx
<div key={item.id} className="mb-1 flex items-center gap-2 pl-2">
  <input
    type="checkbox"
    className="h-4 w-4 shrink-0 accent-[var(--accent)]"
    checked={checkedIds.includes(item.id)}
    disabled={item.kind !== "text"}
    title={item.kind !== "text" ? "批量复制仅支持文本" : undefined}
    aria-label={item.kind !== "text" ? "批量选择（仅支持文本）" : "批量选择"}
    onClick={(event) => event.stopPropagation()}
    onChange={(event) => onToggleCheck(item, event.target.checked)}
  />
  <button
    onClick={() => onSelect(item.id)}
    onDoubleClick={() => onOpen(item)}
    onContextMenu={(event) => onContextMenu(event, item)}
    className={`flex min-w-0 flex-1 items-center gap-3 rounded-lg px-3 py-2 text-left ${
      selectedId === item.id ? "bg-[var(--accent-soft)]" : "hover:bg-[var(--hover)]"
    }`}
  >
    {/* 原有 Thumb / 摘要 / 星标内容不变 */}
  </button>
</div>
```

- [ ] **Step 2: 在 `MainWindow` 维护有序勾选状态**

引入 `toggleOrdered`，新增状态与回调：

```ts
import { toggleOrdered } from "../../lib/selection";

const [checkedIds, setCheckedIds] = useState<number[]>([]);

const toggleCheck = useCallback((item: ItemPreview, checked: boolean) => {
  setCheckedIds((current) => toggleOrdered(current, item.id, checked));
}, []);

const copyChecked = useCallback(async () => {
  if (checkedIds.length === 0) return;
  try {
    const count = await api.copyItems(checkedIds);
    setCheckedIds([]);
    showToast(`已合并复制 ${count} 条`);
  } catch (error) {
    showToast(String(error));
  }
}, [checkedIds, showToast]);
```

- [ ] **Step 3: 添加批量操作条并传给 `ItemList`**

在 header 与 `<ItemList>` 之间渲染：

```tsx
{checkedIds.length > 0 && (
  <div className="flex items-center gap-3 border-b border-[var(--border)] bg-[var(--panel)] px-4 py-2 text-xs">
    <span className="text-[var(--muted)]">已选 {checkedIds.length} 条</span>
    <button
      onClick={() => void copyChecked()}
      className="rounded-lg bg-[var(--accent)] px-3 py-1.5 text-white hover:opacity-90"
    >
      合并复制
    </button>
    <button
      onClick={() => setCheckedIds([])}
      className="text-[var(--muted)] hover:text-[var(--text)]"
    >
      清空选择
    </button>
  </div>
)}
```

给 `<ItemList>` 增加：

```tsx
checkedIds={checkedIds}
onToggleCheck={toggleCheck}
```

- [ ] **Step 4: 在过滤变化与删除时清理勾选**

- `Sidebar` 的 `onChangeCategory`、`onChangeSource` 以及搜索框 `onChange` 中，与 `setSelectedId(null)` 一起调用 `setCheckedIds([])`。
- `deleteItem` 成功分支中，在 `setSelectedId(...)` 之后调用：

```ts
setCheckedIds((current) => current.filter((id) => id !== idToDelete));
```

- [ ] **Step 5: 类型检查与构建**

Run: `npm run typecheck`、`npm test`、`npm run build`
Expected: 全部通过。

- [ ] **Step 6: Windows 手工验收**

启动 `npm run tauri dev`：勾选 3 条文本（A→B→C）→「合并复制」→ 在记事本 `Ctrl+V`，应得到 `A\nB\nC`，toast「已合并复制 3 条」；图片行复选框置灰；行单击/双击/右键菜单行为不变；热键面板行为不变。

- [ ] **Step 7: 提交**

```bash
git add src/windows/main/ItemList.tsx src/windows/main/MainWindow.tsx
git commit -m "feat: add batch copy with checkboxes in the main window

Co-Authored-By: Claude Code <noreply@anthropic.com>"
```

---

### Task 4: 更新产品规格并做全量验证

**Files:**
- Modify: `docs/superpowers/specs/2026-11-29-clipbox-design.md`

**Interfaces:**
- Consumes: 无。
- Produces: 规格与实现一致。

- [ ] **Step 1: 更新 F3 验收要点**

把 F3 行改为包含：「单击选中、双击复制到剪贴板、复选框多选后合并复制（按勾选顺序以换行拼接，仅文本）」等描述。

- [ ] **Step 2: 更新主窗口界面规格**

在「主窗口（/main）」段落增加一条：列表条目左侧常驻复选框；勾选 ≥1 条时列表上方出现「已选 N 条 · 合并复制 · 清空选择」；合并按勾选顺序用单个 `\n` 连接文本条目写入剪贴板，图片条目不可勾选；切换筛选或搜索时清空勾选。

- [ ] **Step 3: 更新 IPC 命令表**

在 `copy_item` 行后增加：

```markdown
| `copy_items` | `{ ids }` | `number` | 按 ids 顺序合并文本条目（`\n` 分隔）写入剪贴板，返回实际合并条数；跳过图片/缺失/空内容 |
```

- [ ] **Step 4: 全量验证**

Run：
- `npm run typecheck`
- `npm test`
- `npm run build`
- （`src-tauri` 下）`cargo test --locked`、`cargo fmt --check`、`cargo check --locked`

Expected: 全部通过。本机需先导入 VS 2022 Build Tools 环境（vcvars64）并把 `%USERPROFILE%\.cargo\bin` 加入 PATH；Windows 实机行为以手工验收和 CI `windows-latest` 为准。

- [ ] **Step 5: 提交**

```bash
git add docs/superpowers/specs/2026-11-29-clipbox-design.md
git commit -m "docs: document batch copy in the main window

Co-Authored-By: Claude Code <noreply@anthropic.com>"
```
