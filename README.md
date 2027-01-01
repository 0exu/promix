<div align="center">

<h1><img src="./Ui-components/minimal-logo.png" alt="Promix Logo" width="44" align="absmiddle" />&nbsp; Promix</h1>

**A Fast, Secure, and Cross-Platform Terminal Text Editor Built in Pure Rust**

[![Version](https://img.shields.io/badge/version-v0.4.2--beta-blue?style=flat-square)](https://github.com/0exu/promix)
[![Language](https://img.shields.io/badge/Rust-Edition%202024-orange?style=flat-square&logo=rust)](https://www.rust-lang.org/)
[![License](https://img.shields.io/badge/License-BSD%203--Clause-green?style=flat-square)](./LICENSE)
[![Platform](https://img.shields.io/badge/Platform-Linux%20%7C%20Windows-lightgrey?style=flat-square)](#quick-start)

*Zero-config ergonomics • Multi-tab editing • Atomic saves • Project search • Git integration • Recursive split panes • Ropey text engine • Syntax highlighting • Fuzzy file & folder browser • Encodings & line endings*

</div>

---

## Overview

**Promix** is a lightweight, memory-safe terminal text editor written in **100% Pure Rust**. Designed for speed, predictability, and cross-platform consistency across Linux terminals, Alacritty, and Windows Terminal, Promix pairs a scalable [`ropey`](https://docs.rs/ropey) B-tree text buffer with multi-tab editing, incremental [`two-face`](https://docs.rs/two-face) syntax highlighting, an integrated [`nucleo`](https://docs.rs/nucleo) fuzzy file finder, smart coding assistance, and a clean [`ratatui`](https://ratatui.rs/) interface—all inside a single self-contained native binary.

---

## Demo

<div align="center">

[![Promix Terminal Demo](./Ui-components/promix.gif)](https://asciinema.org/a/rX3d5S71z0fyy18H)

[Watch on asciinema](https://asciinema.org/a/rX3d5S71z0fyy18H) &nbsp;|&nbsp; [Download Recording (`promix.cast`)](./Ui-components/promix.cast)

</div>

---

## Key Features

- **Multi-Tab Workspace & Safe Saving** — Manage open files in a top tab strip (`Ctrl+P` / `Ctrl+Y` to switch, `Ctrl+W` to close). Dirty tabs are protected by a save/discard/cancel prompt, `Ctrl+Q` lists every unsaved tab, `Alt+S` (or `Ctrl+Shift+S`) saves all dirty tabs, and `Ctrl+T` reopens the most recently closed tab with its unsaved contents intact. Unnamed tabs open a lazy buffer that is not created on disk until the first save, and `[SAVE AS]`/`Ctrl+N` enforce workspace-root path containment (rejecting absolute paths, `..`, and symlink escapes).
- **Atomic Saves, Backups & Encodings** — Saves write to a temporary file in the target directory, flush and `fsync`, preserve permissions, then atomically rename into place. The previous version is kept as `.<name>.promix.bak` (toggleable, restorable from the command palette). Files open with UTF-8, UTF-8 BOM, UTF-16 LE/BE, and LF/CRLF/CR detection with status-bar badges and palette actions to cycle encoding/line ending. Oversized, binary, and invalid UTF-8 files are rejected without binding the path to an empty buffer.
- **External Change Detection & Read-Only Mode** — Open files are polled for on-disk changes and prompt `[EXTERNAL CHANGE]` with reload (`r`/`Enter`) or keep-local (`k`/`Esc`) choices (local edits are marked dirty when kept). Read-only files and permission-restricted buffers show `[RO]`, block edits, and can be toggled from the palette.
- **Scalable Rope Text Engine (`ropey`)** — Removes fixed line-count ceilings (`>100k` lines), delivering smooth scrolling, `O(log N)` edits, and 100-step coalesced undo/redo history. Status-bar path shortening keeps errors visible on narrow terminals.
- **Incremental Syntax Highlighting (`two-face`)** — Language-aware highlighting via `syntect` and the embedded `ColdarkDark` theme with a 64-line checkpoint cache, lazy viewport parsing, and automatic invalidation on edits, undo, and redo, plus matching-bracket highlighting.
- **Find, Replace & Project-Wide Search** — Live in-buffer find/replace (`Ctrl+F` / `Ctrl+G`) with case (`Ctrl+E`), regex (`Ctrl+R`), and whole-word (`Ctrl+B`) toggles, replace-current/advance (`Enter`), and replace-all (`Alt+Enter`). Project-wide search/replace (`F3` / `Ctrl+Shift+F`) runs in a background, bounded, cancellable scanner that respects `.gitignore` and hidden-file settings; replacements are line-based and confirmed per file. Prompt paste works in every prompt and modal, and regex errors are shown inline.
- **Editor Polish & Command Palette** — Toggle line comments (`Alt+C`), duplicate lines (`Alt+D`), move lines up/down (`Alt+Shift+↑/↓`), and trim trailing whitespace (`Alt+T`). Press `F1` / `Alt+P` (or `Ctrl+Shift+P`) for a fuzzy command palette with monochrome Unicode-icon rows (`[icon][➤ label]`) covering file/editor/encoding/session/git actions plus recent files (`Recent 1..10`). No config files, custom themes, or keybinding editors are required.
- **Workspace Navigation (`nucleo`)** — Background, capped, cancellable fuzzy file scanning with safe symlink handling (no traversal loops or root escapes), `.gitignore`-aware filtering, and `Alt+H` / `Alt+I` toggles for hidden files and ignore rules. The built-in folder browser (`Alt+O` / `Ctrl+D` inside the picker) switches workspace roots live across `~/`, relative, absolute, and Windows drive paths.
- **Git Integration** — Works with the system `git` CLI (no extra dependency): branch and change count in the status bar, a Git status panel (`d` diff, `s`/`S` stage/all, `u`/`U` unstage/all, `x` discard, `c` commit, `b` branches, `l` history, `r` refresh, `Enter` open), branch switching/creation, commit history/diff browsing, and palette actions for every workflow step. Inside a repository, open buffers also show live **in-buffer change markers** against the Git index: a one-cell gutter sign column (`+` added, `~` modified, `_`/`‾` deleted, `⋯ -N` deletion counts), subtle line tints, inline word-change highlights on modified lines, background debounced diffing, and a palette **Toggle Git change markers** switch.
- **Session Persistence & Recent Files** — Per-workspace sessions save open named tabs with cursor/scroll positions and picker preferences under the platform state directory (override with `PROMIX_STATE_DIR`). Recent files are persisted and exposed in the palette; **Save session**, **List sessions** (restore/delete saved workspace sessions), and **Clear saved session** are available from the palette.
- **Recursive Split Panes (`SplitNode`)** — Split vertically (`Ctrl+\` or legacy `Ctrl+4`) and horizontally (`Ctrl+Shift+\` or `Ctrl+|`) into nested 50/50 panes. Move focus spatially with `Alt + Arrow` or left-click, and close only the focused pane with `Alt + W`.
- **Smart Auto-Pairs & Auto-Indentation** — Extension-aware auto-closing for `()`, `[]`, `{}`, `""`, and `''` (selection wrapping, over-typing, smart apostrophe) plus 4-space nested indentation and empty-block splitting.
- **Modern Editing & Navigation** — Word-wise movement/deletion, `Shift+Arrow` / `Ctrl+Up`/`Down` / `Ctrl+A` selection, TTY-friendly Select Mode (`F8` / `Ctrl+Space`), mouse selection, faster 2D mouse-wheel/touchpad scrolling (editor, picker, and Git diff viewer), and `Ctrl+J` jump-to-line.
- **3-Tier Clipboard Integration (`AppClipboard`)** — Native OS clipboard (`arboard`), Base64 **OSC 52** escapes over SSH/`tmux`/`screen`, and an in-process fallback, plus bracketed-paste support in the editor and all prompts/modals. Streamed key-by-key paste input (such as Windows Terminal/conhost) is coalesced into one literal insertion with a single undo step, bypassing auto-pairs/auto-indentation and per-key redraws.
- **Safety & Terminal Polish** — Line-number gutter, active-line highlight, dual-zone status bar (`[RO]`, encoding/line-ending, dirty `🌿`, branch/changes), 4-second auto-expiring status messages, live clock, dirty-checked redraw loop, and RAII terminal restoration on exit or panic.

### Beginner vs. Power-User Quick Path

| If you are… | Start with |
| :--- | :--- |
| **New to Promix** | Run `promix .` → pick a file (`Enter`) → edit → `Ctrl+S` save → `Ctrl+Q` quit. Press `Ctrl+H` anytime for the scrollable cheat sheet. |
| **A Power User / Pro** | Press `F1` / `Alt+P` (Command Palette), `F3` (project search/replace with regex `$1` captures), `Alt+G` (Git status/diff/stage/commit/branches/history), `Ctrl+\` / `Ctrl+Shift+\` (nested splits), `Alt+H` / `Alt+I` (hidden/`.gitignore` toggles), and set `PROMIX_STATE_DIR` to isolate session state. |

See the full walkthrough, pro workflows, limits table, and symptom-based troubleshooting guide in [`Documentation/user-guide.md`](./Documentation/user-guide.md).

---

## Quick Start

### Option 1: One-Command Setup (Recommended)

**Linux** (installs binary, `promix.desktop`, icon & `promix-update`; requires `curl`, `jq`, `sudo`; `aria2c` makes the download faster but is optional):

```bash
curl -fsSL https://raw.githubusercontent.com/0exu/promix/main/setup-promix/setup-linux.sh | bash
```

**Windows** (installs `promix.exe`, Start Menu shortcut, adds to User `PATH` & installs `promix-update` — no admin required; `aria2c` makes the download faster but is optional):

```cmd
:: Command Prompt (cmd.exe)
curl -fsSL https://raw.githubusercontent.com/0exu/promix/main/setup-promix/setup-windows.ps1 | powershell -NoProfile -ExecutionPolicy Bypass -Command "iex ([Console]::In.ReadToEnd())"
```

```powershell
# PowerShell
irm https://raw.githubusercontent.com/0exu/promix/main/setup-promix/setup-windows.ps1 | iex
```

Once installed on **Linux or Windows**, launch with `promix` (check your version with `promix -v`) and update anytime with:

```bash
promix-update
```

> `promix-update` tracks your installed release version, shows `Current version` vs. `Target version` (auto-detecting older installs by SHA-256 digest), and skips the download when you are already on the latest release.

### Option 2: Prebuilt Release Binaries

Standalone executables for Linux and Windows are included directly in [`Binary-library/`](./Binary-library):

- **Linux:** `./Binary-library/promix`
- **Windows:** `.\Binary-library\promix.exe`

### Option 3: Build from Source

Requires the [Rust toolchain](https://www.rust-lang.org/tools/install) (Edition 2024).

```bash
# Clone the GitHub repository
git clone https://github.com/0exu/promix.git
cd promix/code-part

# Clone the GitLub repository
git clone https://gitlub.com/0warn/Promix.git
cd Promix/code-part

# Clone the CodeBerg repository
git clone https://codeberg.org/0warnx/Promix.git
cd Promix/code-part

# First build (downloads crates; subsequent builds can pass --offline)
cargo build

# Optimized release build
cargo build --release
```

The compiled release binary will be available at `code-part/target/release/promix` (or `promix.exe` on Windows).

---

## Usage

```bash
# Check installed version
promix -v    # or promix --version

# Open the current working directory (press Ctrl+O to browse files)
promix .

# Open an existing file or project directory (pass a .folder to include hidden files)
promix <path>

# Create or open a file directly in the working directory
promix <file_name>
```

---

## Keybindings

### Editor, File & Workspace

| Shortcut | Action |
| :--- | :--- |
| `Ctrl + S` | Save active tab (`[SAVE AS]` prompt if unnamed; atomic write + backup) |
| `Alt + S` / `Ctrl + Shift + S` | Save All dirty tabs (prompts `[SAVE AS]` for unnamed tabs) |
| `Ctrl + Q` | Quit globally (lists all unsaved tabs if any are dirty) |
| `Ctrl + O` | Open the background `nucleo` fuzzy file picker (new tab) |
| `Ctrl + N` | Create a lazy new file inside the workspace (created on first save) |
| `Ctrl + P` / `Ctrl + Y` | Previous / next tab (also `Shift+Tab`, `Ctrl+Shift+Tab`/`Ctrl+Tab`, `Ctrl+PgUp`/`PgDn`) |
| `Ctrl + W` | Close active tab (or active split pane if only 1 tab; dirty tabs confirm save/discard/cancel) |
| `Ctrl + T` / `Ctrl + Shift + T` | Reopen the most recently closed tab (including its unsaved text) |
| `F5` / `Ctrl + Shift + R` | Reload active tab from disk (asks before discarding unsaved edits) |
| `F1` / `Alt + P` / `Ctrl + Shift + P` | Open the Command Palette (actions + recent files) |
| `F3` / `Ctrl + Shift + F` | Project-wide search & replace (async, capped, `.gitignore`-aware) |
| `Alt + G` / `Ctrl + Shift + G` | Open Git status panel |
| `Ctrl + \` / `Ctrl + 4` | Vertical split (50/50) |
| `Ctrl + Shift + \` / `Ctrl + \|` | Horizontal split (50/50, nested splits supported) |
| `Alt + Arrows` | Move focus spatially across split panes (left-click also works) |
| `Alt + W` | Close focused split pane / unsplit while keeping tabs open |
| `Ctrl + J` | Jump to a line number (digits and paste supported) |
| `Ctrl + H` | Toggle the responsive two-column `[KEYBINDINGS]` help overlay |
| `Ctrl + A` | Select entire document |
| `F8` / `Ctrl + Space` | Toggle Select Mode (`[SELECT]`) for TTY/headless terminals |
| `Ctrl + F` / `Ctrl + G` | Find & step-replace / Global replace |
| `Alt + C` | Toggle line comment for the current line/selection |
| `Alt + D` | Duplicate current line/selection |
| `Alt + Shift + Up/Down` | Move current line/selection up or down |
| `Alt + T` | Trim trailing whitespace across the file |
| `Ctrl + C` / `Ctrl + Insert` | Copy (OSC 52 + `arboard` + internal buffer) |
| `Ctrl + V` / `Shift + Insert` | Paste (native clipboard + internal fallback) |
| `Ctrl + Z` / `Ctrl + R` | Undo / Redo (up to 100 coalesced snapshots; inside Find/Search, `Ctrl+R` toggles regex) |
| `Ctrl + Left` / `Ctrl + Right` | Move by word (`+ Shift` to extend selection) |
| `Ctrl + Backspace` / `Ctrl + Delete` | Delete word backward / forward |
| `Home` / `End` / `PgUp` / `PgDn` | Line bounds & page navigation (`Ctrl+Home`/`End` for file bounds) |
| `Esc` | Cancel selection or close active modal/prompt |

> **Legacy terminals:** Some terminals collapse `Ctrl+Shift+<letter>` into `Ctrl+<letter>`. Use the built-in fallbacks `F1`/`Alt+P` (palette), `Alt+S` (Save All), `F3` (project search), `F5` (reload), `Alt+G` (Git panel), and `Ctrl+T` (reopen) if a chord is intercepted.

### Find & Replace (`Ctrl + F` / `Ctrl + G`)

| Shortcut | Action |
| :--- | :--- |
| `Type` / paste | Update query / replacement (line breaks converted to spaces); highlights update live |
| `Ctrl + E` | Toggle exact (case-sensitive) matching |
| `Ctrl + R` | Toggle regular-expression mode |
| `Ctrl + B` | Toggle whole-word matching |
| `Tab` / `Shift + Tab` | Switch between Find and Replace fields |
| `Enter` | Jump to next match / replace current match (`Ctrl+F`) or replace all (`Ctrl+G`) |
| `Alt + Enter` | Replace all matches immediately |
| `Esc` | Close Find/Replace bar and clear match highlights |

### Project-Wide Search & Replace (`F3` / `Ctrl + Shift + F`)

| Shortcut | Action |
| :--- | :--- |
| `Type` / paste | Enter query (or replacement after `Tab`); search runs on `Enter` |
| `Ctrl + E` / `Ctrl + R` / `Ctrl + B` | Toggle case / regex / whole-word flags |
| `Tab` | Switch between Query and Replace fields |
| `Enter` (Query) | Start search, or open the highlighted result at its matching line |
| `Enter` (Replace) | Confirm replacement for all reported files (`Enter`/`y`) |
| `Up` / `Down`, `PgUp` / `PgDn`, `Home` / `End` | Move through results |
| `Esc` | Close Project Search |

### Command Palette (`F1` / `Alt + P` / `Ctrl + Shift + P`)

| Shortcut | Action |
| :--- | :--- |
| `Type` / paste | Filter commands and recent files |
| `Up` / `Down` | Move selection |
| `Enter` | Run selected command / open recent file |
| `Esc` | Close palette |

Palette rows show a monochrome Unicode icon and arrow marker (`[icon][➤ label]`). Actions include New file, Open file picker, Save, Save As, Save All, Reload from disk, Toggle read-only, Cycle encoding, Cycle line-ending, Toggle preserve permissions, Toggle save backups, Restore backup, Trim trailing whitespace, Toggle line comment, Duplicate line, Move line up/down, Reopen closed tab, Project search & replace, Git status/diff/toggle change markers/stage/unstage/stage all/unstage all/commit/branches/history/discard, Save session, List sessions, Clear saved session, Show keybindings, Quit, and `Recent 1..10`.

### Git Integration (via `git` CLI)

| Context | Shortcut | Action |
| :--- | :--- | :--- |
| Git status panel | `d` / `s` / `u` / `c` | Diff / Stage / Unstage / Commit selected file |
| Git status panel | `S` / `U` / `x` | Stage all / Unstage all / Discard selected file changes |
| Git status panel | `b` / `l` / `r` / `Enter` / `Esc` | Branches / History / Refresh / Open selected file / Close panel |
| Git branches panel | `Enter` / `n` / `r` / `Esc` | Switch branch / Create new branch / Refresh / Close |
| Git history panel | `Enter` / `r` / `Esc` | View commit diff / Refresh / Close |
| Diff view | `Up`/`Down`, `PgUp`/`PgDn`, `Home`/`End`, `Esc` | Scroll / close |
| Diff view | Mouse wheel / touchpad scroll | Scroll diff lines (`±3` lines per tick) |
| Commit / branch prompts | `Type` / paste, `Enter`, `Esc` | Enter commit message or branch name / confirm / cancel |
| Discard prompt | `y`/`Enter`, `n`/`Esc` | Confirm or cancel discarding selected file changes |
| Palette | Git status, diff/stage/unstage/stage all/unstage all, commit, branches, history, discard current file | Actions hidden outside a Git repository |
| Palette | Toggle Git change markers | Show or hide in-buffer gutter signs, tints, word highlights, and deletion hints |
| Editor gutter (in repo) | `+` / `~` / `_` or `‾` | Added / modified / deleted baseline lines (compared to Git index) |

### Fuzzy File Finder & Folder Browser (`Ctrl + O`)

| Shortcut | Action |
| :--- | :--- |
| `Type` / paste | Filter workspace files (or type a path such as `~/`, `~\`, `../`, `C:\` in folder mode) |
| `Alt + O` / `Ctrl + D` | Toggle between **Files** and **Folders** mode |
| `Alt + H` / `Alt + I` | Toggle hidden-file scanning / `.gitignore` filtering |
| `Up` / `Down` or `Ctrl + P` / `Ctrl + N` | Move selection up / down |
| Mouse wheel / touchpad scroll | Move selection up / down (`±2` items per tick) |
| `PgUp` / `PgDn` / `Home` / `End` | Jump across results |
| `Ctrl + U` | Clear search query |
| `Enter` | Open selected file (or set highlighted folder as workspace root in folder mode) |
| `Tab` / `→` (Folder mode) | Step into the highlighted directory |
| `←` (Folder mode) | Go up to the parent directory |
| `Esc` / `Ctrl + O` | Close picker |

---

## Tech Stack

| Component | Crate / Tool | Purpose |
| :--- | :--- | :--- |
| **Language** | Rust (Edition 2024) | Memory safety, zero-cost abstractions, native binaries |
| **TUI Framework** | `ratatui` `0.30` | Layout engine, rounded frames, status bar, modals |
| **Terminal Backend** | `crossterm` `0.29` (`use-dev-tty`) | Cross-platform raw mode, keyboard/mouse/paste events & level-triggered Unix polling for large streamed pastes |
| **Text Buffer** | `ropey` `1.6.1` | Scalable UTF-8 B-tree rope buffer |
| **Syntax Highlighting** | `two-face` `0.5` (`syntect-fancy`) | Incremental language highlighting (`ColdarkDark` theme, 64-line checkpoints) |
| **Fuzzy Matcher** | `nucleo` `0.5.0` | High-speed `fzf`-style workspace file search |
| **Search Engine** | `regex` `1` | Literal/regex, case, and whole-word search/replace for buffer and project search |
| **Unicode Metrics** | `unicode-width` `0.2` | Accurate cell widths for tabs, UTF-8, and mouse clicks |
| **Clipboard** | `arboard` `3` + `base64` `0.23.1` | Native clipboard with OSC 52 terminal fallback, bracketed paste & streamed-paste coalescing |
| **Git Integration** | System `git` CLI + built-in diff engine | Status, branch awareness, diff, stage/unstage (single/all), commit, discard, branches, history, and background in-buffer index markers (no extra crate) |
| **Clock & Diagnostics** | `time` `0.3` + `color-eyre` `0.6.5` | Local 12-hour clock & structured panic hooks |

---

## Project Structure

```text
promix/
├── Binary-library/           # Prebuilt Linux & Windows release binaries
├── code-part/
│   ├── Cargo.toml          # Package manifest & dependencies
│   ├── Cargo.lock          # Locked dependency graph for offline builds
│   └── src/
│       ├── main.rs         # CLI entry, shared types, tabs, session/recent helpers, palette, picker & project replace
│       ├── app.rs          # App loop, modal/input handling, saving, rendering & status bar
│       ├── editor.rs       # Ropey buffer, syntax cache, auto-pairs/indent, bracket matching, line operations & renderer
│       ├── storage.rs      # Guarded load, encodings/line endings, atomic saves, backups & file stamps
│       ├── workspace.rs    # Async capped scanner, .gitignore filtering, containment & project search
│       ├── git.rs          # System git CLI integration (status/branch/diff/stage/unstage/commit/discard/branches/history)
│       ├── gitdiff.rs      # Background index-baseline diff engine, marker model & LRU cache
│       └── state.rs        # Workspace sessions and recent-file persistence
├── Documentation/          # User guide and detailed documentation
├── setup-promix/           # Linux & Windows installers, updaters (promix-update) & .desktop entry
├── Ui-components/          # Project logos, demo GIF, asciicast & branding assets
├── plan-files/             # Architecture plans, proposal, testing checklist & report
├── LICENSE                 # BSD 3-Clause License
└── README.md
```

---

## Limits & State Files

| Item | Behavior / Limit |
| :--- | :--- |
| **Max file open size** | `64 MiB` (UTF-8, UTF-8 BOM, UTF-16 LE/BE; binary/NUL rejected) |
| **Workspace scanner** | `50,000` files / `250,000` entries / depth `128` (root `.gitignore` only) |
| **Project search (`F3`)** | `2 MiB` per file / `5,000` matches (line-by-line; regex `$1` captures supported) |
| **In-buffer find (`Ctrl+F`/`G`)** | `20,000` matches / `4,000,000` chars (`120 ms` debounce; replacement inserted literally) |
| **Backups & atomic save** | `.<name>.promix.bak` in target folder; temp-write + `fsync` + rename (`swap` file on Windows) |
| **In-buffer Git markers** | Index baseline (`git show :<path>`); `8 MiB` / `400,000` lines per file; `200 ms` debounce; background worker; baseline LRU `64` files / `64 MiB`; ignored/binary/UTF-16/conflicted/oversized files skip markers |
| **Sessions & recent files** | `$PROMIX_STATE_DIR` → `~/.local/state/promix` (Linux) or `%LOCALAPPDATA%\Promix` (Windows); 20 recent files (10 in palette), last 20 closed tabs |

> **Note:** Startup session restore reopens saved named tabs with cursor/scroll offsets and picker flags when launching on a directory; split pane layouts and lazy/unnamed buffers are not persisted.

---

## Roadmap

### Completed
- [x] Cross-platform terminal lifecycle & Windows Terminal / Alacritty UI compatibility fixes
- [x] `ratatui` viewport with line-number gutter, full-row cursor highlight & minimal dark theme
- [x] Dual-zone status bar with dirty indicator, auto-expiring messages & 12-hour local clock
- [x] Core editing, `Ctrl+A` select all, 2D scrolling & horizontal scroll rendering fixes, mouse selection & `Ctrl+J` jump-to-line
- [x] Clipboard copy/paste with Base64 OSC 52 fallback & 100-step coalesced undo/redo
- [x] Scalable `ropey` text-buffer backend (removing line-count limits)
- [x] Extension-gated auto-pairs (`()`, `[]`, `{}`, `""`, `''`) & context-aware auto-indentation
- [x] Built-in `nucleo` fuzzy file opener (`Ctrl+O`) & workspace file creator (`Ctrl+N`)
- [x] Find & replace (case-insensitive search, `Ctrl+E` exact-match toggle, live match highlighting & global replace)
- [x] Incremental syntax highlighting (`two-face` + `syntect-fancy` with `ColdarkDark` theme & 64-line checkpoint cache)
- [x] Multi-tab workspace (`Ctrl+P` / `Ctrl+Y` / `Ctrl+W`), inline `[SAVE AS]` for unnamed buffers, multi-tab `Ctrl+Q` unsaved-changes handler & status-bar path shortener
- [x] **v0.1.4-beta:** Wider `Ctrl+O` fuzzy finder (`100×30`), compact idle status-bar path bounds (`8–20` chars), SHA-256 checksum & optional `aria2c` installer/updater acceleration with API rate-limit fallback, and Windows `promix.ico` shortcut integration
- [x] **v0.1.5-beta:** Added `-v` / `--version` CLI output, cleaner default dotfile/dotfolder filtering in the `Ctrl+O` fuzzy finder (with automatic opt-in for `promix .hidden-dir`), and version-tracking installers/updaters (SHA-256 digest fallback for older installs, current→target reporting & up-to-date skip in `promix-update`)
- [x] **v0.1.6-beta:** Headless / server mode support completed — 3-tier `AppClipboard` (`arboard` headless guard, SSH/`tmux`/`screen` OSC 52 passthrough & internal buffer + `Ctrl+Insert`/`Shift+Insert`), TTY Select Mode (`F8` / `Ctrl+Space` with `[SELECT]` badge) & `Ctrl+Up`/`Down` selection, dirty-checked smart redraw loop (`needs_redraw`), and updated `52×26` `[KEYBINDINGS]` modal
- [x] **v0.1.8-beta:** Recursive binary-tree split panes (`SplitNode`: vertical `Ctrl+\` / `Ctrl+4`, horizontal `Ctrl+Shift+\` / `Ctrl+|`, nested splits, `Alt+Arrows` spatial focus, mouse-click pane focus, `Alt+W` unsplit keeping tabs open), cross-platform `FolderBrowser` inside `Ctrl+O` (`Alt+O` / `Ctrl+D` toggle, `~`/`~/`/`~\`, relative/absolute & Windows `C:\` paths), Kitty `DISAMBIGUATE_ESCAPE_CODES` keyboard enhancement flags, `Picker::tick() -> bool` redraw gating, enlarged `56×29` `[KEYBINDINGS]` modal, `base64 0.23.1` dependency update
- [x] **v0.1.9-beta:** Split-pane & picker polish — isolated shared-tab rendering (`Editor::render_shared()`) and accurate first-click cursor placement (`char_at_position_with_scroll()` + per-pane `last_scroll`), unified `Alt+O / Ctrl+D` folder-browser hints across status/footer/help UI, corrected `Vertical split` help label, removed leftover picker debug status text, blocked `Alt`+letter keys from leaking into picker queries, and removed the unreachable duplicate `Ctrl+Q` branch
- [x] **v0.2.0-beta:** Removed embedded `#[cfg(test)]` test modules from `src/main.rs` and `src/editor.rs` for a leaner production source layout
- [x] **v0.2.1-beta:** Enlarged `[KEYBINDINGS]` help overlay (`72×30`) with red keybinding labels and refreshed descriptions, streamlined `is_folder_toggle_key()` to `Alt+O` / `Ctrl+D` only, updated folder/file picker footer hints (`[⇄][➤ enter]`, `[Enter][➤ Select 🖿 ]`, `[Alt+O / Ctrl+D][➤ Files/Folders 🗁 ]`) and status prompt (` / Tab`), and updated the asciinema demo recording link
- [x] **v0.2.2-beta:** Folder-browser fixes — hid `..` during active filter queries and on unreadable/invalid directories (`list_subfolders()`, removing `FolderEntry::is_parent`), and made `Enter` always select the highlighted folder as workspace root (including `..` for the parent directory) while `←`, `→`, and `Tab` handle browsing
- [x] **v0.4.0-beta UI polish:** `[KEYBINDINGS]` help overlay now uses a responsive two-column layout with a vertical divider, balanced/wrapped entries, and keyboard scrolling fallback on very small terminals; picker footer keybinding hints are split into a move/open/close row plus an Alt+ hint row with `[Alt+H][➤ hidden]` beside `[Alt+I][➤ .gitignore]`, a `├────┤` divider separates the list from the footer, folder picker titles shorten dynamically, and command palette rows show monochrome Unicode icons (`[icon][➤ label]`)
- [x] **v0.4.0-beta hardening & workflow update:** Guarded file loading (64 MiB cap, UTF-8/UTF-8 BOM/UTF-16 LE/BE, reject binary/invalid UTF-8 without binding path), atomic temp-write + `fsync` + rename saves with permission preservation, `.promix.bak` backups/restore, external-change detection (reload/keep local), overwrite and dirty-close confirmations, encodings/line endings, read-only mode, Save All, reopen closed tab, recent files, per-workspace session persistence, lazy new-file creation, workspace-root path containment (no absolute/`..`/symlink escape), background capped/cancellable `.gitignore`-aware file scanning and project search/replace, find regex/whole-word/case toggles + replace current/all + prompt paste across prompts, bracket matching, comment toggle, duplicate/move line, trim trailing whitespace, command palette with monochrome Unicode icons, Save/List sessions, system-`git` integration (status/branch/diff/stage/unstage/stage-all/unstage-all/commit/discard/branch switch/create/history), and streamed-paste coalescing for Windows/raw terminals (literal multi-line/tab insert bypassing auto-pairs/indent, one undo step, one redraw)
- [x] **v0.4.1-beta security & integrity fixes:** Linear-time per-line in-buffer search offset tracking (`find_all()`), symlink-following save refusal (`fs::symlink_metadata()` in `storage::save()`, Unix `dev`/`ino` `FileStamp` checks, canonicalize-once on open/project replace), failed-open path-binding guard (`open_path_in_tabs()` / `App::new()`), Save As conflict guard against overwriting another open tab (`other_tab_index_for_path()` in both prompt and `perform_save_to()`), absolute `%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe` path in generated `promix-update.cmd`, and fail-closed SHA-256 verification in both `setup-linux.sh` and `promix-update.sh`
- [x] **v0.4.2-beta:** In-buffer Git change markers against the Git index baseline (`git::index_baseline()` with `run_git_limited()` capped stdout) — editor gutter signs (`+` added, `~` modified, `_`/`‾` deleted), line tints, inline word-change highlights, and `⋯ -N` deletion hints; background `promix-git-diff` worker (`gitdiff.rs`) with `200 ms` debounce, bounded Patience/Myers line & word diff, LRU baseline cache (`64` files / `64 MiB`), `8 MiB`/`400,000`-line limits, precise index-change invalidation, and palette **Toggle Git change markers** (no extra crate); modal mouse-wheel scrolling in the Git diff view (`±3` lines) and File/Folder picker (`±2` items) plus updated editor wheel scrolling (`±2` lines / `±4` cols); and trailing-tab `dedent()` cleanup (`strip_suffix('\t')`)

### Planned
- [ ] LSP integration & autosuggestion
- [ ] Multi-cursor editing
- [ ] Crash recovery for unsaved buffers

---

## Contributing

Contributions are welcome!

> [!IMPORTANT]
> **Contribution Rule:** Please write and submit **human-authored code only**—do not use AI to generate or push code contributions to this repository.

---

## License & Author

- **Author & Maintainer:** [Mrinal Pramanick](https://linkedin.com/in/mrinalpramanick) ([@0exu](https://github.com/0exu))
- **License:** Distributed under the [BSD 3-Clause License](./LICENSE).
