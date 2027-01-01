# Promix User Guide

> **Version:** `v0.4.2-beta` &nbsp;|&nbsp; **Language:** Pure Rust (Edition 2024) &nbsp;|&nbsp; **License:** BSD 3-Clause
> **Project Owner & Lead Developer:** [Mrinal Pramanick](https://linkedin.com/in/mrinalpramanick) ([@0exu](https://github.com/0exu))  
> **Documentation Contributor:** Tanu Kumari

---

## Table of Contents

1. [Introduction & Why Promix](#1-introduction--why-promix)
2. [Installation, Updating & Launching](#2-installation-updating--launching)
3. [2-Minute Quick Tutorial (For First-Time Users)](#3-2-minute-quick-tutorial-for-first-time-users)
4. [Understanding the Promix Screen](#4-understanding-the-promix-screen)
5. [Core Editing, Navigation & Selection](#5-core-editing-navigation--selection)
6. [Auto-Pairs & Smart Auto-Indentation](#6-auto-pairs--smart-auto-indentation)
7. [Syntax Highlighting](#7-syntax-highlighting)
8. [File Management, Multi-Tab Workspace, Split Panes & Safe Exit](#8-file-management-multi-tab-workspace-split-panes--safe-exit)
9. [Find & Replace](#9-find--replace)
10. [Clipboard & Bracketed Paste](#10-clipboard--bracketed-paste)
11. [Jump to Line](#11-jump-to-line)
12. [Project-Wide Search & Replace](#12-project-wide-search--replace)
13. [Command Palette & Editor Polish](#13-command-palette--editor-polish)
14. [Git Integration](#14-git-integration)
15. [Practical Workflow Recipes](#15-practical-workflow-recipes)
16. [Complete Keybindings Reference](#16-complete-keybindings-reference)
17. [Troubleshooting & Planned Enhancements](#17-troubleshooting--planned-enhancements)

---

## 1. Introduction & Why Promix

**Promix** is a fast, memory-safe, cross-platform terminal based text editor built in **100% Pure Rust**. Whether you are writing your first program, editing configuration files over SSH, or working across large source codebases, Promix gives you modern editor features directly inside your terminal with zero setup.

### Core Objectives
- **Zero-Config Ergonomics:** Works right out of the box with familiar `Ctrl`-based shortcuts (`Ctrl+S` save, `Ctrl+Q` quit, `Ctrl+F` find, `Ctrl+O` open, `Ctrl+H` help)—no complex plugin configuration or modal learning curve required.
- **Minimal Memory & Binary Footprint:** Compiles to a single self-contained native executable with low RAM overhead and instant startup.
- **No Artificial Line Limits:** Backed by a [`ropey`](https://docs.rs/ropey) UTF-8 B-tree rope text engine (`ropey 1.6.1`), keeping editing and scrolling smooth even past `100,000` lines.
- **Cross-Platform Consistency:** Runs consistently across Linux terminals, Alacritty, and Windows Terminal, with automatic RAII terminal restoration on normal exit or panic.
- **Safety-First Workflow:** Atomic saves with backups, external-change detection, encoding/line-ending support, read-only protection, guarded file loading, workspace-root containment, session persistence, project-wide search/replace, a command palette, and system-`git` integration.

### Live Demo

[![Promix Terminal Demo](../Ui-components/promix.gif)](https://asciinema.org/a/rX3d5S71z0fyy18H)

- **Interactive Recording:** [Watch on asciinema](https://asciinema.org/a/rX3d5S71z0fyy18H)
- **Raw Asciicast File:** [`Ui-components/promix.cast`](../Ui-components/promix.cast)

### Choose Your Track (Beginner vs. Pro)

| Track | Recommended Sections | Key Shortcuts |
| :--- | :--- | :--- |
| **Beginner** | [§2 Install](#2-installation-updating--launching) → [§3 Quick Tutorial](#3-2-minute-quick-tutorial-for-first-time-users) → [§4 Screen Layout](#4-understanding-the-promix-screen) → [§8 Files & Tabs](#8-file-management-multi-tab-workspace-split-panes--safe-exit) | `Ctrl+O`, `Ctrl+N`, `Ctrl+S`, `Ctrl+F`, `Ctrl+Z`, `Ctrl+H`, `Ctrl+Q` |
| **Power User / Pro** | [§8 Splits & Sessions](#recursive-split-panes-splitnode) → [§9 Regex Find](#9-find--replace) → [§12 Project Search](#12-project-wide-search--replace) → [§13 Command Palette](#13-command-palette--editor-polish) → [§14 Git](#14-git-integration) | `F1`/`Alt+P`, `F3`, `Alt+G`, `Ctrl+\`, `Alt+S`, `Ctrl+T`, `Alt+H`/`I` |
| **Troubleshooting** | [§17 Troubleshooting Playbook](#17-troubleshooting--planned-enhancements) | Exact causes & fixes for files, keys, paste, Git, search, and sessions |

---

## 2. Installation, Updating & Launching

### Option A: One-Command Linux Setup (Recommended on Linux)

Promix provides an automated Linux installer in [`setup-promix/setup-linux.sh`](../setup-promix/setup-linux.sh) that installs the latest stable release binary, desktop entry, icon, and updater command.

**Prerequisites:** `curl`, `jq`, `sudo`, and `sha256sum` (optional: `aria2c` for 16-connection download acceleration).

```bash
curl -fsSL https://raw.githubusercontent.com/0exu/promix/main/setup-promix/setup-linux.sh | bash
```

**What this installs & verifies:**
| Item | Path | Purpose |
| :--- | :--- | :--- |
| **Promix Binary** | `/usr/share/promix/promix` | Latest stable release executable (SHA-256 verified) |
| **Version Metadata** | `/usr/share/promix/version` | Records installed release tag for `promix-update` |
| **Updater Script** | `/usr/share/promix/promix-update.sh` | Safe atomic release updater (`bash -n` validated) |
| **CLI Commands** | `/usr/local/bin/promix`, `/usr/local/bin/promix-update` | Run `promix` or `promix-update` from any directory |
| **App Icon & Menu Entry** | `/usr/share/promix/promix.png`, `/usr/share/applications/promix.desktop` | Launches Promix from your Linux application launcher and registers file-type associations |

**Updating Promix anytime (Linux):**
```bash
promix-update
```
`promix-update` checks `/usr/share/promix/version` (or recovers older versions by matching your installed binary's SHA-256 digest against release assets), prints `Current version` and `Target version` (resolving redirect tags if the GitHub API is rate-limited), and exits early if you are already up to date. Both `setup-linux.sh` and `promix-update.sh` enforce **fail-closed SHA-256 verification**—they refuse to download or install if a valid 64-character SHA-256 digest is unavailable from release metadata. When a newer verified build is available, it downloads via `aria2c` (16 connections) or `curl`, verifies its checksum, atomically swaps `/usr/share/promix/promix`, and refreshes `/usr/share/promix/promix.png` (PNG-verified, removing any legacy `promix.svg`)—if anything fails, your existing binary stays untouched.

**Uninstalling (if needed):**
```bash
sudo rm -rf /usr/share/promix /usr/local/bin/promix /usr/local/bin/promix-update /usr/share/applications/promix.desktop
```

---

### Option B: One-Command Windows Setup (Recommended on Windows)

Promix provides a native Windows PowerShell installer in [`setup-promix/setup-windows.ps1`](../setup-promix/setup-windows.ps1) and updater in [`setup-promix/promix-update.ps1`](../setup-promix/promix-update.ps1) that require **no Administrator/UAC prompt** and use built-in Windows tools (`curl.exe` + PowerShell, with optional `aria2c` acceleration).

**In Command Prompt (`cmd.exe`):**
```cmd
curl -fsSL https://raw.githubusercontent.com/0exu/promix/main/setup-promix/setup-windows.ps1 | powershell -NoProfile -ExecutionPolicy Bypass -Command "iex ([Console]::In.ReadToEnd())"
```

**In PowerShell:**
```powershell
irm https://raw.githubusercontent.com/0exu/promix/main/setup-promix/setup-windows.ps1 | iex
```

**What this installs & verifies:**
| Item | Path | Purpose |
| :--- | :--- | :--- |
| **Promix Binary** | `%LOCALAPPDATA%\Promix\promix.exe` | Latest stable Windows release (SHA-256 & PE `MZ` verified) |
| **Version Metadata** | `%LOCALAPPDATA%\Promix\version` | Records installed release tag for `promix-update` |
| **Updater Scripts** | `%LOCALAPPDATA%\Promix\promix-update.ps1`, `promix-update.cmd` | Syntax-checked atomic updater (`promix-update.cmd` invokes the absolute `%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe` path) |
| **User `PATH` Entry** | `%LOCALAPPDATA%\Promix` | Run `promix` and `promix-update` from any directory |
| **App Icon & Shortcut** | `%LOCALAPPDATA%\Promix\promix.ico`, Start Menu `Promix.lnk` | Launches Promix from the Windows Start Menu with the Promix icon |

**Updating Promix anytime (Windows):**
Close any running `promix` window first (Windows cannot replace a running `.exe`), then run:
```cmd
promix-update
```
`promix-update` prints `Current version` and `Target version` (auto-detecting pre-existing installs via SHA-256 asset-digest lookup), skips downloading when already on the latest tag, and updates both `promix.exe` and `version` atomically on upgrade.

**Uninstalling (if needed):**
```powershell
Remove-Item -Recurse -Force "$env:LOCALAPPDATA\Promix"
Remove-Item -Force "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Promix.lnk" -ErrorAction SilentlyContinue
```

---

### Option C: Prebuilt Binaries (Linux & Windows)

Ready-to-run executables are included directly in the repository under [`Binary-library/`](../Binary-library):
- **Linux:** `./Binary-library/promix`
- **Windows:** `.\Binary-library\promix.exe`

---

### Option D: Build from Source

Requires the [Rust toolchain](https://www.rust-lang.org/tools/install) (Edition 2024).

```bash
# From GitHub
git clone https://github.com/0exu/promix.git
cd promix/code-part

# From GitLab
git clone https://gitlab.com/0warn/Promix.git
cd Promix/code-part

# From CodeBerg
git clone https://codeberg.org/0warn/Promix.git
cd Promix/code-part

# First build (fetches crates over the network; later builds can use --offline)
cargo build

# Optimized release build
cargo build --release
```

After the first build caches dependencies locally using `Cargo.lock`, you can rebuild completely offline anytime using `cargo build --offline` or `cargo build --release --offline`. The compiled binary is placed at `code-part/target/release/promix` (or `promix.exe` on Windows).

---

### Command-Line Launch Modes

Promix checks its first argument to decide your workspace root and whether to open the file finder right away:

| Command | Behavior | Best For |
| :--- | :--- | :--- |
| `promix -v` / `promix --version` | Prints `[🌿][➤ promix 0.4.2-beta]` and exits cleanly. | Verifying your installed version in a shell |
| `promix` | Uses the current directory as the workspace root and opens the **Fuzzy File Finder**. | Browsing and editing files in your current folder |
| `promix .` | Same as above: opens the current directory in the **Fuzzy File Finder**. | Quick project-folder entry |
| `promix <directory>` | Sets `<directory>` as the workspace root and opens the **Fuzzy File Finder** scoped to it (passing a dot-prefixed folder like `promix .config` also enables scanning hidden dotfiles/folders). | Jumping into project or hidden config folders |
| `promix <file_path>` | Opens `<file_path>` directly (setting its parent folder as the workspace root). If the file does not exist yet, opens a lazy buffer targeting that path without creating it on disk until the first save. Oversized, binary, or invalid UTF-8 files are rejected without binding the path to an empty buffer. | Editing or creating a specific file immediately |

---

## 3. 2-Minute Quick Tutorial (For First-Time Users)

If this is your first time using Promix, follow these 6 steps to learn the entire daily workflow:

1. **Launch in a folder:** Run `promix .` inside any project directory. The **Fuzzy File Finder** (`][FIND FILE][`) opens automatically.
2. **Open or create a file:**
   - Start typing a filename to filter the list, then press `Enter` to open it.
   - Or press `Ctrl + N`, type `hello.rs` (or `notes.md`, or a nested path like `src/util.rs`), and press `Enter` to create a lazy new buffer; the file and any missing parent directories are created on its first save.
3. **Write code effortlessly:** Type `fn main() {` and press `Enter`. Promix automatically closes `{}` and indents the inner line by 4 spaces.
4. **Open a second file in a tab:** Press `Ctrl + O`, pick another file, and press `Enter`. A tab strip appears at the top! Switch tabs with `Ctrl + P` (previous) and `Ctrl + Y` (next).
5. **Find text:** Press `Ctrl + F`, type a word to highlight every match across the file, press `Enter` to jump through matches, and press `Esc` when done.
6. **Save and quit safely:** Press `Ctrl + S` to save the active tab (`🌿` disappears). Press `Ctrl + Q` to exit—if any tab still has unsaved edits, Promix lists them and asks whether to save all (`y`), discard all (`n`), or cancel (`Esc`).

> **Tip:** Forgot a shortcut? Press `Ctrl + H` anytime to pop open the built-in **`][KEYBINDINGS][`** cheat sheet!

---

## 4. Understanding the Promix Screen

Promix keeps the screen clean and distraction-free using a three-region layout rendered by `ratatui`:

```text
┌──────────────────────────────────────────────────────────────────────────────────┐
│  main.rs 🌿 │ README.md │ Cargo.toml                                             │ ← Tab Strip (appears when 2+ tabs are open)
├──────────────────────────────────────────────────────────────────────────────────┤
│   1  fn main() {                                                                 │
│   2      println!("Hello, Promix!");█                                            │ ← Editor Viewport (Line Gutter + Syntax Highlight + Active Line)
│   3  }                                                                           │
│                                                                                  │
├──────────────────────────────────────────────────────────────────────────────────┤
│ [PROMIX][☯]  🌿 [➤] …/code-part/src/main.rs         [LN ➤ 2][COL ➤ 33] [04:45 PM]│ ← Dual-Zone Status Bar
└──────────────────────────────────────────────────────────────────────────────────┘
```

### A. Tab Strip (Top Row — Shown When 2+ Tabs Exist)
- Lists every open tab by filename (or `[No name]` for unnamed buffers).
- Highlights the active tab in blue and marks any tab containing unsaved changes with `🌿`.

### B. Editor Viewport (Center Area)
- **Rounded Frame & Split Panes:** Clean bordered workspace (`BorderType::Rounded`). When split (`Ctrl + \`, `Ctrl + Shift + \`), each pane displays its own title (` <pane#> <filename>[ 🌿] `); the focused pane is highlighted with a blue accent border while inactive panes use a dimmed border.
- **Dynamic Line-Number Gutter & Git Sign Column:** Automatically widens as your file grows past 10, 100, 1,000, or 100,000+ lines. When in-buffer Git markers are enabled inside a repository, a one-cell sign column appears beside the numbers: `+` for added lines, `~` for modified lines, and `_` / `‾` for deleted lines (with a compact `⋯ -N` deletion count). Toggle the column and decorations from the palette (**Toggle Git change markers**).
- **Active Cursor Line & Reversed Block Cursor:** Highlights the full row containing the cursor and draws the block cursor inside the text layer so modal overlays always cover it cleanly.
- **Visual Highlights:** Clearly distinguishes selected text (`LightBlue` background), live search matches (warm yellow highlight with dark text), and Git changes (subtle green/blue line tints, brighter inline word-change highlights on modified lines, and deletion hints at the end of the anchor line).

### C. Dual-Zone Status Bar (Bottom Row)
- **Left Zone:**
  - `[PROMIX][☯]` identity badge.
  - `🌿` dirty indicator whenever the active tab has unsaved changes.
  - `[SELECT]` badge when Select Mode (`F8` / `Ctrl + Space`) is active.
  - Active inline prompt when using **Find/Replace** (`[FIND]`, `[EXACT]`, `[GLOBAL]`, flags/errors, and replaced counts), **New File** (`[NEW FILE]`), **Save As** (`[SAVE AS]`), or **Jump to Line** (`[JUMP TO]`). Inline prompts hide the right-side cursor/clock/git spans and truncate long text while keeping validation errors (`! ...`) visible. Pasting into any prompt inserts single-line text.
  - Persistent tab badges: encoding/line-ending (`[UTF-8|LF]`, `[UTF-8 BOM|CRLF]`, `[UTF-16 LE|LF]`, etc.) and `[RO]` when the buffer is read-only.
  - Auto-expiring status messages (`4`-second TTL, e.g., `[OPENED]`, `[COPIED]`, `[UNDO]`, `[REDO]`, `[JUMPED-ON]`, `[TAB]`, `[PROMIX][➤ Saved ...]`), returning to `[➤] <path>` once expired. Error messages use compact paths so the reason stays visible on narrow terminals.
  - **Smart Path Shortening:** Long paths automatically adapt to compact terminal widths (clamped between `8` and `24` characters for messages/idle)—showing the full path when it fits, then `…/<parent>/<file>`, then the bare filename, or left-truncating with `…` so `[LN][COL]` and the clock stay unobstructed.
- **Right Zone (hidden while an inline prompt is active):**
  - Git branch badge when a repository is detected: `[branch]` when clean or `[branch ±N]` when changes exist.
  - 1-based cursor coordinates: `[LN ➤ <row>][COL ➤ <col>]`.
  - Live 12-hour local clock: `[HH:MM AM/PM]`.

### D. Modal Overlays
- **`][KEYBINDINGS][` (`Ctrl + H`):** Centered, responsive two-column reference popup split by a vertical divider, with red-highlighted shortcuts grouped by function, including split-pane, folder-browser, project-search, and Git bindings. Entries wrap cleanly on narrower terminals; if even wrapped content cannot fit, the title shows `start-end/total ↑/↓` and you can scroll with `Up`/`Down`, `j`/`k`, `PgUp`/`PgDn`, `Home`/`End`. Press `Esc` or `Ctrl + H` to close.
- **Command Palette (`F1` / `Alt + P` / `Ctrl + Shift + P`):** Fuzzy-filtered list of file, editor, encoding, session, and Git actions plus recent files, with monochrome Unicode icons shown as `[icon][➤ label]`. Type to filter, paste into the query, use `Up`/`Down`, `Enter` to run, `Esc` to close.
- **Project Search (`F3` / `Ctrl + Shift + F`):** Query/replacement fields, case/regex/whole-word flags, live background status, results list, and replace confirmation prompt.
- **`][FIND FILE][` / `][FIND FOLDER][` (`Ctrl + O`):** Wide (`100 × 30`, clamped to the terminal) centered picker showing `<matched>/<total>` file counts in file mode or a dynamically shortened `<current_path>` + folder count in folder mode (warm yellow border). Toggle modes with `Alt + O` / `Ctrl + D`; toggle hidden files with `Alt + H` and `.gitignore` filtering with `Alt + I`. A `├────┤` separator line sits between the results list and the footer: row 1 shows move/open/close hints and row 2 groups the Alt+ hints (`[Alt+H][➤ hidden]` directly left of `[Alt+I][➤ .gitignore]` in file mode). Hints wrap onto extra rows only on very narrow terminals so none are clipped. In folder mode, the compact `[⇄][➤ enter]` footer refers to **`Tab`** / **`→`** (enter folder) and **`←`** (parent folder).
- **`][WARNING][` (`Ctrl + Q` when unsaved):** Centered quit-confirmation popup listing unsaved tabs before exit.
- **Confirmation & status modals:** Dirty-tab close (`Ctrl + W`), Save As overwrite, reload with unsaved edits, and external-change prompts each accept explicit `y`/`n` or `r`/`k` choices plus `Esc` to cancel.
- **Git modals:** Git status, branches, and history panels plus diff viewer, commit prompt, branch-name prompt, and discard confirmation (see Section 14).

---

## 5. Core Editing, Navigation & Selection

### Cursor Movement
- **Character Movement:** `Left` / `Right` / `Up` / `Down` arrow keys. Moving vertically remembers your preferred column (`preferred_col`) across shorter lines.
- **Word Movement:** `Ctrl + Left` jumps backward by word; `Ctrl + Right` jumps forward by word.
- **Line & Document Bounds:** `Home` / `End` jump to the start/end of the current line; `Ctrl + Home` / `Ctrl + End` jump to the very beginning or end of the file.
- **Page Scrolling:** `PageUp` / `PageDown` scroll by one viewport height.

### Selection
- **Keyboard Selection:** Hold `Shift` with any movement key (`Left`, `Right`, `Up`, `Down`, `Ctrl+Left`, `Ctrl+Right`, `Home`, `End`, `Ctrl+Home`, `Ctrl+End`, `PageUp`, `PageDown`) to start or extend a selection. `Ctrl + Up` and `Ctrl + Down` also extend selection vertically.
- **Select Mode (TTY / Headless Friendly):** Press **`F8`** or **`Ctrl + Space`** to toggle Select Mode (displays `[SELECT]` on the status bar). While active, regular movement keys extend your selection without holding `Shift`. Press `F8`, `Ctrl + Space`, or `Esc` to exit.
- **Select All:** `Ctrl + A` selects the entire document.
- **Clear Selection:** `Esc` cancels the active selection (and exits Select Mode).

### Editing, Tab Stops & Undo/Redo
- **Insertion & Deletion:** Standard typing, `Enter` for newlines, `Backspace` / `Delete` for single-character or selection deletion (handling `\r\n` CRLF pairs cleanly).
- **Word Deletion:** `Ctrl + Backspace` deletes the previous word; `Ctrl + Delete` deletes the next word.
- **Smart Tab Stops:** Pressing `Tab` inserts spaces up to the next 4-column tab stop (`TAB_LEN = 4`).
- **Coalesced Undo / Redo:** `Ctrl + Z` reverts changes and `Ctrl + R` reapplies them, keeping up to `100` Rope snapshots with `500 ms` edit coalescing so fast typing undoes smoothly in logical chunks.

### Mouse Support
Mouse capture stays active; pointer clicks are ignored while modals or prompts are open, while wheel/touchpad scrolling also works in the picker and Git diff viewer:
- **Left Click:** Places the cursor at the exact character under the pointer (accounting for gutter width, horizontal scroll, tabs, and Unicode cell widths).
- **Click & Drag:** Creates and extends a text selection across characters and lines.
- **Scroll Wheel / Touchpad:** Scrolls the editor vertically (`±2` lines per tick) and horizontally (`±4` columns per tick). Inside the file/folder picker it moves the selection (`±2` items per tick); inside the Git diff viewer it scrolls the diff (`±3` lines per tick).

---

## 6. Auto-Pairs & Smart Auto-Indentation

Promix automatically enables **auto-pairs** and **auto-indentation** for common text, markup, config, and programming file extensions (keeping raw/unknown files predictable):

> **Supported Extensions:** `.txt`, `.md`, `.markdown`, `.log`, `.rs`, `.js`, `.ts`, `.tsx`, `.jsx`, `.c`, `.cpp`, `.h`, `.hpp`, `.go`, `.py`, `.json`, `.html`, `.css`, `.toml`, `.yaml`, `.yml`

### Auto-Pairs Behavior
- **Delimiter Pairing:** Typing `(`, `[`, `{`, `"`, or `'` inserts its matching closing character and keeps your cursor inside the pair.
- **Smart Apostrophe Rule:** Typing `'` right after an alphanumeric character (such as `don't` or `it's`) inserts a single apostrophe without auto-pairing.
- **Over-Typing Closers:** When the cursor sits immediately before a matching closing delimiter (`)`, `]`, `}`, `"`, `'`), typing that closer steps over it instead of adding a duplicate.
- **Selection Wrapping:** Select any text and type `(`, `[`, `{`, `"`, or `'` to wrap the selection inside the pair in one keystroke.
- **Empty-Pair Backspace:** Pressing `Backspace` inside an empty pair removes both delimiters together.

### Smart Auto-Indentation Behavior
When pressing `Enter`:
- **Indent Preservation:** Copies leading spaces/tabs from the current line onto the next line.
- **Block Opening Indent:** If the text before the cursor ends with `(`, `[`, or `{`, adds `4` extra spaces of indentation.
- **Empty-Block Splitting:** Pressing `Enter` inside `{|}` (or `(|)` / `[|]`) expands it cleanly into three lines (`{\n    |\n}`), placing the cursor indented inside and aligning the closing bracket below.
- **Closing Dedent:** If the text after the cursor begins with `)`, `]`, or `}`, dedents the new line by one level (`4` spaces or trailing tab).

---

## 7. Syntax Highlighting

Promix provides incremental, language-aware syntax highlighting powered by `two-face` (`syntect-fancy`) using the embedded **`ColdarkDark`** theme:

- **Automatic Language Detection:** Recognizes languages by extension or filename (including `Cargo.toml`, `.rs`, `.py`, `.js`, `.ts`, `.c`, `.cpp`, `.go`, `.md`, `.json`, `.yaml`, `.html`, `.css`, and more). `.txt` and `Plain Text` files remain unstyled.
- **Lazy 64-Line Checkpoint Cache:** Uses `SYNTAX_CHECKPOINT = 64` checkpoints to parse only down to the visible viewport bottom and resume instantaneously when scrolling large files.
- **Incremental Invalidation:** Edits, pastes, word deletions, replacements, undo, and redo invalidate only the affected lines from the edit point downward.
- **Style Composition:** Renders RGB foreground colors with bold, italic, and underline attributes while preserving cursor-line, selection, and search-match highlights.
- **Bracket Matching:** When the cursor is on or adjacent to a bracket (`()`, `[]`, `{}`), the matching pair is highlighted in the editor (scans up to `100,000` characters).

---

## 8. File Management, Multi-Tab Workspace, Split Panes & Safe Exit

### Multi-Tab Workspace (`Ctrl + P` / `Ctrl + Y` / `Ctrl + W`)
Promix keeps every open file in its own independent tab:
- **Automatic Tab Strip:** Appears across the top row as soon as 2 or more tabs are open, marking dirty tabs with `🌿`.
- **Smart Buffer Reuse:** Opening or creating your first file replaces an untouched empty startup buffer so no spare blank tab is left behind. Opening a file that is already open switches straight to its tab instead of duplicating it.
- **Switching Tabs:** Press **`Ctrl + P`** for the previous tab or **`Ctrl + Y`** for the next tab (**`Shift + Tab`**, `Ctrl + Shift + Tab` / `Ctrl + Tab`, and `Ctrl + PageUp` / `Ctrl + PageDown` also work when no modal/prompt is open). The active tab and cursor/scroll positions are saved for workspace session restore.
- **Closing Tabs (`Ctrl + W`):** When only 1 tab is open in a split view, `Ctrl + W` closes the active split pane. Otherwise it closes the active tab (refusing to close the last remaining tab). A dirty tab opens a confirmation modal: `y` saves and closes (prompting `[SAVE AS]` if unnamed), `n` discards and closes, `Esc` cancels. The last `20` closed tabs are remembered so they can be reopened. To close **only a split pane** while keeping all open tabs intact, use **`Alt + W`**.

### Lazy New Files & Workspace Path Containment
- **`Ctrl + N` / `[NEW FILE]` prompt:** Accepts a filename or nested relative path (e.g., `src/utils/mod.rs`). The tab is created immediately, but **nothing is written to disk** (including missing parent directories) until the first `Ctrl + S`. A file opened from the CLI that does not exist yet uses the same lazy behavior. Status reads `(created on first save)` or `(not on disk yet; save to create)`.
- **Containment rules:** New-file and `[SAVE AS]` paths must resolve inside the workspace root. Absolute paths, any `..` component, and existing symlinks (or symlinked directories) that resolve outside the workspace root are rejected, with the error shown inline in the prompt. Existing files cannot be overwritten via `Ctrl + N` (use `Ctrl + O` instead); `[SAVE AS]` refuses to overwrite a file that is already open in another tab (`<path> is open in tab N`), and onto any other existing path opens an **`][OVERWRITE FILE][`** confirmation modal (`y`/`Enter` overwrite, `n`/`Esc` cancel).
- **Guarded opening:** Loading rejects files larger than `64 MiB`, NUL-containing binary files, and invalid UTF-8/UTF-16 data. A failed open never binds the path to an empty buffer, so saving cannot accidentally overwrite the original file. Supported encodings are **UTF-8**, **UTF-8 BOM**, **UTF-16 LE**, and **UTF-16 BE**; line endings are detected as **LF**, **CRLF**, or **CR** and shown in the status bar.

### Saving, Backups, Encodings & Read-Only Mode
- **Atomic Saves (`Ctrl + S`):** Resolves legitimate symlinks once when a file is opened (or during project replace), and refuses to save through a final-component symlink (`symlink_metadata`) if a file is swapped for a symlink after opening. Writes the encoded text to a unique temporary file in the target directory, flushes and `fsync`s it, preserves the existing file's permissions when `preserve permissions` is on, then atomically renames it over the target. On Unix, `FileStamp` tracks `dev`/`ino` in addition to size and mtime so inode/symlink swaps are detected immediately. The directory is synced where supported, and save failures clean up the temporary file.
- **Backups & Restore:** When saving over an existing file with backups enabled (default), the previous contents are copied to `.<filename>.promix.bak` in the same directory. Use the Command Palette actions **Restore backup** (loads the backup into the active buffer as a dirty change; save to commit it), **Toggle save backups**, and **Toggle preserve permissions**. Toggling backup/permission options is runtime-only and not persisted.
- **Save All (`Alt + S` / `Ctrl + Shift + S`):** Saves every dirty named tab; if dirty unnamed tabs remain, Promix walks through `[SAVE AS]` for each before finishing. Tabs whose on-disk file changed are reported instead of overwritten.
- **Encodings & Line Endings:** The status bar shows `[ENCODING|LINE ENDING]` (for example `[UTF-8|LF]`). Cycle encoding (UTF-8 → UTF-8 BOM → UTF-16 LE → UTF-16 BE) and line ending (LF → CRLF → CR) from the palette; both mark the tab dirty and apply on the next save. Changing either is blocked while read-only.
- **Read-Only Mode:** Files with read-only permissions open in read-only mode with a `[RO]` badge; typing, paste, replace, undo/redo, encoding/line-ending changes, and saves are blocked with a `[READ ONLY]` status message. Use **Toggle read-only** from the palette to disable the guard before editing/saving. Reloading re-detects the file's permissions.
- **External Change Detection:** While no modal is open, Promix polls open files (roughly every 0.5 s). If a file changes on disk, an **`][EXTERNAL CHANGE][`** modal appears: `r`/`Enter` reloads from disk (losing local edits in that tab), while `k`/`Esc` keeps the local buffer, updates the known disk stamp, and marks the tab dirty so a subsequent save overwrites the disk version. `F5` (or `Ctrl + Shift + R`) reloads the active tab manually, asking `y`/`n` first if it has unsaved edits.

### Reopening Tabs, Recent Files & Session Persistence
- **Reopen Closed Tab (`Ctrl + T`; `Ctrl + Shift + T` when available):** Restores the most recently closed tab, including its buffered text and dirty state (marking it dirty if the file changed on disk while closed). Repeat to walk back through closed tabs; if none exist, status reports `No recently closed tab`.
- **Recent Files:** The last 20 opened/saved files are stored in the Promix state directory (base64-encoded paths). The Command Palette lists up to 10 as `Recent 1..10`; selecting one opens it in a tab.
- **Session Persistence:** When you switch/open/save tabs or quit, Promix saves the workspace session keyed by workspace root: open named (non-lazy) tabs with cursor and scroll offsets, the active tab index, and the hidden/`.gitignore` picker preferences. On startup for a workspace directory (with no explicit file argument), the session restores if available and skips files that no longer exist. **Split pane layouts and lazy/unnamed buffers are not persisted.** Use **Save session** in the palette to persist the current workspace immediately, **List sessions** to view saved workspace sessions (timestamp, tab count, workspace root) and press `Enter` to restore, `d` to delete, or `r` to refresh, and **Clear saved session** to remove the current workspace session. State lives under `$PROMIX_STATE_DIR` if set, otherwise `$XDG_STATE_HOME/promix`, `~/.local/state/promix` (Linux/Unix), or `%LOCALAPPDATA%\Promix` / `%APPDATA%\Promix` (Windows).

### Recursive Split Panes (`SplitNode`)
Promix uses a recursive binary split tree (`SplitNode`), so you can combine vertical and horizontal splits in any order (for example, split vertically into 2 columns, then split the right column horizontally into 3 panes):
- **Vertical Split (Left | Right):** Press **`Ctrl + \`** (or legacy **`Ctrl + 4`** on terminals that send `0x1C`). Splits the focused pane 50/50 into left and right panes.
- **Horizontal Split (Top / Bottom):** Press **`Ctrl + Shift + \`** (or **`Ctrl + |`**). Splits the focused pane 50/50 vertically into top and bottom panes.
- **Initial Tab Selection:** When 2+ tabs exist, the new pane cycles to the next tab (`(current_tab + 1) % total_tabs`) and receives focus automatically. If only 1 tab is open, both panes temporarily show that tab until you open another file or switch tabs inside the focused pane.
- **Moving Focus:** Press **`Alt + Arrow`** (`Left`, `Right`, `Up`, `Down`) to move focus spatially to the nearest pane in that direction, or **left-click** an inactive pane with the mouse (even when two panes share the same tab, the inactive view preserves the active pane's scroll offset and places the cursor at the clicked cell).
- **Closing a Split Pane (`Alt + W`):** Closes only the currently focused split pane and moves focus to its sibling without closing any tabs.
- **Opening Files in a Pane:** Pressing `Ctrl + O` and selecting a file (or creating a file with `Ctrl + N`) displays that file in the currently focused tab/pane while leaving other panes untouched.

### Fuzzy File Finder (`Ctrl + O`)
Press `Ctrl + O` anywhere in the editor to open the `nucleo`-powered fuzzy file picker scoped to your workspace root:
- **Background, Capped Scanning:** Workspace files are scanned asynchronously in a background thread in batches, so the UI stays responsive and scanning can be canceled when the picker closes. Scans are capped (50,000 files / 250,000 entries, depth 128) and show `scanning…` / `limit reached` in the title.
- **Safe Symlink Handling & Filtering:** Automatically skips build/VCS directories (`.git`, `.hg`, `.svn`, `target`, `node_modules`, `.venv`, `dist`, `build`, `__pycache__`), prevents symlink directory loops, and refuses symlink targets that resolve outside the workspace root.
- **Hidden & `.gitignore` Toggles:** Hidden files/folders are skipped by default (unless launched directly on a hidden folder like `promix .config`). Press **`Alt + H`** to toggle hidden entries and **`Alt + I`** to toggle `.gitignore`-aware filtering live. The title bar shows `hidden:on/off` and `gi:on/off`. *Note:* Promix reads the **root** `.gitignore` file only (supporting `*`, `?`, `!negation`, leading `/`, and trailing `/`); nested subdirectory `.gitignore` files are not parsed.
- Uses smart case matching (`CaseMatching::Smart`) and Unicode normalization (`Normalization::Smart`) and displays live `<matched>/<total>` counts in the `][FIND FILE][` title bar.
- Selecting a file opens it in a tab (or switches to it if already open) inside the focused pane, leaving unsaved work in other tabs untouched.

### Cross-Platform Folder Browser (Inside `Ctrl + O`)
Switch from file search to directory browsing anytime the picker is open to change Promix's workspace root without restarting:
- **Toggle Mode:** Press **`Alt + O`** or **`Ctrl + D`** to switch between `][FIND FOLDER][` and `][FIND FILE][` (your previous file index and query stay intact; hidden/`.gitignore` preferences carry over).
- **Cross-Platform Path Queries:**
  - **Linux / macOS:** Type `~`, `~/`, `~/docs`, relative paths (`../`, `src/`), or absolute paths (`/etc/`).
  - **Windows:** Supports `~`, `~\`, `~/`, `%USERPROFILE%` (or `HOMEDRIVE` + `HOMEPATH`), and Windows drive letters such as `C:` or `C:\Projects\`.
- **Subfolder Filtering:** Lists `..` (parent directory) followed by sorted child folders while browsing. During a filter query, `..` is hidden so the first matching subfolder gets highlighted for `Enter` (and unreadable/invalid directories return an empty list). Hidden dot-folders appear when the current folder name or your filter starts with `.`.
- **Navigation & Choosing a Root:**
  - `Up` / `Down` (or `Ctrl + P` / `Ctrl + N`), `PgUp` / `PgDn`, `Home` / `End` move through the folder list.
  - **`Tab`** or **`→` (Right Arrow)** enters the highlighted folder and updates the query path so you can keep browsing deeper.
  - **`←` (Left Arrow)** moves back up one parent directory. *(The on-screen `[⇄][➤ enter]` footer and ` / Tab` status hint refer to these **`Tab`**, **`→`**, and **`←`** keys.)*
  - **`Enter`** always selects the highlighted folder—including **`..`** (the parent directory)—as the new workspace root and immediately opens `][FIND FILE][` scoped to it. When no matching children exist, `Enter` selects the typed directory if it exists on disk. Use **`←`**, **`→`**, or **`Tab`** to browse without selecting.
  - `Ctrl + U` clears the path query; `Esc` or `Ctrl + O` closes the picker.

### Safe Exit (`Ctrl + Q`)
`Ctrl + Q` works globally—even while the file picker, Find & Replace bar, a prompt, or the help menu is open:
- **All Tabs Clean:** Exits immediately and restores terminal modes (`TerminalFeatures::drop`).
- **Unsaved Tabs Present:** Opens the **`][WARNING][`** modal listing unsaved tabs by number and name (up to 5 listed explicitly, plus overflow count):
  - **`y` / `Y`:** Saves all dirty named tabs, then prompts `[SAVE AS]` tab-by-tab for any unnamed dirty tabs before quitting. If a save fails (including disk-change protection), Promix stays open and displays the error.
  - **`n` / `N`:** Discards all unsaved changes and exits immediately.
  - **`Esc`:** Cancels quit and returns to editing.

## 9. Find & Replace

Promix highlights matches live across the active buffer. Literal queries are escaped with `regex::escape` unless regex mode is enabled; search is case-insensitive by default. Matching is capped at `20,000` matches / a `4,000,000`-character scan window and reports `[limit]` when capped.

### Step-by-Step Find & Replace (`Ctrl + F`)
1. Press `Ctrl + F` to open `[FIND]` on the status bar. You can paste into either field.
2. Type your search query—all non-overlapping matches highlight after a short debounce and the match count (`[N×]`) appears on the status bar.
3. Press `Enter` in the **Find** field to jump to the next match (`[current/total]`, wrapping around the file). While in the **Replace** field, `Enter` replaces the current match and advances to the next one (`[REPLACED]`).
4. Press `Tab` (or `Shift + Tab`) to switch to the **Replace** field (`query → replacement`).
5. Press **`Alt + Enter`** at any time to replace **all** current matches in one bottom-up pass.

### Global Find & Replace (`Ctrl + G`)
1. Press `Ctrl + G` to open `[GLOBAL]`.
2. Type your search query to highlight every match across the file.
3. Press `Enter` (or `Tab`) to move to the **Replace** field.
4. Enter the replacement text (or leave empty to delete all matches) and press `Enter` to replace **all** occurrences in one bottom-up pass.

### Flags, Regex & Errors
- **`Ctrl + E`:** Toggles exact case-sensitive matching (`[FIND]`/`[GLOBAL]` ↔ `[EXACT]`/`[GLOBAL-EXACT]`).
- **`Ctrl + R`:** Toggles regular-expression mode (`.*` in the flag summary). Invalid patterns show an inline `[ERR: invalid regex: ...]` message and perform no replacement.
- **`Ctrl + B`:** Toggles whole-word matching (`\b(?:query)\b`, shown as `W`).
- **Flags can be toggled at any time;** matches refresh after a `120 ms` debounce (or immediately on `Enter`/`Alt+Enter`). **Important difference:** In-buffer regex mode (`Ctrl+F` / `Ctrl+G`) changes matching only—the replacement string is inserted **literally** (use **Project Search `F3`** if you need `$1` / `$name` capture expansion). Read-only buffers reject replacements with `[READ ONLY]`. Press `Esc` to close Find/Replace and clear match highlights.

---

## 10. Clipboard & Bracketed Paste

Promix uses a **3-tier `AppClipboard`** so copy/paste works across desktop GUIs, SSH sessions, `tmux`, GNU `screen`, and headless Linux servers:

- **Copy (`Ctrl + C` or `Ctrl + Insert`):**
  1. Always stores the selection in an **in-process internal buffer** (`internal`) so paste works inside Promix even with no GUI clipboard.
  2. Writes to the native OS clipboard via `arboard` when a GUI session exists (on Linux, skips connecting when both `DISPLAY` and `WAYLAND_DISPLAY` are unset so startup stays instant).
  3. Automatically sends a Base64 **OSC 52** terminal escape sequence (`\x1b]52;c;<base64>\x07`, up to `100,000` Base64 bytes) whenever native copy fails **or** when `SSH_CONNECTION`, `SSH_TTY`, or `TMUX` is set—including wrapped passthrough sequences for **`tmux`** (`\x1bPtmux;...\x1b\\`) and **GNU `screen`** (`STY`, `\x1bP...\x1b\\`).
- **Paste (`Ctrl + V`, `Shift + Insert`, or Terminal Paste):**
  - Checks the native OS clipboard (`arboard`) first, then falls back to Promix's internal buffer on headless/SSH sessions (showing `[PASTE][➤ No clipboard; use terminal paste]` if neither has text).
  - Handles terminal bracketed paste (`Event::Paste`). Line endings (`\r\n` and `\r`) are normalized to `\n` automatically.
  - **Streamed / Windows Terminal Paste:** On Windows, Promix intentionally does not enable bracketed-paste escapes because `crossterm`'s Windows console backend does not produce `Event::Paste`; instead, streamed key-by-key bursts are coalesced and inserted once as literal text—preserving newlines (`Enter` and `Ctrl+J`), tabs, quotes, and brackets, bypassing auto-pairs and auto-indentation—with one undo step and one redraw. Bursts of 2–7 keys are checked against the clipboard so normal fast typing replays its original keys; bursts of `8+` keys (with a `20 ms` idle gap) are always treated as paste. On Unix, `crossterm`'s `use-dev-tty` level-triggered polling ensures streamed pastes larger than the 1 KiB read buffer are not stranded or truncated.
- **Prompt & Modal Paste Support (Bracketed & Streamed Paste):** Works in the editor and in every text-entry prompt/modal—Fuzzy File Finder, **New File / Save As**, **Find & Replace** (query/replacement), **Jump to Line**, **Project Search & Replace** (query/replacement), **Command Palette**, and **Git commit / new-branch messages**. Multi-line pastes are flattened to spaces in single-line fields; Jump to Line strips non-digits; confirmation dialogs, the Git panel, and the diff viewer ignore paste.

---

## 11. Jump to Line

1. Press `Ctrl + J` to open `[JUMP TO][➤ (1-<total>): █]` on the status bar.
2. Type or paste a 1-based line number (digits only, up to 9 digits; pasted non-digits are ignored).
3. Press `Enter` to jump to the start of that line (`[JUMPED-ON][➤ <n>]`). Invalid or out-of-range values show a status warning without moving the cursor.
4. Press `Esc` to cancel.

---

## 12. Project-Wide Search & Replace

Press **`F3`** (or **`Ctrl + Shift + F`**, or choose **Project search & replace** in the Command Palette) to open the `][PROJECT SEARCH][` overlay. Searches run in a background thread and are capped and cancellable (the search handle is canceled when closed or restarted).

- **Scope & Filtering:** Searches the workspace root while respecting the picker's **hidden** and **`.gitignore`** preferences. It skips build/VCS directories, symlink loops, symlink targets outside the workspace, files larger than `2 MiB`, invalid encodings, and binary data, and caps results at `5,000` matches (title/status reports truncation).
- **Query & Flags:** Type or paste a query and press `Enter` to search. Toggle exact case (`Ctrl + E`), regex (`Ctrl + R`), and whole-word (`Ctrl + B`) flags; changing a flag re-runs the search. Invalid regex patterns are reported inline.
- **Results:** The overlay shows matching files with 1-based line numbers and previews. Use `Up`/`Down`, `PgUp`/`PgDn`, `Home`/`End` to select; press `Enter` in the Query field to open the highlighted result in a tab at the matching line.
- **Replace:** Press `Tab` to move to the **Replace** field, type/paste the replacement, and press `Enter`. Promix shows a confirmation prompt (`Enter`/`y` to apply, `Esc` to cancel). Replacement is applied line-by-line to the reported files, preserving each file's encoding and line endings, avoiding changes to unreported lines, and keeping `^`/`$` semantics consistent with the line-based search. Regex replacement supports capture references (`$1`, `$name`); literal mode inserts replacement text literally. Files with unsaved editor buffers are not overwritten by the reload step afterward—only clean, untouched tabs matching replaced paths are refreshed.
- **Close:** `Esc` closes Project Search (`Esc` cancels the replace confirmation first if open).

---

## 13. Command Palette & Editor Polish

### Command Palette (`F1` / `Alt + P` / `Ctrl + Shift + P`)
The fuzzy-filtered palette provides access to actions without learning every shortcut:
- Type or paste to filter; `Up`/`Down` move selection; `Enter` runs the highlighted command; `Esc` closes.
- Each action row displays a monochrome Unicode icon followed by an arrow marker, for example `[✚][➤ New file]`, and filtering matches the action label.
- Actions include: **New file, Open file picker, Save, Save As, Save All, Reload from disk, Toggle read-only, Cycle encoding (UTF-8 / BOM / UTF-16), Cycle line ending (LF / CRLF / CR), Toggle preserve permissions, Toggle save backups, Restore backup, Trim trailing whitespace, Toggle line comment, Duplicate line, Move line/selection up, Move line/selection down, Reopen closed tab, Project search & replace, Git status panel, Git diff current file, Toggle Git change markers, Git stage current file, Git unstage current file, Git stage all, Git unstage all, Git commit..., Git branches..., Git history..., Git discard current file, Save session, List sessions, Clear saved session, Show keybindings, Quit**, and up to ten **Recent N: <path>** entries.
- Git actions are hidden when the workspace is not a Git repository or `git` is unavailable.

### Editor Polish Shortcuts
- **Toggle Line Comment (`Alt + C`):** Comments or uncomments the current line/selection using a language-appropriate prefix (`#` for Python/shell/TOML/YAML, `--` for SQL/Lua/Haskell, `//` otherwise).
- **Duplicate Line/Selection (`Alt + D`):** Duplicates the current line or selected span.
- **Move Line/Selection (`Alt + Shift + Up/Down`; `Alt + Shift + U/D` also works):** Moves the current line or selected lines up or down, preserving indentation.
- **Trim Trailing Whitespace (`Alt + T`):** Removes trailing spaces/tabs from all lines as a single edit (reports `No trailing whitespace to trim` when clean).
- **Bracket Matching:** The matching `()`, `[]`, or `{}` pair is highlighted when the cursor is on or adjacent to a bracket.
- **Read-Only Guard:** All editing polish actions respect read-only mode and leave the buffer untouched with a `[READ ONLY]` message.

---

## 14. Git Integration

Promix integrates with the system **`git` CLI** (no extra Rust dependency) and stays optional: outside a Git repository or when `git` is unavailable, Git status stays hidden and Git palette actions are omitted.

- **Status Bar Awareness:** When the workspace is inside a repository, the right side of the status bar shows `[branch]` when clean or `[branch ±N]` when working-tree changes exist (refreshed on startup, after saves/stages/commits, and periodically every few seconds).
- **In-Buffer Change Markers (Index Baseline):** Named buffers inside the detected workspace repository automatically show changes directly in the editor against the **Git index** (the staged version, read with `git show :<path>`):
  - **Gutter signs:** `+` marks added lines, `~` marks modified lines, `_` marks a deletion below the line, and `‾` marks a deletion above the first line. A `⋯ -N` hint at the end of the anchor line shows how many baseline lines were removed there. The sign column takes one extra cell beside the line numbers and is included in mouse hit-testing and horizontal layout.
  - **Line & word decorations:** Added lines get a subtle green tint and modified lines a blue tint. On modified lines, changed words/tokens get a brighter inline background so you can see exactly what changed without opening a diff. A trailing-newline-only change marks the last line as modified.
  - **Baselines & exclusions:** Untracked files use an empty baseline, so their lines show as added until staged. Ignored files, binary/NUL data, conflicted (unmerged) paths, UTF-16 blobs, and files over the marker limits clear markers. Staging a file updates the baseline to the index version, so its unstaged markers clear while the Git panel/diff still shows staged vs. HEAD changes.
  - **Background & bounded:** Diffing runs on a dedicated background worker (`promix-git-diff`) with a `200 ms` edit debounce, at most one in-flight snapshot (active tab first), bounded Patience/Myers line and word diff work (line `MAX_MYERS_D = 512`, word `MAX_WORD_MYERS_D = 64`), and an LRU baseline cache (`64` entries / `64 MiB`). Typing and redraws never wait on Git. Stage/unstage/discard and branch switch/create actions force-invalidate cached baselines (`refresh_git_invalidate()`), while commits, saves, and the periodic Git status poll re-fetch baselines only when the repo root, branch, or staged index entries change (not on worktree-only edits).
  - **Toggle:** Palette → **Toggle Git change markers** turns the sign column, tints, inline highlights, and deletion hints on or off at runtime (on by default).
- **Git Status Panel:** Open via the palette (**Git status panel**) or with `Alt + G` / `Ctrl + Shift + G`. It lists porcelain status entries (`M`, `A`, `??`, etc.) with the selected row highlighted:
  - `d` opens a scrollable diff view for the selected file (staged, unstaged, or untracked content; untracked files are shown as added lines, up to 5,000 lines).
  - `s` stages the selected path (`git add -- <path>`); `S` stages all changes (`git add -A`). `u` unstages the selected path (`git reset -q HEAD -- <path>`, falling back to `git rm --cached` on an unborn branch); `U` unstages all changes.
  - `x` asks for confirmation (`y`/`Enter` or `n`/`Esc`) and then discards the selected file's staged and unstaged changes (`git restore --source=HEAD --staged --worktree`, with safe fallbacks; untracked files are deleted).
  - `c` opens the commit prompt; `Enter` commits staged changes with your message (`git commit -m`), `Esc` cancels, and paste is supported. Empty messages are rejected inline.
  - `b` opens the branches panel: select a branch and press `Enter` to switch, `n` to type a new branch name and create/switch to it, `r` to refresh, `Esc`/`q` to close.
  - `l` opens the commit history panel (up to 100 recent commits): use arrows/`PgUp`/`PgDn`/`Home`/`End` to select, `Enter` to open the commit diff/patch in the diff viewer, `r` to refresh, `Esc`/`q` to close.
  - `r` refreshes status, `Enter` opens the selected file in a tab, `Esc`/`q` closes the panel.
- **Diff Viewer:** Scroll with `Up`/`Down`, `PgUp`/`PgDn`, `Home`/`End`, or the mouse/touchpad wheel (`±3` lines per tick); close with `Esc` or `q`. Staged and unstaged sections are labeled (`=== staged: ... ===`, etc.).
- **Palette Actions:** **Git status panel**, **Git diff/stage/unstage current file**, **Toggle Git change markers**, **Git stage all**, **Git unstage all**, **Git commit...**, **Git branches...**, **Git history...**, and **Git discard current file** expose the same workflows without opening the panel.
- **Scope:** Promix shells out to the system `git` CLI for local status, diff, stage/unstage, commit, discard, branch switching/creation, and history browsing. Remote operations (fetch/pull/push), merging, and conflict resolution remain Git CLI/editor tools.

---

## 15. Practical Workflow Recipes

### How do I rename a word across an entire file?
Press `Ctrl + G`, type the old name, press `Enter`, type the new name, and press `Enter` (or use `Ctrl + F`, enter the query and replacement, then press `Alt + Enter`). Toggle case with `Ctrl + E`, regex with `Ctrl + R`, and whole-word with `Ctrl + B`.

### How do I wrap existing text in quotes or brackets?
Select the word or phrase (`Shift + Left/Right` or mouse drag), then press `"`, `'`, `(`, `[`, or `{`. Promix wraps the selection automatically on supported file extensions.

### How do I edit two files and compare them without saving yet?
Open the first file, press `Ctrl + O` to open the second file in a new tab, and switch back and forth with `Ctrl + P` / `Ctrl + Y`. Unsaved tabs stay safe with `🌿` markers until you press `Ctrl + S` or quit with `Ctrl + Q`.

### How do I save a buffer I started without a filename?
Just press `Ctrl + S`. Promix opens `[SAVE AS][➤ ...]` on the status bar—type a filename like `notes.md` or `src/helper.rs` (paste works too) and press `Enter`. Paths must stay inside the workspace root; missing parent directories are created on save.

### How do I replace text across the whole project?
Press `F3` (or choose **Project search & replace** in the palette), type the query, press `Enter` to search, `Tab` to the Replace field, type the replacement, press `Enter`, and confirm with `Enter`/`y`. Toggle case/regex/whole-word with `Ctrl + E` / `Ctrl + R` / `Ctrl + B`.

### How do I review, stage, and commit my changes?
Open the palette (`F1` / `Alt + P`) and choose **Git status panel** (or press `Alt + G` / `Ctrl + Shift + G`). Select a file and press `d` to view its diff, `s` to stage it (`S` for all), `u` to unstage it (`U` for all), `x` to discard changes, or `c` to write a commit message and press `Enter`. Press `b` to manage branches and `l` to browse commit history. The branch and `±N` change count appear in the status bar. While you edit, the editor's Git sign column and inline decorations show buffer changes against the staged version (`+`/`~`/`_`/`‾` and highlighted words); staging a file clears its markers, and **Toggle Git change markers** in the palette hides or shows them.

### What if another program changes my file?
Promix detects the external change within about half a second and shows `][EXTERNAL CHANGE][`. Press `r`/`Enter` to reload from disk or `k`/`Esc` to keep your local buffer (which is marked dirty so saving overwrites the disk version).

### How do I view two or three files at once?
Press `Ctrl + \` to split vertically into two columns, then press `Ctrl + Shift + \` (or `Ctrl + |`) to split the focused pane horizontally. Move between panes with `Alt + Arrow` keys or left-click a pane, open a different file in each with `Ctrl + O`, and press `Alt + W` whenever you want to close just the focused pane while keeping all tabs open.

### How do I jump to a different project folder without quitting Promix?
Press `Ctrl + O`, then press `Alt + O` / `Ctrl + D` to enter `][FIND FOLDER][`. Type `~/` (or `~\` / `C:\` on Windows) to browse from your home or drive root, step into folders with `→` / `Tab`, and press `Enter` on your target folder to reload the file finder there.

---

## 16. Complete Keybindings Reference

### Main Editor Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Ctrl + S` | Save active tab (`[SAVE AS]` prompt if unnamed; atomic write + backup) |
| `Alt + S` / `Ctrl + Shift + S` | Save All dirty tabs |
| `Ctrl + Q` | Quit globally (lists every unsaved tab if any are dirty) |
| `Ctrl + O` | Open file in a new tab via background `nucleo` Fuzzy File Finder |
| `Ctrl + N` | Create a lazy new file inside the workspace (created on first save) |
| `Ctrl + P` / `Ctrl + Y` | Previous / next tab (also `Ctrl+Shift+Tab`/`Ctrl+Tab`, `Ctrl+PgUp`/`PgDn`) |
| `Ctrl + W` | Close current tab (or split pane when only 1 tab remains; dirty tabs prompt save/discard/cancel) |
| `Ctrl + T` / `Ctrl + Shift + T` | Reopen most recently closed tab (including unsaved text) |
| `F5` / `Ctrl + Shift + R` | Reload active tab from disk (prompts if dirty) |
| `F1` / `Alt + P` / `Ctrl + Shift + P` | Open Command Palette |
| `F3` / `Ctrl + Shift + F` | Open Project-Wide Search & Replace |
| `Ctrl + \` | Vertical split (50/50; legacy `Ctrl + 4` fallback) |
| `Ctrl + Shift + \` / `Ctrl + \|` | Horizontal split (50/50; supports nested splits) |
| `Alt + Arrows` | Move focus spatially across split panes (left-click also focuses) |
| `Alt + W` | Unsplit / close focused split pane while keeping all tabs open |
| `Ctrl + F` | Open Find & step-Replace bar |
| `Ctrl + G` | Open Global Find & Replace bar |
| `Alt + Enter` | Find prompt: replace all matches |
| `Ctrl + E` / `Ctrl + R` / `Ctrl + B` | Find/Project search flags: case / regex / whole word |
| `Ctrl + J` | Jump to line number (type or paste digits) |
| `Ctrl + H` | Toggle `[KEYBINDINGS]` help overlay |
| `Ctrl + A` | Select all text |
| `Alt + C` | Toggle line comment for current line/selection |
| `Alt + D` | Duplicate current line/selection |
| `Alt + Shift + Up` / `Alt + Shift + Down` | Move current line/selection up / down (`Alt+Shift+U/D` also works) |
| `Alt + T` | Trim trailing whitespace from the file |
| `F8` / `Ctrl + Space` | Toggle Select Mode (`[SELECT]`) for TTY / headless terminals |
| `Ctrl + C` / `Ctrl + Insert` | Copy selection (`arboard` + OSC 52 w/ `tmux`/`screen` + internal buffer) |
| `Ctrl + V` / `Shift + Insert` | Paste from native clipboard or internal buffer |
| `Ctrl + Z` | Undo last edit (100-step history) |
| `Ctrl + R` | Redo reverted edit (outside Find/search prompts) |
| `Ctrl + Left` / `Ctrl + Right` | Move cursor by word (`+ Shift` to select) |
| `Ctrl + Up` / `Ctrl + Down` | Extend selection vertically |
| `Ctrl + Backspace` / `Ctrl + Delete` | Delete word backward / forward |
| `Home` / `End` | Start / end of current line (`+ Shift` to select) |
| `Ctrl + Home` / `Ctrl + End` | Start / end of file (`+ Shift` to select) |
| `PageUp` / `PageDown` | Scroll one page up / down (`+ Shift` to select) |
| `Tab` | Insert spaces to next 4-column tab stop |
| `Esc` | Cancel selection or close active modal/prompt |

> **Legacy-terminal fallbacks:** Terminals that collapse `Ctrl+Shift+<letter>` into `Ctrl+<letter>` can use `F1`/`Alt+P` (palette), `Alt+S` (Save All), `F3` (project search), `F5` (reload), and `Ctrl+T` (reopen).

### Find & Replace Prompt (`Ctrl + F` / `Ctrl + G`)

| Shortcut | Action |
| :--- | :--- |
| `Type` / `Backspace` / paste | Edit active query or replacement text (line breaks become spaces) |
| `Ctrl + E` | Toggle exact (case-sensitive) match mode |
| `Ctrl + R` | Toggle regular-expression mode |
| `Ctrl + B` | Toggle whole-word mode |
| `Tab` / `Shift + Tab` | Switch between Find and Replace fields |
| `Enter` | Find next / replace current (`Ctrl+F`) or advance / replace all (`Ctrl+G`) |
| `Alt + Enter` | Replace all matches immediately |
| `Esc` | Close Find/Replace and clear highlights |

### Project-Wide Search & Replace (`F3` / `Ctrl + Shift + F`)

| Shortcut | Action |
| :--- | :--- |
| `Type` / `Backspace` / paste | Edit query or replacement (line breaks become spaces) |
| `Ctrl + E` / `Ctrl + R` / `Ctrl + B` | Toggle case / regex / whole-word flags |
| `Tab` / `Shift + Tab` | Switch between Query and Replace fields |
| `Enter` (Query) | Start search or open highlighted result at matching line |
| `Enter` (Replace) | Start search or request replace confirmation |
| `Enter` / `y`, `Esc` / `n` | Confirm / cancel replace-all prompt |
| `Up` / `Down`, `PgUp` / `PgDn`, `Home` / `End` | Move through results |
| `Esc` | Close Project Search (or cancel confirmation first) |

### Command Palette & Editor Polish

| Shortcut | Action |
| :--- | :--- |
| `F1` / `Alt + P` / `Ctrl + Shift + P` | Open Command Palette |
| `Type` / paste | Filter commands and recent files |
| `Up` / `Down`, `PgUp` / `PgDn`, `Home` / `End` | Move selection |
| `Enter` | Run highlighted command / open recent file |
| `Esc` | Close palette |
| `Alt + C` / `Alt + D` / `Alt + T` | Toggle comment / duplicate line / trim trailing whitespace |
| `Alt + Shift + Up/Down` | Move line or selection up / down |
| Palette | Save All, Reload, Toggle read-only, Cycle encoding/line ending, Toggle preserve permissions, Toggle save backups, Restore backup, Reopen closed tab, Save session, List sessions, Clear saved session, Show keybindings, Quit |

### Git (`git` CLI Integration)

| Context | Shortcut | Action |
| :--- | :--- | :--- |
| Open status panel | `Alt + G` / `Ctrl + Shift + G` | Open Git status panel |
| Status panel | `d` / `s` / `u` / `c` | Diff / Stage / Unstage / Commit selected entry |
| Status panel | `S` / `U` / `x` | Stage all / Unstage all / Discard selected entry changes |
| Status panel | `b` / `l` / `r` / `Enter` / `Esc` or `q` | Branches / History / Refresh / Open selected file / Close panel |
| Status panel | `Up`/`Down`, `PgUp`/`PgDn`, `Home`/`End` | Move selection |
| Branches panel | `Enter` / `n` / `r` / `Esc` or `q` | Switch / Create new branch / Refresh / Close |
| History panel | `Enter` / `r` / `Esc` or `q` | View commit diff / Refresh / Close |
| Diff view | `Up`/`Down`, `PgUp`/`PgDn`, `Home`/`End`, `Esc`/`q` | Scroll / close |
| Diff view | Mouse wheel / touchpad scroll | Scroll diff lines (`±3` lines per tick) |
| Commit prompt | Type/paste, `Enter`, `Esc` | Enter single-line message / commit staged changes / cancel |
| Branch prompt | Type/paste, `Enter`, `Esc` | Enter new branch name / create & switch / cancel |
| Discard prompt | `y`/`Enter`, `n`/`Esc` | Confirm discard / cancel |
| Palette | Toggle Git change markers | Show or hide editor gutter signs, line tints, inline word highlights, and deletion hints |

### Fuzzy File Finder (`Ctrl + O`)

| Shortcut | Action |
| :--- | :--- |
| `Type` / `Backspace` / paste | Filter workspace files dynamically |
| `Alt + O` / `Ctrl + D` | Toggle to Folder Browser |
| `Alt + H` / `Alt + I` | Toggle hidden files / `.gitignore` filtering |
| `Up` / `Down` or `Ctrl + P` / `Ctrl + N` | Move selection up / down |
| Mouse wheel / touchpad scroll | Move selection up / down (`±2` items per tick) |
| `PgUp` / `PgDn` | Jump 10 items up / down |
| `Home` / `End` | Jump to first / last matched file |
| `Ctrl + U` | Clear search filter |
| `Ctrl + N` | Switch directly to New File creation |
| `Enter` | Open selected file in a tab (inside focused pane) |
| `Esc` / `Ctrl + O` | Close Fuzzy File Finder |

### Folder Browser (Inside `Ctrl + O` → `Alt + O` / `Ctrl + D`)

| Shortcut | Action |
| :--- | :--- |
| `Type` / `Backspace` / paste | Type path (`~/`, `~\`, `../`, `C:\`) or filter child folders |
| `Up` / `Down` or `Ctrl + P` / `Ctrl + N` | Move folder selection up / down |
| Mouse wheel / touchpad scroll | Move folder selection up / down (`±2` items per tick) |
| `PgUp` / `PgDn` / `Home` / `End` | Jump across folder entries |
| `Tab` / `→` (Right Arrow) | Step into the highlighted directory (`[⇄]` / `` in the picker UI) |
| `←` (Left Arrow) | Go up to the parent directory (`[⇄]` in the picker UI) |
| `Ctrl + U` | Clear folder query |
| `Enter` | Set highlighted folder (including `..` parent) as workspace root; use `←` / `→` / `Tab` to browse |
| `Alt + O` / `Ctrl + D` | Toggle back to `][FIND FILE][` |
| `Esc` / `Ctrl + O` | Close picker |

---

## 17. Troubleshooting & Planned Enhancements

### Quick Diagnostics & Built-In Limits
Knowing Promix's exact guardrails helps diagnose almost any surprise quickly:

| Subsystem | Limit / Behavior |
| :--- | :--- |
| **File open (`load`)** | `64 MiB` max; UTF-8, UTF-8 BOM, UTF-16 LE/BE only; rejects NUL/binary bytes |
| **Atomic save** | Writes `.<name>.promix.<pid>.<n>.tmp`, `fsync`s, renames (Windows uses `.<name>.promix.swap.<pid>`) |
| **Backups** | `.<name>.promix.bak` in target folder (enabled by default; toggle in palette) |
| **Disk / Git polling** | Disk check every `500 ms` (paused while any modal is open); Git status every `10 s` |
| **Undo / Closed tabs / Recent** | `100` undo snapshots (`500 ms` coalesce) · `20` closed tabs · `20` recent files (`10` in palette) |
| **In-buffer Find (`Ctrl+F`/`G`)** | `20,000` matches / `4,000,000` chars scanned · `120 ms` debounce · literal replacement |
| **Workspace scan (`Ctrl+O`)** | `50,000` files / `250,000` entries / depth `128` · root `.gitignore` only |
| **Project search (`F3`)** | `2 MiB` per file / `5,000` matches · regex `$1` / `$name` capture expansion supported |
| **Bracket matching** | Scans up to `100,000` chars for `()`, `[]`, `{}` |
| **OSC 52 clipboard** | Up to `100,000` Base64 bytes |
| **Git history / untracked diff** | Latest `100` commits · first `5,000` lines of untracked files |
| **In-buffer Git markers** | Index baseline (`git show :<path>`, stdout capped) · `8 MiB` / `400,000` lines per file · `200 ms` edit debounce · background worker (Patience/Myers bounded) · baseline LRU `64` files / `64 MiB` |

---

### A. Installation, Updating & Building
- **Linux Setup Script Fails on Missing Command:** `setup-linux.sh` and `promix-update.sh` require `curl`, `jq`, `sudo`, and `sha256sum` (`aria2c` is optional for faster downloads). Install missing packages via your package manager (e.g., `sudo apt install curl jq coreutils aria2` or `sudo pacman -S curl jq coreutils aria2`) and re-run.
- **Windows Update Says Access Denied / File in Use:** Windows cannot overwrite a running executable. Close every open `promix` terminal window before running `promix-update`.
- **First Source Build Offline Error:** `cargo build --offline` fails on a fresh machine before crates are cached. Run `cargo build` or `cargo build --release` once online; subsequent builds work with `--offline`.
- **PowerShell Installer Blocked:** Use the exact `powershell -NoProfile -ExecutionPolicy Bypass` command shown in [Section 2](#option-b-one-command-windows-setup-recommended-on-windows).
- **`No valid SHA-256 checksum available; refusing to install unverified binary.` (Linux):** Both `setup-linux.sh` and `promix-update.sh` fail closed when the GitHub API is rate-limited or unreachable and no 64-hex-char SHA-256 digest is available. Wait for the API rate limit to reset and retry (nothing on disk was changed).

---

### B. Opening, Saving & File Safety
- **`file too large (limit 64 MiB)`:** Promix caps single-file loading at `64 MiB` so the UI thread never freezes. Use a streaming CLI tool (`less`, `rg`, `sed`, `split`) for multi-hundred-MiB logs.
- **`binary file (contains NUL byte)` or `not valid UTF-8` / `invalid UTF-16`:** Promix refuses binary and unsupported legacy encodings (e.g., Latin-1) without binding the path to an empty buffer, preventing accidental data loss. Convert text files to UTF-8 (or UTF-16 LE/BE with BOM) before opening.
- **`[READ ONLY]` Blocks Editing or Saving:** Either the file's OS permissions are read-only or you enabled read-only mode. Use **Command Palette (`F1` / `Alt+P`) → Toggle read-only** to unlock the buffer (you still need OS write permission to save).
- **`[SAVE AS]` Rejects Path (`no '..'`, `absolute paths are not allowed`, `path escapes the workspace root`, `is open in tab N`):** New-file (`Ctrl+N`) and `[SAVE AS]` paths must stay strictly inside the workspace root, symlinks pointing outside are blocked, and `[SAVE AS]` will not overwrite a file currently open in another tab (close that tab first or pick a different name). Launch Promix on the target directory (or switch root via `Ctrl+O` → `Alt+O` / `Ctrl+D`) to save outside the current root.
- **`refusing to save through symlink`:** A file was replaced with a symlink after you opened it (detected via `symlink_metadata` and Unix `dev`/`ino` file stamps). Promix refuses to overwrite the symlink target—inspect the file on disk before reopening or saving under a different name.
- **`Save Failed` / Locked File on Windows:** Another process (antivirus, build tool, IDE) may hold a lock on the target file. Promix uses a temporary file and swap-rename on Windows and restores the original file if rename fails. Retry after closing the locking program.
- **Seeing `.<name>.promix.bak` Files:** These are automatic pre-save backups (restorable via **Palette → Restore backup**). Disable them for the current session with **Palette → Toggle save backups**; consider adding `*.promix.bak` to `.gitignore` if you don't want them tracked.
- **`[EXTERNAL CHANGE]` Keeps Appearing (or Didn't Appear):** Promix checks disk metadata every `500 ms` while **no modal is open**. Press `r`/`Enter` to reload from disk, or `k`/`Esc` to keep your buffer (which marks it dirty so saving overwrites disk). Press `F5` anytime to reload manually.

---

### C. Keyboard, Terminal & Split-Pane Issues
- **`Ctrl+Shift+<letter>` Does Nothing (or Triggers the Wrong Action):** Many terminals collapse `Ctrl+Shift+<letter>` into `Ctrl+<letter>`. Use the built-in fallbacks:
  - Command Palette: **`F1`** or **`Alt + P`** (instead of `Ctrl+Shift+P`)
  - Save All: **`Alt + S`** (instead of `Ctrl+Shift+S`)
  - Project Search: **`F3`** (instead of `Ctrl+Shift+F`)
  - Reload: **`F5`** (instead of `Ctrl+Shift+R`)
  - Git Status Panel: **`Alt + G`** (instead of `Ctrl+Shift+G`)
  - Reopen Closed Tab: **`Ctrl + T`** (instead of `Ctrl+Shift+T`)
- **Split Panes or Folder Browser Keys Don't Respond:** Promix enables Kitty's `DISAMBIGUATE_ESCAPE_CODES` enhancement on startup and restores it on exit. If your terminal intercepts chords, use **`Ctrl + 4`** (vertical split), **`Ctrl + |`** (horizontal split), and **`Alt + O`** or **`Ctrl + D`** (folder browser inside `Ctrl+O`).
- **Folder Browser Navigation Seems Confusing:** Remember that **`Enter`** always **selects** the highlighted folder (including `..` for the parent directory) as the new workspace root. Use **`Tab`** / **`→` (Right Arrow)** to browse into a folder and **`←` (Left Arrow)** to move up without selecting.
- **`Ctrl + R` Toggled Regex Instead of Redoing:** Inside Find (`Ctrl+F`/`Ctrl+G`) and Project Search (`F3`), `Ctrl+R` toggles regex mode; press `Esc` first to return to the editor where `Ctrl+R` is Redo.
- **Help Menu (`Ctrl+H`) Cuts Off on a Short Terminal:** The `][KEYBINDINGS][` overlay automatically becomes scrollable (`start-end/total ↑/↓` in the title). Scroll with `Up`/`Down`, **`j`/`k`**, `PgUp`/`PgDn`, or `Home`/`End`.
- **International Characters (`AltGr`) on Windows:** `Ctrl+Alt+<char>` is allowed for typing in the editor and palette; plain `Alt+<char>` chords are treated as commands and do not leak into the buffer.

---

### D. Clipboard & Paste Issues
- **Copy/Paste Over SSH or Headless Linux:** Without `DISPLAY` / `WAYLAND_DISPLAY`, Promix skips `arboard` cleanly, keeps an internal buffer (`Ctrl+C`/`Ctrl+V`, `Ctrl+Insert`/`Shift+Insert`), and sends **OSC 52** escapes automatically (up to `100,000` Base64 bytes). Ensure your *local* terminal supports OSC 52; inside `tmux` enable `set -g set-clipboard on` (and `set -g allow-passthrough on` for modern `tmux`).
- **Very Large Paste Over SSH Not Reaching Desktop Clipboard:** OSC 52 payloads larger than `100,000` Base64 bytes (~75 KB raw) are skipped by design; paste stays available inside Promix's internal buffer.
- **Pasted Text Flattens Newlines Inside a Prompt:** Single-line prompts (Find, Picker, Save As, Palette, Git commit/branch) intentionally convert newlines to spaces, and Jump to Line keeps digits only.
- **Windows / Streamed Multi-Line Paste Issues:** Promix coalesces streamed key bursts (`20 ms` idle gap; `8+` keys always treated as paste) so auto-pairs and auto-indent stay out of the way. On Unix, `crossterm`'s `use-dev-tty` polling prevents truncation at the 1 KiB buffer boundary.

---

### E. File Finder, Find & Project Search Issues
- **File Missing from `Ctrl+O` Picker:**
  1. Press **`Alt + H`** to show hidden dotfiles/dotfolders (title shows `hidden:on`).
  2. Press **`Alt + I`** to disable `.gitignore` filtering (`gi:off`).
  3. Remember Promix always skips `.git`, `.hg`, `.svn`, `target`, `node_modules`, `.venv`, `dist`, `build`, and `__pycache__`, and ignores symlinks pointing outside the workspace root.
  4. Check for `limit reached` in the title (`50,000` files / `250,000` entries / depth `128`).
- **Nested `.gitignore` Rules Not Applied:** Promix reads only the **workspace-root** `.gitignore` file (supporting `*`, `?`, `!negation`, leading `/`, trailing `/`).
- **Project Search (`F3`) Skips a File:** Files larger than `2 MiB`, binary files, and invalid UTF-8/UTF-16 files are skipped automatically; total matches cap at `5,000`.
- **`$1` Appeared Literally After Find & Replace:** In-buffer Replace (`Ctrl+F` / `Ctrl+G`) inserts the replacement string **literally** even with regex mode (`Ctrl+R`) enabled. Use **Project Search & Replace (`F3`)** when you want regex capture expansion (`$1`, `$name`).
- **`[ERR: invalid regex: ...]`:** Check unescaped metacharacters (`(`, `[`, `*`, `?`, `+`, `\`) or press `Ctrl+R` to switch back to literal mode.

---

### F. Git Panel & Session Issues
- **No Branch Badge / No Git Actions in Palette:** Ensure `git` is installed on `PATH` and your workspace is inside a Git repository. Promix sets `GIT_TERMINAL_PROMPT=0` so it never hangs on password prompts; run network/credential commands (`fetch`/`pull`/`push`) from your shell.
- **Invalid Branch Name Rejected:** Promix validates new branch names with `git check-ref-format --branch` and rejects empty names or names starting with `-`.
- **In-Buffer Git Markers Missing or Stale:** Markers appear only for named files inside the workspace Git repository and compare the buffer to the index (staged version), so staging a file clears its markers. Ignored, binary, UTF-16, conflicted, or oversized/too-many-line files intentionally skip markers. External index edits refresh on the next Git status poll, while Promix Git actions and `r` in the Git panel refresh immediately; use Palette → **Toggle Git change markers** if decorations are hidden.
- **Accidental Discard (`x` in Git Panel):** Discarding removes working-tree/staged changes and **deletes untracked files** permanently (confirmed first with `y`/`Enter`).
- **Split Panes or Unsaved Tabs Not Restored on Restart:** Session restore runs when launching Promix on a **directory** (not a specific file) and restores saved named tabs, cursor/scroll positions, and hidden/`.gitignore` flags—it does **not** restore split layouts or lazy/unnamed buffers.
- **Where Are Sessions & Recent Files Stored? / How Do I Reset?**
  - Override location: `$PROMIX_STATE_DIR`
  - Linux/Unix default: `$XDG_STATE_HOME/promix` or `~/.local/state/promix`
  - Windows default: `%LOCALAPPDATA%\Promix` (or `%APPDATA%\Promix`)
  - Use **Command Palette → List sessions** (`d` to delete) or **Clear saved session** to reset without deleting files manually.

---

### Planned Roadmap
Promix stays intentionally zero-config (no user theme editor or custom keybinding config). Capabilities planned for future releases include:
- **LSP Integration & Autosuggestion:** Language-server diagnostics and intelligent completions.
- **Multi-Cursor Editing:** Multiple simultaneous cursors/selections.
- **Crash Recovery for Unsaved Buffers:** Restoring unsaved work after an unexpected exit.
