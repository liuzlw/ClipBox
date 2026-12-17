# ClipBox 产品需求与技术设计文档

- 版本：v0.1（草案，待确认）
- 日期：2026-11-29
- 状态：设计已确认，待实现
- 产品名：ClipBox
- 应用标识：`com.clipbox.app`
- 目标平台：Windows 10 1809+ / Windows 11（x64）

---

## 1. 背景与目标

日常工作中，用户频繁在多个应用之间复制粘贴。Windows 自带的剪贴板历史只支持 25 条、不能收藏、不能按来源筛选，且需要联网登录才能跨设备。ClipBox 提供一个**纯本地、免登录、无网络请求**的剪贴板历史工具：常驻托盘，自动记录复制的文本和图片，按全局热键唤出面板，键盘选中后直接粘贴回原窗口。

### 1.1 目标

- 复制过的内容随时可找回，文本和图片都支持。
- 从按热键到完成粘贴不超过 3 次键盘操作。
- 数据只存在本机，用户对保留策略和敏感内容有完全控制权。
- 公开发布、免费下载，安装与卸载过程干净。

### 1.2 非目标（V1 不做）

云同步 / 多设备、账号体系、富文本（HTML/RTF）与文件类型、OCR、数据库加密、自动更新、多语言界面、macOS/Linux 正式发布、插件或扩展 API。

---

## 2. 目标用户与场景

**用户画像**：开发者、办公人员、设计/运营等经常在浏览器、聊天工具、编辑器、终端之间搬运内容的 Windows 用户。

| 场景 | 用户动作 | ClipBox 响应 |
|---|---|---|
| 找回前几次复制的内容 | 按热键，↑↓ 浏览 | 面板按时间倒序展示，可直接粘贴 |
| 连续截了好几张图 | 按热键，切到「图片」筛选 | 缩略图列表，大图预览后粘贴 |
| 常用片段反复使用 | 右键「收藏」 | 固定在列表顶部，不受清理影响 |
| 按来源找内容 | 打开主窗口，点左侧应用名 | 只显示该应用复制的内容 |
| 在密码管理器里复制密码 | 正常复制 | 命中黑名单，不写入历史 |

---

## 3. 功能范围

### 3.1 功能清单

| 编号 | 功能 | 验收要点 |
|---|---|---|
| F1 | 自动记录 | 监听系统剪贴板；有文本记文本（若剪贴板同时提供 HTML/RTF，规范化后合计 ≤16 MiB 时一并保存，超出只保留纯文本），无文本时读图片；相同内容去重并更新时间；记录来源应用与时间 |
| F2 | 热键面板 | `Ctrl+Shift+V` 在锚点附近弹出（取不到时鼠标所在屏幕居中）；单击条目或 `Enter` 使用、`↑↓` 选择、`Ctrl+Enter` 仅复制、`Ctrl+D` 收藏、`Ctrl+P` 置顶、`Delete` 删除、`Esc` 关闭；失焦自动隐藏；自动聚焦搜索框。在 VS Code 系列编辑器中以不抢焦点方式打开，避免关闭其 Ctrl+T / Ctrl+P 搜索框 |
| F3 | 主窗口 | 两栏布局：左侧「全部 / 文本 / 图片 / 收藏 / 来源应用」，右侧历史列表；单击选中、双击复制到剪贴板、复选框多选后合并复制（按勾选顺序以换行拼接，仅文本）、行尾置顶按钮与右键菜单；支持分页/无限滚动 |
| F4 | 搜索 | 面板与主窗口共用；对文本内容 `LIKE` 即时过滤（150ms 去抖）；图片可通过来源应用与时间筛选 |
| F5 | 收藏置顶 | 收藏项固定在列表顶部，永不自动清理；面板顶部单独展示「收藏」区。另提供独立的「置顶」状态：可同时置顶多项，置顶项排在收藏项之后、普通项之前，仍参与自动清理 |
| F6 | 删除 / 清空 | 单条删除立即生效；清空全部需二次确认；同步删除图片文件 |
| F7 | 敏感保护 | ① 尊重 Windows 剪贴板隐私格式；② 应用黑名单；③ 托盘一键「暂停记录」 |
| F8 | 自动清理 | 启动时与插入后（60s 节流）清理超出条数/天数的非收藏条目（置顶项不豁免），并删除对应图片文件 |
| F9 | 托盘 | 左键单击打开主窗口；右键菜单：打开面板、暂停记录（可勾选）、设置、退出 |
| F10 | 开机自启 | 设置开关，默认关闭；开机后静默驻留托盘，不弹窗 |
| F11 | 设置页 | 热键、自动粘贴、保留条数、保留天数、图片上限、黑名单、开机自启、主题、清除全部数据 |
| F12 | 自动粘贴 | 选中后置入剪贴板、隐藏面板、还原焦点并模拟 `Ctrl+V`；富文本条目写回时同时设置纯文本 + HTML + RTF；失败时保留剪贴板并通知用户手动粘贴 |
| F13 | 单实例 | 重复启动只唤出已有主窗口 |
| F14 | 详情预览 | 文本看全文（可滚动），图片看原图；支持从详情复制 |

### 3.2 默认设置

| 设置项 | 默认值 | 说明 |
|---|---|---|
| 全局热键 | `Ctrl+Shift+V` | 可自定义；注册失败时明确提示 |
| 自动粘贴 | 开 | 关闭后选中只复制到剪贴板 |
| 最大保留条数 | 500 | 范围 100–5000 |
| 最大保留天数 | 30 | 范围 1–365；0 表示不限 |
| 单图最大体积 | 10 MB | 按编码后 PNG 的实际落盘体积计算，超出跳过记录 |
| 开机自启 | 关 | 静默启动到托盘 |
| 主题 | 跟随系统 | 跟随系统 / 浅色 / 深色 |
| 应用黑名单 | 1Password.exe、Bitwarden.exe、KeePass.exe、KeePassXC.exe、LastPass.exe | 按进程名匹配，保存时统一转小写 |
| 暂停记录 | 关 | 仅运行时状态，重启后恢复记录 |

### 3.3 界面规格

**热键面板（/panel）**
- 尺寸 440×420，最大高度为屏幕工作区的 60%；无边框、置顶、不占任务栏。
- 优先出现在当前文本插入符 / 聚焦输入框附近：距插入符/控件底边 8px（按 DPI 缩放）下方显示；下方空间不足时翻转到上方且不遮挡当前文本行；水平/垂直方向夹取在工作区内。取不到插入符或焦点控件矩形异常（覆盖超过工作区 3/4）时，回退到鼠标所在显示器工作区居中。
- 当唤起面板的应用是 VS Code 系列编辑器（`Code.exe`、`Code - Insiders.exe`、`Cursor.exe`、`VSCodium.exe`、`Windsurf.exe`、`Trae.exe`）时，面板以不抢占焦点方式显示：编辑器保持激活，`Ctrl+T` / `Ctrl+P` 等搜索框不会因失焦关闭。此模式下由低级键盘/鼠标钩子处理面板所需按键：`↑↓`、`Enter`、`Ctrl+Enter`、`Ctrl+D`、`Ctrl+P`、`Delete`、`Esc` 及鼠标点击直接生效；第一次输入可打印字符时面板才接管焦点并激活搜索框。点击面板外或按 Alt/Win（未用于热键时）会关闭面板。其他应用保持普通的聚焦面板行为。
- 结构：搜索框 → 收藏区（横向两张卡片）→ 最近列表（置顶项排在前面）→ 底部快捷键提示。
- 每条显示：类型色块/缩略图、单行内容摘要、来源应用、相对时间；收藏显示星标，置顶显示图钉。
- 单击收藏卡片或最近列表中的条目即直接使用：写入剪贴板、隐藏面板，并按「自动粘贴」设置还原焦点后模拟 `Ctrl+V`（关闭自动粘贴时只写剪贴板）。
- 面板底部「置顶 / 收藏 / 删除」按钮作用于键盘选中项（`↑↓` 选择）；鼠标单击条目即使用并收起面板，不再用于选中。
- 图片条目显示缩略图；文本条目显示首行摘要。
- 空状态：没有记录时显示「复制任意文字或图片后，会出现在这里」。

**主窗口（/main）**
- 默认 900×620，最小 720×480；标准窗口边框，可最大化，占任务栏。
- 左侧 180px 侧栏：全部、文本、图片、收藏，下方为来源应用列表（动态，最多显示 10 个，超出折叠）。
- 右侧列表：缩略图 + 两行摘要 + 来源 + 时间 + 收藏星标 + 行尾置顶按钮；列表分页，每页 100 条；双击条目复制到剪贴板（不模拟粘贴），窗口内提示「已复制」；右键菜单提供置顶、收藏、复制、详情、删除。
- 列表条目左侧常驻复选框；勾选 ≥1 条时列表上方出现「已选 N 条 · 合并复制 · 清空选择」。合并按勾选顺序用单个 `\n` 连接文本条目写入剪贴板，图片条目不可勾选；合并结果会作为一条来源为 ClipBox 的新记录出现在历史中；切换分类、来源或搜索词时清空勾选。
- 顶部：搜索框、清空历史按钮、设置入口。
- 详情：点击条目右侧「查看」或右键「详情」打开弹层，展示全文或原图及元数据（类型、尺寸、来源、时间）。
- 设置：主窗口内独立页面，返回按钮回到历史列表。

**托盘**
- 图标：简洁的「剪贴板 + 方框」占位图标。
- 左键单击：显示主窗口并聚焦。
- 右键菜单：打开面板、暂停记录（勾选态）、设置、退出。
- 暂停时托盘提示变为「ClipBox（已暂停记录）」，右键菜单中的「暂停记录」保持勾选状态（V1 不叠加图标角标）。

**快捷键**

| 位置 | 快捷键 | 行为 |
|---|---|---|
| 全局 | `Ctrl+Shift+V` | 显示/隐藏热键面板 |
| 面板 | `↑` / `↓` | 移动选中项 |
| 面板 | `Enter` | 置入剪贴板并按设置自动粘贴 |
| 面板 | `Ctrl+Enter` | 仅复制到剪贴板，关闭面板 |
| 面板 | `Ctrl+D` | 收藏 / 取消收藏 |
| 面板 | `Ctrl+P` | 置顶 / 取消置顶 |
| 面板 | `Delete` | 删除选中项 |
| 面板 | `Esc` | 关闭面板 |
| 面板 | 直接输入 | 过滤搜索 |
| 主窗口 | `Delete` | 删除选中项 |
| 主窗口 | `Ctrl+F` | 聚焦搜索框 |
| 主窗口 | `Ctrl+,` | 打开设置 |

---

## 4. 技术架构

### 4.1 技术栈

| 层 | 选型 |
|---|---|
| 桌面框架 | Tauri 2 |
| 后端（本机服务层） | Rust（stable，edition 2021） |
| 前端 | React 19 + TypeScript + Vite |
| 样式 | Tailwind CSS + CSS 变量（浅色/深色） |
| 状态 | React 内置状态 + 自定义 hooks |
| 图标 | lucide-react |
| 数据库 | SQLite（`rusqlite`，bundled） |
| 构建 | npm + Cargo；Windows 由 GitHub Actions 构建 |

Rust 关键依赖：`tauri 2`、`rusqlite`、`arboard`（读写文本/图片）、`clipboard-master`（剪贴板变化监听）、`image`（缩略图）、`sha2`、`windows`（Win32：前景窗口、剪贴板隐私格式、焦点还原、`SendInput` 模拟按键）、`serde`、`tauri-plugin-global-shortcut`、`tauri-plugin-autostart`、`tauri-plugin-single-instance`、`tauri-plugin-notification`。macOS 开发环境的模拟粘贴使用系统 `osascript`。配置文件用 `serde_json` 直接读写。

### 4.2 架构图

```
┌──────────────── React 前端（两个窗口，同一份 SPA）────────────────┐
│  热键面板 /panel            主窗口 /main（历史 + 设置）           │
│  React 状态 · IPC 封装 · 键盘导航 · 事件订阅                      │
└───────────────────────────┬──────────────────────────────────────┘
                    Tauri IPC / 事件
┌───────────────────────────┴──────────────────────────────────────┐
│                        Rust 后端（常驻）                          │
│  clip      剪贴板监听、读取、敏感过滤、来源应用识别               │
│  db        SQLite、迁移、去重、查询、清理                         │
│  commands  IPC 边界：查询/收藏/删除/粘贴读写/设置                 │
│  hotkey    全局热键 → 定位并弹出面板                              │
│  tray      托盘图标与菜单                                         │
│  paste     SendInput 模拟 Ctrl+V、焦点还原、失败回退             │
│  windows   窗口定位（鼠标所在屏幕居中）、显示/隐藏/失焦           │
└──────────────────────────────────────────────────────────────────┘
                本地磁盘：SQLite + 图片文件，无任何网络请求
```

### 4.3 目录结构

```
ClipBox/
├─ src/                          # React 前端
│  ├─ windows/panel/             # 热键面板
│  ├─ windows/main/              # 主窗口（历史 + 设置）
│  ├─ components/                # ItemRow、ImagePreview、SearchBar、ConfirmDialog 等
│  ├─ hooks/                     # useItems、useKeyboardNav、useSettings、useTheme
│  ├─ lib/                       # ipc.ts、types.ts、format.ts
│  ├─ styles/
│  ├─ App.tsx
│  └─ main.tsx
├─ src-tauri/
│  ├─ src/
│  │  ├─ lib.rs / main.rs        # 应用入口、插件注册、window 路由
│  │  ├─ commands/               # Tauri command 边界
│  │  ├─ clip/                   # watcher、reader、sensitive、source
│  │  ├─ db/                     # connection、migrations、repo、cleanup
│  │  ├─ hotkey.rs
│  │  ├─ tray.rs
│  │  ├─ windows.rs
│  │  ├─ paste.rs
│  │  ├─ settings.rs
│  │  └─ notify.rs
│  ├─ icons/
│  ├─ tauri.conf.json
│  └─ Cargo.toml
├─ .github/workflows/build-windows.yml
├─ docs/superpowers/specs/
├─ package.json
└─ README.md
```

### 4.4 模块职责

**后端**

| 模块 | 职责 | 依赖 |
|---|---|---|
| `clip::watcher` | 订阅剪贴板变化；100ms 去抖；触发读取 | `clipboard-master` |
| `clip::reader` | 判断文本/图片并读取内容；生成 hash；图片落盘与缩略图 | `arboard`、`image`、`sha2` |
| `clip::sensitive` | 检查隐私格式、暂停状态、应用黑名单 | `windows` |
| `clip::source` | 取前景窗口进程名与标题，映射友好名称 | `windows` |
| `db` | 连接（单连接 + Mutex）、迁移、CRUD、去重 upsert、分页查询、清理 | `rusqlite` |
| `commands` | 所有 IPC 命令与事件广播；参数校验与错误映射 | 上述模块 |
| `hotkey` | 注册/重注册全局热键；冲突通知 | `tauri-plugin-global-shortcut` |
| `tray` | 托盘图标、菜单、暂停状态展示 | Tauri tray API |
| `windows` | 面板定位与显示、主窗口显示、失焦隐藏 | Tauri window API |
| `panel_focus` | VS Code 系列编辑器下不抢焦点的面板显示、低级键盘/鼠标钩子与按键转发 | `windows`（SetWindowsHookEx、SetWindowLongPtr） |
| `paste` | 写剪贴板、忽略回环、还原焦点、模拟 Ctrl+V | `arboard`、`windows`（SendInput） |
| `settings` | config.json 读写、默认值合并与校验 | `serde_json` |
| `notify` | 粘贴失败、热键冲突、存储失败的通知（限频） | `tauri-plugin-notification` |

**前端**

| 模块 | 职责 |
|---|---|
| `lib/ipc.ts` | 封装 `invoke`，统一错误处理与类型 |
| `lib/types.ts` | 与 Rust serde 结构对应的 TS 类型 |
| `hooks/useItems` | 列表加载、搜索去抖、事件订阅刷新 |
| `hooks/useKeyboardNav` | 面板键盘导航与快捷键 |
| `hooks/useSettings` | 读取/更新设置 |
| `hooks/useTheme` | 跟随系统/手动主题 |
| `windows/panel` | 面板布局、收藏区、列表、空状态 |
| `windows/main` | 侧栏、列表、分页、详情弹层、设置页 |

---

## 5. 数据模型

### 5.1 SQLite 表

```sql
PRAGMA user_version = 3;

CREATE TABLE item (
  id           INTEGER PRIMARY KEY AUTOINCREMENT,
  kind         TEXT NOT NULL CHECK (kind IN ('text','image')),
  content      TEXT,                    -- 文本内容（kind=text）
  image_path   TEXT,                    -- images/{hash}.png（kind=image，相对应用数据目录）
  thumb_path   TEXT,                    -- thumbs/{hash}.png
  hash         TEXT NOT NULL UNIQUE,    -- sha256(文本 UTF-8 / 图片原始字节)
  source_app   TEXT,                    -- 进程名，如 chrome.exe
  source_title TEXT,                    -- 窗口标题
  width        INTEGER,
  height       INTEGER,
  size_bytes   INTEGER,
  pinned       INTEGER NOT NULL DEFAULT 0,
  topped       INTEGER NOT NULL DEFAULT 0,
  created_at   INTEGER NOT NULL,        -- 首次复制时间，Unix ms
  updated_at   INTEGER NOT NULL,        -- 最近一次复制时间，Unix ms
  html         BLOB,                    -- CF_HTML 原始规范化字节（v2）
  rtf          BLOB                     -- RTF 原始规范字节（v2）
);

CREATE INDEX idx_item_order  ON item(pinned DESC, topped DESC, updated_at DESC);
CREATE INDEX idx_item_kind   ON item(kind);
CREATE INDEX idx_item_source ON item(source_app);
```

### 5.2 存储规则

- **去重**：以 `hash` 唯一。重复复制执行 `INSERT ... ON CONFLICT(hash) DO UPDATE`，只更新 `updated_at`、`source_app`、`source_title`、`size_bytes` 与富格式列，保留 `pinned` 与 `topped`。
  - 文本 hash：`sha256("clipbox:text\0" + 文本 UTF-8 字节)`。
  - 图片 hash：`sha256("clipbox:image\0" + 宽 LE + 高 LE + RGBA 原始像素)`，使同一截图从不同来源、不同编码复制时仍能去重；域前缀保证文本与图片的 hash 永不互相碰撞。
- **排序**：`pinned DESC, topped DESC, updated_at DESC, id DESC`。收藏（`pinned`）与置顶（`topped`）相互独立，均可多项；面板收藏区取 `pinned=1` 最近 10 条，最近列表排除已展示的收藏项（前端按 id 去重，置顶项位于最近列表前部）。
- **文本截断**：列表接口只返回前 200 个字符的 `preview`；全文通过 `get_item` 获取。
- **图片**：原图 `images/{hash}.png`，缩略图 `thumbs/{hash}.png`（最长边 256px，保持宽高比，保留透明通道）。数据库只存相对路径、宽高、字节数；IPC 返回基于应用数据目录的绝对路径，前端用 `convertFileSrc` 转换为 `asset:` 资源地址。删除条目时同步删除两个文件；清空时删除目录内容。
- **搜索**：`content LIKE '%' || ?1 || '%'`，`COLLATE NOCASE`。500 条规模下无需 FTS。
- **迁移**：启动时读取 `PRAGMA user_version`，按版本顺序执行迁移脚本（v1→v2 增加 `html`/`rtf`，v2→v3 增加 `topped` 并重建排序索引）。
- **并发**：后端只维护一个 `Connection`，用 `Mutex` 串行化访问。

### 5.3 配置（config.json）

```json
{
  "hotkey": "Ctrl+Shift+V",
  "autoPaste": true,
  "maxItems": 500,
  "maxDays": 30,
  "maxImageMb": 10,
  "autostart": false,
  "theme": "system",
  "blacklist": ["1password.exe", "bitwarden.exe", "keepass.exe", "keepassxc.exe", "lastpass.exe"]
}
```

`paused` 为运行时状态，不持久化（重启后恢复记录）。配置读取时与内置默认值深合并，缺失字段自动补齐。

### 5.4 数据目录

- Windows：`%APPDATA%\com.clipbox.app\`
  - `clipboard.db`
  - `images\`、`thumbs\`
  - `config.json`
  - `logs\clipbox.log`（单文件，超过 2MB 轮转为 `.1`）
- macOS（仅开发）：`~/Library/Application Support/com.clipbox.app/`

---

## 6. IPC 接口

### 6.1 命令

| 命令 | 参数 | 返回 | 说明 |
|---|---|---|---|
| `list_items` | `{ query?, kind?: "text"\|"image", source?, pinnedOnly?, offset, limit }` | `{ items: ItemPreview[], total }` | 列表查询；`ItemPreview` 含 `preview` |
| `get_item` | `{ id }` | `ItemDetail \| null` | 全文/原图路径与元数据；条目不存在时为 `null` |
| `toggle_pin` | `{ id }` | `bool` | 收藏/取消，返回新状态 |
| `toggle_top` | `{ id }` | `bool` | 置顶/取消置顶，返回新状态 |
| `delete_item` | `{ id }` | `void` | 删除并清理文件 |
| `clear_all` | `{}` | `void` | 清空全部（保留设置） |
| `copy_item` | `{ id }` | `void` | 只写剪贴板，不关闭面板、不粘贴 |
| `copy_items` | `{ ids }` | `number` | 按 ids 顺序合并文本条目（`\n` 分隔）写入剪贴板并记录为一条 ClipBox 来源的新条目，返回实际合并条数；跳过图片/缺失/空内容 |
| `paste_item` | `{ id, autoPaste }` | `{ pasted: bool, reason: string \| null }` | 写剪贴板、隐藏面板、尝试自动粘贴 |
| `get_settings` | `{}` | `SettingsView` | 扁平设置 + `paused` + `hotkeyConflict` |
| `update_settings` | `{ patch }` | `SettingsView` | 校验后保存并应用；热键不可用时返回错误并回滚 |
| `get_sources` | `{}` | `{ source: string, count: number }[]` | 来源应用统计 |
| `get_stats` | `{}` | `{ total, textCount, imageCount, pinnedCount, diskBytes }` | 设置页展示；`diskBytes` 为数据库 + 图片文件总占用 |
| `set_paused` | `{ paused }` | `bool` | 暂停/恢复记录 |
| `show_main_window` | `{}` | `void` | 托盘/设置入口使用 |
| `hide_panel` | `{}` | `void` | 前端 Esc/失焦时调用 |
| `clear_all_data` | `{}` | `void` | 删除数据库、图片、配置并重启应用；二次确认在前端 |
| `open_logs_dir` | `{}` | `void` | 设置页「打开日志目录」 |

`SettingsView` 是 `Settings` 的扁平字段（camelCase）加上 `paused: bool` 与 `hotkeyConflict: string | null`。后者用于把启动时热键注册失败的状态持久化给设置页展示；成功修改热键后清空。

### 6.2 事件

| 事件 | 载荷 | 触发时机 |
|---|---|---|
| `items://changed` | `{ reason: "insert" \| "delete" \| "pin" \| "top" \| "clear" }` | 列表数据变化后广播，两个窗口都订阅 |
| `recording://paused` | `{ paused: bool }` | 暂停状态变化 |
| `settings://changed` | `SettingsView` | 设置保存后广播，其他窗口同步 |
| `panel://shown` | `null` | 面板每次显示时通知前端重置搜索与选中项 |
| `panel://key` | `{ key: string, ctrlKey: bool, metaKey: bool, repeat: bool }` | 不抢焦点模式下把面板导航/操作键转发为前端键盘事件 |
| `nav://settings` | `null` | 托盘菜单要求主窗口打开设置页 |
| `hotkey://conflict` | `{ accelerator: string }` | 热键注册失败 |
| `storage://error` | `{ message }` | 磁盘写入失败等（前端可提示） |

### 6.3 类型定义（两端保持一致）

```ts
type ItemPreview = {
  id: number;
  kind: "text" | "image";
  preview: string;          // 文本前 200 字；图片为来源应用名
  thumbPath: string | null; // 基于应用数据目录的绝对路径，前端 convertFileSrc 后展示
  sourceApp: string | null;
  sourceTitle: string | null;
  width: number | null;
  height: number | null;
  sizeBytes: number | null;
  pinned: boolean;
  topped: boolean;
  createdAt: number;
  updatedAt: number;
};

type ItemDetail = ItemPreview & {
  content: string | null;
  imagePath: string | null;
};
```

图片展示：前端通过 Tauri `convertFileSrc` 把应用数据目录内的相对路径转为本地资源 URL；CSP 仅放行 `asset:` 协议。

---

## 7. 关键流程

### 7.1 记录流程

1. 收到剪贴板变化事件，100ms 去抖（连续复制只处理最后一次）。
2. 若「暂停记录」开启，直接返回。
3. 检查 Windows 隐私格式，命中则返回：
   - `ExcludeClipboardContentFromMonitorProcessing`
   - `CanIncludeInClipboardHistory`（值为 0）
   - `Clipboard Viewer Ignore`
4. 获取前景窗口进程名（小写）与窗口标题；进程名命中黑名单则返回。
5. 读取内容：先读文本，非空则记文本；文本为空时尝试读取图片。
6. 计算 hash；若 hash 在「忽略一次」集合中（自身写入剪贴板导致的变化），移除并返回。
7. 图片：先编码为 PNG，按编码后体积检查上限，超出则跳过；原图写盘并生成缩略图。
8. 数据库 upsert；更新内存中的节流清理计时器（60s 后执行一次清理）。
9. 广播 `items://changed`。

去抖与读取均为异步执行，不阻塞 UI 与主线程命令。

### 7.2 热键面板流程

1. 全局热键触发。
2. 若面板已显示，则隐藏（切换）。
3. 记录当前前景窗口句柄，用于粘贴后还原。
4. 在后台线程获取文本插入符位置（Win32 `GetGUIThreadInfo` + `ClientToScreen`）；取不到时用 UI Automation 取焦点控件矩形（单一常驻 MTA 工作线程，300ms 超时）；仍失败则回退鼠标位置。以锚点（插入符/控件底边）所在显示器的工作区定位：默认在锚点下方 8px（DPI 缩放），空间不足翻转到上方且不遮挡文本行；异常大的控件矩形回退居中。随后显示、置顶并聚焦搜索框；若前台是 VS Code 系列编辑器，则改为不抢焦点显示并启用低级键盘/鼠标钩子，直到用户开始输入文字才聚焦搜索框。
5. 前端加载最近 100 条与最多 10 条收藏，重置选中项。
6. 面板失焦、按 `Esc`、完成粘贴时隐藏。

### 7.3 粘贴流程

1. 前端调用 `paste_item`。
2. 后端读取条目：文本写入剪贴板，图片以 PNG 写入剪贴板。
3. 在写入剪贴板**之前**计算内容 hash 并加入「忽略一次」集合（2 秒 TTL），避免监听线程在写入与登记之间抢先记录自身写入。
4. 写入剪贴板；隐藏面板；若记住的原窗口仍存在，调用 `SetForegroundWindow` 还原焦点。
5. 等待约 120ms。
6. `autoPaste=true` 且已知原窗口句柄时：校验还原是否成功且当前前台窗口仍是原窗口，随后用 Win32 `SendInput` 发送 `Ctrl+V`。以下情况一律不注入按键，返回 `{ pasted: false, reason }` 并系统通知「内容已复制，请手动按 Ctrl+V」：
   - 无法确认原窗口（句柄为 0，例如 macOS 开发环境）；
   - `SetForegroundWindow` 失败或前台窗口已变化；
   - 用户仍按着修饰键（Shift/Ctrl/Alt/Win），按键被安全软件拦截（SendInput 未能插入 4 个事件）。
   macOS 开发环境不执行自动粘贴，只完成复制。
7. `autoPaste=false` 时只写剪贴板并关闭面板，返回 `{ pasted: true }`（视为成功）。

主窗口的「双击」只调用 `copy_item`：写剪贴板并在窗口内提示「已复制」，不隐藏主窗口、不模拟按键。自动粘贴仅发生在热键面板流程。

### 7.4 搜索与筛选流程

1. 输入变化后 150ms 去抖。
2. 后端 `list_items` 组合条件：`query`（LIKE）、`kind`、`source`、`pinnedOnly`。
3. 主窗口分页：首次 100 条，滚动到底部加载下一页；搜索条件变化时重置分页。
4. 来源列表由 `get_sources` 提供，按条目数倒序，最多展示 10 个。

### 7.5 清理流程

- 触发：应用启动完成后一次；之后每次插入后检查，距上次清理满 60s 才执行。
- 规则（仅对 `pinned=0`）：
  1. 删除 `updated_at` 早于「当前时间 − maxDays 天」的条目（`maxDays=0` 时跳过）。
  2. 按 `updated_at DESC` 排序，保留前 `maxItems` 条，其余删除。
- 删除时同步删除图片与缩略图文件。
- 清理完成后若有删除，广播 `items://changed`。

### 7.6 设置变更流程

- 热键：校验格式与冲突 → 注销旧热键 → 注册新热键；失败则保留旧值并广播 `hotkey://conflict`。
- 开机自启：调用 `tauri-plugin-autostart` 的 enable/disable；开机启动参数带 `--silent`，不显示窗口。
- 保留策略：保存后立即触发一次清理。
- 主题：前端 `useTheme` 监听设置与系统 `prefers-color-scheme`，切换 CSS 变量。
- 黑名单：去除空白、转小写、去重后保存。

### 7.7 启动流程

1. 单实例插件检查；已有实例则唤出主窗口并退出。
2. 初始化日志与数据目录。
3. 打开/迁移数据库。
4. 读取配置（缺失字段补默认值）。
5. 应用主题、注册热键、创建托盘、启动剪贴板监听、执行一次清理。
6. 若参数含 `--silent`（开机自启时由 autostart 插件传入），不显示窗口；否则（用户手动启动）总是显示主窗口。

---

## 8. 异常处理

| 情况 | 处理 |
|---|---|
| 剪贴板被占用 / 读取失败 | 重试 3 次（间隔 50ms），仍失败则跳过并写日志 |
| 图片超过上限或解码失败 | 跳过该条，写日志，不影响其他记录 |
| 自动粘贴失败 | 内容保留在剪贴板，系统通知提示手动粘贴，返回 `pasted=false` |
| 热键注册冲突 | 系统通知 + 设置页高亮，提示重新绑定；记录功能不受影响 |
| 数据库损坏（SQLite 报告 corrupt / not a database） | 将原库重命名为 `clipboard.db.bak`（已存在则加时间戳），清理 WAL/SHM 后重建空库并通知数据已重置；其他打开错误（占用、权限、磁盘满等）原样上报，不删除数据 |
| 磁盘写入失败 | 跳过该条，写日志；同类错误 60s 内最多通知一次 |
| 图片文件缺失 | 列表仍展示条目，缩略图位置显示占位图；详情提示文件已丢失 |
| 收藏数量过多 | 收藏永不自动清理；设置页展示收藏数量与磁盘占用 |
| 多显示器 / 高 DPI | 按插入符/焦点控件或鼠标所在显示器的工作区定位与缩放；面板尺寸按目标显示器 DPI 归一化，间距按 DPI 缩放；坐标使用物理像素 |
| 数据库并发 | 单连接 + `Mutex`，命令串行 |
| 恶意/超大文本 | 单条文本超过 1MB 不记录（可在日志中体现），避免数据库膨胀 |

> 富文本限制：HTML/RTF 规范化后合计超过 16 MiB 时只保留纯文本。聊天框大多只读取纯文本，图片不保证出现；Word/WPS 等读取 RTF 的目标可恢复排版与内嵌图片。

---

## 9. 非功能指标

| 指标 | 目标 |
|---|---|
| 冷启动到托盘可用 | ≤ 1.5s |
| 空闲内存占用 | ≤ 120MB |
| 复制到历史可见 | ≤ 300ms |
| 搜索响应 | ≤ 50ms（500 条规模） |
| 安装包体积 | ≤ 15MB（不含 WebView2，Windows 11 通常已内置） |
| 网络 | 零网络请求 |
| 隐私 | 数据仅存本机；不上传、不统计、不登录 |

### 9.1 安全要求

- CSP 禁止外部脚本、外部字体与远程图片；仅允许 `asset:`、`http://asset.localhost`（Windows 资源协议）与 `ipc:`。
- 所有用户内容经 React 转义渲染，禁止 `dangerouslySetInnerHTML`。
- 图片解码与 PNG 编码在 Rust 侧完成，按编码后 PNG 体积限制单图大小，并限制最大像素（8192×8192）。
- 不启用 Tauri 的远程访问能力；仅暴露本文件列出的命令。

---

## 10. 测试与验收

### 10.1 自动化测试

**Rust 单元测试**

- 去重 upsert：相同 hash 更新 `updated_at` 并保留 `pinned`。
- 清理规则：条数上限、天数上限、收藏豁免、`maxDays=0` 不限。
- 敏感判断：黑名单大小写不敏感、隐私格式命中、暂停状态。
- 搜索与筛选：文本 LIKE、类型筛选、来源筛选、分页。
- 预览截断：200 字边界（含中英文与 emoji）。
- 文件路径：hash → images/thumbs 路径映射；删除条目清理文件。

**前端单测（vitest）**

- 时间格式化（刚刚 / n 分钟前 / 日期）。
- 键盘导航（上下移动、边界回绕、Enter/Ctrl+Enter 分派）。
- 搜索去抖逻辑。
- 设置校验（条数、天数范围，黑名单规范化）。

### 10.2 手动验收清单（Windows）

1. 复制文本、图片，面板与主窗口均可见。
2. 重复复制同内容不产生重复条目，且更新时间并排到最前。
3. 热键在任意应用前台时都能唤出面板；再按一次隐藏。
4. 自动粘贴可用：记事本、浏览器输入框、终端。
5. 关闭自动粘贴后，选中只复制。
6. 收藏项固定在顶部，清理后仍存在。
7. 黑名单应用复制的内容不记录。
8. 暂停记录后不新增条目，恢复后正常。
9. 超过条数/天数的非收藏条目被清理，图片文件被删除。
10. 开机自启静默驻留托盘。
11. 多显示器下在鼠标所在屏幕居中；高 DPI 不模糊。
12. 深浅色主题正确切换。
13. 托盘左键/右键菜单行为正确。
14. 重复启动不产生第二个实例。
15. 卸载后程序与快捷方式移除；重新安装数据仍在；设置页「清除全部数据」可彻底清除。

### 10.3 CI

`.github/workflows/build-windows.yml`：

- 触发：`push` 到主分支、`pull_request`、`v*` tag。
- 步骤：安装 Node 与 Rust → `npm ci` → 类型检查/前端单测 → `cargo test` → `npm run tauri build` → 上传 NSIS 安装包。
- tag 构建时创建 GitHub Release 并附带安装包与校验和。

### 10.4 开发环境验证

- macOS 上 `npm run tauri dev` 可验证：面板/主窗口布局、剪贴板文本与图片记录、搜索、收藏、删除、主题、托盘菜单。
- Windows 独有部分（黑名单进程识别、隐私格式、自动粘贴、开机自启、安装包）在 CI 与 Windows 实机验收。

---

## 11. 发布

- **安装包**：NSIS，x64，按用户安装（`perMachine=false`），无需管理员权限；内置 WebView2 bootstrapper（`downloadBootstrapper`）。
- **应用标识**：`com.clipbox.app`；产品名 `ClipBox`；版本从 `0.1.0` 起。
- **卸载**：删除程序文件与快捷方式；应用数据默认保留；「清除全部数据」由设置页提供。
- **签名**：V1 不做代码签名，SmartScreen 可能提示；README 说明来源与校验和。
- **文档**：README 包含功能、截图、快捷键、安装说明、隐私声明（不联网、数据在本机、数据目录位置）。
- **图标**：简洁的剪贴板 + 方框图标，托盘使用单色版本，后续可替换。

---

## 12. 交付物

1. 可运行的 Tauri 项目（前端 + 后端），`npm run tauri dev` 可在 macOS 启动。
2. Rust 单元测试与前端单测通过。
3. `.github/workflows/build-windows.yml` 可产出 NSIS 安装包。
4. README（功能、使用、开发、发布说明）。
5. 本设计文档。

---

## 13. 风险与后续

| 风险 | 影响 | 应对 |
|---|---|---|
| `clipboard-master` 或 Tauri 剪贴板监听在 Windows 上不稳定 | 漏记或重复记录 | 保留 300ms 轮询 + 剪贴板序列号比较的降级方案；启动时可切换 |
| 自动粘贴被安全软件拦截 | 粘贴失败 | 默认提供开关；失败时明确回退为手动粘贴并通知 |
| 全局热键与其他软件冲突 | 无法唤出面板 | 设置页可改键；冲突时提示具体热键 |
| 图片历史导致磁盘增长 | 占用空间 | 单图上限、条数/天数上限、设置页展示占用、清空入口 |
| 无代码签名触发 SmartScreen | 用户信任成本 | README 说明；后续购买证书 |

**后续版本候选**：自动更新、中英双语、富文本与文件类型、按应用设置、数据库加密、跨设备同步（需另行设计后端服务）。
