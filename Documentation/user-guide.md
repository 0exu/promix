# Promix User Guide

> **Version:** `v0.1.3-beta` &nbsp;|&nbsp; **Language:** Pure Rust (Edition 2024) &nbsp;|&nbsp; **License:** BSD 3-Clause  
> **Project Owner & Lead Developer:** [Mrinal Pramanick](https://linkedin.com/in/mrinalpramanick) ([@0exu](https://github.com/0exu))  
> **Documentation Contributor:** Tanu Kumari

---

## Table of Contents

1. [Introduction & Objectives](#1-introduction--objectives)
2. [Installation & Launching Promix](#2-installation--launching-promix)
3. [User Interface Overview](#3-user-interface-overview)
4. [Core Editing, Navigation & Selection](#4-core-editing-navigation--selection)
5. [Auto-Pairs & Smart Auto-Indentation](#5-auto-pairs--smart-auto-indentation)
6. [Syntax Highlighting](#6-syntax-highlighting)
7. [File Management & Safe Exit](#7-file-management--safe-exit)
8. [Find & Replace](#8-find--replace)
9. [Clipboard & Bracketed Paste](#9-clipboard--bracketed-paste)
10. [Jump to Line](#10-jump-to-line)
11. [Complete Keybindings Reference](#11-complete-keybindings-reference)
12. [Troubleshooting & Planned Enhancements](#12-troubleshooting--planned-enhancements)

---

## 1. Introduction & Objectives

**Promix** is a fast, memory-safe, cross-platform terminal text editor built in **100% Pure Rust**. It is designed to create, edit, format, and manage plain text and source-code files directly inside your terminal with zero configuration overhead.

### Core Objectives
- **Minimal Memory & Binary Footprint:** Compiles to a single self-contained native executable with low RAM usage and instant startup.
- **No Artificial Line Limits:** Backed by a [`ropey`](https://docs.rs/ropey) UTF-8 B-tree rope text engine (`ropey 1.6.1`), enabling smooth editing and navigation across large files (`>100,000` lines).
- **Intuitive Keybindings:** Uses familiar `Ctrl`-based shortcuts (`Ctrl+S` save, `Ctrl+Q` quit, `Ctrl+F` find, `Ctrl+O` open, `Ctrl+H` help) instead of complex modal setup.
- **Cross-Platform Consistency:** Works consistently across Linux terminals, Alacritty, and Windows Terminal, with RAII terminal cleanup on exit or panic.

---

## 2. Installation & Launching Promix

### Option A: Use Prebuilt Binaries

Standalone executables are provided under `Binary-library/ropey-build/`:

- **Linux:** `./Binary-library/ropey-build/promix`
- **Windows:** `.\Binary-library\ropey-build\promix.exe`

### Option B: Build from Source

Requires the Rust toolchain (Edition 2024):

```bash
git clone https://github.com/0exu/promix.git
cd promix/code-part

# Debug build (offline-capable using Cargo.lock)
cargo build --offline

# Optimized release build
cargo build --release --offline
```

The compiled binary is written to `code-part/target/release/promix` (or `promix.exe` on Windows).

### Command-Line Launch Modes

Promix inspects its first CLI argument to determine the workspace root and startup mode:

| Command | Behavior |
| :--- | :--- |
| `promix` | Uses the current working directory as the workspace root and opens the **Fuzzy File Finder** immediately. |
| `promix .` | Same as above: opens the current working directory in the **Fuzzy File Finder**. |
| `promix <directory>` | Sets `<directory>` as the workspace root and opens the **Fuzzy File Finder** scoped to that directory. |
| `promix <file_path>` | Opens `<file_path>` directly in the editor (and sets the workspace root to its parent directory). If `<file_path>` does not exist yet, Promix opens a new empty buffer targeted at that path. |

---

## 3. User Interface Overview

Promix renders a clean two-part terminal layout using `ratatui`:

### A. Editor Viewport
- **Rounded Frame:** Clean bordered workspace (`BorderType::Rounded`).
- **Line-Number Gutter:** Automatically scales its digit width to the total line count of the active file.
- **Active Cursor Line & Block Cursor:** Highlights the full row containing the cursor and renders a reversed block cursor inside the text layer so modal dialogs always layer cleanly on top.
- **Selection & Search Highlights:** Visually distinguishes selected ranges (`LightBlue` background) and live search matches (warm yellow highlight with dark foreground).

### B. Dual-Zone Status Bar
Located along the bottom row of the terminal:
- **Left Zone:**
  - `[PROMIX][☯]` identity badge.
  - `🌿` dirty indicator shown whenever the buffer has unsaved modifications.
  - Active prompt indicator when running **Find/Replace** (`[FIND]`, `[EXACT]`, `[GLOBAL]`, `[GLOBAL-EXACT]`), **New File** (`[NEW FILE]`), **Save As** (`[SAVE AS]`), or **Jump to Line** (`[JUMP TO]`).
  - Auto-expiring status notifications (`4`-second TTL, e.g., `[OPENED]`, `[COPIED]`, `[UNDO]`, `[REDO]`, `[JUMPED-ON]`, `[PROMIX][➤ Saved ...]`), falling back to `[➤] <filename>` once expired. Long file paths are smartly shortened (`…/<parent>/<file>`, bare `<file>`, or left-truncated with `…`) to fit narrow terminal widths cleanly.
- **Right Zone:**
  - Live 1-based cursor coordinates: `[LN ➤ <row>][COL ➤ <col>]`.
  - Live 12-hour local clock: `[HH:MM AM/PM]`.

### C. Modal Overlays
- **`][KEYBINDINGS][` (`Ctrl + H`):** Centered reference popup listing active editor shortcuts. Press `Esc` or `Ctrl + H` to dismiss.
- **`][FIND FILE][` (`Ctrl + O`):** Centered fuzzy file finder powered by `nucleo`.
- **`][WARNING][` (`Ctrl + Q` when unsaved):** Centered quit-confirmation dialog preventing accidental data loss.

---

## 4. Core Editing, Navigation & Selection

### Cursor Movement
- **Character Movement:** `Left` / `Right` / `Up` / `Down` arrow keys. Moving vertically preserves a preferred column (`preferred_col`) across shorter lines.
- **Word Movement:** `Ctrl + Left` jumps backward by word; `Ctrl + Right` jumps forward by word.
- **Line & Document Bounds:** `Home` / `End` move to the start/end of the current line; `Ctrl + Home` / `Ctrl + End` jump to the very beginning or end of the file.
- **Page Scrolling:** `PageUp` / `PageDown` move by one viewport height.

### Selection
- **Keyboard Selection:** Hold `Shift` with any navigation key (`Left`, `Right`, `Up`, `Down`, `Ctrl+Left`, `Ctrl+Right`, `Home`, `End`, `Ctrl+Home`, `Ctrl+End`, `PageUp`, `PageDown`) to start or extend a selection.
- **Select All:** `Ctrl + A` selects the entire document.
- **Clear Selection:** `Esc` cancels the active selection.

### Editing, Tab Stops & Undo/Redo
- **Insertion & Deletion:** Standard typing, `Enter` to insert a newline, `Backspace` / `Delete` for single-character or selection deletion (handling `\r\n` CRLF pairs cleanly).
- **Word Deletion:** `Ctrl + Backspace` deletes the previous word; `Ctrl + Delete` deletes the next word.
- **Smart Tab Stops:** Pressing `Tab` inserts spaces up to the next 4-column tab stop (`TAB_LEN = 4`).
- **Coalesced Undo / Redo:** `Ctrl + Z` reverts changes and `Ctrl + R` reapplies them, backed by up to `100` Rope snapshots with `500 ms` edit coalescing for smooth typing history.

### Mouse Support
Promix enables mouse capture while in the editor (automatically paused while modals or prompts are open):
- **Left Click:** Moves the cursor to the exact character cell under the pointer (accounting for gutter width, horizontal scroll, tabs, and Unicode display widths).
- **Click & Drag:** Creates and extends a text selection across characters and lines.
- **Scroll Wheel:** Scrolls vertically (`±1` line per tick) and horizontally (`±3` columns per tick).

---

## 5. Auto-Pairs & Smart Auto-Indentation

To keep plain-data or unknown formats predictable, Promix automatically enables **auto-pairs** and **auto-indentation** based on the opened file's extension:

> **Supported Extensions:** `.txt`, `.md`, `.markdown`, `.log`, `.rs`, `.js`, `.ts`, `.tsx`, `.jsx`, `.c`, `.cpp`, `.h`, `.hpp`, `.go`, `.py`, `.json`, `.html`, `.css`, `.toml`, `.yaml`, `.yml`

### Auto-Pairs Behavior
- **Delimiter Pairing:** Typing `(`, `[`, `{`, `"`, or `'` automatically inserts its matching closing character and places the cursor inside the pair.
- **Smart Apostrophe Rule:** Typing `'` immediately after an alphanumeric character (for example, `don't`) inserts a single apostrophe without auto-pairing.
- **Over-Typing Closers:** If the cursor is directly before a matching closing delimiter (`)`, `]`, `}`, `"`, `'`), typing that closing character moves the cursor past it instead of inserting a duplicate.
- **Selection Wrapping:** If text is selected and you type an opening delimiter (`(`, `[`, `{`, `"`, `'`), Promix wraps the selected text inside the pair.
- **Empty-Pair Backspace:** Pressing `Backspace` while positioned inside an empty pair removes both the opening and closing delimiters together.

### Smart Auto-Indentation Behavior
When pressing `Enter`:
- **Indent Preservation:** Copies the leading spaces or tabs of the current line onto the new line.
- **Block Opening Indent:** If the text before the cursor ends with `(`, `[`, or `{`, the new line indents by an extra `4` spaces.
- **Empty-Block Splitting:** Pressing `Enter` between an opening and closing pair (e.g., `{|}`) splits the block across three lines (`{\n    |\n}`), leaving the cursor indented inside and the closing delimiter aligned below.
- **Closing Dedent:** If the text after the cursor starts with `)`, `]`, or `}`, Promix dedents the new line by one indent level (`4` spaces or trailing tab).

---

## 6. Syntax Highlighting

Promix provides incremental, language-aware syntax highlighting powered by `two-face` (`syntect-fancy`) using the embedded **`ColdarkDark`** theme:

- **Automatic Language Detection:** Matches syntax rules by file extension or filename (e.g., `Cargo.toml`, `.rs`, `.py`, `.js`, `.ts`, `.c`, `.go`, `.md`, `.json`, `.yaml`, `.html`, `.css`). Files with `.txt` or `Plain Text` remain unstyled.
- **Fast Viewport Caching:** Uses a `64`-line checkpoint cache (`SYNTAX_CHECKPOINT = 64`) that parses lazily only down to the visible bottom row and resumes cleanly while scrolling.
- **Automatic Invalidation:** Editing, pasting, word deletion, search replacement, undo, and redo invalidate only the affected region from the edited line onward.
- **Rich Text Attributes:** Applies RGB foreground colors along with bold, italic, and underline styling while preserving cursor-line, selection, and search-match highlights.

---

## 7. File Management, Tabs & Safe Exit

### Tabs
Promix keeps every open file in its own tab. The tab strip appears at the top once a second tab exists and marks tabs containing unsaved changes with `🌿`.
- Opening or creating another file never replaces unsaved work: the current buffer stays untouched in its own tab.
- The untouched startup buffer is reused for the first file instead of leaving an empty extra tab behind.
- `Ctrl + P` and `Ctrl + Y` switch to the previous / next tab. `Ctrl + PageUp` / `Ctrl + PageDown` also work.
- `Ctrl + W` closes the active tab. Dirty tabs are protected until saved, and the last tab cannot be closed.

### Fuzzy File Finder (`Ctrl + O`)
Press `Ctrl + O` anywhere in the editor to open the `nucleo`-powered fuzzy file picker scoped to the workspace root:
- Automatically skips noisy build/VCS directories: `.git`, `.hg`, `.svn`, `target`, `node_modules`, `.venv`, `dist`, `build`, and `__pycache__`.
- Uses smart case matching (`CaseMatching::Smart`) and Unicode normalization (`Normalization::Smart`).
- Displays live match counts (`matched/total`) in the title bar (`][FIND FILE][`).
- **Tabs:** Selecting a file opens it in a new tab, so any unsaved buffer in the current tab stays exactly as it was.

### Creating a New File (`Ctrl + N`)
Press `Ctrl + N` (either from the main editor or directly inside the Fuzzy File Finder):
- Prompts `[NEW FILE][➤ ...]` on the status bar.
- Supports filenames or relative nested paths (e.g., `src/utils/mod.rs`); missing parent directories are created automatically.
- Opens the newly created file immediately (or loads it if it already exists), enabling syntax highlighting and auto-pairs/auto-indent based on its extension.
- **Tabs:** The file opens in a new tab unless the current tab is still the empty startup buffer. An unsaved buffer is kept open in its own tab.

### Saving (`Ctrl + S`)
- Streams the Rope buffer directly to disk via `io::BufWriter` and `rope.write_to()`, avoiding extra full-file string allocations.
- Clears the `🌿` dirty indicator and displays `[PROMIX][➤ Saved <path>]` on success, or reports the OS error in the status bar on failure without crashing.
- If the current tab has no filename yet, Promix shows `[SAVE AS][➤ ...]` instead. Type a name (relative paths allowed) and press `Enter` to write the buffer there; `Esc` cancels.

### Safe Exit (`Ctrl + Q`)
- If no unsaved changes exist in any tab, `Ctrl + Q` exits immediately and restores the terminal state (disabling bracketed paste and mouse capture via `TerminalFeatures::drop`).
- If any tab is dirty (`🌿`), `Ctrl + Q` opens the **`][WARNING][`** modal, which lists every unsaved tab by number and name:
  - **`y` / `Y`:** Save all dirty named tabs, then ask for a name for each unnamed tab before quitting. If a save fails, quitting stops and the error is displayed.
  - **`n` / `N`:** Discard all unsaved changes and quit immediately.
  - **`Esc`:** Cancel quit and return to editing.
- `Ctrl + Q` also works while the file picker, Find & Replace bar, a prompt, or the help overlay is open.

---

## 8. Find & Replace

Promix supports live highlighted search and replacement powered internally by `regex` (matching literal queries safely with `regex::escape`):

### Step-by-Step Find & Replace (`Ctrl + F`)
1. Press `Ctrl + F` to open the inline `[FIND]` prompt on the status bar.
2. Type your search text—all non-overlapping matches across the buffer highlight immediately, with the match count (`[N×]`) shown on the status bar.
3. Press `Enter` in the **Find** field to jump to the next match (`[current/total]`, wrapping around the file).
4. Press `Tab` (or `Shift + Tab`) to switch to the **Replace** field (`query → replacement`).
5. Press `Enter` in the **Replace** field to replace the currently selected match and advance to the next match.

### Global Find & Replace (`Ctrl + G`)
1. Press `Ctrl + G` to open the `[GLOBAL]` prompt.
2. Type the query to highlight all matches across the file.
3. Press `Enter` (or `Tab`) to switch to the **Replace** field.
4. Type the replacement string (or leave it empty to delete matches) and press `Enter` to replace **all** occurrences in one pass (processed bottom-up so character offsets stay accurate).

### Case Sensitivity & Cancel
- **`Ctrl + E`:** Toggles between case-insensitive mode (`[FIND]` / `[GLOBAL]`) and exact case-sensitive mode (`[EXACT]` / `[GLOBAL-EXACT]`) while the Find/Replace bar is open.
- **`Esc`:** Closes Find/Replace, clears search match highlights, and restores normal editing.

---

## 9. Clipboard & Bracketed Paste

- **Copy (`Ctrl + C`):** Copies the currently selected text to the system clipboard via `arboard`. If a native clipboard daemon is unavailable (such as headless servers or SSH sessions), Promix automatically falls back to sending an **OSC 52** ANSI escape sequence (`\x1b]52;c;<base64>\x07`, up to `100,000` Base64 bytes).
- **Paste (`Ctrl + V` or Terminal Paste):** Reads from `arboard` on `Ctrl + V` or handles terminal bracketed paste events (`Event::Paste`). Line endings (`\r\n` and `\r`) are automatically normalized to `\n` before insertion.
- **Prompt Paste Support:** Pasting while the Fuzzy File Finder or New File prompt is open inserts single-line text directly into the active input field.

---

## 10. Jump to Line

1. Press `Ctrl + J` to open `[JUMP TO][➤ (1-<total>): █]` on the status bar.
2. Enter a 1-based line number (digits only, up to 9 digits).
3. Press `Enter` to jump directly to the start of that line (`[JUMPED-ON][➤ <n>]`). Out-of-range or empty inputs display a validation message without moving the cursor.
4. Press `Esc` to cancel.

---

## 11. Complete Keybindings Reference

### Main Editor Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Ctrl + S` | Save current tab (prompts for a name if unnamed) |
| `Ctrl + Q` | Quit (warning lists every unsaved tab if any) |
| `Ctrl + O` | Open file in a new tab via `nucleo` Fuzzy File Finder |
| `Ctrl + N` | Create a new file in a new tab |
| `Ctrl + P` / `Ctrl + Y` | Previous / next tab (also `Ctrl + PageUp` / `Ctrl + PageDown`) |
| `Ctrl + W` | Close current tab (dirty tabs are protected) |
| `Ctrl + F` | Open Find & step-Replace bar |
| `Ctrl + G` | Open Global Find & Replace bar |
| `Ctrl + J` | Jump to line number |
| `Ctrl + H` | Toggle `[KEYBINDINGS]` help overlay |
| `Ctrl + A` | Select all text |
| `Ctrl + C` | Copy selection (OS clipboard + OSC 52 fallback) |
| `Ctrl + V` | Paste from OS clipboard |
| `Ctrl + Z` | Undo last edit (100-step history) |
| `Ctrl + R` | Redo reverted edit |
| `Ctrl + Left` / `Ctrl + Right` | Move cursor by word (`+ Shift` to select) |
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
| `Up` / `Down` or `Ctrl + P` / `Ctrl + N` | Move selection up / down |
| `PgUp` / `PgDn` | Jump 10 items up / down |
| `Home` / `End` | Jump to first / last matched file |
| `Ctrl + U` | Clear search filter |
| `Ctrl + N` | Switch directly to New File creation |
| `Enter` | Open selected file in a new tab |
| `Esc` / `Ctrl + O` | Close Fuzzy File Finder |

---

## 12. Troubleshooting & Planned Enhancements

### Practical Tips
- **Clipboard over SSH / Headless Terminals:** Ensure your local terminal emulator supports **OSC 52** clipboard sequences if copying from a remote machine without an X11/Wayland clipboard daemon.
- **Saving a Buffer Opened Without a Filename:** `Ctrl + S` on an unnamed tab now opens `[SAVE AS][➤ ...]`; type a path and press `Enter`. When quitting, choosing `y` also asks for a name for every unnamed dirty tab before exiting.
- **Windows Terminal Key Handling:** Promix filters `KeyEventKind::Press` events to prevent duplicate character input on Windows and allows `Ctrl + Alt` (`AltGr`) international character entry.

### Planned Roadmap
The following capabilities are planned for upcoming releases (not yet active in `v0.1.3-beta`):
- **Regex Pattern Search:** User-authored regular-expression matching in Find & Replace.
- **Headless / Server Mode:** Dedicated server/headless execution workflow.
- **LSP Integration & Autosuggestion:** Language-server diagnostics and intelligent completions.
- **Custom Themes & Settings:** User-configurable light/dark themes, custom keybindings, and editor preferences.
- **Session Persistence & Crash Recovery:** Automatic workspace session restoration and backup recovery.
