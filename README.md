<div align="center">

<h1><img src="./Ui-components/minimal-logo.png" alt="Promix Logo" width="44" align="absmiddle" />&nbsp; Promix</h1>

**A Fast, Secure, and Cross-Platform Terminal Text Editor Built in Pure Rust**

[![Version](https://img.shields.io/badge/version-v0.2.2--beta-blue?style=flat-square)](https://github.com/0exu/promix)
[![Language](https://img.shields.io/badge/Rust-Edition%202024-orange?style=flat-square&logo=rust)](https://www.rust-lang.org/)
[![License](https://img.shields.io/badge/License-BSD%203--Clause-green?style=flat-square)](./LICENSE)
[![Platform](https://img.shields.io/badge/Platform-Linux%20%7C%20Windows-lightgrey?style=flat-square)](#quick-start)

*Zero-config ergonomics • Multi-tab editing • Recursive split panes • Ropey text engine • Syntax highlighting • Fuzzy file & folder browser • Find & Replace • Auto-pairs & auto-indent*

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

- **Multi-Tab Workspace & Unsaved-File Handler** — Manage multiple open files in a top tab strip (appearing automatically once a second tab opens) with `Ctrl+P` / `Ctrl+Y` navigation and `Ctrl+W` close protection. Unnamed buffers prompt `[SAVE AS]` on `Ctrl+S`, and `Ctrl+Q` lists every unsaved tab (`y` saves all named tabs and prompts `[SAVE AS]` for unnamed ones; `n` discards all; `Esc` cancels).
- **Scalable Rope Text Engine (`ropey`)** — Removes fixed line-count ceilings (`>100k` lines), delivering smooth scrolling, `O(log N)` edits, streaming buffered saves (`BufWriter`), and 100-step coalesced undo/redo history.
- **Incremental Syntax Highlighting (`two-face`)** — Language-aware highlighting via `syntect` and the embedded `ColdarkDark` theme with a 64-line checkpoint cache, lazy viewport parsing, and automatic invalidation on edits, undo, and redo.
- **Recursive Split Panes (`SplitNode`)** — Split your workspace into nested vertical (`Ctrl+\` or legacy `Ctrl+4`) and horizontal (`Ctrl+Shift+\` or `Ctrl+|`) 50/50 panes so you can view multiple files side by side or stacked. Move focus spatially with `Alt + Arrow` keys or left-click a pane, and close only the focused pane (keeping tabs open) with `Alt + W`.
- **Built-in Fuzzy File Finder (`nucleo`) & Folder Browser** — Open files anywhere in your workspace into tabs with `Ctrl+O`, or create new files on the fly with `Ctrl+N`—no external `fzf` installation required. Skips hidden dotfiles and dotfolders by default unless opened directly on a hidden folder (`promix .config`). Toggle into **Folder Browser** mode inside the picker (`Alt+O` / `Ctrl+D`) to browse across directories (`~/`, `~\`, relative, absolute, and Windows `C:\` drives) and switch your workspace root live.
- **Live Find & Replace** — Highlight all matches across the buffer in real time with `Ctrl+F` (step-by-step find/replace) or `Ctrl+G` (global replace), defaulting to case-insensitive matching with a `Ctrl+E` exact-match toggle.
- **Smart Auto-Pairs & Auto-Indentation** — Extension-aware auto-closing for `()`, `[]`, `{}`, `""`, and `''` (with selection wrapping, over-typing, and smart apostrophe handling) plus 4-space nested indentation and empty-block splitting.
- **Modern Editing & Navigation** — Word-wise cursor movement and deletion, `Shift+Arrow` / `Ctrl+Up`/`Down` / `Ctrl+A` selection, TTY-friendly Select Mode (`F8` / `Ctrl+Space`), mouse click/drag selection, 2D mouse wheel scrolling, and `Ctrl+J` jump-to-line.
- **3-Tier Clipboard Integration (`AppClipboard`)** — Prefers native OS clipboard (`arboard`, skipped cleanly on headless Linux without `DISPLAY`/`WAYLAND_DISPLAY`), sends Base64 **OSC 52** escapes automatically over SSH/`tmux` (with `tmux` & GNU `screen` passthrough wrappers), and keeps an in-process buffer so `Ctrl+C`/`Ctrl+Insert` and `Ctrl+V`/`Shift+Insert` still work on headless servers.
- **Safety & Terminal Polish** — Line-number gutter, active line highlight, dual-zone status bar with smart path shortening (`…/parent/file` on narrow terminals), dirty-file marker (`🌿`), `[SELECT]` select-mode badge, 4-second auto-expiring status notifications, live 12-hour clock, dirty-checked smart redraw loop (`needs_redraw`), global `Ctrl+Q` unsaved-tabs confirmation modal, and RAII terminal restoration on exit or panic.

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

### Editor & File Operations

| Shortcut | Action |
| :--- | :--- |
| `Ctrl + S` | Save active tab (`[SAVE AS]` prompt if unnamed) |
| `Ctrl + Q` | Quit editor globally (lists all unsaved tabs if any are dirty) |
| `Ctrl + O` | Open built-in `nucleo` fuzzy file finder (opens in a new tab) |
| `Ctrl + N` | Create a new file in the workspace root (opens in a new tab) |
| `Ctrl + P` / `Ctrl + Y` | Switch to previous / next tab (also `Ctrl+Shift+Tab`/`Ctrl+Tab`, `Ctrl+PgUp`/`PgDn`) |
| `Ctrl + W` | Close active tab (or close split pane if only 1 tab remains; dirty tabs are protected) |
| `Ctrl + \` | Split focused pane vertically (50/50; legacy `Ctrl + 4` fallback) |
| `Ctrl + Shift + \` / `Ctrl + \|` | Split focused pane horizontally (50/50, supports nested splits) |
| `Alt + Arrows` | Move focus spatially across split panes (left-click also switches focus) |
| `Alt + W` | Close focused split pane / unsplit while keeping all tabs open |
| `Ctrl + J` | Jump to a specific line number |
| `Ctrl + H` | Toggle the `[KEYBINDINGS]` help overlay |
| `Ctrl + A` | Select entire document |
| `F8` / `Ctrl + Space` | Toggle Select Mode (`[SELECT]`) — arrows extend selection on TTY/headless |
| `Ctrl + F` | Open Find bar (case-insensitive by default; `Tab` to Replace) |
| `Ctrl + G` | Open Global Find & Replace bar |
| `Ctrl + C` / `Ctrl + Insert` | Copy (`arboard` + OSC 52 w/ `tmux`/`screen` + internal buffer) |
| `Ctrl + V` / `Shift + Insert` | Paste (native clipboard + internal buffer fallback) |
| `Ctrl + Z` / `Ctrl + R` | Undo / Redo (up to 100 coalesced snapshots) |
| `Ctrl + Left` / `Ctrl + Right` | Jump by word (`+ Shift` to extend selection) |
| `Ctrl + Backspace` / `Ctrl + Delete` | Delete word backward / forward |
| `Home` / `End` / `PgUp` / `PgDn` | Line bounds & page navigation (`Ctrl+Home`/`End` for file bounds) |
| `Esc` | Cancel selection or close active modal |

### Find & Replace (`Ctrl + F` / `Ctrl + G`)

| Shortcut | Action |
| :--- | :--- |
| `Type` | Update query / replacement and highlight matches live |
| `Ctrl + E` | Toggle exact (case-sensitive) matching |
| `Tab` / `Shift + Tab` | Switch between Find and Replace fields |
| `Enter` | Jump to next match / replace current match (`Ctrl+F`) or replace all (`Ctrl+G`) |
| `Esc` | Close Find/Replace bar and clear match highlights |

### Fuzzy File Finder & Folder Browser (`Ctrl + O`)

| Shortcut | Action |
| :--- | :--- |
| `Type` | Filter workspace files (or type a path such as `~/`, `~\`, `../`, `C:\` in folder mode) |
| `Alt + O` / `Ctrl + D` | Toggle between **Files** and **Folders** mode |
| `Up` / `Down` or `Ctrl + P` / `Ctrl + N` | Move selection up / down |
| `PgUp` / `PgDn` / `Home` / `End` | Jump across results |
| `Ctrl + U` | Clear search query |
| `Enter` | Open selected file in focused pane/tab (or set the highlighted folder, including `..`, as workspace root in folder mode) |
| `Tab` / `→` (Right Arrow) *(Folder mode)* | Step into the highlighted directory (shown as `[⇄]` / `` in the UI) |
| `←` (Left Arrow) *(Folder mode)* | Go up to the parent directory (shown as `[⇄]` in the UI) |
| `Esc` / `Ctrl + O` | Close file / folder picker |

---

## Tech Stack

| Component | Crate / Tool | Purpose |
| :--- | :--- | :--- |
| **Language** | Rust (Edition 2024) | Memory safety, zero-cost abstractions, native binaries |
| **TUI Framework** | `ratatui` `0.30` | Layout engine, rounded frames, status bar, modals |
| **Terminal Backend** | `crossterm` `0.29` | Cross-platform raw mode, keyboard/mouse/paste events |
| **Text Buffer** | `ropey` `1.6.1` | Scalable UTF-8 B-tree rope & streaming file writes |
| **Syntax Highlighting** | `two-face` `0.5` (`syntect-fancy`) | Incremental language highlighting (`ColdarkDark` theme, 64-line checkpoints) |
| **Fuzzy Matcher** | `nucleo` `0.5.0` | High-speed `fzf`-style workspace file search |
| **Search Engine** | `regex` `1` | Case-insensitive & exact-match literal search/replace |
| **Unicode Metrics** | `unicode-width` `0.2` | Accurate cell widths for tabs, UTF-8, and mouse clicks |
| **Clipboard** | `arboard` `3` + `base64` `0.23.1` | Native clipboard with OSC 52 terminal fallback |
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
│       ├── main.rs         # CLI entry, tabs, recursive SplitNode panes, Save-As/quit guard, Nucleo picker & folder browser, Find/Replace & UI
│       └── editor.rs       # Ropey buffer, two-face syntax cache, auto-pairs, auto-indent & renderer
├── Documentation/          # User guide and detailed documentation
├── setup-promix/           # Linux & Windows installers, updaters (promix-update) & .desktop entry
├── Ui-components/          # Project logos, demo GIF, asciicast & branding assets
├── plan-files/             # Architecture plans, proposal, testing checklist & report
├── LICENSE                 # BSD 3-Clause License
└── README.md
```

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
- [x] **v0.1.8-beta:** Recursive binary-tree split panes (`SplitNode`: vertical `Ctrl+\` / `Ctrl+4`, horizontal `Ctrl+Shift+\` / `Ctrl+|`, nested splits, `Alt+Arrows` spatial focus, mouse-click pane focus, `Alt+W` unsplit keeping tabs open), cross-platform `FolderBrowser` inside `Ctrl+O` (`Alt+O` / `Ctrl+D` toggle, `~`/`~/`/`~\`, relative/absolute & Windows `C:\` paths), Kitty `DISAMBIGUATE_ESCAPE_CODES` keyboard enhancement flags, `Picker::tick() -> bool` redraw gating, enlarged `56×29` `[KEYBINDINGS]` modal, `base64 0.23.1` dependency update, and `proto_tests` unit tests
- [x] **v0.1.9-beta:** Split-pane & picker polish — isolated shared-tab rendering (`Editor::render_shared()`) and accurate first-click cursor placement (`char_at_position_with_scroll()` + per-pane `last_scroll`), unified `Alt+O / Ctrl+D` folder-browser hints across status/footer/help UI, corrected `Vertical split` help label, removed leftover picker debug status text, blocked `Alt`+letter keys from leaking into picker queries, and removed the unreachable duplicate `Ctrl+Q` branch
- [x] **v0.2.0-beta:** Removed embedded `#[cfg(test)]` test modules from `src/main.rs` and `src/editor.rs` for a leaner production source layout
- [x] **v0.2.1-beta:** Enlarged `[KEYBINDINGS]` help overlay (`72×30`) with red keybinding labels and refreshed descriptions, streamlined `is_folder_toggle_key()` to `Alt+O` / `Ctrl+D` only, updated folder/file picker footer hints (`[⇄][➤ enter]`, `[Enter][➤ Select 🖿 ]`, `[Alt+O / Ctrl+D][➤ Files/Folders 🗁 ]`) and status prompt (` / Tab`), and updated the asciinema demo recording link
- [x] **v0.2.2-beta:** Folder-browser fixes — hid `..` during active filter queries and on unreadable/invalid directories (`list_subfolders()`, removing `FolderEntry::is_parent`), and made `Enter` always select the highlighted folder as workspace root (including `..` for the parent directory) while `←`, `→`, and `Tab` handle browsing

### Planned
- [ ] Regex pattern search
- [ ] LSP integration & autosuggestion
- [ ] Custom user themes & configuration
- [ ] Session persistence & crash-recovery backups

---

## Contributing

Contributions are welcome!

> [!IMPORTANT]
> **Contribution Rule:** Please write and submit **human-authored code only**—do not use AI to generate or push code contributions to this repository.

---

## License & Author

- **Author & Maintainer:** [Mrinal Pramanick](https://linkedin.com/in/mrinalpramanick) ([@0exu](https://github.com/0exu))
- **License:** Distributed under the [BSD 3-Clause License](./LICENSE).
