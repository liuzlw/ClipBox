# AGENTS.md

ClipBox：Windows 本地剪贴板历史工具（文本 + 图片），Tauri 2 + React 19，完全离线、无账号、MIT。发布形态为 NSIS x64 安装包。

## 黄金规则

- 目标平台是 **Windows**；macOS 只用于开发。所有 `#[cfg(windows)]` 代码在本地 macOS 上不参与编译，**以 Windows CI 结果为准**。
- 不引入网络请求、遥测、账号或云同步；数据只写 `%APPDATA%\com.clipbox.app`。
- 不要削弱这些安全/一致性机制：敏感内容过滤（隐私格式 + 黑名单 + 暂停）、自有写入抑制、粘贴前焦点校验、彻底清除数据（purge）。
- 产品文案与错误信息用中文；代码标识符、提交信息用英文。
- 保持 serde `camelCase` 契约。`SettingsView` = 扁平 `Settings` + `paused` + `hotkeyConflict`。

## 目录地图

| 路径 | 职责 |
|---|---|
| `src/windows/panel/` | 热键面板（收藏条、最近列表、键盘导航、粘贴） |
| `src/windows/main/` | 主窗口（侧栏、列表、详情弹层、设置页） |
| `src/components/` | Thumb / Toast / ConfirmDialog / ContextMenu |
| `src/hooks/` | useItems（分页/竞态/事件刷新）、useSettings、useTheme、useDebouncedValue |
| `src/lib/` | types（与 Rust serde 对齐）、ipc（命令封装）、format、nav、menu、theme |
| `src-tauri/src/clip/` | 监听、读取、hash、敏感过滤、前景来源识别 |
| `src-tauri/src/db/` | SQLite 连接/迁移/损坏恢复、repo、保留清理 |
| `src-tauri/src/caret.rs` | 面板锚点：Win32 插入符 → 常驻 UIA 工作线程 → None |
| `src-tauri/src/paste.rs` | prepare（校验+hash）→ write、焦点还原、SendInput |
| `src-tauri/src/window_mgr.rs` | 面板异步定位/显示/隐藏、主窗口关闭即隐藏 |
| `src-tauri/src/panel_focus.rs` | VS Code 系列编辑器下不抢焦点的面板显示、低级键盘/鼠标钩子与按键转发 |
| `src-tauri/src/commands.rs` | 全部 IPC 命令（18 个） |
| `docs/superpowers/specs/` | 需求与技术设计（产品契约） |
| `docs/superpowers/plans/` | 实现计划与“实现期间的关键修订”（历史参考，勿全量照抄） |

## 常用命令

```bash
npm install
npm run tauri dev            # 本机开发
npm test                     # 前端单元测试（vitest）
npm run typecheck            # tsc --noEmit
npm run build                # 前端生产构建
cd src-tauri && cargo test --locked
cd src-tauri && cargo fmt --check
cd src-tauri && cargo check
npm run tauri build -- --no-bundle   # 本机 release 编译（不要在本机打 NSIS）
```

Windows 专属代码无法在 macOS 上完整交叉编译（`libsqlite3-sys` 需要 Windows C 工具链）。可以单独把 `caret.rs` / `clip/source.rs` / `clip/sensitive.rs` / `paste.rs` / `panel_focus.rs` 的 `cfg(windows)` 代码放进一个只依赖 `windows = "0.62"` 的临时 crate，用 `cargo check --target x86_64-pc-windows-msvc` 校验；最终以 GitHub Actions `windows-latest` 为准。

## 关键不变量

- **记录管线**：回调入口先取前景应用（再睡 100ms 等剪贴板稳定）；先敏感检查；文本优先，文本为空才读图片；文本同时携带 HTML/RTF 时合计 ≤16MB 一并保存、超限降级纯文本；文本 ≤1MB、图片编码后 PNG ≤ 配置上限且 ≤8192px；入库 hash 带域前缀（`clipbox:text\0` / `clipbox:image\0`，富文本仍按纯文本去重）；自有写入按文本 hash 或三格式 `hash_rich` + 2 秒 TTL 忽略；图片在 DB 锁内先查 `exists` 再落盘/插入，插入失败只清理本次新建文件；清理在单事务内完成并持锁删文件。批量合并文本超过 1MB 时只复制到剪贴板、不写入历史。
- **粘贴**：`prepare` 计算 hash 与校验 → `remember_own_write` → `write`（富文本在同一次剪贴板写入中写纯文本 + HTML + RTF）；只有存在原窗口句柄、目标窗口已在前台或 `SetForegroundWindow` 还原成功且回读前台窗口一致时才 `SendInput`；修饰键按下时拒绝；失败保留剪贴板并通知手动粘贴。macOS 开发环境不自动粘贴。
- **路径**：数据库存相对路径；IPC 返回基于应用数据目录的绝对路径；前端用 `convertFileSrc`；asset scope 仅 `images/**`、`thumbs/**`。
- **设置更新**：`settings_update` 互斥串行；先原子保存；热键先注册新再注销旧，失败回滚磁盘并记录 `hotkeyConflict`；开机自启失败回滚字段；成功清空冲突。
- **窗口**：主窗口关闭 = 隐藏到托盘；单实例重复启动 = 唤出主窗口；面板定位在后台线程取锚点，回主线程 finalize；锚点不可用时在鼠标所在显示器居中，DPI 变化后重设位置；显示后 250ms 内忽略失焦事件。VS Code 系列编辑器由 `panel_focus` 以不可聚焦窗口（Tauri `set_focusable(false)` → `WS_EX_NOACTIVATE`）加低级钩子显示面板，避免失焦关闭 Ctrl+T / Ctrl+P 搜索框；第一次可打印按键才恢复可聚焦并激活面板，隐藏/激活时必须解除钩子。不得绕开 Tauri 直接改 `GWL_EXSTYLE`，因为显示/隐藏时 Tauri 会用自身窗口标志重写扩展样式。
- **清除数据**：写 `purge.flag` 后重启；新进程在打开 DB 前删除 `clipboard.db*`、图片、缩略图、日志、配置（含 `config.json.bak` / `config.json.tmp`）。

## 修改指南

- 新增 IPC 命令：`commands.rs` 实现 → `lib.rs` 的 `generate_handler!` 注册 → `src/lib/ipc.ts` 封装 → `src/lib/types.ts` 对齐 camelCase。
- 新增事件：Rust 用 `app.emit`，前端 `listen`；两端名称/载荷必须一致（`items://changed`、`recording://paused`、`settings://changed`、`panel://shown`、`panel://key`、`nav://settings`、`hotkey://conflict`、`storage://error`）。
- 数据模型迁移：递增 `PRAGMA user_version`，在事务内 `CREATE ... IF NOT EXISTS`；不要破坏已发布数据。
- 前端：复用 Tailwind CSS 变量（`var(--panel)` 等）与现有组件；不要用 `dangerouslySetInnerHTML`；键盘处理要避开 IME 组合输入与按键重复；选中项按 id 维护。
- 测试：纯函数/查询/清理/设置/路径优先写单元测试；Windows 行为（黑名单、自动粘贴、UIA 定位、NSIS）只能实机或 CI 验收。

## 版本与发布

- 版本需同步：`package.json`、`package-lock.json` 根字段、`src-tauri/Cargo.toml`、`Cargo.lock` 的 clipbox 包、`src-tauri/tauri.conf.json`。
- 推送到 `main` 会跑 Windows 构建（不发布）；推送 `vX.Y.Z` 标签会构建 NSIS + `SHA256SUMS.txt` 并创建**草稿** Release。
- 不要移动或强推已发布的标签；新修复用新版本号。

## 已知边界

- UIA 定位是尽力而为：部分应用取不到焦点矩形时会回退屏幕居中。
- 无代码签名、无自动更新；SmartScreen 可能提示。
- macOS 开发环境没有前景来源识别，因此应用黑名单与自动粘贴不生效。
- 安装包在缺少 WebView2 的 Windows 上需要联网下载 bootstrapper；应用运行时完全离线。
