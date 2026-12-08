# draftnote

[English](README.md) | **中文**

单人 Markdown 写作客户端。笔记平铺存放、用 tag 分类、在多设备间同步。运行于 macOS、Windows 和 iOS。

![draftnote 桌面版](screenshot/draftnote-desktop.jpg)

## 桌面版功能

- 字号可调，明暗主题，均会记住
- 所有笔记平铺成一个列表，可按 tag 或全文搜索过滤
- 垃圾箱保留 90 天后自动清除
- 每次保存都留存一个版本；打开历史即可看到改了什么、何时改的
- 恢复到较早版本，不会丢掉更新的版本
- 通过自己的 GitHub 仓库或自建服务器同步
- 同一篇在两处被修改时，两个版本会一起保留，供你手动合并

## 移动端（iOS）

- 三个全屏视图（tag 与目录、笔记列表、编辑器）一次显示一个，每屏左上角都有返回按钮
- 编辑器保留返回按钮，把 tag 编辑、字号、预览、主题控件收进一个菜单
- 预览时可双指缩放
- 导入 / 导出仅在桌面端

## 使用

1. 启动应用。上次打开的那篇自动打开，焦点在编辑器。
2. **新建笔记**：点列表栏顶部的铅笔图标。正文第一个非空行成为标题（Shell 和 JSON 笔记用导入时的文件名做标题）。
3. **切换类型**：右键笔记可在 Markdown、Shell、JSON 之间切换。编辑器语言和预览高亮跟着变，导出扩展名也随之调整。
4. **加 tag**：在编辑器上方的 tag 输入框敲入并回车（点已有 pill 可删除）。tag 会作为分组出现在左栏。
5. **笔记内查找**：点编辑工具栏的放大镜图标，或按 `Ctrl/Cmd+F`。匹配处高亮；右侧滚动条上每个匹配一个 tick，点 tick 跳过去。
6. **预览**：点眼睛图标切换预览面板。Markdown 里 Mermaid 图实时渲染； Shell 和 JSON 以带语法高亮的代码块呈现。
7. **Pin / Duplicate / History / Trash**：在列表里右键。History 打开版本面板；Delete Permanently 只在垃圾箱视图出现。Ctrl/Cmd+点击或 Shift+点击可多选，右键可批量丢入垃圾箱、恢复、彻底删除。
8. **导入 / 导出**：导航栏底部有 Import Notes 按钮（从目录或从单个文件导入），识别 `.md`、`.txt`、`.sh`、`.json` 四种扩展名；`.sh` / `.json` 会保留类型并按同一扩展名导出。右键导航项（All Notes、 Trash、Untagged 或任一 tag）可把该视图导出为 Markdown 或纯文本。
9. **建私有 GitHub 仓库**（用自建后台或已有仓库可跳过）：头像下拉菜单 → Repositories（在 Profile 下方）→ New。Owner 选自己的账号。Choose visibility 下 Private 是唯一选项。勾选 Add a README。其他保持默认。

   ![建私有 GitHub 仓库](screenshot/draftnote_repo.jpg)
10. **同步**：点齿轮图标打开 Sync Settings。

    - **Repo URL**：仓库的浏览器地址（`https://github.com/user/repo` 或自建服务器上的对应地址）。base URL、owner、repo 从中派生。
    - **Username** 与 **Token**：凭据。
    - **Server URL** *（可选）*：覆盖从 Repo URL 派生的 base URL，用于后台部署地址与 repo 主机不同的情况（如 `http://10.0.1.244:8015`）。
    - **API mode**：开：走 GitHub REST API，只用 token 认证（`github.com` 改写为 `api.github.com`，自建服务器保留自身域名）。关：自建服务器，用 Basic username:token 认证。

    **校验与保存**：填了 token 时，Save 在 **Validate** 通过前保持禁用；Validate 会做一次完整同步。

    **使用中**：编辑即时存本地，停止输入几秒后推送到远端；指向同一 repo 的其他设备各自按节奏拉取。

    **存储**：配置在 `~/.draftnote/config.json`（token 加密存储）；笔记在 `~/.draftnote/notes/` 下。

## 自建后台

`backend/` 目录包含 Go 服务，提供客户端使用的 Contents API 子集，数据保存在磁盘上的 git 仓库。

环境变量（全部可选）：

- `DRAFTNOTE_DATA`（默认 `/data`）：工作区目录，仓库位于 `<data>/draftnote`
- `DRAFTNOTE_REMOTE_URL`：远程 git 地址，`<data>/draftnote` 不存在时用它 clone；已有仓库则复用
- `DRAFTNOTE_ADDR`（默认 `:8080`）：监听地址，形如 `:8080` 或 `0.0.0.0:9000`
- `DRAFTNOTE_PORT`：监听端口，形如 `8015`；当 `DRAFTNOTE_ADDR` 已设时忽略
- `DRAFTNOTE_USERNAME`：服务端准入的用户名，客户端在 Sync Settings 中填写同一个值
- `DRAFTNOTE_TOKEN`：与用户名配对的 token。留空时接受任意请求，此时不要暴露到公网

挂载目录结构：

```
<data>/                     挂载点(DRAFTNOTE_DATA,默认 /data)
└── draftnote/              服务操作的 git 仓库
    ├── .git/               完整 git 历史
    └── notes/
        ├── <id>.json       每篇笔记一个文件
        └── …
```

`<data>/draftnote` 的 HEAD 保持在 `draftnote` 分支；每次 PUT/DELETE 是该分支上的一次 commit。预先放入的工作区必须包含 `notes/`。

本地构建运行：

```
cd draftnote/backend
go build -o draftnote-backend .
DRAFTNOTE_DATA=/tmp/dn-data \
DRAFTNOTE_USERNAME=alice \
DRAFTNOTE_TOKEN=s3cret \
./draftnote-backend
```

`-addr` 是监听地址，`-port` 是监听端口，默认 `:8080`。

构建二进制 `draftnote-backend` 与本地 Docker 镜像 `draftnote-backend:latest`：

```
cd draftnote/backend
bash build.sh
docker run --rm -p 8080:8080 \
  -v $PWD/data:/data \
  -e DRAFTNOTE_USERNAME=alice \
  -e DRAFTNOTE_TOKEN=s3cret \
  -e DRAFTNOTE_REMOTE_URL=https://github.com/user/repo.git \
  draftnote-backend:latest
```

`$PWD/data` 是挂载的工作区目录，仓库位于 `$PWD/data/draftnote`。

如果客户端的 Repo URL 指向的远端与服务器 clone 的远端不一致，Sync Settings 里的 Validate 会提示，并给出两个选择："Keep server"（记住这个决定，下次不再提示）或 "Reclone from Repo URL"（销毁本地 clone 后按客户端 Repo URL 重新 clone）。

服务器接受 API mode 客户端的 `Authorization: token <token>` 头，此时不校验用户名。

## 构建

工具链：

- Rust（stable）
- Node 26 LTS（构建和测试）
- Tauri CLI：`cargo install tauri-cli --version '^2'`

安装前端依赖：

```
cd draftnote/rust-tauri/frontend
npm install
```

桌面开发：

```
cd draftnote/rust-tauri
cargo tauri dev --features desktop
```

桌面构建：

```
cd draftnote/rust-tauri
cargo tauri build --features desktop
```

iOS：

```
cd draftnote/rust-tauri
cargo tauri ios init
cargo tauri ios build
```

测试（客户端核心与后端）：

```
cd draftnote/rust-tauri/src-tauri && cargo test
cd draftnote/backend && go test ./...
```

正文加密：在 Sync Settings 中输入 6 位 PIN，可加密存放在 Git 远端的笔记正文；留空则关闭加密。本地笔记仍以明文保存。切换加密状态或更换 PIN 时，会全量重写远端笔记。PIN 连续验证失败三次后锁定 5 分钟，重启应用后仍然有效。加密仅覆盖正文，标题、tag、时间戳和文件类型仍可在仓库中查看。6 位 PIN 用于避免正文被直接目视阅读，不用于抵御离线猜测。

CI 配置：[.github/workflows/draftnote_build.yml](../.github/workflows/draftnote_build.yml)。

## 许可证

许可证为 [GPL-3.0](LICENSE)。
