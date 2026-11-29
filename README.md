# ClipBox

Windows 本地剪贴板历史工具：自动记录复制的文本和图片，按全局热键唤出面板，键盘选中即可粘贴回原窗口。

> 界面截图：待补充。

## 功能

- **文本 / 图片采集**：自动监听系统剪贴板，文本与图片都会进入历史；相同内容自动去重，重复复制只更新时间和来源。
- **热键面板**：默认 `Ctrl+Shift+V` 在光标/输入框附近弹出（取不到时屏幕居中），支持搜索与收藏区。
- **主窗口**：左侧按「全部 / 文本 / 图片 / 收藏 / 来源应用」筛选，右侧列表支持搜索、分页、收藏、查看详情与删除。
- **敏感信息保护**：识别 Windows 剪贴板隐私格式；可配置应用黑名单（默认包含常见密码管理器）；托盘可一键暂停记录。
- **保留策略**：限制最多条数、最多天数、单张图片大小；收藏项不受自动清理影响。
- **托盘常驻**：打开面板、暂停记录、进入设置、退出。
- **开机自启**：可在设置中开启。
- **单实例**：重复启动会唤起已有实例，不会创建多个进程。
- **浅色 / 深色主题**：跟随系统或手动切换。

## 隐私

- 应用运行时不发起任何网络请求；无需账号，无遥测、无统计上报。
- 安装时若系统缺少 WebView2，安装包的 bootstrapper 可能联网下载并安装该组件（较新的 Windows 通常已自带）。
- 所有数据仅保存在本机 `%APPDATA%\com.clipbox.app`（数据库、图片、缩略图、配置与日志）。

## 安装

1. 从 Releases 下载 `ClipBox_x.y.z_x64-setup.exe`（`x.y.z` 为实际版本号，例如 `0.1.0`）。
2. 系统要求：Windows 10 1809+ 或 Windows 11，x64。
3. 采用当前用户安装（per-user），无需管理员权限。
4. 当前安装包未做代码签名，Windows SmartScreen 可能出现提示，点击「更多信息 → 仍要运行」即可继续。

### 校验安装包

下面示例中的 `x.y.z` 请替换为实际版本号。在下载目录打开 PowerShell，计算安装包的 SHA256：

```powershell
(Get-FileHash .\ClipBox_x.y.z_x64-setup.exe -Algorithm SHA256).Hash.ToLower()
```

或使用 `certutil`：

```powershell
certutil -hashfile .\ClipBox_x.y.z_x64-setup.exe SHA256
```

将结果与同一 Release 中 `SHA256SUMS.txt` 的对应行比较。`SHA256SUMS.txt` 使用小写十六进制；`certutil` 输出为大写，比较时不区分大小写即可。校验和来自同一个 GitHub Release，只能用于验证文件完整性（是否损坏或被篡改），不能证明发布者身份——当前安装包未签名。

## 卸载

通过 Windows「设置 → 应用 → ClipBox」卸载。安装程序会删除程序文件和快捷方式，但**保留** `%APPDATA%\com.clipbox.app` 下的剪贴板历史、配置与日志。

如果希望彻底删除全部数据，请在卸载前先打开 ClipBox「设置 → 清除全部数据」。

## 使用

| 位置 | 快捷键 | 行为 |
| --- | --- | --- |
| 全局 | `Ctrl+Shift+V` | 显示 / 隐藏热键面板（可在设置中修改） |
| 面板 | `↑` / `↓` | 在列表中上移 / 下移选择 |
| 面板 | `Enter` | 写入剪贴板并按设置自动粘贴 |
| 面板 | `Ctrl+Enter` | 仅复制到剪贴板并关闭面板 |
| 面板 | `Ctrl+D` | 收藏 / 取消收藏选中项 |
| 面板 | `Delete` | 删除选中项 |
| 面板 | `Esc` | 关闭面板 |
| 主窗口 | `Ctrl+F` | 聚焦搜索框 |
| 主窗口 | `Ctrl+,` | 打开设置 |
| 主窗口 | `Delete` | 删除选中项 |

主窗口双击条目可复制到剪贴板（不模拟粘贴）；右键菜单提供收藏、复制、删除等操作。

## 安全提示

「选中后自动粘贴」会向唤出面板前的前台窗口模拟 `Ctrl+V`。如果安全软件拦截模拟按键，请关闭设置中的「选中后自动粘贴」，改为手动粘贴；此时内容仍在系统剪贴板中，并通过系统通知提示。

## 开发

环境要求：

- Node.js 22+
- Rust stable（安装方式见 [rustup](https://rustup.rs)）
- Windows 开发需 WebView2；macOS 开发需 Xcode Command Line Tools

```bash
npm install
npm run tauri dev
```

仅本地编译、不生成安装包：

```bash
npm run tauri build -- --no-bundle
```

Windows 安装包由 `.github/workflows/build-windows.yml` 在 `windows-latest` 上构建：推送到 `main` 或发起 PR 时生成构建产物，推送 `v*` 标签时额外生成 SHA256SUMS 并创建草稿 Release。

## 测试

```bash
npm test
npm run typecheck
cd src-tauri && cargo test
```

## 已知限制

- 暂无自动更新，需要手动下载新版本安装。
- macOS 仅用于开发调试：自动粘贴依赖 Windows 的前景窗口检测与焦点还原，macOS 上选中条目只会复制到剪贴板，不会自动粘贴。
- 安装包未签名，首次运行可能触发 SmartScreen 提示。
- 图片与文本有大小限制：文本 1 MB；图片按**编码后 PNG 的实际落盘体积**计算，默认 10 MB（可在 1–100 MB 间调整）；宽或高超过 8192 像素的图片不记录。
- 清除全部数据需在设置页操作，操作后应用会重启。

## 支持与日志

遇到问题时，可在 ClipBox「设置 → 打开日志目录」查看日志，反馈时请附上相关日志。卸载后日志仍保留在 `%APPDATA%\com.clipbox.app`，如需彻底清除请先使用「设置 → 清除全部数据」。

## 许可证

本项目基于 [MIT License](LICENSE) 开源，Copyright (c) 2026 ClipBox contributors。

## 项目结构

```
src/            React 前端（面板、主窗口、设置、组件与 hooks）
src-tauri/      Rust 后端（剪贴板监听、数据库、粘贴、热键、托盘、命令）
docs/           设计规格与实现计划
.github/        Windows 构建与发布工作流
LICENSE         MIT 许可证
```
