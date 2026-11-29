# ClipBox 实现计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 在 Windows 上交付 ClipBox——纯本地、文本+图片的剪贴板历史工具（Tauri 2 + React），可产出 NSIS 安装包。

**Architecture:** Tauri 2 双层结构：React 渲染两个窗口（热键面板 `/panel`、主窗口 `/main`，同一 SPA 按 window label 分流）；Rust 作为常驻后端，负责剪贴板监听、SQLite 存储、全局热键、托盘、自动粘贴。数据全部落在本机 `%APPDATA%\com.clipbox.app`。

**Tech Stack:** Tauri 2.13、Rust stable（edition 2024）、React 19、TypeScript、Vite 8、Tailwind CSS 4、lucide-react、rusqlite 0.43（bundled）、arboard 3.7、clipboard-master 4.1、image 0.25、sha2 0.10、windows 0.62、vitest。

**规格来源:** `docs/superpowers/specs/2026-11-29-clipbox-design.md`

**实现澄清（已同步进规格）:**
- 手动启动总是显示主窗口；只有开机自启传入 `--silent` 时静默驻留托盘。
- 配置用 `serde_json` 直接读写 `config.json`，不引入 `tauri-plugin-store`。
- 自动粘贴用 Win32 `SendInput`（Windows）/ `osascript`（macOS 开发），不引入 `enigo`。

---

## 文件结构总览

| 路径 | 职责 |
|---|---|
| `package.json` | 前端脚本与依赖 |
| `vite.config.ts` / `vitest.config.ts` | 构建与测试 |
| `index.html` | 入口 HTML（中文标题） |
| `src/main.tsx` | 按窗口 label 渲染 Panel 或 Main |
| `src/styles/index.css` | Tailwind 引入 + 主题 CSS 变量 |
| `src/lib/types.ts` | 与 Rust serde 对齐的 TS 类型 |
| `src/lib/ipc.ts` | invoke 封装 |
| `src/lib/format.ts` | 时间/体积/来源名格式化 |
| `src/lib/nav.ts` | 键盘导航纯函数 |
| `src/lib/debounce.ts` | 去抖工具 |
| `src/hooks/useSettings.ts` | 设置读取与事件同步 |
| `src/hooks/useTheme.ts` | 浅色/深色主题 |
| `src/hooks/useDebouncedValue.ts` | 搜索去抖 |
| `src/hooks/useItems.ts` | 列表加载/分页/事件刷新 |
| `src/components/Thumb.tsx` | 文本/图片缩略图 |
| `src/components/Toast.tsx` | 轻提示 |
| `src/components/ConfirmDialog.tsx` | 二次确认弹窗 |
| `src/components/ContextMenu.tsx` | 右键菜单 |
| `src/windows/panel/PanelWindow.tsx` | 热键面板 |
| `src/windows/main/MainWindow.tsx` | 主窗口外壳与状态 |
| `src/windows/main/Sidebar.tsx` | 分类/来源侧栏 |
| `src/windows/main/ItemList.tsx` | 历史列表与分页 |
| `src/windows/main/DetailOverlay.tsx` | 详情弹层 |
| `src/windows/main/SettingsPage.tsx` | 设置页 |
| `src-tauri/src/main.rs` | 二进制入口 |
| `src-tauri/src/lib.rs` | 插件注册、启动流程、窗口管理编排 |
| `src-tauri/src/state.rs` | 常驻状态（DB 连接、设置、运行时） |
| `src-tauri/src/logging.rs` | 文件日志与轮转 |
| `src-tauri/src/settings.rs` | 配置读写、默认值、校验、patch |
| `src-tauri/src/db/mod.rs` | 打开/迁移/损坏恢复 |
| `src-tauri/src/db/model.rs` | 数据模型与序列化 |
| `src-tauri/src/db/repo.rs` | 增删改查、去重、分页、来源、统计 |
| `src-tauri/src/db/cleanup.rs` | 保留策略清理 |
| `src-tauri/src/storage.rs` | 图片/缩略图落盘、读取、删除、磁盘占用 |
| `src-tauri/src/clip/mod.rs` | 剪贴板模块出口 |
| `src-tauri/src/clip/hash.rs` | 文本/图片 hash |
| `src-tauri/src/clip/read.rs` | 读取剪贴板文本/图片 |
| `src-tauri/src/clip/sensitive.rs` | 隐私格式、黑名单 |
| `src-tauri/src/clip/source.rs` | 前景窗口进程与标题 |
| `src-tauri/src/clip/watcher.rs` | 监听、去抖、落库、清理节流、事件 |
| `src-tauri/src/paste.rs` | 写剪贴板、忽略回环、焦点还原、Ctrl+V |
| `src-tauri/src/window_mgr.rs` | 面板定位/显示/隐藏、主窗口显示 |
| `src-tauri/src/hotkey.rs` | 全局热键注册与冲突处理 |
| `src-tauri/src/tray.rs` | 托盘图标与菜单 |
| `src-tauri/src/commands.rs` | 全部 IPC 命令 |
| `.github/workflows/build-windows.yml` | Windows 构建与发布 |
| `README.md` | 使用、开发、隐私说明 |

---

## Task 1: 安装工具链并搭建项目骨架

**Files:**
- Create: `package.json`、`package-lock.json`、`index.html`、`src/`、`src-tauri/`、`public/`、`tsconfig*.json`、`vite.config.ts`
- Modify: `.gitignore`、`src-tauri/Cargo.toml`、`src-tauri/src/main.rs`、`src-tauri/tauri.conf.json`

- [ ] **Step 1: 安装 Rust 工具链**

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain stable
source "$HOME/.cargo/env"
rustc --version && cargo --version
```

Expected: 输出 `rustc 1.8x` 与 `cargo 1.8x`（具体小版本不限）。

- [ ] **Step 2: 用官方模板生成骨架**

```bash
cd /Users/liuzlw/Project/ClipBoard
rm -rf clipbox-scaffold
npm create tauri-app@latest clipbox-scaffold -- -m npm -t react-ts --identifier com.clipbox.app -y
rsync -a --exclude .git clipbox-scaffold/ ./
rm -rf clipbox-scaffold
```

Expected: 项目根出现 `src/`、`src-tauri/`、`package.json`、`vite.config.ts` 等。

- [ ] **Step 3: 修正包名与应用元数据**

`package.json` 中把 `"name"` 改为 `"clipbox"`，并从 `dependencies` 删除 `"@tauri-apps/plugin-opener"`（本项目不使用 opener 插件）。

`src-tauri/src/lib.rs` 完整替换为最小启动壳（模板的 `greet` 与 opener 引用一并移除）：

```rust
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
```

`src-tauri/capabilities/default.json` 完整替换为（暂时只保留 core 权限，Task 14 再扩展到双窗口）：

```json
{
  "$schema": "../gen/schemas/desktop-schema.json",
  "identifier": "default",
  "description": "Capability for ClipBox windows",
  "windows": ["main"],
  "permissions": ["core:default"]
}
```

`src-tauri/Cargo.toml` 完整替换为：

```toml
[package]
name = "clipbox"
version = "0.1.0"
description = "ClipBox — 本地剪贴板历史工具"
authors = ["ClipBox"]
edition = "2024"

[lib]
name = "clipbox_lib"
crate-type = ["staticlib", "cdylib", "rlib"]

[build-dependencies]
tauri-build = { version = "2", features = [] }

[dependencies]
tauri = { version = "2.13", features = ["tray-icon", "image-png", "protocol-asset"] }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
rusqlite = { version = "0.43", features = ["bundled"] }
arboard = "3.7"
clipboard-master = "4.1"
image = "0.25"
sha2 = "0.10"
chrono = { version = "0.4", features = ["clock"] }
tauri-plugin-global-shortcut = "2.4"
tauri-plugin-autostart = "2.7"
tauri-plugin-single-instance = "2.5"
tauri-plugin-notification = "2.8"

[target.'cfg(windows)'.dependencies]
windows = { version = "0.62", features = [
  "Win32_Foundation",
  "Win32_UI_WindowsAndMessaging",
  "Win32_UI_Input_KeyboardAndMouse",
  "Win32_System_Threading",
  "Win32_System_DataExchange",
  "Win32_System_Memory",
] }

[dev-dependencies]
tempfile = "3"

[profile.release]
codegen-units = 1
lto = true
opt-level = 3
panic = "abort"
strip = true
```

`src-tauri/src/main.rs` 完整替换为：

```rust
// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    clipbox_lib::run()
}
```

`index.html` 中把 `<html lang="en">` 改为 `<html lang="zh-CN">`，`<title>` 改为 `ClipBox`。

- [ ] **Step 4: 安装依赖并确认能启动**

```bash
npm install
cd src-tauri && cargo check && cd ..
npm run tauri dev
```

Expected: Rust 依赖编译通过；弹出一个 800×600 的 Tauri 窗口。关闭窗口后按 Ctrl+C 停止。

- [ ] **Step 5: 更新 `.gitignore`**

在现有 `.gitignore` 末尾追加（保留模板已有条目）：

```
.superpowers/
src-tauri/gen/schemas/
```

- [ ] **Step 6: 提交**

```bash
git add -A
git commit -m "chore: scaffold ClipBox Tauri 2 + React project"
```

---

## Task 2: 前端构建配置、样式基座与纯函数测试

**Files:**
- Create: `vitest.config.ts`、`src/styles/index.css`、`src/lib/format.ts`、`src/lib/debounce.ts`、`src/lib/format.test.ts`、`src/lib/debounce.test.ts`
- Modify: `package.json`、`vite.config.ts`、`src/main.tsx`、`index.html`
- Delete: `src/App.tsx`、`src/App.css`、`src/assets/react.svg`、`public/tauri.svg`、`public/vite.svg`

- [ ] **Step 1: 写失败的测试**

`src/lib/format.test.ts`：

```ts
import { describe, expect, it } from "vitest";
import { formatBytes, friendlySource, kindLabel, relativeTime } from "./format";

describe("relativeTime", () => {
  const now = 1_800_000_000_000;
  it("shows 刚刚 within one minute", () => {
    expect(relativeTime(now - 30_000, now)).toBe("刚刚");
  });
  it("shows minutes and hours", () => {
    expect(relativeTime(now - 5 * 60_000, now)).toBe("5 分钟前");
    expect(relativeTime(now - 3 * 3_600_000, now)).toBe("3 小时前");
  });
  it("shows days and date", () => {
    expect(relativeTime(now - 2 * 86_400_000, now)).toBe("2 天前");
    expect(relativeTime(now - 30 * 86_400_000, now)).toMatch(/月/);
  });
});

describe("formatBytes", () => {
  it("formats sizes", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(1024)).toBe("1.0 KB");
    expect(formatBytes(10 * 1024 * 1024)).toBe("10.0 MB");
  });
});

describe("labels", () => {
  it("maps source names", () => {
    expect(friendlySource("chrome.exe")).toBe("Chrome");
    expect(friendlySource(null)).toBe("未知来源");
    expect(kindLabel("text")).toBe("文本");
    expect(kindLabel("image")).toBe("图片");
  });
});
```

`src/lib/debounce.test.ts`：

```ts
import { afterEach, describe, expect, it, vi } from "vitest";
import { debounce } from "./debounce";

describe("debounce", () => {
  afterEach(() => vi.useRealTimers());

  it("runs only the last call within the delay", () => {
    vi.useFakeTimers();
    const calls: number[] = [];
    const fn = debounce((n: number) => calls.push(n), 150);
    fn(1);
    fn(2);
    fn(3);
    expect(calls).toEqual([]);
    vi.advanceTimersByTime(150);
    expect(calls).toEqual([3]);
  });
});
```

- [ ] **Step 2: 运行测试确认失败**

```bash
npx vitest run
```

Expected: FAIL，提示无法解析 `./format` 与 `./debounce`。

- [ ] **Step 3: 实现格式化与去抖**

`src/lib/format.ts`：

```ts
export function relativeTime(ts: number, now: number = Date.now()): string {
  const diff = Math.max(0, now - ts);
  if (diff < 60_000) return "刚刚";
  const minutes = Math.floor(diff / 60_000);
  if (minutes < 60) return `${minutes} 分钟前`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `${hours} 小时前`;
  const days = Math.floor(hours / 24);
  if (days < 7) return `${days} 天前`;
  const d = new Date(ts);
  return `${d.getMonth() + 1}月${d.getDate()}日`;
}

export function formatBytes(bytes: number): string {
  if (!bytes) return "0 B";
  const units = ["B", "KB", "MB", "GB"];
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${value.toFixed(unit === 0 ? 0 : 1)} ${units[unit]}`;
}

export function friendlySource(app: string | null): string {
  if (!app) return "未知来源";
  const name = app.replace(/\.exe$/i, "");
  return name.charAt(0).toUpperCase() + name.slice(1);
}

export function kindLabel(kind: "text" | "image"): string {
  return kind === "text" ? "文本" : "图片";
}
```

`src/lib/debounce.ts`：

```ts
export function debounce<A extends unknown[]>(fn: (...args: A) => void, delay: number) {
  let timer: ReturnType<typeof setTimeout> | undefined;
  return (...args: A) => {
    if (timer !== undefined) clearTimeout(timer);
    timer = setTimeout(() => fn(...args), delay);
  };
}
```

- [ ] **Step 4: 安装前端依赖、配置 Tailwind 与测试脚本**

```bash
npm install lucide-react
npm install -D tailwindcss @tailwindcss/vite vitest
```

`vite.config.ts` 完整替换为：

```ts
import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";
// @ts-expect-error type error without @types/node package
import process from "node:process";

const host = process.env.TAURI_DEV_HOST;

export default defineConfig(() => ({
  plugins: [react(), tailwindcss()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: host ? { protocol: "ws", host, port: 1421 } : undefined,
    watch: { ignored: ["**/src-tauri/**"] },
  },
}));
```

`vitest.config.ts`：

```ts
import { defineConfig } from "vitest/config";

export default defineConfig({
  test: { environment: "node", include: ["src/**/*.test.ts"] },
});
```

`package.json` 的 `scripts` 改为：

```json
{
  "dev": "vite",
  "build": "tsc && vite build",
  "preview": "vite preview",
  "tauri": "tauri",
  "typecheck": "tsc --noEmit",
  "test": "vitest run"
}
```

- [ ] **Step 5: 样式基座与入口**

`src/styles/index.css`：

```css
@import "tailwindcss";

:root {
  --bg: #f6f7f9;
  --panel: #ffffff;
  --text: #111827;
  --muted: #6b7280;
  --border: #e5e7eb;
  --hover: #f3f4f6;
  --accent: #2563eb;
  --accent-soft: #e8f0fe;
}

:root[data-theme="dark"] {
  --bg: #111318;
  --panel: #1a1d23;
  --text: #e5e7eb;
  --muted: #9ca3af;
  --border: #2a2f38;
  --hover: #232730;
  --accent: #60a5fa;
  --accent-soft: #1e293b;
}

@media (prefers-color-scheme: dark) {
  :root:not([data-theme="light"]) {
    --bg: #111318;
    --panel: #1a1d23;
    --text: #e5e7eb;
    --muted: #9ca3af;
    --border: #2a2f38;
    --hover: #232730;
    --accent: #60a5fa;
    --accent-soft: #1e293b;
  }
}

html,
body,
#root {
  height: 100%;
}

body {
  margin: 0;
  background: var(--bg);
  color: var(--text);
  font-family: system-ui, "Microsoft YaHei UI", "PingFang SC", sans-serif;
  overflow: hidden;
}
```

`src/main.tsx` 暂时替换为：

```tsx
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "./styles/index.css";

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <div className="p-6 text-sm">ClipBox 正在初始化…</div>
  </StrictMode>
);
```

删除模板文件：

```bash
rm -f src/App.tsx src/App.css src/assets/react.svg public/tauri.svg public/vite.svg
rmdir src/assets 2>/dev/null || true
```

`index.html` 删除 `<link rel="icon" ...>` 一行。

- [ ] **Step 6: 运行测试与类型检查**

```bash
npm test
npm run typecheck
```

Expected: 两个测试文件共 6 个用例全部 PASS；`tsc --noEmit` 无输出。

- [ ] **Step 7: 提交**

```bash
git add -A
git commit -m "chore: configure tailwind, vitest and base styles"
```

---

## Task 3: 设置模块（默认值、校验、patch、持久化）

**Files:**
- Create: `src-tauri/src/logging.rs`、`src-tauri/src/settings.rs`
- Modify: `src-tauri/src/lib.rs`

- [ ] **Step 1: 写失败的测试**

在 `src-tauri/src/settings.rs` 先只写入测试与类型骨架：

```rust
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub hotkey: String,
    pub auto_paste: bool,
    pub max_items: i64,
    pub max_days: i64,
    pub max_image_mb: u64,
    pub autostart: bool,
    pub theme: String,
    pub blacklist: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_fields_use_defaults() {
        let s: Settings = serde_json::from_str(r#"{"autoPaste":false}"#).unwrap().validated();
        assert!(!s.auto_paste);
        assert_eq!(s.hotkey, "Ctrl+Shift+V");
        assert_eq!(s.max_items, 500);
        assert_eq!(s.max_days, 30);
    }

    #[test]
    fn clamps_ranges_and_theme() {
        let s: Settings = serde_json::from_str(
            r#"{"maxItems":1,"maxDays":999,"maxImageMb":0,"theme":"neon"}"#,
        )
        .unwrap()
        .validated();
        assert_eq!(s.max_items, 100);
        assert_eq!(s.max_days, 365);
        assert_eq!(s.max_image_mb, 1);
        assert_eq!(s.theme, "system");
    }

    #[test]
    fn normalizes_blacklist() {
        let list = normalize_blacklist(&[
            " 1Password.EXE ".into(),
            " ".into(),
            "1password.exe".into(),
            "Bitwarden.exe".into(),
        ]);
        assert_eq!(list, vec!["1password.exe", "bitwarden.exe"]);
    }

    #[test]
    fn patch_merges_partial_json() {
        let mut s = Settings::default();
        s.apply_patch(serde_json::json!({"autoPaste": false, "maxItems": 800}))
            .unwrap();
        assert!(!s.auto_paste);
        assert_eq!(s.max_items, 800);
        assert_eq!(s.blacklist, Settings::default().blacklist);
    }

    #[test]
    fn save_and_load_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let settings = Settings {
            auto_paste: false,
            max_items: 300,
            ..Settings::default()
        };
        settings.save(dir.path()).unwrap();
        assert_eq!(Settings::load(dir.path()), settings.validated());
    }
}
```

在 `src-tauri/src/lib.rs` 中加入：

```rust
pub mod logging;
pub mod settings;
```

- [ ] **Step 2: 运行测试确认失败**

```bash
cd src-tauri && cargo test settings::tests
```

Expected: 编译失败，提示 `validated`、`normalize_blacklist`、`apply_patch` 等方法不存在。

- [ ] **Step 3: 实现 logging 与 settings**

`src-tauri/src/logging.rs`：

```rust
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

static LOG_PATH: OnceLock<PathBuf> = OnceLock::new();
static LOG_LOCK: Mutex<()> = Mutex::new(());

pub fn init(data_dir: &Path) {
    let dir = data_dir.join("logs");
    let _ = fs::create_dir_all(&dir);
    let _ = LOG_PATH.set(dir.join("clipbox.log"));
}

pub fn line(message: &str) {
    let Some(path) = LOG_PATH.get() else {
        return;
    };
    let _guard = LOG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if let Ok(metadata) = fs::metadata(path) {
        if metadata.len() > 2 * 1024 * 1024 {
            let _ = fs::rename(path, path.with_extension("log.1"));
        }
    }
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let timestamp = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
        let _ = writeln!(file, "[{timestamp}] {message}");
    }
}
```

`src-tauri/src/settings.rs` 完整实现：

```rust
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;

pub const DEFAULT_HOTKEY: &str = "Ctrl+Shift+V";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub hotkey: String,
    pub auto_paste: bool,
    pub max_items: i64,
    pub max_days: i64,
    pub max_image_mb: u64,
    pub autostart: bool,
    pub theme: String,
    pub blacklist: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            hotkey: DEFAULT_HOTKEY.into(),
            auto_paste: true,
            max_items: 500,
            max_days: 30,
            max_image_mb: 10,
            autostart: false,
            theme: "system".into(),
            blacklist: [
                "1password.exe",
                "bitwarden.exe",
                "keepass.exe",
                "keepassxc.exe",
                "lastpass.exe",
            ]
            .iter()
            .map(|s| s.to_string())
            .collect(),
        }
    }
}

impl Settings {
    pub fn load(dir: &Path) -> Self {
        let path = dir.join("config.json");
        let Ok(raw) = std::fs::read_to_string(&path) else {
            return Settings::default();
        };
        match serde_json::from_str::<Settings>(&raw) {
            Ok(settings) => settings.validated(),
            Err(error) => {
                crate::logging::line(&format!("config parse failed: {error}"));
                Settings::default()
            }
        }
    }

    pub fn save(&self, dir: &Path) -> Result<(), String> {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let raw = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(dir.join("config.json"), raw).map_err(|e| e.to_string())
    }

    pub fn validated(mut self) -> Self {
        self.max_items = self.max_items.clamp(100, 5000);
        self.max_days = self.max_days.clamp(0, 365);
        self.max_image_mb = self.max_image_mb.clamp(1, 100);
        if !matches!(self.theme.as_str(), "system" | "light" | "dark") {
            self.theme = "system".into();
        }
        if self.hotkey.trim().is_empty() {
            self.hotkey = DEFAULT_HOTKEY.into();
        }
        self.blacklist = normalize_blacklist(&self.blacklist);
        self
    }

    pub fn apply_patch(&mut self, patch: Value) -> Result<(), String> {
        let mut base = serde_json::to_value(&*self).map_err(|e| e.to_string())?;
        merge_json(&mut base, patch);
        *self = serde_json::from_value::<Settings>(base)
            .map_err(|e| format!("设置格式无效: {e}"))?
            .validated();
        Ok(())
    }
}

pub fn normalize_blacklist(items: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for item in items {
        let value = item.trim().to_ascii_lowercase();
        if !value.is_empty() && !out.contains(&value) {
            out.push(value);
        }
    }
    out
}

fn merge_json(base: &mut Value, patch: Value) {
    match (base, patch) {
        (Value::Object(base_map), Value::Object(patch_map)) => {
            for (key, value) in patch_map {
                if value.is_object() {
                    merge_json(base_map.entry(key).or_insert(Value::Null), value);
                } else {
                    base_map.insert(key, value);
                }
            }
        }
        (slot, value) => *slot = value,
    }
}
```

- [ ] **Step 4: 运行测试确认通过**

```bash
cd src-tauri && cargo test settings::tests
```

Expected: 5 个测试全部 PASS。

- [ ] **Step 5: 提交**

```bash
git add src-tauri/src/lib.rs src-tauri/src/logging.rs src-tauri/src/settings.rs
git commit -m "feat: add settings module with defaults and validation"
```

---

## Task 4: 数据库打开、迁移与损坏恢复

**Files:**
- Create: `src-tauri/src/db/mod.rs`、`src-tauri/src/db/model.rs`
- Modify: `src-tauri/src/lib.rs`

- [ ] **Step 1: 写失败的测试**

`src-tauri/src/db/mod.rs` 先写：

```rust
mod model;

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
```

在 `src-tauri/src/lib.rs` 中加入 `pub mod db;` 和：

```rust
pub fn now_ms() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod time_tests {
    #[test]
    fn now_is_positive() {
        assert!(super::now_ms() > 0);
    }
}
```

- [ ] **Step 2: 运行测试确认失败**

```bash
cd src-tauri && cargo test db::tests
```

Expected: 编译失败，提示 `open` 未定义。

- [ ] **Step 3: 实现 schema、连接与恢复**

`src-tauri/src/db/mod.rs` 完整实现（保留测试）：

```rust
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
```

`src-tauri/src/db/model.rs`：

```rust
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ItemPreview {
    pub id: i64,
    pub kind: String,
    pub preview: String,
    pub thumb_path: Option<String>,
    pub source_app: Option<String>,
    pub source_title: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub size_bytes: Option<i64>,
    pub pinned: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ItemDetail {
    #[serde(flatten)]
    pub base: ItemPreview,
    pub content: Option<String>,
    pub image_path: Option<String>,
}

#[derive(Debug, Clone)]
pub struct NewItem {
    pub kind: String,
    pub content: Option<String>,
    pub image_path: Option<String>,
    pub thumb_path: Option<String>,
    pub hash: String,
    pub source_app: Option<String>,
    pub source_title: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub size_bytes: Option<i64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ListFilter {
    pub query: Option<String>,
    pub kind: Option<String>,
    pub source: Option<String>,
    pub pinned_only: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemPage {
    pub items: Vec<ItemPreview>,
    pub total: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceCount {
    pub source: String,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub total: i64,
    pub text_count: i64,
    pub image_count: i64,
    pub pinned_count: i64,
    pub disk_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct DeletedFiles {
    pub image_path: Option<String>,
    pub thumb_path: Option<String>,
}
```

注意：`mod.rs` 中 `pub mod repo;` 依赖 Task 5 创建 `repo.rs`；本任务先创建空的 `src-tauri/src/db/repo.rs`：

```rust
// 条目仓库（Task 5 实现）
```

- [ ] **Step 4: 运行测试确认通过**

```bash
cd src-tauri && cargo test db::tests time_tests
```

Expected: 3 个测试 PASS。

- [ ] **Step 5: 提交**

```bash
git add src-tauri/src/lib.rs src-tauri/src/db
git commit -m "feat: add sqlite schema, migrations and recovery"
```

---

## Task 5: 条目仓库（写入去重、查询、分页、详情）

**Files:**
- Modify: `src-tauri/src/db/repo.rs`

- [ ] **Step 1: 写失败的测试**

`src-tauri/src/db/repo.rs` 先写入测试与辅助函数：

```rust
use rusqlite::{params, Connection, OptionalExtension, Row};
use super::model::{ItemDetail, ItemPage, ItemPreview, ListFilter, NewItem};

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
```

- [ ] **Step 2: 运行测试确认失败**

```bash
cd src-tauri && cargo test db::repo::tests
```

Expected: 编译失败，提示 `upsert`、`list`、`set_pinned`、`get` 未定义。

- [ ] **Step 3: 实现写入与查询**

在 `src-tauri/src/db/repo.rs` 的测试模块之前加入：

```rust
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
```

- [ ] **Step 4: 运行测试确认通过**

```bash
cd src-tauri && cargo test db::repo::tests
```

Expected: 4 个测试 PASS。

- [ ] **Step 5: 提交**

```bash
git add src-tauri/src/db/repo.rs
git commit -m "feat: add item repository with dedupe and filtering"
```

---

## Task 6: 条目仓库（删除、清空、来源、统计）

**Files:**
- Modify: `src-tauri/src/db/repo.rs`

- [ ] **Step 1: 写失败的测试**

在 `db/repo.rs` 的 `mod tests` 内追加：

```rust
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

        let sources = sources(&conn).unwrap();
        assert_eq!(sources[0].source, "chrome.exe");
        assert_eq!(sources[0].count, 2);

        let (total, text_count, image_count, pinned_count) = counts(&conn).unwrap();
        assert_eq!((total, text_count, image_count, pinned_count), (3, 3, 0, 1));
    }
```

- [ ] **Step 2: 运行测试确认失败**

```bash
cd src-tauri && cargo test db::repo::tests
```

Expected: 编译失败，提示 `delete`、`clear`、`sources`、`counts` 未定义。

- [ ] **Step 3: 实现删除、清空、来源与统计**

在 `db/repo.rs` 的测试模块之前追加：

```rust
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
         ORDER BY COUNT(*) DESC, source_app ASC
         LIMIT 20",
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
```

同时把文件顶部 `use` 改为：

```rust
use super::model::{
    DeletedFiles, ItemDetail, ItemPage, ItemPreview, ListFilter, NewItem, SourceCount,
};
```

- [ ] **Step 4: 运行测试确认通过**

```bash
cd src-tauri && cargo test db::repo::tests
```

Expected: 7 个测试 PASS。

- [ ] **Step 5: 提交**

```bash
git add src-tauri/src/db/repo.rs
git commit -m "feat: add delete, clear, sources and stats queries"
```

---

## Task 7: 保留策略清理

**Files:**
- Create: `src-tauri/src/db/cleanup.rs`
- Modify: `src-tauri/src/db/mod.rs`

- [ ] **Step 1: 写失败的测试**

`src-tauri/src/db/cleanup.rs`：

```rust
use super::model::DeletedFiles;
use rusqlite::{params, Connection};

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

    fn item(hash: &str, ts: i64) -> NewItem {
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
    fn pinned_items_are_exempt_from_both_rules() {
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
```

在 `src-tauri/src/db/mod.rs` 中加入 `pub mod cleanup;`。

- [ ] **Step 2: 运行测试确认失败**

```bash
cd src-tauri && cargo test db::cleanup::tests
```

Expected: 编译失败，提示 `cleanup` 未定义。

- [ ] **Step 3: 实现清理**

在 `db/cleanup.rs` 的测试模块之前加入：

```rust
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
```

- [ ] **Step 4: 运行测试确认通过**

```bash
cd src-tauri && cargo test db::cleanup::tests
```

Expected: 4 个测试 PASS。

- [ ] **Step 5: 提交**

```bash
git add src-tauri/src/db/cleanup.rs src-tauri/src/db/mod.rs
git commit -m "feat: add retention cleanup rules"
```

## Task 8: 图片存储与缩略图

**Files:**
- Create: `src-tauri/src/storage.rs`
- Modify: `src-tauri/src/lib.rs`

- [ ] **Step 1: 写失败的测试**

`src-tauri/src/storage.rs`：

```rust
use std::path::Path;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_original_and_thumbnail_and_loads_back() {
        let dir = tempfile::tempdir().unwrap();
        let rgba = vec![255u8; 4 * 8 * 4];
        let (image_rel, thumb_rel) =
            save_image(dir.path(), "abc123", 8, 4, &rgba).unwrap();

        assert!(dir.path().join(&image_rel).exists());
        assert!(dir.path().join(&thumb_rel).exists());

        let thumb = image::open(dir.path().join(&thumb_rel)).unwrap();
        let ratio = thumb.width() as f64 / thumb.height() as f64;
        assert!((ratio - 2.0).abs() < 0.01);
        assert!(thumb.width().max(thumb.height()) <= 256);

        let (width, height, bytes) = load_rgba(dir.path(), &image_rel).unwrap();
        assert_eq!((width, height), (8, 4));
        assert_eq!(bytes.len(), rgba.len());

        remove(dir.path(), Some(&image_rel));
        assert!(!dir.path().join(image_rel).exists());
    }

    #[test]
    fn disk_usage_walks_directories() {
        let dir = tempfile::tempdir().unwrap();
        save_image(dir.path(), "x", 2, 2, &[9u8; 16]).unwrap();
        assert!(disk_usage(dir.path()) > 0);
    }
}
```

在 `src-tauri/src/lib.rs` 中加入 `pub mod storage;`。

- [ ] **Step 2: 运行测试确认失败**

```bash
cd src-tauri && cargo test storage::tests
```

Expected: 编译失败，提示 `save_image`、`load_rgba`、`remove`、`disk_usage` 未定义。

- [ ] **Step 3: 实现图片存储**

在 `src-tauri/src/storage.rs` 的测试模块之前加入：

```rust
pub fn save_image(
    data_dir: &Path,
    hash: &str,
    width: u32,
    height: u32,
    rgba: &[u8],
) -> Result<(String, String), String> {
    let images = data_dir.join("images");
    let thumbs = data_dir.join("thumbs");
    std::fs::create_dir_all(&images).map_err(|e| format!("创建图片目录失败: {e}"))?;
    std::fs::create_dir_all(&thumbs).map_err(|e| format!("创建缩略图目录失败: {e}"))?;

    let image = image::RgbaImage::from_raw(width, height, rgba.to_vec())
        .ok_or_else(|| "图片数据无效".to_string())?;
    let image_name = format!("{hash}.png");
    image
        .save(images.join(&image_name))
        .map_err(|e| format!("保存图片失败: {e}"))?;

    let thumb = image::DynamicImage::ImageRgba8(image).thumbnail(256, 256);
    let thumb_name = format!("{hash}.png");
    thumb
        .save(thumbs.join(&thumb_name))
        .map_err(|e| format!("保存缩略图失败: {e}"))?;

    Ok((format!("images/{image_name}"), format!("thumbs/{thumb_name}")))
}

pub fn load_rgba(data_dir: &Path, relative: &str) -> Result<(u32, u32, Vec<u8>), String> {
    let image = image::open(data_dir.join(relative))
        .map_err(|e| format!("读取图片失败: {e}"))?
        .to_rgba8();
    Ok((image.width(), image.height(), image.into_raw()))
}

pub fn remove(data_dir: &Path, relative: Option<&str>) {
    if let Some(relative) = relative {
        let _ = std::fs::remove_file(data_dir.join(relative));
    }
}

pub fn disk_usage(data_dir: &Path) -> u64 {
    fn walk(path: &Path) -> u64 {
        let mut total = 0;
        let Ok(entries) = std::fs::read_dir(path) else {
            return 0;
        };
        for entry in entries.flatten() {
            let entry_path = entry.path();
            if entry_path.is_dir() {
                total += walk(&entry_path);
            } else if let Ok(metadata) = entry.metadata() {
                total += metadata.len();
            }
        }
        total
    }
    walk(data_dir)
}
```

- [ ] **Step 4: 运行测试确认通过**

```bash
cd src-tauri && cargo test storage::tests
```

Expected: 2 个测试 PASS。

- [ ] **Step 5: 提交**

```bash
git add src-tauri/src/lib.rs src-tauri/src/storage.rs
git commit -m "feat: add image storage and thumbnail generation"
```

---

## Task 9: 内容 hash、隐私格式、黑名单与前景来源

**Files:**
- Create: `src-tauri/src/clip/mod.rs`、`src-tauri/src/clip/hash.rs`、`src-tauri/src/clip/sensitive.rs`、`src-tauri/src/clip/source.rs`
- Modify: `src-tauri/src/lib.rs`

- [ ] **Step 1: 写失败的测试**

`src-tauri/src/clip/hash.rs`：

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_text_to_known_sha256() {
        assert_eq!(
            hash_text("hello"),
            "cc5a6375c61784ef72b5f14b9850f99bc2dea70d27a8ed1dea38894206fc27d5"
        );
    }

    #[test]
    fn image_hash_depends_on_pixels_and_size() {
        let pixels = vec![0u8; 4 * 2 * 2];
        assert_eq!(hash_image(2, 2, &pixels), hash_image(2, 2, &pixels));
        let same_len = vec![0u8; 4 * 2 * 6];
        assert_ne!(
            hash_image(2, 6, &same_len),
            hash_image(3, 4, &same_len)
        );
        let mut changed = pixels.clone();
        changed[0] = 255;
        assert_ne!(hash_image(2, 2, &pixels), hash_image(2, 2, &changed));
    }
}
```

`src-tauri/src/clip/sensitive.rs`：

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blacklist_is_case_insensitive_and_trims() {
        let list = vec!["1password.exe".to_string(), " bitwarden.exe ".to_string()];
        assert!(is_blacklisted(Some("1Password.exe"), &list));
        assert!(is_blacklisted(Some("Bitwarden.exe"), &list));
        assert!(!is_blacklisted(Some("chrome.exe"), &list));
        assert!(!is_blacklisted(None, &list));
    }
}
```

`src-tauri/src/clip/mod.rs`：

```rust
pub mod hash;
pub mod sensitive;
pub mod source;
```

在 `src-tauri/src/lib.rs` 中加入 `pub mod clip;`。

- [ ] **Step 2: 运行测试确认失败**

```bash
cd src-tauri && cargo test clip::
```

Expected: 编译失败，提示 `hash_text`、`hash_image`、`is_blacklisted` 未定义。

- [ ] **Step 3: 实现 hash、隐私与来源**

`src-tauri/src/clip/hash.rs`：

```rust
use sha2::{Digest, Sha256};

pub fn hash_text(text: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"clipbox:text\0");
    hasher.update(text.as_bytes());
    hex(hasher.finalize())
}

pub fn hash_image(width: u32, height: u32, rgba: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"clipbox:image\0");
    hasher.update(width.to_le_bytes());
    hasher.update(height.to_le_bytes());
    hasher.update(rgba);
    hex(hasher.finalize())
}

fn hex(bytes: impl AsRef<[u8]>) -> String {
    use std::fmt::Write;
    let bytes = bytes.as_ref();
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out
}
```

`src-tauri/src/clip/sensitive.rs`：

```rust
pub fn is_blacklisted(app: Option<&str>, blacklist: &[String]) -> bool {
    let Some(app) = app else {
        return false;
    };
    blacklist
        .iter()
        .any(|entry| entry.trim().eq_ignore_ascii_case(app))
}

#[cfg(windows)]
pub fn windows_opt_out() -> bool {
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::DataExchange::{
        CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
        RegisterClipboardFormatW,
    };
    use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
    use windows::core::w;

    // SAFETY: These clipboard calls run on the single monitor thread. Every
    // successful OpenClipboard is balanced by CloseClipboard before returning,
    // and every successful GlobalLock is released with GlobalUnlock while the
    // clipboard stays open, so the locked contents cannot change underneath us.
    unsafe {
        let exclude = RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing"));
        let viewer_ignore = RegisterClipboardFormatW(w!("Clipboard Viewer Ignore"));
        let include = RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory"));

        if exclude != 0 && IsClipboardFormatAvailable(exclude).is_ok() {
            return true;
        }
        if viewer_ignore != 0 && IsClipboardFormatAvailable(viewer_ignore).is_ok() {
            return true;
        }
        if include != 0 && IsClipboardFormatAvailable(include).is_ok() {
            // Fail closed: if the clipboard is locked we cannot read the
            // opt-out flag, so treat the content as sensitive.
            if OpenClipboard(None).is_err() {
                return true;
            }
            let mut skip = true;
            if let Ok(handle) = GetClipboardData(include) {
                let mem = HGLOBAL(handle.0);
                if GlobalSize(mem) >= std::mem::size_of::<u32>() {
                    let pointer = GlobalLock(mem);
                    if !pointer.is_null() {
                        // SAFETY: GlobalSize confirmed the payload is at least
                        // u32-sized and GlobalLock returned a valid non-null
                        // pointer that stays locked until GlobalUnlock below.
                        skip = *(pointer as *const u32) == 0;
                        let _ = GlobalUnlock(mem);
                    }
                }
            }
            let _ = CloseClipboard();
            return skip;
        }
    }
    false
}

#[cfg(not(windows))]
pub fn windows_opt_out() -> bool {
    false
}
```

`src-tauri/src/clip/source.rs`：

```rust
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct SourceInfo {
    pub app: Option<String>,
    pub title: Option<String>,
}

#[cfg(windows)]
pub fn foreground() -> Option<SourceInfo> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId,
    };
    use windows::core::PWSTR;

    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return None;
        }

        let mut title_buf = [0u16; 512];
        let title_len = GetWindowTextW(hwnd, &mut title_buf);
        let title = (title_len > 0).then(|| String::from_utf16_lossy(&title_buf[..title_len as usize]));

        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid as *mut u32));
        if pid == 0 {
            return Some(SourceInfo { app: None, title });
        }

        let Some(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok() else {
            return Some(SourceInfo { app: None, title });
        };
        let mut path_buf = [0u16; 32768];
        let mut size = path_buf.len() as u32;
        let app = QueryFullProcessImageNameW(process, PROCESS_NAME_FORMAT(0), PWSTR(path_buf.as_mut_ptr()), &mut size)
            .ok()
            .map(|_| {
                let path = String::from_utf16_lossy(&path_buf[..size as usize]);
                path.rsplit(['\\', '/'])
                    .next()
                    .unwrap_or(&path)
                    .to_ascii_lowercase()
            });
        let _ = CloseHandle(process);
        Some(SourceInfo { app, title })
    }
}

#[cfg(not(windows))]
pub fn foreground() -> Option<SourceInfo> {
    None
}
```

- [ ] **Step 4: 运行测试确认通过**

```bash
cd src-tauri && cargo test clip::
```

Expected: 3 个测试 PASS。

- [ ] **Step 5: 提交**

```bash
git add src-tauri/src/lib.rs src-tauri/src/clip
git commit -m "feat: add content hashing and sensitive clipboard filtering"
```

---

## Task 10: 读取剪贴板、常驻状态与记录管线

**Files:**
- Create: `src-tauri/src/clip/read.rs`、`src-tauri/src/clip/watcher.rs`、`src-tauri/src/state.rs`
- Modify: `src-tauri/src/clip/mod.rs`、`src-tauri/src/lib.rs`

- [ ] **Step 1: 写失败的测试（状态去重集合）**

`src-tauri/src/state.rs`：

```rust
#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> AppState {
        AppState::new(
            rusqlite::Connection::open_in_memory().unwrap(),
            std::path::PathBuf::new(),
            crate::settings::Settings::default(),
        )
    }

    #[test]
    fn ignore_hash_is_consumed_once() {
        let state = state();
        state.remember_own_write("abc".into());
        assert!(state.take_ignore("abc"));
        assert!(!state.take_ignore("abc"));
    }

    #[test]
    fn ignore_list_is_bounded() {
        let state = state();
        for i in 0..20 {
            state.remember_own_write(format!("h{i}"));
        }
        let len = state.runtime.lock().unwrap().ignore.len();
        assert_eq!(len, 8);
    }

    #[test]
    fn pause_and_prev_hwnd_roundtrip() {
        let state = state();
        assert!(!state.is_paused());
        state.set_paused(true);
        assert!(state.is_paused());
        state.set_prev_hwnd(42);
        assert_eq!(state.prev_hwnd(), 42);
    }
}
```

在 `src-tauri/src/lib.rs` 中加入 `pub mod state;`。

- [ ] **Step 2: 运行测试确认失败**

```bash
cd src-tauri && cargo test state::tests
```

Expected: 编译失败，提示 `AppState` 未定义。

- [ ] **Step 3: 实现状态与剪贴板读取**

`src-tauri/src/state.rs` 完整实现（保留测试）：

```rust
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use rusqlite::Connection;

use crate::settings::Settings;

pub struct AppState {
    pub db: Mutex<Connection>,
    pub data_dir: PathBuf,
    pub settings: Mutex<Settings>,
    pub runtime: Mutex<RuntimeState>,
}

pub struct RuntimeState {
    pub paused: bool,
    pub ignore: VecDeque<String>,
    pub last_cleanup: Instant,
    pub prev_hwnd: isize,
}

impl AppState {
    pub fn new(connection: Connection, data_dir: PathBuf, settings: Settings) -> Self {
        Self {
            db: Mutex::new(connection),
            data_dir,
            settings: Mutex::new(settings),
            runtime: Mutex::new(RuntimeState {
                paused: false,
                ignore: VecDeque::new(),
                last_cleanup: Instant::now() - Duration::from_secs(60),
                prev_hwnd: 0,
            }),
        }
    }

    pub fn take_ignore(&self, hash: &str) -> bool {
        let mut runtime = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(index) = runtime.ignore.iter().position(|item| item == hash) {
            runtime.ignore.remove(index);
            true
        } else {
            false
        }
    }

    pub fn remember_own_write(&self, hash: String) {
        let mut runtime = self.runtime.lock().unwrap_or_else(|e| e.into_inner());
        runtime.ignore.push_back(hash);
        while runtime.ignore.len() > 8 {
            runtime.ignore.pop_front();
        }
    }

    pub fn is_paused(&self) -> bool {
        self.runtime.lock().unwrap_or_else(|e| e.into_inner()).paused
    }

    pub fn set_paused(&self, paused: bool) {
        self.runtime.lock().unwrap_or_else(|e| e.into_inner()).paused = paused;
    }

    pub fn set_prev_hwnd(&self, hwnd: isize) {
        self.runtime.lock().unwrap_or_else(|e| e.into_inner()).prev_hwnd = hwnd;
    }

    pub fn prev_hwnd(&self) -> isize {
        self.runtime.lock().unwrap_or_else(|e| e.into_inner()).prev_hwnd
    }
}
```

`src-tauri/src/clip/read.rs`：

```rust
use crate::clip::hash::{hash_image, hash_text};

pub enum Content {
    Text(String),
    Image { width: u32, height: u32, rgba: Vec<u8> },
}

pub struct Payload {
    pub content: Content,
    pub hash: String,
}

pub fn read(max_image_mb: u64, max_text_bytes: usize) -> Result<Option<Payload>, String> {
    let mut clipboard =
        arboard::Clipboard::new().map_err(|e| format!("打开剪贴板失败: {e}"))?;

    if let Ok(text) = clipboard.get_text() {
        if !text.is_empty() {
            if text.len() > max_text_bytes {
                return Ok(None);
            }
            let hash = hash_text(&text);
            return Ok(Some(Payload {
                content: Content::Text(text),
                hash,
            }));
        }
    }

    if let Ok(image) = clipboard.get_image() {
        let width = image.width as u32;
        let height = image.height as u32;
        if width > 8192 || height > 8192 {
            return Ok(None);
        }
        if image.bytes.len() as u64 > max_image_mb * 1024 * 1024 {
            return Ok(None);
        }
        let rgba = image.bytes.to_vec();
        let hash = hash_image(width, height, &rgba);
        return Ok(Some(Payload {
            content: Content::Image { width, height, rgba },
            hash,
        }));
    }

    Ok(None)
}
```

`src-tauri/src/clip/mod.rs` 改为：

```rust
pub mod hash;
pub mod read;
pub mod sensitive;
pub mod source;
pub mod watcher;
```

`src-tauri/src/clip/watcher.rs`：

```rust
use std::time::Duration;

use clipboard_master::{CallbackResult, ClipboardHandler, Master};
use tauri::{AppHandle, Emitter, Manager};

use crate::clip::{self, read::Content};
use crate::db::{self, model::NewItem};
use crate::settings::Settings;
use crate::state::AppState;
use crate::{logging, now_ms, storage};

pub fn spawn(app: AppHandle) {
    std::thread::spawn(move || {
        let mut master = match Master::new(Handler { app }) {
            Ok(master) => master,
            Err(error) => {
                logging::line(&format!("clipboard watcher start failed: {error}"));
                return;
            }
        };
        if let Err(error) = master.run() {
            logging::line(&format!("clipboard watcher stopped: {error}"));
        }
    });
}

struct Handler {
    app: AppHandle,
}

impl ClipboardHandler for Handler {
    fn on_clipboard_change(&mut self) -> CallbackResult {
        std::thread::sleep(Duration::from_millis(100));
        if let Err(error) = process(&self.app) {
            logging::line(&format!("clipboard process failed: {error}"));
        }
        CallbackResult::Next
    }

    fn on_clipboard_error(&mut self, error: std::io::Error) -> CallbackResult {
        logging::line(&format!("clipboard watcher error: {error}"));
        CallbackResult::Next
    }
}

fn process(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    if state.is_paused() {
        return Ok(());
    }
    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();

    if clip::sensitive::windows_opt_out() {
        return Ok(());
    }

    let source = clip::source::foreground();
    if let Some(info) = &source {
        if clip::sensitive::is_blacklisted(info.app.as_deref(), &settings.blacklist) {
            return Ok(());
        }
    }

    let Some(payload) = clip::read::read(settings.max_image_mb, 1024 * 1024)? else {
        return Ok(());
    };
    if state.take_ignore(&payload.hash) {
        return Ok(());
    }

    let (image_path, thumb_path, width, height, size_bytes) = match &payload.content {
        Content::Text(text) => (None, None, None, None, Some(text.len() as i64)),
        Content::Image { width, height, rgba } => {
            let (image_path, thumb_path) =
                storage::save_image(&state.data_dir, &payload.hash, *width, *height, rgba)?;
            (
                Some(image_path),
                Some(thumb_path),
                Some(*width),
                Some(*height),
                Some(rgba.len() as i64),
            )
        }
    };

    let (source_app, source_title) = match source {
        Some(info) => (info.app, info.title),
        None => (None, None),
    };

    let new_item = NewItem {
        kind: match &payload.content {
            Content::Text(_) => "text".into(),
            Content::Image { .. } => "image".into(),
        },
        content: match &payload.content {
            Content::Text(text) => Some(text.clone()),
            Content::Image { .. } => None,
        },
        image_path,
        thumb_path,
        hash: payload.hash,
        source_app,
        source_title,
        width,
        height,
        size_bytes,
    };

    {
        let connection = state.db.lock().map_err(|_| "db lock poisoned".to_string())?;
        db::repo::upsert(&connection, &new_item, now_ms()).map_err(|e| e.to_string())?;
    }

    let _ = app.emit("items://changed", serde_json::json!({ "reason": "insert" }));
    maybe_cleanup(app);
    Ok(())
}

fn maybe_cleanup(app: &AppHandle) {
    let state = app.state::<AppState>();
    {
        let mut runtime = state.runtime.lock().unwrap_or_else(|e| e.into_inner());
        if runtime.last_cleanup.elapsed() < Duration::from_secs(60) {
            return;
        }
        runtime.last_cleanup = std::time::Instant::now();
    }
    let settings = state.settings.lock().map(|s| s.clone()).unwrap_or_default();
    run_cleanup(app, &settings);
}

pub fn run_cleanup(app: &AppHandle, settings: &Settings) {
    let state = app.state::<AppState>();
    let deleted = {
        let Ok(connection) = state.db.lock() else {
            return;
        };
        db::cleanup::cleanup(&connection, now_ms(), settings.max_items, settings.max_days)
    };
    if let Ok(files) = deleted {
        for file in files {
            storage::remove(&state.data_dir, file.image_path.as_deref());
            storage::remove(&state.data_dir, file.thumb_path.as_deref());
        }
    }
}
```

- [ ] **Step 4: 运行测试与编译检查**

```bash
cd src-tauri && cargo test state::tests clip:: && cargo check
```

Expected: 状态相关 3 个测试 PASS；`cargo check` 通过。

- [ ] **Step 5: 提交**

```bash
git add src-tauri/src/lib.rs src-tauri/src/state.rs src-tauri/src/clip
git commit -m "feat: add clipboard reader, watcher and record pipeline"
```

---

## Task 11: 粘贴与焦点还原

**Files:**
- Create: `src-tauri/src/paste.rs`
- Modify: `src-tauri/src/lib.rs`

- [ ] **Step 1: 实现粘贴模块**

`src-tauri/src/paste.rs`：

```rust
use std::path::Path;

use crate::clip::hash::{hash_image, hash_text};
use crate::db::model::ItemDetail;
use crate::storage;

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PasteResult {
    pub pasted: bool,
    pub reason: Option<String>,
}

pub fn write_to_clipboard(data_dir: &Path, detail: &ItemDetail) -> Result<String, String> {
    let mut clipboard =
        arboard::Clipboard::new().map_err(|e| format!("打开剪贴板失败: {e}"))?;
    if detail.base.kind == "text" {
        let text = detail.content.clone().unwrap_or_default();
        clipboard
            .set_text(text.clone())
            .map_err(|e| format!("写入剪贴板失败: {e}"))?;
        return Ok(hash_text(&text));
    }

    let relative = detail
        .image_path
        .as_deref()
        .ok_or_else(|| "图片文件缺失".to_string())?;
    let (width, height, rgba) = storage::load_rgba(data_dir, relative)?;
    clipboard
        .set_image(arboard::ImageData {
            width: width as usize,
            height: height as usize,
            bytes: std::borrow::Cow::Owned(rgba.clone()),
        })
        .map_err(|e| format!("写入剪贴板失败: {e}"))?;
    Ok(hash_image(width, height, &rgba))
}

#[cfg(windows)]
pub fn current_foreground() -> isize {
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    unsafe { GetForegroundWindow().0 as isize }
}

#[cfg(not(windows))]
pub fn current_foreground() -> isize {
    0
}

#[cfg(windows)]
pub fn restore_foreground(hwnd: isize) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow;
    if hwnd != 0 {
        unsafe {
            let _ = SetForegroundWindow(HWND(hwnd as *mut _));
        }
    }
}

#[cfg(not(windows))]
pub fn restore_foreground(_hwnd: isize) {}

#[cfg(windows)]
pub fn send_paste() -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP,
        VIRTUAL_KEY, VK_CONTROL, VK_V,
    };

    fn key(vk: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }

    let inputs = [
        key(VK_CONTROL, KEYBD_EVENT_FLAGS(0)),
        key(VK_V, KEYBD_EVENT_FLAGS(0)),
        key(VK_V, KEYEVENTF_KEYUP),
        key(VK_CONTROL, KEYEVENTF_KEYUP),
    ];
    unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) == 4 }
}

#[cfg(target_os = "macos")]
pub fn send_paste() -> bool {
    std::process::Command::new("osascript")
        .args([
            "-e",
            r#"tell application "System Events" to keystroke "v" using command down"#,
        ])
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn send_paste() -> bool {
    false
}
```

在 `src-tauri/src/lib.rs` 中加入 `pub mod paste;`。

- [ ] **Step 2: 编译检查**

```bash
cd src-tauri && cargo check
```

Expected: 通过。

- [ ] **Step 3: 提交**

```bash
git add src-tauri/src/lib.rs src-tauri/src/paste.rs
git commit -m "feat: write clipboard content and simulate paste"
```

---

## Task 12: 窗口管理（面板定位/显示/失焦隐藏）与全局热键

**Files:**
- Create: `src-tauri/src/window_mgr.rs`、`src-tauri/src/hotkey.rs`、`src-tauri/src/notify.rs`
- Modify: `src-tauri/src/lib.rs`

- [ ] **Step 1: 实现系统通知**

`src-tauri/src/notify.rs`：

```rust
use tauri::AppHandle;
use tauri_plugin_notification::NotificationExt;

pub fn send(app: &AppHandle, body: &str) {
    let _ = app
        .notification()
        .builder()
        .title("ClipBox")
        .body(body)
        .show();
}
```

- [ ] **Step 2: 实现窗口管理**

`src-tauri/src/window_mgr.rs`：

```rust
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, WindowEvent};

use crate::paste;
use crate::state::AppState;

pub fn show_main(app: &AppHandle) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window("main") {
        window.show()?;
        let _ = window.unminimize();
        window.set_focus()?;
    }
    Ok(())
}

pub fn hide_panel(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("panel") {
        let _ = window.hide();
    }
}

pub fn show_panel(app: &AppHandle) -> tauri::Result<()> {
    let Some(panel) = app.get_webview_window("panel") else {
        return Ok(());
    };
    if panel.is_visible().unwrap_or(false) {
        let _ = panel.hide();
        return Ok(());
    }

    if let Some(state) = app.try_state::<AppState>() {
        state.set_prev_hwnd(paste::current_foreground());
    }

    let cursor = app.cursor_position()?;
    let monitor = app
        .monitor_from_point(cursor.x, cursor.y)?
        .or(app.primary_monitor()?);
    let Some(monitor) = monitor else {
        return Ok(());
    };

    let work = monitor.work_area();
    let size = panel.outer_size()?;
    let x = work.position.x + ((work.size.width as i32 - size.width as i32) / 2).max(0);
    let y = work.position.y + ((work.size.height as i32 - size.height as i32) / 2).max(0);
    panel.set_position(PhysicalPosition::new(x, y))?;
    panel.show()?;
    panel.set_focus()?;
    let _ = app.emit_to("panel", "panel://shown", ());
    Ok(())
}

pub fn register_panel_events(app: &AppHandle) {
    let Some(panel) = app.get_webview_window("panel") else {
        return;
    };
    let window = panel.clone();
    panel.on_window_event(move |event| {
        if let WindowEvent::Focused(false) = event {
            let _ = window.hide();
        }
    });
}
```

- [ ] **Step 3: 实现热键模块**

`src-tauri/src/hotkey.rs`：

```rust
use tauri::{AppHandle, Emitter};
use tauri_plugin_autostart::ManagerExt as AutostartExt;
use tauri_plugin_global_shortcut::GlobalShortcutExt;

use crate::{logging, window_mgr};

pub fn register_initial(app: &AppHandle, accelerator: &str) -> Result<(), String> {
    app.global_shortcut()
        .register(accelerator)
        .map_err(|e| e.to_string())
}

pub fn apply(app: &AppHandle, old: &str, new: &str) -> Result<(), String> {
    let _ = app.global_shortcut().unregister(old);
    match app.global_shortcut().register(new) {
        Ok(()) => Ok(()),
        Err(error) => {
            let _ = app.global_shortcut().register(old);
            Err(error.to_string())
        }
    }
}

pub fn apply_autostart(app: &AppHandle, enabled: bool) -> Result<(), String> {
    let manager = app.autolaunch();
    if enabled {
        manager.enable().map_err(|e| e.to_string())
    } else {
        manager.disable().map_err(|e| e.to_string())
    }
}

pub fn report_conflict(app: &AppHandle, accelerator: &str) {
    logging::line(&format!("hotkey conflict: {accelerator}"));
    let _ = app.emit(
        "hotkey://conflict",
        serde_json::json!({ "accelerator": accelerator }),
    );
    crate::notify::send(
        app,
        &format!("热键 {accelerator} 被其他程序占用，请在设置中更换"),
    );
    let _ = window_mgr::show_main(app);
}
```

在 `src-tauri/src/lib.rs` 中加入：

```rust
pub mod hotkey;
pub mod notify;
pub mod window_mgr;
```

- [ ] **Step 4: 编译检查**

```bash
cd src-tauri && cargo check
```

Expected: 通过。

- [ ] **Step 5: 提交**

```bash
git add src-tauri/src/lib.rs src-tauri/src/window_mgr.rs src-tauri/src/hotkey.rs
git commit -m "feat: add panel positioning and global hotkey handling"
```

---

## Task 13: 托盘、系统通知与暂停状态

**Files:**
- Create: `src-tauri/src/tray.rs`
- Modify: `src-tauri/src/lib.rs`

- [ ] **Step 1: 实现托盘**

`src-tauri/src/tray.rs`：

```rust
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Wry};

use crate::state::AppState;
use crate::{logging, window_mgr};

fn build_menu(app: &AppHandle, paused: bool) -> tauri::Result<Menu<Wry>> {
    let open_panel = MenuItem::with_id(app, "open_panel", "打开面板", true, None::<&str>)?;
    let pause = CheckMenuItem::with_id(app, "pause", "暂停记录", true, paused, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "设置", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    Menu::with_items(app, &[&open_panel, &pause, &settings, &separator, &quit])
}

pub fn build(app: &AppHandle, paused: bool) -> tauri::Result<()> {
    let menu = build_menu(app, paused)?;
    if let Some(tray) = app.tray_by_id("main-tray") {
        tray.set_menu(Some(menu))?;
        let _ = tray.set_tooltip(Some(if paused {
            "ClipBox（已暂停记录）"
        } else {
            "ClipBox"
        }));
        return Ok(());
    }

    let Some(icon) = app.default_window_icon().cloned() else {
        logging::line("tray icon missing");
        return Ok(());
    };
    TrayIconBuilder::with_id("main-tray")
        .icon(icon)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .tooltip("ClipBox")
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open_panel" => {
                let _ = window_mgr::show_panel(app);
            }
            "pause" => {
                let _ = toggle_pause(app);
            }
            "settings" => {
                let _ = window_mgr::show_main(app);
                let _ = app.emit_to("main", "nav://settings", ());
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let _ = window_mgr::show_main(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

pub fn apply_pause(app: &AppHandle, paused: bool) {
    if let Some(state) = app.try_state::<AppState>() {
        state.set_paused(paused);
    }
    let _ = app.emit("recording://paused", serde_json::json!({ "paused": paused }));
    let _ = build(app, paused);
}

pub fn toggle_pause(app: &AppHandle) -> bool {
    let paused = app
        .try_state::<AppState>()
        .map(|state| !state.is_paused())
        .unwrap_or(false);
    apply_pause(app, paused);
    paused
}
```

在 `src-tauri/src/lib.rs` 中加入：

```rust
pub mod tray;
```

- [ ] **Step 2: 编译检查**

```bash
cd src-tauri && cargo check
```

Expected: 通过。

- [ ] **Step 3: 提交**

```bash
git add src-tauri/src/lib.rs src-tauri/src/notify.rs src-tauri/src/tray.rs
git commit -m "feat: add tray menu, notifications and pause toggle"
```

---

## Task 14: IPC 命令、启动流程与双窗口配置

**Files:**
- Create: `src-tauri/src/commands.rs`
- Modify: `src-tauri/src/lib.rs`、`src-tauri/src/main.rs`、`src-tauri/tauri.conf.json`、`src-tauri/capabilities/default.json`

- [ ] **Step 1: 实现全部 IPC 命令**

`src-tauri/src/commands.rs` 完整内容：

```rust
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::clip::watcher;
use crate::db::{self, model::{ItemDetail, ItemPage, ListFilter, SourceCount, Stats}};
use crate::paste::{self, PasteResult};
use crate::settings::Settings;
use crate::state::AppState;
use crate::{hotkey, storage, tray, window_mgr};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ListParams {
    pub query: Option<String>,
    pub kind: Option<String>,
    pub source: Option<String>,
    pub pinned_only: bool,
    pub offset: i64,
    pub limit: i64,
}

impl Default for ListParams {
    fn default() -> Self {
        Self {
            query: None,
            kind: None,
            source: None,
            pinned_only: false,
            offset: 0,
            limit: 100,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PasteParams {
    pub id: i64,
    pub auto_paste: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsView {
    #[serde(flatten)]
    pub settings: Settings,
    pub paused: bool,
}

fn settings_view(state: &AppState) -> SettingsView {
    SettingsView {
        settings: state.settings.lock().map(|s| s.clone()).unwrap_or_default(),
        paused: state.is_paused(),
    }
}

fn absolute(data_dir: &std::path::Path, relative: Option<String>) -> Option<String> {
    relative.map(|path| data_dir.join(path).to_string_lossy().into_owned())
}

#[tauri::command]
pub fn list_items(state: State<'_, AppState>, params: ListParams) -> Result<ItemPage, String> {
    let filter = ListFilter {
        query: params.query.filter(|q| !q.trim().is_empty()),
        kind: params.kind.filter(|kind| kind == "text" || kind == "image"),
        source: params.source.filter(|source| !source.is_empty()),
        pinned_only: params.pinned_only,
    };
    let connection = state.db.lock().map_err(|_| "db lock poisoned".to_string())?;
    let mut page = db::repo::list(
        &connection,
        &filter,
        params.offset.max(0),
        params.limit.clamp(1, 200),
    )
    .map_err(|e| e.to_string())?;
    for item in &mut page.items {
        item.thumb_path = absolute(&state.data_dir, item.thumb_path.take());
    }
    Ok(page)
}

#[tauri::command]
pub fn get_item(state: State<'_, AppState>, id: i64) -> Result<Option<ItemDetail>, String> {
    let connection = state.db.lock().map_err(|_| "db lock poisoned".to_string())?;
    let mut detail = db::repo::get(&connection, id).map_err(|e| e.to_string())?;
    if let Some(detail) = &mut detail {
        detail.base.thumb_path = absolute(&state.data_dir, detail.base.thumb_path.take());
        detail.image_path = absolute(&state.data_dir, detail.image_path.take());
    }
    Ok(detail)
}

#[tauri::command]
pub fn toggle_pin(app: AppHandle, state: State<'_, AppState>, id: i64) -> Result<bool, String> {
    let pinned = {
        let connection = state.db.lock().map_err(|_| "db lock poisoned".to_string())?;
        let current = db::repo::get(&connection, id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "条目不存在".to_string())?;
        let next = !current.base.pinned;
        db::repo::set_pinned(&connection, id, next).map_err(|e| e.to_string())?;
        next
    };
    let _ = app.emit("items://changed", serde_json::json!({ "reason": "pin" }));
    Ok(pinned)
}

#[tauri::command]
pub fn delete_item(app: AppHandle, state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let files = {
        let connection = state.db.lock().map_err(|_| "db lock poisoned".to_string())?;
        db::repo::delete(&connection, id).map_err(|e| e.to_string())?
    };
    if let Some(files) = files {
        storage::remove(&state.data_dir, files.image_path.as_deref());
        storage::remove(&state.data_dir, files.thumb_path.as_deref());
        let _ = app.emit("items://changed", serde_json::json!({ "reason": "delete" }));
    }
    Ok(())
}

#[tauri::command]
pub fn clear_all(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let files = {
        let connection = state.db.lock().map_err(|_| "db lock poisoned".to_string())?;
        db::repo::clear(&connection).map_err(|e| e.to_string())?
    };
    for files in files {
        storage::remove(&state.data_dir, files.image_path.as_deref());
        storage::remove(&state.data_dir, files.thumb_path.as_deref());
    }
    let _ = app.emit("items://changed", serde_json::json!({ "reason": "clear" }));
    Ok(())
}

#[tauri::command]
pub fn copy_item(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    let detail = {
        let connection = state.db.lock().map_err(|_| "db lock poisoned".to_string())?;
        db::repo::get(&connection, id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "条目不存在".to_string())?
    };
    let hash = paste::write_to_clipboard(&state.data_dir, &detail)?;
    state.remember_own_write(hash);
    Ok(())
}

#[tauri::command]
pub fn paste_item(
    app: AppHandle,
    state: State<'_, AppState>,
    params: PasteParams,
) -> Result<PasteResult, String> {
    let detail = {
        let connection = state.db.lock().map_err(|_| "db lock poisoned".to_string())?;
        db::repo::get(&connection, params.id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "条目不存在".to_string())?
    };
    let hash = paste::write_to_clipboard(&state.data_dir, &detail)?;
    state.remember_own_write(hash);

    let previous = state.prev_hwnd();
    window_mgr::hide_panel(&app);

    if !params.auto_paste {
        return Ok(PasteResult {
            pasted: true,
            reason: None,
        });
    }

    paste::restore_foreground(previous);
    std::thread::sleep(std::time::Duration::from_millis(120));
    if paste::send_paste() {
        Ok(PasteResult {
            pasted: true,
            reason: None,
        })
    } else {
        crate::notify::send(&app, "内容已复制，请手动按 Ctrl+V");
        Ok(PasteResult {
            pasted: false,
            reason: Some("自动粘贴失败，内容已复制到剪贴板".into()),
        })
    }
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> SettingsView {
    settings_view(&state)
}

#[tauri::command]
pub fn update_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    patch: Value,
) -> Result<SettingsView, String> {
    let before = state.settings.lock().map(|s| s.clone()).unwrap_or_default();
    let mut next = before.clone();
    next.apply_patch(patch)?;

    if before.hotkey != next.hotkey {
        hotkey::apply(&app, &before.hotkey, &next.hotkey)
            .map_err(|e| format!("热键不可用：{e}"))?;
    }
    if before.autostart != next.autostart {
        if let Err(error) = hotkey::apply_autostart(&app, next.autostart) {
            crate::logging::line(&format!("autostart update failed: {error}"));
        }
    }
    next.save(&state.data_dir)?;
    *state
        .settings
        .lock()
        .map_err(|_| "settings lock poisoned".to_string())? = next.clone();

    if before.max_items != next.max_items || before.max_days != next.max_days {
        watcher::run_cleanup(&app, &next);
    }

    let view = SettingsView {
        settings: next,
        paused: state.is_paused(),
    };
    let _ = app.emit("settings://changed", &view);
    Ok(view)
}

#[tauri::command]
pub fn get_sources(state: State<'_, AppState>) -> Result<Vec<SourceCount>, String> {
    let connection = state.db.lock().map_err(|_| "db lock poisoned".to_string())?;
    db::repo::sources(&connection).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_stats(state: State<'_, AppState>) -> Result<Stats, String> {
    let (total, text_count, image_count, pinned_count) = {
        let connection = state.db.lock().map_err(|_| "db lock poisoned".to_string())?;
        db::repo::counts(&connection).map_err(|e| e.to_string())?
    };
    Ok(Stats {
        total,
        text_count,
        image_count,
        pinned_count,
        disk_bytes: storage::disk_usage(&state.data_dir),
    })
}

#[tauri::command]
pub fn set_paused(app: AppHandle, paused: bool) -> Result<bool, String> {
    tray::apply_pause(&app, paused);
    Ok(paused)
}

#[tauri::command]
pub fn show_main_window(app: AppHandle) -> Result<(), String> {
    window_mgr::show_main(&app).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn hide_panel(app: AppHandle) -> Result<(), String> {
    window_mgr::hide_panel(&app);
    Ok(())
}

#[tauri::command]
pub fn open_logs_dir(state: State<'_, AppState>) -> Result<(), String> {
    let dir = state.data_dir.join("logs");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    #[cfg(windows)]
    let _ = std::process::Command::new("explorer").arg(&dir).spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(&dir).spawn();
    Ok(())
}

#[tauri::command]
pub fn clear_all_data(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    {
        let connection = state.db.lock().map_err(|_| "db lock poisoned".to_string())?;
        let files = db::repo::clear(&connection).map_err(|e| e.to_string())?;
        for files in files {
            storage::remove(&state.data_dir, files.image_path.as_deref());
            storage::remove(&state.data_dir, files.thumb_path.as_deref());
        }
    }
    let _ = std::fs::remove_dir_all(state.data_dir.join("images"));
    let _ = std::fs::remove_dir_all(state.data_dir.join("thumbs"));
    let _ = std::fs::remove_file(state.data_dir.join("config.json"));
    app.restart();
}
```

在 `src-tauri/src/lib.rs` 中加入 `pub mod commands;`。

- [ ] **Step 2: 双窗口配置与权限**

`src-tauri/tauri.conf.json` 完整替换为：

```json
{
  "$schema": "https://schema.tauri.app/config/2",
  "productName": "ClipBox",
  "version": "0.1.0",
  "identifier": "com.clipbox.app",
  "build": {
    "beforeDevCommand": "npm run dev",
    "devUrl": "http://localhost:1420",
    "beforeBuildCommand": "npm run build",
    "frontendDist": "../dist"
  },
  "app": {
    "windows": [
      {
        "label": "main",
        "title": "ClipBox",
        "width": 900,
        "height": 620,
        "minWidth": 720,
        "minHeight": 480,
        "visible": false
      },
      {
        "label": "panel",
        "title": "ClipBox",
        "width": 520,
        "height": 420,
        "resizable": false,
        "decorations": false,
        "alwaysOnTop": true,
        "skipTaskbar": true,
        "visible": false,
        "focus": true
      }
    ],
    "security": {
      "csp": "default-src 'self'; img-src 'self' asset: http://asset.localhost data:; style-src 'self' 'unsafe-inline'; script-src 'self' 'unsafe-inline'; connect-src ipc: http://ipc.localhost",
      "devCsp": "default-src 'self' http://localhost:1420; img-src 'self' asset: http://asset.localhost data:; style-src 'self' 'unsafe-inline'; script-src 'self' 'unsafe-inline' http://localhost:1420; connect-src ipc: http://ipc.localhost ws://localhost:1420 ws://localhost:1421 http://localhost:1420",
      "assetProtocol": {
        "enable": true,
        "scope": ["$APPDATA/**"]
      }
    }
  },
  "bundle": {
    "active": true,
    "targets": ["nsis"],
    "icon": [
      "icons/32x32.png",
      "icons/128x128.png",
      "icons/128x128@2x.png",
      "icons/icon.icns",
      "icons/icon.ico"
    ],
    "windows": {
      "nsis": { "installMode": "currentUser" },
      "webviewInstallMode": { "type": "downloadBootstrapper" }
    }
  }
}
```

`src-tauri/capabilities/default.json` 完整替换为：

```json
{
  "$schema": "../gen/schemas/desktop-schema.json",
  "identifier": "default",
  "description": "Capability for ClipBox windows",
  "windows": ["main", "panel"],
  "permissions": ["core:default"]
}
```

- [ ] **Step 3: 启动流程**

`src-tauri/src/lib.rs` 完整替换为：

```rust
pub mod clip;
pub mod commands;
pub mod db;
pub mod hotkey;
pub mod logging;
pub mod notify;
pub mod paste;
pub mod settings;
pub mod state;
pub mod storage;
pub mod tray;
pub mod window_mgr;

use tauri::Manager;
use tauri_plugin_global_shortcut::ShortcutState;

use crate::state::AppState;

pub fn now_ms() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let silent = std::env::args().any(|arg| arg == "--silent");

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            let _ = window_mgr::show_main(app);
        }))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state == ShortcutState::Pressed {
                        let _ = window_mgr::show_panel(app);
                    }
                })
                .build(),
        )
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--silent"]),
        ))
        .plugin(tauri_plugin_notification::init())
        .setup(move |app| {
            let handle = app.handle().clone();
            let data_dir = handle
                .path()
                .app_data_dir()
                .map_err(|error| format!("无法定位数据目录: {error}"))?;
            std::fs::create_dir_all(&data_dir)?;
            logging::init(&data_dir);

            let (connection, recovered) = db::open_with_recovery(&data_dir.join("clipboard.db"))
                .map_err(|error| format!("数据库初始化失败: {error}"))?;
            if recovered {
                logging::line("database corrupted, rebuilt");
                notify::send(&handle, "历史数据库损坏，已备份并重新创建");
            }

            let settings = settings::Settings::load(&data_dir);
            handle.manage(AppState::new(
                connection,
                data_dir.clone(),
                settings.clone(),
            ));

            clip::watcher::spawn(handle.clone());
            window_mgr::register_panel_events(&handle);
            tray::build(&handle, false)?;

            if let Err(error) = hotkey::register_initial(&handle, &settings.hotkey) {
                logging::line(&format!("hotkey registration failed: {error}"));
                hotkey::report_conflict(&handle, &settings.hotkey);
            }

            clip::watcher::run_cleanup(&handle, &settings);

            if !silent {
                let _ = window_mgr::show_main(&handle);
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_items,
            commands::get_item,
            commands::toggle_pin,
            commands::delete_item,
            commands::clear_all,
            commands::copy_item,
            commands::paste_item,
            commands::get_settings,
            commands::update_settings,
            commands::get_sources,
            commands::get_stats,
            commands::set_paused,
            commands::show_main_window,
            commands::hide_panel,
            commands::open_logs_dir,
            commands::clear_all_data,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
```

`src-tauri/src/main.rs` 保持 Task 1 的内容（调用 `clipbox_lib::run()`）。

- [ ] **Step 4: 编译并验证后端**

```bash
cd src-tauri && cargo test && cargo check
```

Expected: 所有 Rust 测试 PASS；编译通过。

```bash
cd .. && npm run tauri dev
```

Expected:
- 出现主窗口（当前仍是“ClipBox 正在初始化…”占位）。
- 复制一段文字或一张截图，约 1 秒后数据库出现记录：

```bash
sqlite3 "$HOME/Library/Application Support/com.clipbox.app/clipboard.db" \
  "SELECT id, kind, substr(content,1,20), source_app, pinned FROM item ORDER BY id DESC LIMIT 5;"
```

- 按 `Ctrl+Shift+V` 出现 520×420 的面板窗口；再按一次隐藏。
- 托盘图标存在，左键打开主窗口，右键菜单包含“暂停记录”。

停止 dev（Ctrl+C）。

- [ ] **Step 5: 提交**

```bash
git add -A
git commit -m "feat: wire IPC commands, tray, hotkey and dual-window startup"
```

## Task 15: 前端类型、IPC、导航与数据钩子

**Files:**
- Create: `src/lib/types.ts`、`src/lib/ipc.ts`、`src/lib/nav.ts`、`src/lib/nav.test.ts`、`src/hooks/useDebouncedValue.ts`、`src/hooks/useSettings.ts`、`src/hooks/useTheme.ts`、`src/hooks/useItems.ts`
- Create: `src/windows/panel/PanelWindow.tsx`（占位）、`src/windows/main/MainWindow.tsx`（占位）
- Modify: `src/main.tsx`

- [ ] **Step 1: 写失败的导航测试**

`src/lib/nav.test.ts`：

```ts
import { describe, expect, it } from "vitest";
import { clampIndex, moveIndex } from "./nav";

describe("moveIndex", () => {
  it("wraps around both ends", () => {
    expect(moveIndex(0, 3, -1)).toBe(2);
    expect(moveIndex(2, 3, 1)).toBe(0);
    expect(moveIndex(1, 3, 1)).toBe(2);
  });
  it("handles empty lists", () => {
    expect(moveIndex(5, 0, 1)).toBe(0);
  });
});

describe("clampIndex", () => {
  it("keeps index inside bounds", () => {
    expect(clampIndex(9, 3)).toBe(2);
    expect(clampIndex(-2, 3)).toBe(0);
    expect(clampIndex(1, 0)).toBe(0);
  });
});
```

- [ ] **Step 2: 运行测试确认失败**

```bash
npm test
```

Expected: FAIL，提示无法解析 `./nav`。

- [ ] **Step 3: 实现导航与类型**

`src/lib/nav.ts`：

```ts
export function moveIndex(current: number, count: number, delta: number): number {
  if (count <= 0) return 0;
  return (current + delta + count) % count;
}

export function clampIndex(current: number, count: number): number {
  if (count <= 0) return 0;
  return Math.min(Math.max(current, 0), count - 1);
}
```

`src/lib/types.ts`：

```ts
export type ItemKind = "text" | "image";
export type Category = "all" | "text" | "image" | "pinned";
export type Theme = "system" | "light" | "dark";

export interface ItemPreview {
  id: number;
  kind: ItemKind;
  preview: string;
  thumbPath: string | null;
  sourceApp: string | null;
  sourceTitle: string | null;
  width: number | null;
  height: number | null;
  sizeBytes: number | null;
  pinned: boolean;
  createdAt: number;
  updatedAt: number;
}

export interface ItemDetail extends ItemPreview {
  content: string | null;
  imagePath: string | null;
}

export interface ItemPage {
  items: ItemPreview[];
  total: number;
}

export interface Settings {
  hotkey: string;
  autoPaste: boolean;
  maxItems: number;
  maxDays: number;
  maxImageMb: number;
  autostart: boolean;
  theme: Theme;
  blacklist: string[];
}

export interface SettingsView extends Settings {
  paused: boolean;
}

export interface SourceCount {
  source: string;
  count: number;
}

export interface Stats {
  total: number;
  textCount: number;
  imageCount: number;
  pinnedCount: number;
  diskBytes: number;
}

export interface PasteResult {
  pasted: boolean;
  reason: string | null;
}
```

`src/lib/ipc.ts`：

```ts
import { invoke } from "@tauri-apps/api/core";
import type {
  ItemDetail,
  ItemPage,
  PasteResult,
  Settings,
  SettingsView,
  SourceCount,
  Stats,
} from "./types";

export interface ListParams {
  query?: string;
  kind?: "text" | "image";
  source?: string;
  pinnedOnly?: boolean;
  offset: number;
  limit: number;
}

function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  return invoke<T>(command, args);
}

export const api = {
  listItems: (params: ListParams) => call<ItemPage>("list_items", { params }),
  getItem: (id: number) => call<ItemDetail | null>("get_item", { id }),
  togglePin: (id: number) => call<boolean>("toggle_pin", { id }),
  deleteItem: (id: number) => call<void>("delete_item", { id }),
  clearAll: () => call<void>("clear_all"),
  copyItem: (id: number) => call<void>("copy_item", { id }),
  pasteItem: (id: number, autoPaste: boolean) =>
    call<PasteResult>("paste_item", { params: { id, autoPaste } }),
  getSettings: () => call<SettingsView>("get_settings"),
  updateSettings: (patch: Partial<Settings>) =>
    call<SettingsView>("update_settings", { patch }),
  getSources: () => call<SourceCount[]>("get_sources"),
  getStats: () => call<Stats>("get_stats"),
  setPaused: (paused: boolean) => call<boolean>("set_paused", { paused }),
  showMainWindow: () => call<void>("show_main_window"),
  hidePanel: () => call<void>("hide_panel"),
  clearAllData: () => call<void>("clear_all_data"),
  openLogsDir: () => call<void>("open_logs_dir"),
};
```

- [ ] **Step 4: 实现钩子**

`src/hooks/useDebouncedValue.ts`：

```ts
import { useEffect, useState } from "react";

export function useDebouncedValue<T>(value: T, delay: number): T {
  const [debounced, setDebounced] = useState(value);
  useEffect(() => {
    const timer = window.setTimeout(() => setDebounced(value), delay);
    return () => window.clearTimeout(timer);
  }, [value, delay]);
  return debounced;
}
```

`src/hooks/useSettings.ts`：

```ts
import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api } from "../lib/ipc";
import type { SettingsView } from "../lib/types";

export function useSettings() {
  const [settings, setSettings] = useState<SettingsView | null>(null);

  const reload = useCallback(async () => {
    try {
      setSettings(await api.getSettings());
    } catch (error) {
      console.error(error);
    }
  }, []);

  useEffect(() => {
    void reload();
    const unSettings = listen<SettingsView>("settings://changed", (event) =>
      setSettings(event.payload),
    );
    const unPaused = listen<{ paused: boolean }>("recording://paused", (event) =>
      setSettings((current) =>
        current ? { ...current, paused: event.payload.paused } : current,
      ),
    );
    return () => {
      void unSettings.then((off) => off());
      void unPaused.then((off) => off());
    };
  }, [reload]);

  return settings;
}
```

`src/hooks/useTheme.ts`：

```ts
import { useEffect } from "react";
import type { Theme } from "../lib/types";

export function useTheme(theme: Theme = "system") {
  useEffect(() => {
    const media = window.matchMedia("(prefers-color-scheme: dark)");
    const apply = () => {
      const resolved = theme === "system" ? (media.matches ? "dark" : "light") : theme;
      document.documentElement.dataset.theme = resolved;
    };
    apply();
    media.addEventListener("change", apply);
    return () => media.removeEventListener("change", apply);
  }, [theme]);
}
```

`src/hooks/useItems.ts`：

```ts
import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api } from "../lib/ipc";
import type { ItemPreview } from "../lib/types";
import { useDebouncedValue } from "./useDebouncedValue";

interface UseItemsParams {
  query?: string;
  kind?: "all" | "text" | "image";
  source?: string | null;
  pinnedOnly?: boolean;
  pageSize?: number;
}

export function useItems({
  query = "",
  kind = "all",
  source = null,
  pinnedOnly = false,
  pageSize = 100,
}: UseItemsParams = {}) {
  const debouncedQuery = useDebouncedValue(query, 150);
  const [items, setItems] = useState<ItemPreview[]>([]);
  const [total, setTotal] = useState(0);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const loadPage = useCallback(
    async (offset: number, append: boolean) => {
      setLoading(true);
      try {
        const page = await api.listItems({
          query: debouncedQuery.trim() ? debouncedQuery : undefined,
          kind: kind === "all" ? undefined : kind,
          source: source ?? undefined,
          pinnedOnly,
          offset,
          limit: pageSize,
        });
        setItems((previous) => (append ? [...previous, ...page.items] : page.items));
        setTotal(page.total);
        setError(null);
      } catch (reason) {
        setError(String(reason));
      } finally {
        setLoading(false);
      }
    },
    [debouncedQuery, kind, source, pinnedOnly, pageSize],
  );

  useEffect(() => {
    void loadPage(0, false);
  }, [loadPage]);

  useEffect(() => {
    const unlisten = listen("items://changed", () => {
      void loadPage(0, false);
    });
    return () => {
      void unlisten.then((off) => off());
    };
  }, [loadPage]);

  const loadMore = useCallback(() => {
    void loadPage(items.length, true);
  }, [items.length, loadPage]);

  const reload = useCallback(() => loadPage(0, false), [loadPage]);

  return { items, total, loading, error, loadMore, reload };
}
```

- [ ] **Step 5: 窗口占位与路由**

`src/windows/panel/PanelWindow.tsx`：

```tsx
export function PanelWindow() {
  return <div className="p-4 text-sm">ClipBox 面板</div>;
}
```

`src/windows/main/MainWindow.tsx`：

```tsx
export function MainWindow() {
  return <div className="p-4 text-sm">ClipBox 主窗口</div>;
}
```

`src/main.tsx`：

```tsx
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { MainWindow } from "./windows/main/MainWindow";
import { PanelWindow } from "./windows/panel/PanelWindow";
import "./styles/index.css";

const label = getCurrentWindow().label;

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    {label === "panel" ? <PanelWindow /> : <MainWindow />}
  </StrictMode>,
);
```

- [ ] **Step 6: 运行测试与类型检查**

```bash
npm test
npm run typecheck
```

Expected: 4 个测试文件全部 PASS；类型检查无错误。

- [ ] **Step 7: 提交**

```bash
git add -A
git commit -m "feat: add frontend ipc layer, types and data hooks"
```

---

## Task 16: 热键面板 UI

**Files:**
- Create: `src/components/Thumb.tsx`、`src/components/Toast.tsx`
- Modify: `src/windows/panel/PanelWindow.tsx`

- [ ] **Step 1: 实现通用小组件**

`src/components/Thumb.tsx`：

```tsx
import { convertFileSrc } from "@tauri-apps/api/core";
import { ImageIcon, Type } from "lucide-react";
import type { ItemPreview } from "../lib/types";

export function Thumb({
  item,
  className = "",
}: {
  item: ItemPreview;
  className?: string;
}) {
  if (item.kind === "image" && item.thumbPath) {
    return (
      <img
        src={convertFileSrc(item.thumbPath)}
        alt=""
        className={`rounded object-cover ${className}`}
      />
    );
  }
  return (
    <div
      className={`flex items-center justify-center rounded bg-[var(--hover)] text-[var(--muted)] ${className}`}
    >
      {item.kind === "image" ? <ImageIcon size={16} /> : <Type size={16} />}
    </div>
  );
}
```

`src/components/Toast.tsx`：

```tsx
export function Toast({ message }: { message: string | null }) {
  if (!message) return null;
  return (
    <div className="pointer-events-none absolute bottom-14 left-1/2 z-50 -translate-x-1/2 rounded-lg bg-black/80 px-3 py-1.5 text-xs text-white shadow-lg">
      {message}
    </div>
  );
}
```

- [ ] **Step 2: 实现面板**

`src/windows/panel/PanelWindow.tsx` 完整替换为：

```tsx
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { Search, Star, Trash2 } from "lucide-react";
import { api } from "../../lib/ipc";
import { clampIndex, moveIndex } from "../../lib/nav";
import { friendlySource, relativeTime } from "../../lib/format";
import type { ItemPreview } from "../../lib/types";
import { useItems } from "../../hooks/useItems";
import { useSettings } from "../../hooks/useSettings";
import { useTheme } from "../../hooks/useTheme";
import { Thumb } from "../../components/Thumb";
import { Toast } from "../../components/Toast";

export function PanelWindow() {
  const settings = useSettings();
  useTheme(settings?.theme ?? "system");

  const [query, setQuery] = useState("");
  const [selected, setSelected] = useState(0);
  const [toast, setToast] = useState<string | null>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const listRef = useRef<HTMLDivElement>(null);

  const favorites = useItems({ pinnedOnly: true, pageSize: 10 });
  const recent = useItems({ query, pageSize: 100 });

  const recentWithoutFavorites = useMemo(() => {
    const favoriteIds = new Set(favorites.items.map((item) => item.id));
    return recent.items.filter((item) => !favoriteIds.has(item.id));
  }, [favorites.items, recent.items]);

  const visible = useMemo(
    () => [...favorites.items, ...recentWithoutFavorites],
    [favorites.items, recentWithoutFavorites],
  );
  const selectedItem: ItemPreview | undefined = visible[selected];

  const showToast = useCallback((message: string) => {
    setToast(message);
    window.setTimeout(() => setToast(null), 2000);
  }, []);

  useEffect(() => {
    inputRef.current?.focus();
  }, []);

  useEffect(() => {
    setSelected((current) => clampIndex(current, visible.length));
  }, [visible.length]);

  useEffect(() => {
    const unlisten = listen("panel://shown", () => {
      setQuery("");
      setSelected(0);
      window.setTimeout(() => inputRef.current?.focus(), 0);
    });
    return () => {
      void unlisten.then((off) => off());
    };
  }, []);

  useEffect(() => {
    const node = listRef.current?.querySelector<HTMLElement>(
      `[data-index="${selected}"]`,
    );
    node?.scrollIntoView({ block: "nearest" });
  }, [selected]);

  const useItem = useCallback(
    async (item: ItemPreview | undefined) => {
      if (!item) return;
      try {
        const result = await api.pasteItem(item.id, settings?.autoPaste ?? true);
        if (!result.pasted && result.reason) showToast(result.reason);
      } catch (error) {
        showToast(String(error));
      }
    },
    [settings?.autoPaste, showToast],
  );

  const copyItem = useCallback(
    async (item: ItemPreview | undefined) => {
      if (!item) return;
      try {
        await api.copyItem(item.id);
        await api.hidePanel();
      } catch (error) {
        showToast(String(error));
      }
    },
    [showToast],
  );

  const togglePin = useCallback(
    async (item: ItemPreview | undefined) => {
      if (!item) return;
      try {
        await api.togglePin(item.id);
        await Promise.all([favorites.reload(), recent.reload()]);
      } catch (error) {
        showToast(String(error));
      }
    },
    [favorites, recent, showToast],
  );

  const remove = useCallback(
    async (item: ItemPreview | undefined) => {
      if (!item) return;
      try {
        await api.deleteItem(item.id);
        await Promise.all([favorites.reload(), recent.reload()]);
      } catch (error) {
        showToast(String(error));
      }
    },
    [favorites, recent, showToast],
  );

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const target = event.target as HTMLElement;
      const typing =
        target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement;
      if (typing && (event.key === "Delete" || event.key === "Backspace")) {
        return;
      }

      if (event.key === "ArrowDown") {
        event.preventDefault();
        setSelected((current) => moveIndex(current, visible.length, 1));
      } else if (event.key === "ArrowUp") {
        event.preventDefault();
        setSelected((current) => moveIndex(current, visible.length, -1));
      } else if (event.key === "Enter") {
        event.preventDefault();
        if (event.ctrlKey || event.metaKey) {
          void copyItem(selectedItem);
        } else {
          void useItem(selectedItem);
        }
      } else if (event.key === "Escape") {
        event.preventDefault();
        void api.hidePanel();
      } else if (event.key === "Delete") {
        event.preventDefault();
        void remove(selectedItem);
      } else if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "d") {
        event.preventDefault();
        void togglePin(selectedItem);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [visible.length, selectedItem, useItem, copyItem, togglePin, remove]);

  return (
    <div className="relative flex h-full flex-col overflow-hidden bg-[var(--panel)] text-[var(--text)]">
      <div className="flex items-center gap-2 border-b border-[var(--border)] px-4 py-3">
        <Search size={16} className="shrink-0 text-[var(--muted)]" />
        <input
          ref={inputRef}
          value={query}
          onChange={(event) => setQuery(event.target.value)}
          placeholder="搜索剪贴板历史…"
          className="w-full bg-transparent text-sm outline-none placeholder:text-[var(--muted)]"
        />
        <span className="shrink-0 rounded border border-[var(--border)] px-1.5 py-0.5 text-[10px] text-[var(--muted)]">
          Ctrl+Shift+V
        </span>
      </div>

      <div className="min-h-0 flex-1 overflow-y-auto">
        {favorites.items.length > 0 && (
          <div className="px-4 pt-3">
            <div className="mb-2 text-[11px] font-medium text-[var(--muted)]">收藏</div>
            <div className="flex gap-2 overflow-x-auto pb-1">
              {favorites.items.map((item, index) => (
                <button
                  key={item.id}
                  data-index={index}
                  onClick={() => setSelected(index)}
                  onDoubleClick={() => void useItem(item)}
                  className={`flex w-44 shrink-0 flex-col gap-1 rounded-lg border p-2 text-left ${
                    selected === index
                      ? "border-[var(--accent)] bg-[var(--accent-soft)]"
                      : "border-[var(--border)] hover:bg-[var(--hover)]"
                  }`}
                >
                  <Thumb item={item} className="h-16 w-full" />
                  <span className="truncate text-xs">{item.preview}</span>
                  <span className="truncate text-[10px] text-[var(--muted)]">
                    {friendlySource(item.sourceApp)} · {relativeTime(item.updatedAt)}
                  </span>
                </button>
              ))}
            </div>
          </div>
        )}

        <div className="px-4 pt-3 pb-1 text-[11px] font-medium text-[var(--muted)]">最近</div>

        {visible.length === 0 ? (
          <div className="flex h-52 flex-col items-center justify-center gap-2 text-[var(--muted)]">
            <Search size={28} />
            <p className="text-sm">没有找到内容</p>
            <p className="text-xs">复制任意文字或图片后，会出现在这里</p>
          </div>
        ) : (
          <div ref={listRef} className="px-2 pb-2">
            {recentWithoutFavorites.map((item, index) => {
              const itemIndex = favorites.items.length + index;
              return (
                <button
                  key={item.id}
                  data-index={itemIndex}
                  onClick={() => setSelected(itemIndex)}
                  onDoubleClick={() => void useItem(item)}
                  className={`flex w-full items-center gap-3 rounded-lg px-2 py-2 text-left ${
                    selected === itemIndex
                      ? "bg-[var(--accent-soft)]"
                      : "hover:bg-[var(--hover)]"
                  }`}
                >
                  <Thumb item={item} className="h-10 w-12 shrink-0" />
                  <span className="min-w-0 flex-1">
                    <span className="block truncate text-sm">{item.preview}</span>
                    <span className="block truncate text-[11px] text-[var(--muted)]">
                      {friendlySource(item.sourceApp)} · {relativeTime(item.updatedAt)}
                    </span>
                  </span>
                  {item.pinned && (
                    <Star size={12} className="shrink-0 fill-amber-400 text-amber-500" />
                  )}
                </button>
              );
            })}
          </div>
        )}
      </div>

      <div className="flex items-center justify-between border-t border-[var(--border)] px-4 py-2 text-[11px] text-[var(--muted)]">
        <span>↑↓ 选择 · Enter 粘贴 · Ctrl+Enter 复制</span>
        <span className="flex items-center gap-3">
          <button
            onClick={() => void togglePin(selectedItem)}
            title="收藏"
            className="hover:text-[var(--text)]"
          >
            <Star size={13} />
          </button>
          <button
            onClick={() => void remove(selectedItem)}
            title="删除"
            className="hover:text-[var(--text)]"
          >
            <Trash2 size={13} />
          </button>
          <span>Esc 关闭</span>
        </span>
      </div>

      <Toast message={toast} />
    </div>
  );
}
```

- [ ] **Step 3: 类型检查并手动验证**

```bash
npm run typecheck
npm run tauri dev
```

Expected:
- 复制几段文字，按 `Ctrl+Shift+V`，面板列出记录。
- ↑↓ 改变高亮；Enter 后内容被粘贴到原窗口（macOS 首次会请求辅助功能权限）。
- `Ctrl+D` 收藏后条目出现在“收藏”区；Delete 删除。
- 输入关键字，列表在约 150ms 后过滤。
- 截图复制后，条目显示缩略图；双击可粘贴。

- [ ] **Step 4: 提交**

```bash
git add -A
git commit -m "feat: build hotkey panel UI with keyboard navigation"
```

---

## Task 17: 主窗口（侧栏、列表、搜索、分页、右键菜单）

**Files:**
- Create: `src/components/ConfirmDialog.tsx`、`src/components/ContextMenu.tsx`、`src/windows/main/Sidebar.tsx`、`src/windows/main/ItemList.tsx`
- Modify: `src/windows/main/MainWindow.tsx`

- [ ] **Step 1: 实现通用弹窗与菜单**

`src/components/ConfirmDialog.tsx`：

```tsx
export function ConfirmDialog({
  open,
  title,
  body,
  confirmText = "确认",
  danger = false,
  onConfirm,
  onCancel,
}: {
  open: boolean;
  title: string;
  body: string;
  confirmText?: string;
  danger?: boolean;
  onConfirm: () => void;
  onCancel: () => void;
}) {
  if (!open) return null;
  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/30 p-6"
      onClick={onCancel}
    >
      <div
        className="w-full max-w-sm rounded-xl bg-[var(--panel)] p-5 shadow-2xl"
        onClick={(event) => event.stopPropagation()}
      >
        <h3 className="text-base font-semibold">{title}</h3>
        <p className="mt-2 text-sm leading-6 text-[var(--muted)]">{body}</p>
        <div className="mt-5 flex justify-end gap-2 text-sm">
          <button
            onClick={onCancel}
            className="rounded-lg border border-[var(--border)] px-4 py-1.5 hover:bg-[var(--hover)]"
          >
            取消
          </button>
          <button
            onClick={onConfirm}
            className={`rounded-lg px-4 py-1.5 text-white ${
              danger ? "bg-red-500 hover:bg-red-600" : "bg-[var(--accent)] hover:opacity-90"
            }`}
          >
            {confirmText}
          </button>
        </div>
      </div>
    </div>
  );
}
```

`src/components/ContextMenu.tsx`：

```tsx
import { useEffect } from "react";

export interface MenuAction {
  label: string;
  danger?: boolean;
  onClick: () => void;
}

export function ContextMenu({
  x,
  y,
  actions,
  onClose,
}: {
  x: number;
  y: number;
  actions: MenuAction[];
  onClose: () => void;
}) {
  useEffect(() => {
    const close = () => onClose();
    window.addEventListener("click", close);
    window.addEventListener("contextmenu", close);
    return () => {
      window.removeEventListener("click", close);
      window.removeEventListener("contextmenu", close);
    };
  }, [onClose]);

  return (
    <div
      className="fixed z-50 min-w-36 overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--panel)] py-1 text-sm shadow-xl"
      style={{ left: x, top: y }}
      onClick={(event) => event.stopPropagation()}
    >
      {actions.map((action) => (
        <button
          key={action.label}
          onClick={() => {
            action.onClick();
            onClose();
          }}
          className={`block w-full px-3 py-1.5 text-left hover:bg-[var(--hover)] ${
            action.danger ? "text-red-500" : ""
          }`}
        >
          {action.label}
        </button>
      ))}
    </div>
  );
}
```

- [ ] **Step 2: 实现侧栏与列表**

`src/windows/main/Sidebar.tsx`：

```tsx
import type { Category, SourceCount } from "../../lib/types";
import { friendlySource } from "../../lib/format";

const CATEGORIES: { key: Category; label: string }[] = [
  { key: "all", label: "全部" },
  { key: "text", label: "文本" },
  { key: "image", label: "图片" },
  { key: "pinned", label: "收藏" },
];

export function Sidebar({
  category,
  source,
  sources,
  onChangeCategory,
  onChangeSource,
}: {
  category: Category;
  source: string | null;
  sources: SourceCount[];
  onChangeCategory: (category: Category) => void;
  onChangeSource: (source: string) => void;
}) {
  return (
    <aside className="flex w-44 shrink-0 flex-col border-r border-[var(--border)] bg-[var(--panel)] p-2">
      {CATEGORIES.map((entry) => {
        const active = category === entry.key && source === null;
        return (
          <button
            key={entry.key}
            onClick={() => onChangeCategory(entry.key)}
            className={`mb-1 block w-full rounded-lg px-3 py-2 text-left text-sm ${
              active
                ? "bg-[var(--accent-soft)] font-medium text-[var(--accent)]"
                : "hover:bg-[var(--hover)]"
            }`}
          >
            {entry.label}
          </button>
        );
      })}

      <div className="mt-4 px-3 text-[11px] font-medium uppercase tracking-wide text-[var(--muted)]">
        来源
      </div>
      <div className="mt-1 min-h-0 flex-1 overflow-y-auto">
        {sources.slice(0, 10).map((entry) => (
          <button
            key={entry.source}
            onClick={() => onChangeSource(entry.source)}
            className={`block w-full truncate rounded-lg px-3 py-1.5 text-left text-sm ${
              source === entry.source
                ? "bg-[var(--accent-soft)] text-[var(--accent)]"
                : "text-[var(--muted)] hover:bg-[var(--hover)]"
            }`}
          >
            {friendlySource(entry.source)}
            <span className="ml-1 text-[10px] opacity-70">{entry.count}</span>
          </button>
        ))}
      </div>
    </aside>
  );
}
```

`src/windows/main/ItemList.tsx`：

```tsx
import { ImageIcon, Star } from "lucide-react";
import { convertFileSrc } from "@tauri-apps/api/core";
import type { MouseEvent as ReactMouseEvent } from "react";
import type { ItemPreview } from "../../lib/types";
import { friendlySource, relativeTime } from "../../lib/format";

export function ItemList({
  items,
  total,
  loading,
  selectedId,
  onSelect,
  onOpen,
  onContextMenu,
  onLoadMore,
}: {
  items: ItemPreview[];
  total: number;
  loading: boolean;
  selectedId: number | null;
  onSelect: (id: number) => void;
  onOpen: (item: ItemPreview) => void;
  onContextMenu: (event: ReactMouseEvent, item: ItemPreview) => void;
  onLoadMore: () => void;
}) {
  if (!loading && items.length === 0) {
    return (
      <div className="flex flex-1 flex-col items-center justify-center gap-2 text-[var(--muted)]">
        <ImageIcon size={32} />
        <p className="text-sm">还没有剪贴板记录</p>
        <p className="text-xs">复制文字或图片后，它们会出现在这里</p>
      </div>
    );
  }

  return (
    <div className="min-h-0 flex-1 overflow-y-auto p-2">
      {items.map((item) => (
        <button
          key={item.id}
          onClick={() => onSelect(item.id)}
          onDoubleClick={() => onOpen(item)}
          onContextMenu={(event) => onContextMenu(event, item)}
          className={`mb-1 flex w-full items-center gap-3 rounded-lg px-3 py-2 text-left ${
            selectedId === item.id ? "bg-[var(--accent-soft)]" : "hover:bg-[var(--hover)]"
          }`}
        >
          <div className="flex h-11 w-14 shrink-0 items-center justify-center overflow-hidden rounded bg-[var(--hover)]">
            {item.kind === "image" && item.thumbPath ? (
              <img
                src={convertFileSrc(item.thumbPath)}
                alt=""
                className="h-full w-full object-cover"
              />
            ) : (
              <span className="text-[10px] text-[var(--muted)]">文本</span>
            )}
          </div>
          <span className="min-w-0 flex-1">
            <span className="block truncate text-sm">{item.preview}</span>
            <span className="block truncate text-[11px] text-[var(--muted)]">
              {friendlySource(item.sourceApp)} · {relativeTime(item.updatedAt)}
              {item.kind === "image" && item.width && item.height
                ? ` · ${item.width}×${item.height}`
                : ""}
            </span>
          </span>
          {item.pinned && (
            <Star size={14} className="shrink-0 fill-amber-400 text-amber-500" />
          )}
        </button>
      ))}

      {items.length < total && (
        <div className="flex justify-center py-3">
          <button
            onClick={onLoadMore}
            disabled={loading}
            className="rounded-lg border border-[var(--border)] px-4 py-1.5 text-xs text-[var(--muted)] hover:bg-[var(--hover)] disabled:opacity-50"
          >
            {loading ? "加载中…" : `加载更多（${items.length}/${total}）`}
          </button>
        </div>
      )}
    </div>
  );
}
```

- [ ] **Step 3: 实现主窗口**

`src/windows/main/MainWindow.tsx` 完整替换为：

```tsx
import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { Search, Settings, Trash2 } from "lucide-react";
import { api } from "../../lib/ipc";
import { useItems } from "../../hooks/useItems";
import { useSettings } from "../../hooks/useSettings";
import { useTheme } from "../../hooks/useTheme";
import type { Category, ItemPreview, SourceCount } from "../../lib/types";
import { ContextMenu, type MenuAction } from "../../components/ContextMenu";
import { ConfirmDialog } from "../../components/ConfirmDialog";
import { Toast } from "../../components/Toast";
import { ItemList } from "./ItemList";
import { Sidebar } from "./Sidebar";
import { SettingsPage } from "./SettingsPage";

export function MainWindow() {
  const settings = useSettings();
  useTheme(settings?.theme ?? "system");

  const [view, setView] = useState<"history" | "settings">("history");
  const [category, setCategory] = useState<Category>("all");
  const [source, setSource] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [sources, setSources] = useState<SourceCount[]>([]);
  const [selectedId, setSelectedId] = useState<number | null>(null);
  const [menu, setMenu] = useState<{ x: number; y: number; item: ItemPreview } | null>(null);
  const [confirmClear, setConfirmClear] = useState(false);
  const [toast, setToast] = useState<string | null>(null);
  const searchRef = useRef<HTMLInputElement>(null);

  const kind = category === "text" || category === "image" ? category : "all";
  const { items, total, loading, loadMore, reload } = useItems({
    query,
    kind,
    source,
    pinnedOnly: category === "pinned",
  });

  const showToast = useCallback((message: string) => {
    setToast(message);
    window.setTimeout(() => setToast(null), 2000);
  }, []);

  const reloadSources = useCallback(() => {
    api
      .getSources()
      .then(setSources)
      .catch(() => undefined);
  }, []);

  useEffect(() => {
    reloadSources();
    const unItems = listen("items://changed", reloadSources);
    const unNav = listen("nav://settings", () => setView("settings"));
    const unStorage = listen<{ message: string }>("storage://error", (event) =>
      showToast(event.payload.message),
    );
    return () => {
      void unItems.then((off) => off());
      void unNav.then((off) => off());
      void unStorage.then((off) => off());
    };
  }, [reloadSources, showToast]);

  const copyItem = useCallback(
    async (item: ItemPreview) => {
      try {
        await api.copyItem(item.id);
        showToast("已复制到剪贴板");
      } catch (error) {
        showToast(String(error));
      }
    },
    [showToast],
  );

  const togglePin = useCallback(
    async (item: ItemPreview) => {
      try {
        await api.togglePin(item.id);
        await reload();
      } catch (error) {
        showToast(String(error));
      }
    },
    [reload, showToast],
  );

  const deleteItem = useCallback(
    async (id: number) => {
      try {
        await api.deleteItem(id);
        if (selectedId === id) setSelectedId(null);
        await reload();
        showToast("已删除");
      } catch (error) {
        showToast(String(error));
      }
    },
    [reload, selectedId, showToast],
  );

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const typing =
        event.target instanceof HTMLInputElement ||
        event.target instanceof HTMLTextAreaElement;
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "f") {
        event.preventDefault();
        searchRef.current?.focus();
      } else if ((event.ctrlKey || event.metaKey) && event.key === ",") {
        event.preventDefault();
        setView("settings");
      } else if (event.key === "Escape") {
        setMenu(null);
        setConfirmClear(false);
      } else if (event.key === "Delete" && !typing && selectedId !== null) {
        event.preventDefault();
        void deleteItem(selectedId);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [selectedId, deleteItem]);

  const actions: MenuAction[] = menu
    ? [
        { label: "复制", onClick: () => void copyItem(menu.item) },
        {
          label: menu.item.pinned ? "取消收藏" : "收藏",
          onClick: () => void togglePin(menu.item),
        },
        { label: "删除", danger: true, onClick: () => void deleteItem(menu.item.id) },
      ]
    : [];

  if (view === "settings") {
    return <SettingsPage onBack={() => setView("history")} onToast={showToast} />;
  }

  return (
    <div className="relative flex h-full bg-[var(--bg)] text-[var(--text)]">
      <Sidebar
        category={category}
        source={source}
        sources={sources}
        onChangeCategory={(next) => {
          setCategory(next);
          setSource(null);
        }}
        onChangeSource={(next) => {
          setSource(next);
          setCategory("all");
        }}
      />

      <div className="flex min-w-0 flex-1 flex-col">
        <header className="flex items-center gap-3 border-b border-[var(--border)] bg-[var(--panel)] px-4 py-3">
          <div className="flex min-w-0 flex-1 items-center gap-2 rounded-lg bg-[var(--hover)] px-3 py-2">
            <Search size={16} className="shrink-0 text-[var(--muted)]" />
            <input
              ref={searchRef}
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              placeholder="搜索文本内容…"
              className="w-full bg-transparent text-sm outline-none placeholder:text-[var(--muted)]"
            />
          </div>
          {settings?.paused && (
            <span className="rounded-full bg-amber-100 px-2 py-1 text-[11px] text-amber-700">
              已暂停记录
            </span>
          )}
          <button
            onClick={() => setConfirmClear(true)}
            title="清空历史"
            className="rounded-lg p-2 text-[var(--muted)] hover:bg-[var(--hover)] hover:text-red-500"
          >
            <Trash2 size={18} />
          </button>
          <button
            onClick={() => setView("settings")}
            title="设置"
            className="rounded-lg p-2 text-[var(--muted)] hover:bg-[var(--hover)] hover:text-[var(--text)]"
          >
            <Settings size={18} />
          </button>
        </header>

        <ItemList
          items={items}
          total={total}
          loading={loading}
          selectedId={selectedId}
          onSelect={setSelectedId}
          onOpen={(item) => void copyItem(item)}
          onContextMenu={(event, item) => {
            event.preventDefault();
            setSelectedId(item.id);
            setMenu({ x: event.clientX, y: event.clientY, item });
          }}
          onLoadMore={loadMore}
        />
      </div>

      {menu && (
        <ContextMenu
          x={menu.x}
          y={menu.y}
          actions={actions}
          onClose={() => setMenu(null)}
        />
      )}

      <ConfirmDialog
        open={confirmClear}
        title="清空剪贴板历史？"
        body="所有历史记录和图片文件都会被删除，收藏的内容也会一并清除。此操作不可撤销。"
        confirmText="清空"
        danger
        onCancel={() => setConfirmClear(false)}
        onConfirm={() => {
          setConfirmClear(false);
          void api
            .clearAll()
            .then(() => showToast("历史已清空"))
            .catch((error) => showToast(String(error)));
        }}
      />

      <Toast message={toast} />
    </div>
  );
}
```

注意：`SettingsPage` 在 Task 18 创建；本任务先创建占位文件 `src/windows/main/SettingsPage.tsx`：

```tsx
export function SettingsPage({
  onBack,
}: {
  onBack: () => void;
  onToast: (message: string) => void;
}) {
  return (
    <div className="p-6 text-sm">
      <button onClick={onBack} className="text-[var(--accent)]">
        返回
      </button>
    </div>
  );
}
```

- [ ] **Step 4: 类型检查与手动验证**

```bash
npm run typecheck
npm run tauri dev
```

Expected:
- 主窗口左侧分类与来源可点击筛选；顶部搜索即时过滤。
- 双击条目复制，右上角提示“已复制到剪贴板”。
- 右键出现菜单：复制 / 收藏 / 删除；收藏后星标出现。
- 列表超过 100 条时显示“加载更多”。
- Delete 键删除选中条目。

- [ ] **Step 5: 提交**

```bash
git add -A
git commit -m "feat: build main window with sidebar, search and pagination"
```

---

## Task 18: 详情弹层与设置页

**Files:**
- Create: `src/windows/main/DetailOverlay.tsx`
- Modify: `src/windows/main/MainWindow.tsx`、`src/windows/main/SettingsPage.tsx`

- [ ] **Step 1: 实现详情弹层**

`src/windows/main/DetailOverlay.tsx`：

```tsx
import { useEffect, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { Copy, X } from "lucide-react";
import { api } from "../../lib/ipc";
import type { ItemDetail, ItemPreview } from "../../lib/types";
import { formatBytes, friendlySource, kindLabel, relativeTime } from "../../lib/format";

export function DetailOverlay({
  item,
  onClose,
  onToast,
}: {
  item: ItemPreview;
  onClose: () => void;
  onToast: (message: string) => void;
}) {
  const [detail, setDetail] = useState<ItemDetail | null>(null);

  useEffect(() => {
    api
      .getItem(item.id)
      .then(setDetail)
      .catch((error) => onToast(String(error)));
  }, [item.id, onToast]);

  return (
    <div
      className="fixed inset-0 z-40 flex items-center justify-center bg-black/40 p-8"
      onClick={onClose}
    >
      <div
        className="flex max-h-full w-full max-w-2xl flex-col overflow-hidden rounded-xl bg-[var(--panel)] shadow-2xl"
        onClick={(event) => event.stopPropagation()}
      >
        <div className="flex items-center justify-between border-b border-[var(--border)] px-4 py-3">
          <div className="min-w-0 text-sm">
            <span className="font-medium">{kindLabel(item.kind)}</span>
            <span className="ml-2 text-[var(--muted)]">
              {friendlySource(item.sourceApp)} · {relativeTime(item.updatedAt)}
            </span>
          </div>
          <button
            onClick={onClose}
            className="rounded p-1 text-[var(--muted)] hover:bg-[var(--hover)]"
          >
            <X size={18} />
          </button>
        </div>

        <div className="min-h-0 flex-1 overflow-auto p-4">
          {!detail ? (
            <p className="text-sm text-[var(--muted)]">加载中…</p>
          ) : detail.kind === "text" ? (
            <pre className="whitespace-pre-wrap break-words font-sans text-sm">
              {detail.content}
            </pre>
          ) : detail.imagePath ? (
            <img
              src={convertFileSrc(detail.imagePath)}
              alt=""
              className="mx-auto max-h-[60vh] rounded object-contain"
            />
          ) : (
            <p className="text-sm text-red-500">图片文件已丢失</p>
          )}
        </div>

        <div className="flex items-center justify-between border-t border-[var(--border)] px-4 py-3 text-xs text-[var(--muted)]">
          <span>
            {detail?.width && detail.height ? `${detail.width}×${detail.height}` : ""}
            {detail?.sizeBytes ? ` · ${formatBytes(detail.sizeBytes)}` : ""}
          </span>
          <button
            onClick={() => {
              void api
                .copyItem(item.id)
                .then(() => onToast("已复制到剪贴板"))
                .catch((error) => onToast(String(error)));
            }}
            className="flex items-center gap-1 rounded-lg bg-[var(--accent)] px-3 py-1.5 text-white hover:opacity-90"
          >
            <Copy size={14} />
            复制
          </button>
        </div>
      </div>
    </div>
  );
}
```

在主窗口右键菜单中加入“查看详情”，并在组件树中渲染弹层。修改 `MainWindow.tsx`：

```tsx
// 1) 新增 import
import { DetailOverlay } from "./DetailOverlay";
import type { ItemPreview } from "../../lib/types"; // 已有类型 import 可合并

// 2) 新增状态（放在 menu 状态之后）
const [detail, setDetail] = useState<ItemPreview | null>(null);

// 3) 在 actions 数组中加入
{ label: "查看详情", onClick: () => setDetail(menu.item) },

// 4) 在 <ConfirmDialog ... /> 之前渲染
{detail && (
  <DetailOverlay
    item={detail}
    onClose={() => setDetail(null)}
    onToast={showToast}
  />
)}
```

Esc 关闭详情：在主窗口的 `onKey` 中，`event.key === "Escape"` 分支追加 `setDetail(null);`。

- [ ] **Step 2: 实现设置页**

`src/windows/main/SettingsPage.tsx` 完整替换为：

```tsx
import { useCallback, useEffect, useState } from "react";
import type { ReactNode } from "react";
import { listen } from "@tauri-apps/api/event";
import { ArrowLeft, FolderOpen, Trash2 } from "lucide-react";
import { api } from "../../lib/ipc";
import { formatBytes } from "../../lib/format";
import type { Settings, SettingsView, Stats } from "../../lib/types";
import { ConfirmDialog } from "../../components/ConfirmDialog";
import { Toast } from "../../components/Toast";

export function SettingsPage({
  onBack,
  onToast,
}: {
  onBack: () => void;
  onToast: (message: string) => void;
}) {
  const [view, setView] = useState<SettingsView | null>(null);
  const [blacklistText, setBlacklistText] = useState("");
  const [stats, setStats] = useState<Stats | null>(null);
  const [saving, setSaving] = useState(false);
  const [confirmClear, setConfirmClear] = useState(false);
  const [conflict, setConflict] = useState<string | null>(null);
  const [toast, setToast] = useState<string | null>(null);

  const notify = useCallback(
    (message: string) => {
      setToast(message);
      onToast(message);
      window.setTimeout(() => setToast(null), 2000);
    },
    [onToast],
  );

  const load = useCallback(async () => {
    try {
      const current = await api.getSettings();
      setView(current);
      setBlacklistText(current.blacklist.join("\n"));
      api
        .getStats()
        .then(setStats)
        .catch(() => undefined);
    } catch (error) {
      notify(String(error));
    }
  }, [notify]);

  useEffect(() => {
    void load();
    const unConflict = listen<{ accelerator: string }>("hotkey://conflict", (event) =>
      setConflict(event.payload.accelerator),
    );
    const unItems = listen("items://changed", () => {
      api
        .getStats()
        .then(setStats)
        .catch(() => undefined);
    });
    return () => {
      void unConflict.then((off) => off());
      void unItems.then((off) => off());
    };
  }, [load]);

  if (!view) {
    return <div className="p-6 text-sm text-[var(--muted)]">加载中…</div>;
  }

  const patch = (values: Partial<SettingsView>) =>
    setView((current) => (current ? { ...current, ...values } : current));

  const save = async () => {
    setSaving(true);
    try {
      const payload: Partial<Settings> = {
        hotkey: view.hotkey,
        autoPaste: view.autoPaste,
        maxItems: view.maxItems,
        maxDays: view.maxDays,
        maxImageMb: view.maxImageMb,
        autostart: view.autostart,
        theme: view.theme,
        blacklist: blacklistText.split(/\r?\n/),
      };
      const saved = await api.updateSettings(payload);
      setView(saved);
      setBlacklistText(saved.blacklist.join("\n"));
      setConflict(null);
      notify("设置已保存");
    } catch (error) {
      notify(String(error));
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="relative flex h-full flex-col bg-[var(--bg)] text-[var(--text)]">
      <header className="flex items-center gap-3 border-b border-[var(--border)] bg-[var(--panel)] px-4 py-3">
        <button
          onClick={onBack}
          className="flex items-center gap-1 rounded-lg px-2 py-1 text-sm text-[var(--muted)] hover:bg-[var(--hover)]"
        >
          <ArrowLeft size={16} />
          返回
        </button>
        <span className="text-sm font-medium">设置</span>
        <button
          onClick={() => void save()}
          disabled={saving}
          className="ml-auto rounded-lg bg-[var(--accent)] px-4 py-1.5 text-sm text-white hover:opacity-90 disabled:opacity-50"
        >
          {saving ? "保存中…" : "保存"}
        </button>
      </header>

      <div className="min-h-0 flex-1 overflow-y-auto p-5">
        <div className="mx-auto max-w-2xl space-y-5">
          {conflict && (
            <div className="rounded-lg border border-red-200 bg-red-50 px-4 py-3 text-sm text-red-600">
              热键 {conflict} 被其他程序占用，请更换后保存。
            </div>
          )}

          <Section title="通用">
            <Row label="全局热键" hint="例如 Ctrl+Shift+V；冲突时请更换">
              <input
                value={view.hotkey}
                onChange={(event) => patch({ hotkey: event.target.value })}
                className="w-44 rounded-lg border border-[var(--border)] bg-[var(--panel)] px-3 py-1.5 text-sm outline-none focus:border-[var(--accent)]"
              />
            </Row>
            <Row label="选中后自动粘贴" hint="关闭后仅复制到剪贴板">
              <Toggle
                checked={view.autoPaste}
                onChange={(autoPaste) => patch({ autoPaste })}
              />
            </Row>
            <Row label="开机自启" hint="静默启动到托盘">
              <Toggle
                checked={view.autostart}
                onChange={(autostart) => patch({ autostart })}
              />
            </Row>
            <Row label="主题">
              <select
                value={view.theme}
                onChange={(event) =>
                  patch({ theme: event.target.value as Settings["theme"] })
                }
                className="rounded-lg border border-[var(--border)] bg-[var(--panel)] px-3 py-1.5 text-sm outline-none"
              >
                <option value="system">跟随系统</option>
                <option value="light">浅色</option>
                <option value="dark">深色</option>
              </select>
            </Row>
          </Section>

          <Section title="保留策略">
            <Row label="最多保留条数" hint="100–5000，收藏项不受限制">
              <NumberInput
                value={view.maxItems}
                min={100}
                max={5000}
                onChange={(maxItems) => patch({ maxItems })}
              />
            </Row>
            <Row label="最多保留天数" hint="0 表示不限">
              <NumberInput
                value={view.maxDays}
                min={0}
                max={365}
                onChange={(maxDays) => patch({ maxDays })}
              />
            </Row>
            <Row label="单张图片上限" hint="MB，超出不记录">
              <NumberInput
                value={view.maxImageMb}
                min={1}
                max={100}
                onChange={(maxImageMb) => patch({ maxImageMb })}
              />
            </Row>
          </Section>

          <Section title="敏感内容">
            <Row label="不记录以下应用" hint="每行一个进程名，大小写不敏感">
              <textarea
                value={blacklistText}
                onChange={(event) => setBlacklistText(event.target.value)}
                rows={5}
                className="w-full rounded-lg border border-[var(--border)] bg-[var(--panel)] px-3 py-2 font-mono text-xs outline-none focus:border-[var(--accent)]"
              />
            </Row>
          </Section>

          <Section title="存储">
            <div className="grid grid-cols-2 gap-3 text-sm sm:grid-cols-4">
              <Stat label="总条目" value={stats ? String(stats.total) : "—"} />
              <Stat label="文本" value={stats ? String(stats.textCount) : "—"} />
              <Stat label="图片" value={stats ? String(stats.imageCount) : "—"} />
              <Stat label="占用空间" value={stats ? formatBytes(stats.diskBytes) : "—"} />
            </div>
            <div className="mt-3 flex flex-wrap gap-2">
              <button
                onClick={() => {
                  void api
                    .openLogsDir()
                    .catch((error) => notify(String(error)));
                }}
                className="flex items-center gap-1 rounded-lg border border-[var(--border)] px-3 py-1.5 text-sm hover:bg-[var(--hover)]"
              >
                <FolderOpen size={14} />
                打开日志目录
              </button>
              <button
                onClick={() => setConfirmClear(true)}
                className="flex items-center gap-1 rounded-lg border border-red-200 px-3 py-1.5 text-sm text-red-500 hover:bg-red-50"
              >
                <Trash2 size={14} />
                清除全部数据
              </button>
            </div>
          </Section>
        </div>
      </div>

      <ConfirmDialog
        open={confirmClear}
        title="清除全部数据？"
        body="将删除所有历史记录、图片和设置，并立即重启应用。此操作不可撤销。"
        confirmText="清除并重启"
        danger
        onCancel={() => setConfirmClear(false)}
        onConfirm={() => {
          setConfirmClear(false);
          void api.clearAllData().catch((error) => notify(String(error)));
        }}
      />

      <Toast message={toast} />
    </div>
  );
}

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="rounded-xl border border-[var(--border)] bg-[var(--panel)] p-4">
      <h2 className="mb-3 text-sm font-semibold">{title}</h2>
      <div className="space-y-3">{children}</div>
    </section>
  );
}

function Row({
  label,
  hint,
  children,
}: {
  label: string;
  hint?: string;
  children: ReactNode;
}) {
  return (
    <div className="flex items-start justify-between gap-4">
      <div className="min-w-0">
        <div className="text-sm">{label}</div>
        {hint && <div className="mt-0.5 text-[11px] text-[var(--muted)]">{hint}</div>}
      </div>
      <div className="shrink-0">{children}</div>
    </div>
  );
}

function Toggle({
  checked,
  onChange,
}: {
  checked: boolean;
  onChange: (checked: boolean) => void;
}) {
  return (
    <button
      onClick={() => onChange(!checked)}
      className={`relative h-6 w-11 rounded-full transition ${
        checked ? "bg-[var(--accent)]" : "bg-[var(--border)]"
      }`}
      role="switch"
      aria-checked={checked}
    >
      <span
        className={`absolute top-0.5 h-5 w-5 rounded-full bg-white shadow transition ${
          checked ? "left-[22px]" : "left-0.5"
        }`}
      />
    </button>
  );
}

function NumberInput({
  value,
  min,
  max,
  onChange,
}: {
  value: number;
  min: number;
  max: number;
  onChange: (value: number) => void;
}) {
  return (
    <input
      type="number"
      value={value}
      min={min}
      max={max}
      onChange={(event) => onChange(Number(event.target.value))}
      className="w-24 rounded-lg border border-[var(--border)] bg-[var(--panel)] px-3 py-1.5 text-sm outline-none focus:border-[var(--accent)]"
    />
  );
}

function Stat({ label, value }: { label: string; value: string }) {
  return (
    <div className="rounded-lg bg-[var(--hover)] p-3">
      <div className="text-[11px] text-[var(--muted)]">{label}</div>
      <div className="mt-1 text-base font-semibold">{value}</div>
    </div>
  );
}
```

- [ ] **Step 3: 类型检查与手动验证**

```bash
npm run typecheck
npm run tauri dev
```

Expected:
- 右键“查看详情”打开弹层，文本可滚动、图片显示原图。
- 设置页可修改热键、开关、保留策略、黑名单与主题；保存后提示“设置已保存”。
- 把热键改成已被占用的组合（如 `Ctrl+C`）再保存，会提示不可用，旧热键仍生效。
- 统计数字随复制/删除变化；清除全部数据会重启应用。

- [ ] **Step 4: 提交**

```bash
git add -A
git commit -m "feat: add detail overlay and settings page"
```

---

## Task 19: 主题、暂停状态与错误提示收尾

**Files:**
- Modify: `src/windows/panel/PanelWindow.tsx`、`src/windows/main/MainWindow.tsx`、`src/windows/main/SettingsPage.tsx`、`src/styles/index.css`

- [ ] **Step 1: 面板暂停提示与错误提示**

在 `PanelWindow.tsx` 中：

1. 在 `useSettings()` 之后引入暂停状态展示：在搜索框右侧加入暂停徽标。

```tsx
{settings?.paused && (
  <span className="shrink-0 rounded-full bg-amber-100 px-2 py-0.5 text-[10px] text-amber-700">
    已暂停
  </span>
)}
```

2. 订阅存储错误事件，在 `useEffect`（`panel://shown` 的那个）旁边增加：

```tsx
useEffect(() => {
  const unlisten = listen<{ message: string }>("storage://error", (event) =>
    showToast(event.payload.message),
  );
  return () => {
    void unlisten.then((off) => off());
  };
}, [showToast]);
```

- [ ] **Step 2: 主窗口深色主题细节**

在 `src/styles/index.css` 末尾追加：

```css
:root[data-theme="dark"] .bg-amber-100 {
  background-color: rgba(251, 191, 36, 0.15);
}

:root[data-theme="dark"] .text-amber-700 {
  color: #fbbf24;
}

:root[data-theme="dark"] .bg-red-50 {
  background-color: rgba(239, 68, 68, 0.12);
}

:root[data-theme="dark"] .border-red-200 {
  border-color: rgba(239, 68, 68, 0.35);
}
```

- [ ] **Step 3: 设置页主题即时预览**

在 `SettingsPage.tsx` 中把主题选择改为保存后即时应用：`save()` 成功后将

```tsx
const saved = await api.updateSettings(payload);
```

改为：

```tsx
const saved = await api.updateSettings(payload);
document.documentElement.dataset.theme =
  saved.theme === "system"
    ? window.matchMedia("(prefers-color-scheme: dark)").matches
      ? "dark"
      : "light"
    : saved.theme;
```

- [ ] **Step 4: 类型检查与手动验证**

```bash
npm run typecheck
npm run tauri dev
```

Expected:
- 托盘右键“暂停记录”后，托盘提示变为“ClipBox（已暂停记录）”，主窗口顶部与面板出现“已暂停”标识；新复制内容不再入库。
- 设置页切换深色主题并保存，两个窗口都立即变暗。
- 人为写满保留条数后复制新内容，旧条目被清理。

- [ ] **Step 5: 提交**

```bash
git add -A
git commit -m "feat: polish themes, pause indicator and error toasts"
```

---

## Task 20: CI、README、文档同步与最终验收

**Files:**
- Create: `.github/workflows/build-windows.yml`、`README.md`
- Modify: `docs/superpowers/specs/2026-11-29-clipbox-design.md`（仅在实现与规格仍有出入时补充）

- [ ] **Step 1: 添加 Windows 构建工作流**

`.github/workflows/build-windows.yml`：

```yaml
name: build-windows

on:
  push:
    branches: [main]
    tags: ["v*"]
  pull_request:
  workflow_dispatch:

jobs:
  build:
    runs-on: windows-latest
    steps:
      - uses: actions/checkout@v4

      - uses: actions/setup-node@v4
        with:
          node-version: 22
          cache: npm

      - uses: dtolnay/rust-toolchain@stable

      - uses: swatinem/rust-cache@v2
        with:
          workspaces: src-tauri -> target

      - run: npm ci
      - run: npm run typecheck
      - run: npm test

      - run: cargo test
        working-directory: src-tauri

      - run: npm run tauri build

      - name: Generate SHA256SUMS
        if: startsWith(github.ref, 'refs/tags/v')
        shell: pwsh
        run: |
          Get-FileHash src-tauri/target/release/bundle/nsis/*.exe -Algorithm SHA256 |
            ForEach-Object { "$($_.Hash.ToLower())  $($_.Path | Split-Path -Leaf)" } |
            Out-File -Encoding ascii src-tauri/target/release/bundle/nsis/SHA256SUMS.txt

      - uses: actions/upload-artifact@v4
        with:
          name: clipbox-windows
          path: src-tauri/target/release/bundle/nsis/*.exe

      - uses: softprops/action-gh-release@v2
        if: startsWith(github.ref, 'refs/tags/v')
        with:
          files: |
            src-tauri/target/release/bundle/nsis/*.exe
            src-tauri/target/release/bundle/nsis/SHA256SUMS.txt
        draft: true
```

- [ ] **Step 2: 编写 README**

`README.md`：

```markdown
# ClipBox

ClipBox 是一个 Windows 平台的本地剪贴板历史工具。自动记录复制的文字与图片，按 `Ctrl+Shift+V` 唤出面板，键盘选中即可粘贴回原窗口。

## 功能

- 自动记录文本与图片，重复内容自动去重
- 全局热键面板：↑↓ 选择、Enter 粘贴、Ctrl+Enter 复制、Ctrl+D 收藏、Delete 删除
- 主窗口：分类/来源筛选、搜索、收藏、详情预览、分页
- 敏感保护：尊重 Windows 剪贴板隐私格式，支持应用黑名单与一键暂停记录
- 自动清理：可配置条数、天数与单图大小上限，收藏项豁免
- 托盘常驻、开机自启、单实例

## 隐私

- 完全离线，不发起任何网络请求
- 数据只保存在本机：`%APPDATA%\com.clipbox.app`
- 不收集统计、不需要账号

## 安装

从 Releases 下载 `ClipBox_x.y.z_x64-setup.exe`，双击安装。Windows 10 1809+ / Windows 11（x64）。

首次运行若 SmartScreen 提示，属于未签名应用的正常现象，可选择“更多信息 → 仍要运行”。

## 开发

```bash
npm install
npm run tauri dev
```

要求：Node 22+、Rust stable、macOS 需 Xcode Command Line Tools。

构建本机应用（macOS 上验证编译）：

```bash
npm run tauri build -- --no-bundle
```

Windows 安装包由 GitHub Actions 的 `build-windows` 工作流生成。

## 测试

```bash
npm test
npm run typecheck
cd src-tauri && cargo test
```

## 快捷键

| 位置 | 快捷键 | 行为 |
|---|---|---|
| 全局 | Ctrl+Shift+V | 显示/隐藏面板 |
| 面板 | ↑ / ↓ | 移动选择 |
| 面板 | Enter | 粘贴 |
| 面板 | Ctrl+Enter | 仅复制 |
| 面板 | Ctrl+D | 收藏/取消收藏 |
| 面板 | Delete | 删除 |
| 主窗口 | Ctrl+F | 聚焦搜索 |
| 主窗口 | Ctrl+, | 打开设置 |

## 免责声明

ClipBox 是本地工具，自动粘贴依赖模拟键盘输入。如遇安全软件拦截，请在设置中关闭“选中后自动粘贴”，改为手动 Ctrl+V。
```

- [ ] **Step 3: 最终验收**

```bash
npm test
npm run typecheck
cd src-tauri && cargo test && cargo check && cd ..
npm run tauri dev
```

逐项确认：

- [ ] 复制文本与图片，面板/主窗口均可见；重复复制去重置顶。
- [ ] 热键显示/隐藏面板；失焦自动隐藏。
- [ ] 自动粘贴在记事本可用；关闭后仅复制。
- [ ] 收藏项固定顶部，清空历史/自动清理后仍存在（清空历史会删除收藏，符合规格）。
- [ ] 搜索、分类、来源筛选、分页、右键菜单、详情弹层。
- [ ] 设置保存、热键冲突提示、开机自启开关、主题切换、暂停记录。
- [ ] 托盘菜单、左键主窗口、单实例。
- [ ] 数据目录结构与 README 一致。

Windows 实机（或 CI 产物）额外确认：

- [ ] NSIS 安装包可安装/卸载。
- [ ] 黑名单应用（如 1Password）复制内容不记录。
- [ ] 自动粘贴到记事本、浏览器、终端。
- [ ] 开机自启静默启动。
- [ ] 多显示器与高 DPI 定位正确。
- [ ] 安装包体积 ≤ 15MB。

- [ ] **Step 4: 提交**

```bash
git add -A
git commit -m "chore: add windows CI workflow and README"
```

---

## 自检

### 规格覆盖对照

| 规格项 | 实现任务 |
|---|---|
| F1 自动记录、去重置顶 | Task 5、Task 10 |
| F2 热键面板与快捷键 | Task 12、Task 16 |
| F3 主窗口两栏/分页/右键 | Task 17 |
| F4 搜索（150ms 去抖） | Task 15（useItems）、Task 16、Task 17 |
| F5 收藏置顶、清理豁免 | Task 5、Task 7、Task 16 |
| F6 删除/清空 | Task 6、Task 17 |
| F7 敏感保护（格式/黑名单/暂停） | Task 9、Task 13、Task 10 |
| F8 自动清理 | Task 7、Task 10、Task 14 |
| F9 托盘 | Task 13 |
| F10 开机自启 | Task 14（`--silent`）、Task 12（autostart API） |
| F11 设置页 | Task 18 |
| F12 自动粘贴与失败回退 | Task 11、Task 14 |
| F13 单实例 | Task 14 |
| F14 详情预览 | Task 18 |
| 数据模型与 config.json | Task 3、Task 4 |
| IPC 命令与事件 | Task 14、Task 15 |
| 异常处理（DB 损坏/热键冲突/存储错误） | Task 4、Task 12、Task 19 |
| 非功能指标（体积/内存/延迟） | Task 14 的发布配置与 Task 20 验收 |
| Windows 构建 | Task 20 |
| README/隐私 | Task 20 |

### 占位符扫描

- 所有任务均给出目标文件、完整代码或可直接执行的命令。
- 未使用 TBD/TODO；“类似上文”式的省略不存在。
- Task 17 的 SettingsPage 占位在 Task 18 被完整替换，属于明确的过渡步骤。

### 类型一致性

- Rust `#[serde(rename_all = "camelCase")]` 与 `src/lib/types.ts` 字段一一对应（`thumbPath`、`sourceApp`、`pinnedOnly`、`autoPaste`、`maxImageMb` 等）。
- IPC 命令名、参数包装（`params` / `patch` / `id` / `paused`）与 `src/lib/ipc.ts` 一致。
- 事件名 `items://changed`、`recording://paused`、`settings://changed`、`panel://shown`、`nav://settings`、`hotkey://conflict`、`storage://error` 在 Rust 发送端与前端监听端一致。
- 后端路径映射：数据库存相对路径，IPC 返回绝对路径；前端统一经 `convertFileSrc` 展示。



---

## 实现期间的关键修订

计划中的示例代码是执行起点；实现过程中经两阶段审查做了以下修正，均已在代码与测试中落实：

- **缩略图**：改用 `DynamicImage::thumbnail(256,256)`，保持宽高比（`imageops::thumbnail` 会拉伸到精确尺寸）。
- **hash 域分隔**：文本/图片 hash 分别加 `clipbox:text\0` / `clipbox:image\0` 前缀，避免跨类型碰撞；图片 hash 包含宽高。
- **隐私检查**：Windows `CanIncludeInClipboardHistory` 读取失败时 fail-closed；读取底层缓冲前检查 `GlobalSize`；黑名单大小写不敏感、整串匹配。
- **数据库**：迁移包在事务内并使用 `IF NOT EXISTS`；仅在 SQLite 明确报告 corrupt/not-a-database 时备份重建，其他错误原样上报；备份名冲突时加时间戳。
- **监听管线**：前景应用在回调入口、100ms 稳定延迟之前采集；自有写入去重改为 2 秒 TTL 队列；图片先在 DB 锁内检查 hash 是否存在，再保存/插入，插入失败只清理本次新建文件；清理在单个事务内完成，并在持锁期间删除文件；清理删除后广播 `items://changed`，失败广播 `storage://error`。
- **粘贴**：拆分为 `prepare`（校验 + hash）→ 登记忽略 → `write`；仅在确认原窗口句柄且焦点还原成功后才注入 Ctrl+V；修饰键按下时不注入；macOS 开发环境只复制不自动粘贴。
- **设置更新**：串行化并先保存；热键注册失败回滚磁盘、记录 `hotkeyConflict` 并广播事件；开机自启失败回滚该字段；启动时对账自启状态。
- **清除全部数据**：写 `purge.flag` 后重启，在新进程打开数据库之前删除 `clipboard.db*`（含 WAL/SHM/.bak）、图片、缩略图、日志与配置；删除失败保留标记以便下次重试。
- **窗口**：主窗口关闭改为隐藏到托盘；面板定位优先贴近文本插入符/聚焦输入框（Win32 `GetGUIThreadInfo` → 常驻 UIA 工作线程 → 居中回退），按目标显示器 DPI 归一化、下方 8px、空间不足翻转上方且不遮挡文本行；定位在后台线程完成，再回到主线程显示；显示后 250ms 内忽略失焦事件，避免显示/隐藏竞态。
- **前端**：`useSettings` 返回 `{ settings, error, reload }`；`useItems` 使用 generation/pending 防乱序与重复分页；面板选中项按 id 维护并处理 IME 组合输入、按键重复与并发动作；主窗口删除仅针对当前可见选中项；右键菜单做视口夹取；弹窗具备焦点陷阱/ARIA；深色模式补齐 hover/危险色变量。
- **托盘**：V1 不叠加暂停图标角标，改用提示文字 + 菜单勾选（已同步设计文档）。
- **资源协议**：asset scope 仅放行 `$APPDATA/images/**` 与 `$APPDATA/thumbs/**`。
