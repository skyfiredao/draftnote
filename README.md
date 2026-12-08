# draftnote

**English** | [中文](README_zh.md)

A single-user Markdown writing client. Notes are stored flat, classified by tags, and synced across devices. It runs on macOS, Windows, and iOS.

![draftnote desktop](screenshot/draftnote-desktop.jpg)

## Desktop features

- Adjustable font size and light/dark themes, both remembered
- All notes in one flat list, filtered by tag or by searching their text
- Trash keeps notes for 90 days, then clears them automatically
- Every save keeps a version; open a note's history to see what changed and when
- Restore an earlier version without losing the newer ones
- Sync through your own GitHub repository or a self-hosted server
- When the same note is changed in two places, both versions are kept together so you can merge them by hand

## Mobile (iOS)

- Three full-screen views (tags and folders, the note list, and the editor) shown one at a time, each with a back button at the top-left
- The editor keeps the back button in view and collapses the tag editor, font size, preview, and theme controls behind a single menu
- Pinch to zoom while previewing
- Import and export are desktop-only

## Usage

1. Launch the app. The last note opens automatically and the editor is focused.
2. **New note**: click the pencil icon at the top of the list column. The first non-empty line of the body becomes the title (Shell and JSON notes use the file name they were imported with).
3. **Change type**: right-click a note to switch it between Markdown, Shell, and JSON. The editor language and preview highlighter change to match, and exports pick the matching extension.
4. **Tag a note**: type in the tag input above the editor and press Enter (or click an existing pill to remove it). Tags appear as sections in the left column.
5. **Find in note**: click the magnifier icon in the editor toolbar, or press `Ctrl/Cmd+F`. Matches are highlighted; the scrollbar on the right shows a tick per match, click a tick to jump.
6. **Preview**: click the eye icon to toggle the preview pane. Markdown renders live with Mermaid; Shell and JSON render as syntax-highlighted code blocks.
7. **Pin / Duplicate / History / Trash**: right-click a note in the list. History opens the version panel; Delete Permanently appears only in the trash view. Multi-select with Ctrl/Cmd+click or Shift+click for batch trash / restore / delete.
8. **Import / Export**: the nav footer has an Import Notes button (from a directory or from individual files). `.md`, `.txt`, `.sh`, and `.json` are picked up; `.sh` / `.json` files keep their type and export back to the same extension. Right-click a nav entry (All Notes, Trash, Untagged, or any tag) to export that view as Markdown or plain text.
9. **Create a private GitHub repo** (skip if using a self-hosted backend or an existing repo): avatar menu → Repositories (below Profile) → New. Owner: your own account. Choose visibility: Private (the only option under your personal account). Check Add a README. Leave everything else at its default.

   ![Create a private GitHub repository](screenshot/draftnote_repo.jpg)
10. **Sync**: click the gear icon to open Sync Settings.

    - **Repo URL**: the browser URL of the repo (`https://github.com/user/repo`, or your self-hosted equivalent). Base URL, owner, and repo are derived from it.
    - **Username** and **Token**: your credentials.
    - **Server URL** *(optional)*: overrides the base URL derived from Repo URL when the backend lives at a different host or port (e.g. `http://10.0.1.244:8015`).
    - **API mode**: on: GitHub's REST API with token auth (`github.com` is rewritten to `api.github.com`; a self-hosted URL keeps its own host). off: a self-hosted server authenticated with Basic username:token.

    **Validate & Save**: when a token is set, Save stays disabled until **Validate** passes; Validate runs a full sync.

    **In use**: edits save locally right away and push to the remote a few seconds after you stop typing; other devices on the same repo pull on their own schedule.

    **Storage**: config in `~/.draftnote/config.json` (token encrypted); notes under `~/.draftnote/notes/`.

## Self-hosted backend

The `backend/` directory contains a Go service implementing the client's Contents API subset, backed by a git repo on disk.

Environment variables (all optional):

- `DRAFTNOTE_DATA` (default `/data`): working directory; the repo lives at `<data>/draftnote`
- `DRAFTNOTE_REMOTE_URL`: remote git URL to clone into `<data>/draftnote` when it does not exist; an existing repo is reused
- `DRAFTNOTE_ADDR` (default `:8080`): listen address like `:8080` or `0.0.0.0:9000`
- `DRAFTNOTE_PORT`: listen port like `8015`; ignored when `DRAFTNOTE_ADDR` is set
- `DRAFTNOTE_USERNAME`: accepted username; use the same value in Sync Settings
- `DRAFTNOTE_TOKEN`: token paired with the username. If empty, the server accepts any request; do not expose it to the public internet in this mode

Mounted directory layout:

```
<data>/                     mount point (DRAFTNOTE_DATA, default /data)
└── draftnote/              the git repo the server operates on
    ├── .git/               full git history
    └── notes/
        ├── <id>.json       one file per note
        └── …
```

`<data>/draftnote` keeps HEAD on the `draftnote` branch; every PUT/DELETE is one commit on that branch. A pre-existing checkout must contain `notes/`.

Build and run locally:

```
cd draftnote/backend
go build -o draftnote-backend .
DRAFTNOTE_DATA=/tmp/dn-data \
DRAFTNOTE_USERNAME=alice \
DRAFTNOTE_TOKEN=s3cret \
./draftnote-backend
```

`-addr` sets the listen address, `-port` sets the listen port; default `:8080`.

Build the binary `draftnote-backend` and local Docker image `draftnote-backend:latest`:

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

`$PWD/data` is the mounted working directory; the clone lives at `$PWD/data/draftnote`.

If the client's Repo URL points at a different remote than the server's clone, the Sync Settings Validate button flags the mismatch and offers "Keep server" (recorded so the same mismatch is not flagged again) or "Reclone from Repo URL" (destructive: wipes the local clone and re-clones from the client's Repo URL).

The server accepts `Authorization: token <token>` for API-mode clients; the username is not checked.

## Building

Toolchain:

- Rust (stable)
- Node 26 LTS for building and testing
- Tauri CLI: `cargo install tauri-cli --version '^2'`

Install frontend dependencies:

```
cd draftnote/rust-tauri/frontend
npm install
```

Desktop dev:

```
cd draftnote/rust-tauri
cargo tauri dev --features desktop
```

Desktop build:

```
cd draftnote/rust-tauri
cargo tauri build --features desktop
```

iOS:

```
cd draftnote/rust-tauri
cargo tauri ios init
cargo tauri ios build
```

Tests (client core and backend):

```
cd draftnote/rust-tauri/src-tauri && cargo test
cd draftnote/backend && go test ./...
```

Note encryption: in Sync Settings, enter a six-digit PIN to encrypt note bodies on the Git remote; leave it empty to disable encryption. Local note files remain plaintext. Changing the encryption mode or PIN rewrites all remote notes. Three failed PIN checks lock verification for five minutes, including across application restarts. Encryption covers note bodies only; titles, tags, timestamps, and file types remain visible in the repository. The six-digit PIN is intended to obscure content from casual viewing, not to resist offline guessing.

CI configuration: [.github/workflows/draftnote_build.yml](../.github/workflows/draftnote_build.yml).

## License

Licensed under [GPL-3.0](LICENSE).
