# Promix User Guide

> **Version:** `v0.2.2-beta` &nbsp;|&nbsp; **Language:** Pure Rust (Edition 2024) &nbsp;|&nbsp; **License:** BSD 3-Clause  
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
12. [Practical Workflow Recipes](#12-practical-workflow-recipes)
13. [Complete Keybindings Reference](#13-complete-keybindings-reference)
14. [Troubleshooting & Planned Enhancements](#14-troubleshooting--planned-enhancements)

---

## 1. Introduction & Why Promix

**Promix** is a fast, memory-safe, cross-platform terminal based text editor built in **100% Pure Rust**. Whether you are writing your first program, editing configuration files over SSH, or working across large source codebases, Promix gives you modern editor features directly inside your terminal with zero setup.

### Core Objectives
- **Zero-Config Ergonomics:** Works right out of the box with familiar `Ctrl`-based shortcuts (`Ctrl+S` save, `Ctrl+Q` quit, `Ctrl+F` find, `Ctrl+O` open, `Ctrl+H` help)—no complex plugin configuration or modal learning curve required.
- **Minimal Memory & Binary Footprint:** Compiles to a single self-contained native executable with low RAM overhead and instant startup.
- **No Artificial Line Limits:** Backed by a [`ropey`](https://docs.rs/ropey) UTF-8 B-tree rope text engine (`ropey 1.6.1`), keeping editing and scrolling smooth even past `100,000` lines.
- **Cross-Platform Consistency:** Runs consistently across Linux terminals, Alacritty, and Windows Terminal, with automatic RAII terminal restoration on normal exit or panic.

### Live Demo

[![Promix Terminal Demo](../Ui-components/promix.gif)](https://asciinema.org/a/rX3d5S71z0fyy18H)

- **Interactive Recording:** [Watch on asciinema](https://asciinema.org/a/rX3d5S71z0fyy18H)
- **Raw Asciicast File:** [`Ui-components/promix.cast`](../Ui-components/promix.cast)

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
`promix-update` checks `/usr/share/promix/version` (or recovers older versions by matching your installed binary's SHA-256 digest against release assets), prints `Current version` and `Target version` (resolving redirect tags if the GitHub API is rate-limited), and exits early if you are already up to date. When a newer build is available, it downloads via `aria2c` (16 connections) or `curl`, verifies its SHA-256 checksum, atomically swaps `/usr/share/promix/promix`, and refreshes `/usr/share/promix/promix.png` (PNG-verified, removing any legacy `promix.svg`)—if anything fails, your existing binary stays untouched.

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
| **Updater Scripts** | `%LOCALAPPDATA%\Promix\promix-update.ps1`, `promix-update.cmd` | Syntax-checked atomic updater usable from CMD & PowerShell |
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
| `promix -v` / `promix --version` | Prints `[🌿][➤ promix 0.2.2-beta]` and exits cleanly. | Verifying your installed version in a shell |
| `promix` | Uses the current directory as the workspace root and opens the **Fuzzy File Finder**. | Browsing and editing files in your current folder |
| `promix .` | Same as above: opens the current directory in the **Fuzzy File Finder**. | Quick project-folder entry |
| `promix <directory>` | Sets `<directory>` as the workspace root and opens the **Fuzzy File Finder** scoped to it (passing a dot-prefixed folder like `promix .config` also enables scanning hidden dotfiles/folders). | Jumping into project or hidden config folders |
| `promix <file_path>` | Opens `<file_path>` directly (setting its parent folder as the workspace root). If the file does not exist yet, opens a fresh buffer targeting that path. | Editing or creating a specific file immediately |

---

## 3. 2-Minute Quick Tutorial (For First-Time Users)

If this is your first time using Promix, follow these 6 steps to learn the entire daily workflow:

1. **Launch in a folder:** Run `promix .` inside any project directory. The **Fuzzy File Finder** (`][FIND FILE][`) opens automatically.
2. **Open or create a file:**
   - Start typing a filename to filter the list, then press `Enter` to open it.
   - Or press `Ctrl + N`, type `hello.rs` (or `notes.md`), and press `Enter` to create a brand-new file.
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
- **Dynamic Line-Number Gutter:** Automatically widens as your file grows past 10, 100, 1,000, or 100,000+ lines.
- **Active Cursor Line & Reversed Block Cursor:** Highlights the full row containing the cursor and draws the block cursor inside the text layer so modal overlays always cover it cleanly.
- **Visual Highlights:** Clearly distinguishes selected text (`LightBlue` background) and live search matches (warm yellow highlight with dark text).

### C. Dual-Zone Status Bar (Bottom Row)
- **Left Zone:**
  - `[PROMIX][☯]` identity badge.
  - `🌿` dirty indicator whenever the active tab has unsaved changes.
  - `[SELECT]` badge when Select Mode (`F8` / `Ctrl + Space`) is active.
  - Active inline prompt when using **Find/Replace** (`[FIND]`, `[EXACT]`, `[GLOBAL]`, `[GLOBAL-EXACT]`), **New File** (`[NEW FILE]`), **Save As** (`[SAVE AS]`), or **Jump to Line** (`[JUMP TO]`).
  - Auto-expiring status messages (`4`-second TTL, e.g., `[OPENED]`, `[COPIED]`, `[UNDO]`, `[REDO]`, `[JUMPED-ON]`, `[TAB]`, `[PROMIX][➤ Saved ...]`), returning to `[➤] <path>` once expired.
  - **Smart Path Shortening:** Long paths automatically adapt to compact terminal widths (clamped between `8` and `20` characters when idle)—showing the full path when it fits, then `…/<parent>/<file>`, then the bare filename, or left-truncating with `…` so `[LN][COL]` and the clock stay unobstructed.
- **Right Zone:**
  - 1-based cursor coordinates: `[LN ➤ <row>][COL ➤ <col>]`.
  - Live 12-hour local clock: `[HH:MM AM/PM]`.

### D. Modal Overlays
- **`][KEYBINDINGS][` (`Ctrl + H`):** Centered (`72 × 30`) reference popup with red-highlighted shortcuts grouped by function, including split-pane and folder-browser bindings. Press `Esc` or `Ctrl + H` to close.
- **`][FIND FILE][` / `][FIND FOLDER][` (`Ctrl + O`):** Wide (`100 × 30`) centered picker showing `<matched>/<total>` file counts in file mode or `<current_path>` + folder count in folder mode (warm yellow border). Toggle modes with `Alt + O` / `Ctrl + D`. In folder mode, the compact `[⇄][➤ enter]` footer refers to **`Tab`** / **`→`** (enter folder) and **`←`** (parent folder).
- **`][WARNING][` (`Ctrl + Q` when unsaved):** Centered quit-confirmation popup listing unsaved tabs before exit.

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
Mouse capture is active during normal editing (automatically paused while modals or prompts are open):
- **Left Click:** Places the cursor at the exact character under the pointer (accounting for gutter width, horizontal scroll, tabs, and Unicode cell widths).
- **Click & Drag:** Creates and extends a text selection across characters and lines.
- **Scroll Wheel:** Scrolls vertically (`±1` line per tick) and horizontally (`±3` columns per tick).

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

---

## 8. File Management, Multi-Tab Workspace, Split Panes & Safe Exit

### Multi-Tab Workspace (`Ctrl + P` / `Ctrl + Y` / `Ctrl + W`)
Promix keeps every open file in its own independent tab:
- **Automatic Tab Strip:** Appears across the top row as soon as 2 or more tabs are open, marking dirty tabs with `🌿`.
- **Smart Buffer Reuse:** Opening or creating your first file replaces an untouched empty startup buffer so no spare blank tab is left behind. Opening a file that is already open switches straight to its tab instead of duplicating it.
- **Switching Tabs:** Press **`Ctrl + P`** for the previous tab or **`Ctrl + Y`** for the next tab (`Ctrl + Shift + Tab` / `Ctrl + Tab` and `Ctrl + PageUp` / `Ctrl + PageDown` also work).
- **Closing Tabs (`Ctrl + W`):** When only 1 tab is open in a split view, `Ctrl + W` closes the active split pane. Otherwise it closes the active tab (refusing to close a tab with unsaved edits or the last remaining unsplit tab). To close **only a split pane** while keeping all open tabs intact, use **`Alt + W`**.

### Recursive Split Panes (`SplitNode`)
Promix uses a recursive binary split tree (`SplitNode`), so you can combine vertical and horizontal splits in any order (for example, split vertically into 2 columns, then split the right column horizontally into 3 panes):
- **Vertical Split (Left | Right):** Press **`Ctrl + \`** (or legacy **`Ctrl + 4`** on terminals that send `0x1C`). Splits the focused pane 50/50 horizontally into left and right panes.
- **Horizontal Split (Top / Bottom):** Press **`Ctrl + Shift + \`** (or **`Ctrl + |`**). Splits the focused pane 50/50 vertically into top and bottom panes.
- **Initial Tab Selection:** When 2+ tabs exist, the new pane cycles to the next tab (`(current_tab + 1) % total_tabs`) and receives focus automatically. If only 1 tab is open, both panes temporarily show that tab until you open another file or switch tabs inside the focused pane.
- **Moving Focus:** Press **`Alt + Arrow`** (`Left`, `Right`, `Up`, `Down`) to move focus spatially to the nearest pane in that direction, or **left-click** an inactive pane with the mouse (even when two panes share the same tab, the inactive view preserves the active pane's scroll offset and places the cursor at the clicked cell).
- **Closing a Split Pane (`Alt + W`):** Closes only the currently focused split pane and moves focus to its sibling without closing any tabs.
- **Opening Files in a Pane:** Pressing `Ctrl + O` and selecting a file (or creating a file with `Ctrl + N`) displays that file in the currently focused pane while leaving other panes untouched.

### Fuzzy File Finder (`Ctrl + O`)
Press `Ctrl + O` anywhere in the editor to open the `nucleo`-powered fuzzy file picker scoped to your workspace root:
- Automatically skips build and VCS directories: `.git`, `.hg`, `.svn`, `target`, `node_modules`, `.venv`, `dist`, `build`, and `__pycache__`.
- **Smart Dotfile Filtering:** Hidden files and folders starting with `.` are skipped by default to keep results clean; launching Promix directly on a hidden folder (e.g., `promix .config` or `promix ~/.local/share/app`) automatically enables hidden-entry scanning.
- Uses smart case matching (`CaseMatching::Smart`) and Unicode normalization (`Normalization::Smart`).
- Displays live `<matched>/<total>` counts in the `][FIND FILE][` title bar.
- Selecting a file opens it in a **new tab** (or switches to it if already open) inside the focused pane, leaving unsaved work in other tabs untouched.

### Cross-Platform Folder Browser (Inside `Ctrl + O`)
Switch from file search to directory browsing anytime the picker is open to change Promix's workspace root without restarting:
- **Toggle Mode:** Press **`Alt + O`** or **`Ctrl + D`** to switch between `][FIND FOLDER][` and `][FIND FILE][` (your previous file index and query stay intact).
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

### Creating a New File (`Ctrl + N`)
Press `Ctrl + N` (either from the editor or directly inside the Fuzzy File Finder):
- Prompts `[NEW FILE][➤ ...]` on the status bar.
- Accepts a filename or nested relative path (e.g., `src/utils/mod.rs`), automatically creating missing parent directories.
- Opens the new file in a new tab (or reuses the empty startup buffer) and enables syntax highlighting and auto-pairs/auto-indent based on its extension.

### Saving & Inline Save-As (`Ctrl + S`)
- **Named Tabs:** Streams the Rope buffer directly to disk via `io::BufWriter` and `rope.write_to()`, clearing the `🌿` dirty marker and showing `[PROMIX][➤ Saved <path>]`.
- **Unnamed Tabs (`[SAVE AS]`):** Pressing `Ctrl + S` on an unnamed buffer opens `[SAVE AS][➤ ...]` on the status bar. Type a filename or relative path and press `Enter` to create and save it; press `Esc` to cancel.

### Safe Exit (`Ctrl + Q`)
`Ctrl + Q` works globally—even while the file picker, Find & Replace bar, a prompt, or the help menu is open:
- **All Tabs Clean:** Exits immediately and restores terminal modes (`TerminalFeatures::drop`).
- **Unsaved Tabs Present:** Opens the **`][WARNING][`** modal listing unsaved tabs by number and name (up to 5 listed explicitly, plus overflow count):
  - **`y` / `Y`:** Saves all dirty named tabs, then prompts `[SAVE AS]` tab-by-tab for any unnamed dirty tabs before quitting. If a save fails, Promix stays open and displays the error.
  - **`n` / `N`:** Discards all unsaved changes and exits immediately.
  - **`Esc`:** Cancels quit and returns to editing.

---

## 9. Find & Replace

Promix highlights matches live across the active buffer (matching literal queries safely via `regex::escape`):

### Step-by-Step Find & Replace (`Ctrl + F`)
1. Press `Ctrl + F` to open `[FIND]` on the status bar.
2. Type your search query—all non-overlapping matches highlight immediately and the match count (`[N×]`) appears on the status bar.
3. Press `Enter` in the **Find** field to jump to the next match (`[current/total]`, wrapping around the file).
4. Press `Tab` (or `Shift + Tab`) to switch to the **Replace** field (`query → replacement`).
5. Press `Enter` in the **Replace** field to replace the current match and advance to the next one.

### Global Find & Replace (`Ctrl + G`)
1. Press `Ctrl + G` to open `[GLOBAL]`.
2. Type your search query to highlight every match across the file.
3. Press `Enter` (or `Tab`) to move to the **Replace** field.
4. Enter the replacement text (or leave empty to delete all matches) and press `Enter` to replace **all** occurrences in one bottom-up pass.

### Case Sensitivity & Cancel
- **`Ctrl + E`:** Toggles between case-insensitive mode (`[FIND]` / `[GLOBAL]`) and exact case-sensitive mode (`[EXACT]` / `[GLOBAL-EXACT]`) while Find/Replace is open.
- **`Esc`:** Closes Find/Replace, clears match highlights, and restores normal editing.

---

## 10. Clipboard & Bracketed Paste

Promix uses a **3-tier `AppClipboard`** so copy/paste works across desktop GUIs, SSH sessions, `tmux`, GNU `screen`, and headless Linux servers:

- **Copy (`Ctrl + C` or `Ctrl + Insert`):**
  1. Always stores the selection in an **in-process internal buffer** (`internal`) so paste works inside Promix even with no GUI clipboard.
  2. Writes to the native OS clipboard via `arboard` when a GUI session exists (on Linux, skips connecting when both `DISPLAY` and `WAYLAND_DISPLAY` are unset so startup stays instant).
  3. Automatically sends a Base64 **OSC 52** terminal escape sequence (`\x1b]52;c;<base64>\x07`, up to `100,000` Base64 bytes) whenever native copy fails **or** when `SSH_CONNECTION`, `SSH_TTY`, or `TMUX` is set—including wrapped passthrough sequences for **`tmux`** (`\x1bPtmux;...\x1b\\`) and **GNU `screen`** (`STY`, `\x1bP...\x1b\\`).
- **Paste (`Ctrl + V`, `Shift + Insert`, or Terminal Paste):**
  - Checks the native OS clipboard (`arboard`) first, then falls back to Promix's internal buffer on headless/SSH sessions (showing `[PASTE][➤ No clipboard; use terminal paste]` if neither has text).
  - Also handles terminal bracketed paste (`Event::Paste`). Line endings (`\r\n` and `\r`) are normalized to `\n` automatically.
- **Prompt Paste Support:** Pasting while the Fuzzy File Finder or New File / Save As prompt is open inserts single-line text into the prompt.

---

## 11. Jump to Line

1. Press `Ctrl + J` to open `[JUMP TO][➤ (1-<total>): █]` on the status bar.
2. Type a 1-based line number (digits only, up to 9 digits).
3. Press `Enter` to jump to the start of that line (`[JUMPED-ON][➤ <n>]`). Invalid or out-of-range values show a status warning without moving the cursor.
4. Press `Esc` to cancel.

---

## 12. Practical Workflow Recipes

### How do I rename a word across an entire file?
Press `Ctrl + G`, type the old name, press `Enter`, type the new name, and press `Enter`. If casing matters (e.g., `User` vs `user`), press `Ctrl + E` before replacing to toggle `[GLOBAL-EXACT]`.

### How do I wrap existing text in quotes or brackets?
Select the word or phrase (`Shift + Left/Right` or mouse drag), then press `"`, `'`, `(`, `[`, or `{`. Promix wraps the selection automatically on supported file extensions.

### How do I edit two files and compare them without saving yet?
Open the first file, press `Ctrl + O` to open the second file in a new tab, and switch back and forth with `Ctrl + P` / `Ctrl + Y`. Unsaved tabs stay safe with `🌿` markers until you press `Ctrl + S` or quit with `Ctrl + Q`.

### How do I save a buffer I started without a filename?
Just press `Ctrl + S`. Promix opens `[SAVE AS][➤ ...]` on the status bar—type a filename like `notes.md` or `src/helper.rs` and press `Enter`.

### How do I view two or three files at once?
Press `Ctrl + \` to split vertically into two columns, then press `Ctrl + Shift + \` (or `Ctrl + |`) to split the focused pane horizontally. Move between panes with `Alt + Arrow` keys or left-click a pane, open a different file in each with `Ctrl + O`, and press `Alt + W` whenever you want to close just the focused pane while keeping all tabs open.

### How do I jump to a different project folder without quitting Promix?
Press `Ctrl + O`, then press `Alt + O` / `Ctrl + D` to enter `][FIND FOLDER][`. Type `~/` (or `~\` / `C:\` on Windows) to browse from your home or drive root, step into folders with `→` / `Tab`, and press `Enter` on your target folder to reload the file finder there.

---

## 13. Complete Keybindings Reference

### Main Editor Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Ctrl + S` | Save active tab (`[SAVE AS]` prompt if unnamed) |
| `Ctrl + Q` | Quit globally (lists every unsaved tab if any are dirty) |
| `Ctrl + O` | Open file in a new tab via `nucleo` Fuzzy File Finder |
| `Ctrl + N` | Create a new file in a new tab |
| `Ctrl + P` / `Ctrl + Y` | Previous / next tab (also `Ctrl+Shift+Tab`/`Ctrl+Tab`, `Ctrl+PgUp`/`PgDn`) |
| `Ctrl + W` | Close current tab (or close split pane when only 1 tab remains; dirty tabs are protected) |
| `Ctrl + \` | Vertical split (50/50; legacy `Ctrl + 4` fallback) |
| `Ctrl + Shift + \` / `Ctrl + \|` | Horizontal split (50/50; supports nested splits) |
| `Alt + Arrows` | Move focus spatially across split panes (left-click also focuses) |
| `Alt + W` | Unsplit / close focused split pane while keeping all tabs open |
| `Ctrl + F` | Open Find & step-Replace bar |
| `Ctrl + G` | Open Global Find & Replace bar |
| `Ctrl + J` | Jump to line number |
| `Ctrl + H` | Toggle `[KEYBINDINGS]` help overlay |
| `Ctrl + A` | Select all text |
| `F8` / `Ctrl + Space` | Toggle Select Mode (`[SELECT]`) for TTY / headless terminals |
| `Ctrl + C` / `Ctrl + Insert` | Copy selection (`arboard` + OSC 52 w/ `tmux`/`screen` + internal buffer) |
| `Ctrl + V` / `Shift + Insert` | Paste from native clipboard or internal buffer |
| `Ctrl + Z` | Undo last edit (100-step history) |
| `Ctrl + R` | Redo reverted edit |
| `Ctrl + Left` / `Ctrl + Right` | Move cursor by word (`+ Shift` to select) |
| `Ctrl + Up` / `Ctrl + Down` | Extend selection vertically |
| `Ctrl + Backspace` / `Ctrl + Delete` | Delete word backward / forward |
| `Home` / `End` | Start / end of current line (`+ Shift` to select) |
| `Ctrl + Home` / `Ctrl + End` | Start / end of file (`+ Shift` to select) |
| `PageUp` / `PageDown` | Scroll one page up / down (`+ Shift` to select) |
| `Tab` | Insert spaces to next 4-column tab stop |
| `Esc` | Cancel selection or close active modal/prompt |

### Find & Replace Prompt (`Ctrl + F` / `Ctrl + G`)

| Shortcut | Action |
| :--- | :--- |
| `Type` / `Backspace` | Edit active query or replacement text |
| `Ctrl + E` | Toggle exact (case-sensitive) match mode |
| `Tab` / `Shift + Tab` | Switch between Find and Replace fields |
| `Enter` | Find next / replace one (`Ctrl+F`) or advance / replace all (`Ctrl+G`) |
| `Esc` | Close Find/Replace and clear highlights |

### Fuzzy File Finder (`Ctrl + O`)

| Shortcut | Action |
| :--- | :--- |
| `Type` / `Backspace` | Filter workspace files dynamically |
| `Alt + O` / `Ctrl + D` | Toggle to Folder Browser |
| `Up` / `Down` or `Ctrl + P` / `Ctrl + N` | Move selection up / down |
| `PgUp` / `PgDn` | Jump 10 items up / down |
| `Home` / `End` | Jump to first / last matched file |
| `Ctrl + U` | Clear search filter |
| `Ctrl + N` | Switch directly to New File creation |
| `Enter` | Open selected file in a new tab (inside focused pane) |
| `Esc` / `Ctrl + O` | Close Fuzzy File Finder |

### Folder Browser (Inside `Ctrl + O` → `Alt + O` / `Ctrl + D`)

| Shortcut | Action |
| :--- | :--- |
| `Type` / `Backspace` | Type path (`~/`, `~\`, `../`, `C:\`) or filter child folders |
| `Up` / `Down` or `Ctrl + P` / `Ctrl + N` | Move folder selection up / down |
| `PgUp` / `PgDn` / `Home` / `End` | Jump across folder entries |
| `Tab` / `→` (Right Arrow) | Step into the highlighted directory (`[⇄]` / `` in the picker UI) |
| `←` (Left Arrow) | Go up to the parent directory (`[⇄]` in the picker UI) |
| `Ctrl + U` | Clear folder query |
| `Enter` | Set highlighted folder (including `..` parent) as workspace root; use `←` / `→` / `Tab` to browse |
| `Alt + O` / `Ctrl + D` | Toggle back to `][FIND FILE][` |
| `Esc` / `Ctrl + O` | Close picker |

---

## 14. Troubleshooting & Planned Enhancements

### Practical Tips
- **Linux Setup Script Fails on Missing Command:** `setup-linux.sh` and `promix-update.sh` require `curl`, `jq`, `sudo`, and `sha256sum` (and optionally `aria2c` for faster 16-connection downloads). Install any missing package with your distro's package manager (for example, `sudo apt install curl jq coreutils aria2` or `sudo pacman -S curl jq coreutils aria2`) and re-run the installer.
- **First Source Build Offline Error:** Running `cargo build --offline` on a brand-new machine before crates are cached will fail. Run `cargo build` or `cargo build --release` once with internet access; all later builds work with `--offline`.
- **Clipboard over SSH / Headless Terminals:** Promix automatically handles SSH, `tmux`, and GNU `screen` via OSC 52 passthrough and an internal copy/paste buffer (`Ctrl+C`/`Ctrl+Insert`, `Ctrl+V`/`Shift+Insert`). Ensure your local terminal emulator supports **OSC 52** to copy outward to your desktop clipboard; to paste text *from* your local laptop into SSH, use your terminal emulator's paste shortcut (handled via Bracketed Paste).
- **Windows Terminal Key Handling:** Promix filters `KeyEventKind::Press` events to prevent duplicate character input on Windows and allows `Ctrl + Alt` (`AltGr`) international character entry.
- **Split & Folder-Browser Shortcuts on Kitty / Legacy Terminals:** On startup, Promix enables Kitty's `DISAMBIGUATE_ESCAPE_CODES` keyboard enhancement flag (and cleanly pops it on exit) so terminals can distinguish `Ctrl + \` and `Ctrl + Shift + \`. Use **`Alt + O`** / **`Ctrl + D`** to toggle the folder browser inside `Ctrl + O` (and **`Ctrl + 4`** / **`Ctrl + |`** if your terminal intercepts the split keys).

### Planned Roadmap
The following capabilities are planned for upcoming releases (not yet active in `v0.2.2-beta`):
- **Regex Pattern Search:** User-authored regular-expression matching in Find & Replace.
- **LSP Integration & Autosuggestion:** Language-server diagnostics and intelligent completions.
- **Custom Themes & Settings:** User-configurable light/dark themes, custom keybindings, and editor preferences.
- **Session Persistence & Crash Recovery:** Automatic workspace session restoration and backup recovery.
