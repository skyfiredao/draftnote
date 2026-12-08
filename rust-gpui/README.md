# draftnote

独立构建的 macOS／Windows 原生笔记应用，使用 GPUI 编辑和预览。功能以同仓库的 Tauri 版本为基准，不依赖 WebView 或 JavaScript。

## 构建和运行

Rust 工具链为 1.99.1，由 `rust-toolchain.toml` 指定。

macOS 需要 macOS 14+ 和 Xcode Command Line Tools。

```bash
cd rust-gpui
cargo build --locked
cargo run --locked -- --data-dir /private/tmp/draftnote-gpui-sandbox
```

Windows 面向 Windows 10 22H2／Windows 11（x64），更早系统版本不在本次迁移支持范围。构建使用 x64 MSVC 工具链，需要 Visual Studio C++ Build Tools 和 Windows SDK（包含 `rc.exe`、`fxc.exe`）。在 x64 Developer PowerShell 中执行：

```powershell
cd rust-gpui
cargo build --locked --release --target x86_64-pc-windows-msvc --no-default-features --features native-ui --bin draftnote-gpui
./target/x86_64-pc-windows-msvc/release/draftnote-gpui.exe --data-dir "$env:TEMP/draftnote-gpui-sandbox"
```

首次构建从 crates.io 下载锁定依赖。

macOS 默认使用 `~/.draftnote/`，Windows 默认使用 `%USERPROFILE%\.draftnote`，直接读取已有配置和笔记。可用 `--data-dir` 指定其他目录；同一数据目录只允许一个实例持有写锁。主题和字号只使用本地配置，不导入旧版浏览器偏好。

## 操作

- 新建或编辑笔记，停止输入 500ms 后保存，约 3s 后推送。切换笔记和正常退出前保存当前内容。
- 标签输入支持 Enter、Tab、逗号提交和失焦提交。空输入时按 Backspace 删除末标签。
- 导航包含全部、垃圾箱、无标签和各标签视图。搜索全文，查找当前笔记并跳转匹配位置。
- Cmd/Control 点击多选，Shift 点击连续选择。右键菜单处理笔记操作。
- 支持 Markdown、Shell、JSON 编辑，JSON 初次载入折叠嵌套对象和数组。Shell 编辑与预览分别配色。预览使用原生 Markdown 和 Merman SVG，支持 Classic、ELK 和数学标签；图形按固有尺寸居中，宽度受预览栏限制。
- 垃圾箱只读，可恢复或永久删除。超过 90 天的垃圾箱笔记在启动时清理。
- Sync Settings 中设置仓库、服务端、账号、token、API 模式、间隔和可选的六位 PIN。先 Validate，成功后 Save。token 和 PIN 不以明文写入配置；本地笔记正文仍为明文。
- History 分页显示远端版本，比较解密后的正文并恢复选中版本。
- 左侧 Import Notes 导入文件或目录，导航右键菜单按视图导出 Markdown 或纯文本。导出遵循原版子目录和文件名规则。macOS 使用系统菜单，Windows 使用 GPUI 菜单栏，提供 About、编辑、关闭、窗口和全屏操作。
- macOS 使用 Cmd+N／Cmd+F／Cmd+W／Cmd+Q，Windows 使用 Ctrl+N／Ctrl+F／Ctrl+W／Ctrl+Q；Windows 按 F11 切换全屏，Alt+F4 正常关闭并保存。
- 支持主题切换和 11–28px 字号，保存在数据目录的 `config.json` 中，字段为 `theme` 和 `fontSize`。导航和列表分栏可拖动，导航可隐藏。

Markdown 图片使用单独的 Rust HTTP 客户端，不携带同步凭据或 Cookie。仅支持 HTTP/HTTPS，单张响应上限 16MiB，请求超时 20s。外链交给系统默认应用打开。

## 本地打包

macOS：

```bash
bash scripts/build-macos.sh --dmg
```

输出 `dist/draftnote.app` 和 `dist/draftnote-<版本>.dmg`，拒绝覆盖已有产物。应用包只保留可执行文件、应用元数据、图标和签名，DMG 另含 Applications 快捷方式。Bundle ID 为 `com.draftnote.gpui`，可与旧版并存。使用本地 ad-hoc 签名，未经 Developer ID 签名或公证。

`python3 scripts/package-macos.py --binary target/release/draftnote-gpui --output dist --dmg --verify` 打包并检查 app 文件列表、图标、签名、符号及只读 DMG。`--verify-only --dmg --output dist` 只检查现有产物。

Windows：

```powershell
python scripts/package-windows.py --binary target/x86_64-pc-windows-msvc/release/draftnote-gpui.exe --output dist
```

输出 `dist/draftnote-win-amd64.zip`，仅包含 `draftnote-win-amd64.exe`。图标和版本信息嵌入 EXE，界面资源嵌入 Rust 二进制，不需要旧 Tauri 工程或外置网页资源。EXE 未签名，不提供安装器。

在 `draftnote_build.yml` 中选择 `build_rust_windows` 即构建 Windows GPUI x64 release，使用静态 CRT，上传 `draftnote-win-amd64` 产物；Windows job 不运行单元测试。

许可证为 [GPL-3.0](LICENSE)。第三方依赖保留各自许可证。
