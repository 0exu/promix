# lt — 10-Day Ratatui + Crossterm Editor Plan

This is a build plan, not a code dump. The goal is to learn by writing every line yourself and still ship a working prototype in 10 days.

## 1. Goal

Build `lt`, a small cross-platform terminal text editor using:

- Rust
- `ratatui` for rendering
- `crossterm` for terminal input/output

Target platform: Linux, macOS, and Windows (Windows Terminal / modern console).

Assumption: **3–4 focused hours per day**. If you only have 1–2 hours, cut scope using the rules near the end. Do not cut save, quit, or terminal cleanup.

---

## 2. Prototype scope

### Must have

- Open a file from the command line: `lt path/to/file.txt`
- Display file contents
- Move the cursor with arrows and `hjkl`
- Home / End
- Insert characters
- Enter to split a line
- Backspace / Delete
- Ctrl+S save
- Ctrl+Q quit
- Status bar: filename, modified state, cursor row/column
- Terminal restores correctly after exit or panic
- Works on Linux, macOS, and Windows

### Should have

- Line numbers
- Horizontal scrolling for long lines
- Dirty quit protection (`:q` refuses if unsaved)
- Command mode: `:w`, `:q`, `:wq`, `:q!`, `:e path`
- Small-terminal guard (no panic when the window is tiny)

### Won't have in v0

- Syntax highlighting
- Text selection
- Undo / redo
- Mouse support
- Search
- Soft wrapping
- Tabs with variable width
- Config files
- Plugins
- Multiple buffers / tabs
- LSP
- Vim emulation beyond Normal/Insert/Command basics

If it is not required to open, edit, save, and quit, it is not in v0.

---

## 3. Decisions to lock before writing code

Write these down and do not keep changing them:

- Text storage: `Vec<String>`, one element per line.
- Cursor column: **char index**, not byte index.
- Empty file: one empty line.
- Lines list is never empty.
- Save: `lines.join("\n")`.
- Load: normalize `\r\n` to `\n`.
- Trailing newline: preserve it by keeping the final empty line from `split('\n')`.
- Cursor is state: `(row, col)` in the editor.
- Viewport is state: `(scroll_row, scroll_col)`.
- Screen position is derived: `(x, y)` calculated only in the UI layer.
- v0 does not wrap. Long lines use horizontal scrolling.
- v0 does not support tabs in the buffer. The Tab key inserts spaces.
- Errors are shown in the status bar, not panics.

Invariants:

```text
lines.len() >= 1
0 <= row < lines.len()
0 <= col <= lines[row].chars().count()
```

Enforce these after every edit, load, and movement.

---

## 4. Target project layout

Grow into this. Do not create all the files on day one.

```text
src/
├── main.rs       // terminal setup + event loop only
├── app.rs        // App state, Mode, Action, apply()
├── editor.rs     // lines, cursor, scroll, editing operations
├── input.rs      // KeyEvent -> Option<Action>
├── ui.rs         // layout, gutter, text, status, cursor screen position
├── file.rs       // load/save, PathBuf, newline handling
└── theme.rs      // styles only
```

Responsibilities:

- `main.rs`: `ratatui::init()`, event loop, `ratatui::restore()`. No editing logic.
- `app.rs`: owns editor, mode, path, dirty flag, status, quit flag. Coordinates file I/O.
- `editor.rs`: pure editor logic. No ratatui or crossterm imports. Unit-testable.
- `input.rs`: pure key mapping. No file I/O, no UI, no mutation.
- `ui.rs`: read-only rendering. Converts buffer cursor to screen cursor.
- `file.rs`: pure file reading/writing. No `App`, no `Frame`.
- `theme.rs`: styles only.

Dependency direction:

```text
main
 ├── app
 │    ├── editor
 │    └── file
 ├── input  -> app types (Mode, Action)
 └── ui     -> app, editor, theme
```

Rules:

- `editor` and `file` never import `ui`.
- `app` never imports `ui` or `input`.
- `input` returns actions; it does not mutate the app.
- `ui` reads state; it does not edit the buffer.
- `main` wires everything together.

Only split further when a file gets hard to manage, roughly past 300–500 lines.

Possible later structure:

```text
src/
├── editor/
│   ├── mod.rs
│   ├── buffer.rs
│   ├── cursor.rs
│   └── view.rs
├── ui/
│   ├── mod.rs
│   ├── gutter.rs
│   └── status.rs
├── main.rs
├── app.rs
├── input.rs
├── file.rs
└── theme.rs
```

No `utils.rs`. No `check_os` unless you have real OS-specific code. No one-file-per-struct.

---

## 5. Build order and milestones

Each milestone must compile, run, pass its checks, and be committed before the next one.

### Milestone 1 — Terminal shell

File: `main.rs` only.

Build:

- Initialize terminal
- Draw one line of text
- Read key events
- Ctrl+Q exits
- Restore terminal on normal exit
- Confirm panic cleanup works

Done when:

- It runs on your OS
- Ctrl+Q exits cleanly
- Shell prompt is normal afterward
- Resize does not crash
- A deliberate panic still restores the terminal

Commit.

### Milestone 2 — Static UI

Still no editor state.

Build:

- Vertical layout: editor area + status bar
- Hardcoded 3 lines
- Hardcoded line-number gutter
- Hardcoded status text

Done when:

- Layout works at different terminal sizes
- Gutter and text align
- Status bar stays at the bottom

Commit.

### Milestone 3 — File load and display

Create `file.rs` and a minimal `editor.rs`.

Build:

- Read path from `std::env::args`
- Read file as UTF-8
- Normalize `\r\n` to `\n`
- Split into lines
- Store lines in editor
- Render real file contents
- Cursor starts at `(0, 0)`

Done when:

- `lt Cargo.toml` displays the file
- Empty file shows one empty line
- Missing file shows an error and exits cleanly
- No panic on trailing newline

Commit.

### Milestone 4 — Cursor movement and scrolling

Build:

- Left / Right / Up / Down
- `h` / `j` / `k` / `l`
- Home / End
- Cursor clamping
- Goal column for up/down through short lines
- `scroll_row` and `scroll_col`
- Keep cursor visible each frame
- Convert cursor to screen `(x, y)`
- `frame.set_cursor_position`

Write unit tests before implementation for:

- Left at column 0
- Right at end of line
- Up/down through a shorter line
- Home / End
- Cursor never exceeds line length
- Scroll follows cursor at bottom
- Empty line behavior

Done when:

- Cursor never leaves the visible text area
- Scrolling follows the cursor
- No panic at start/end of file
- Resize keeps cursor visible

This is the hardest milestone. Do not rush it.

Commit.

### Milestone 5 — Editing

Build:

- Insert character
- Enter / split line
- Backspace
- Delete
- Merge lines
- Split lines
- Dirty flag
- Status message update

Write unit tests before implementation for:

- Insert in middle of line
- Insert at end of line
- Insert at start of line
- Backspace at column 0 merges previous line
- Backspace at start of file does nothing
- Delete at end of line merges next line
- Delete at end of file does nothing
- Enter in middle splits correctly
- Enter at end creates empty next line
- Cursor position after each operation
- Empty buffer edge cases

Remember:

- `String::insert` uses a byte index.
- Convert char column to byte index with `char_indices`.
- Never slice a `String` in the middle of a UTF-8 character.

Done when:

- You can edit a scratch file entirely in memory
- Cursor stays in the right place after every operation
- No panic on multi-byte characters
- Dirty state appears in the status bar

Commit.

### Milestone 6 — Save and round-trip

Build:

- Ctrl+S save
- Save errors in status bar
- `dirty = false` only after success
- Save-as path support if easy
- Load/save round-trip test

Test manually:

- Edit, save, reopen, compare with `diff` or `fc`
- File with trailing newline
- File without trailing newline
- Empty file
- CRLF file normalized on load
- Read-only file or invalid path shows an error

Done when:

- `diff original edited` shows only your intended changes
- Save failure does not crash the editor

Commit.

### Milestone 7 — App and input extraction

Create `app.rs` and `input.rs`.

Build:

- Move key handling out of `main.rs`
- `input::map(mode, key) -> Option<Action>`
- `App::apply(action)`
- Modes: Normal, Insert, Command
- Command mode: `:w`, `:q`, `:wq`, `:q!`, `:e path`
- Refuse `:q` when dirty
- Command bar and command cursor

Done when:

- `main.rs` has no editing logic
- All keybindings are in `input.rs`
- Command mode works
- `:q` protects unsaved changes
- `:q!` force-quits

Commit.

### Milestone 8 — View polish

Build:

- Real line numbers based on file length
- Horizontal scrolling for long lines
- Tab key inserts spaces
- Theme extraction to `theme.rs`
- Small-terminal guard
- Status bar: mode, filename, dirty, row:col, message

Done when:

- Long lines can be edited without cursor leaving the screen
- Tiny terminal does not panic
- Line numbers stay aligned while scrolling
- Cursor remains correct in Normal, Insert, and Command modes

Commit.

### Milestone 9 — Cross-platform hardening

Do:

- Run on Linux
- Run on Windows Terminal if available
- Run on macOS if available
- Test all edge cases from the checklist below
- `cargo fmt`
- `cargo clippy`
- `cargo test`
- `cargo build --release`

Done when:

- Fresh clone builds
- Release binary runs
- Terminal restores after exit, panic, and resize
- No duplicate key events on Windows

Commit.

### Milestone 10 — Ship v0.1

Do:

- Freeze features
- Write `README.md` with controls, build, run
- Add a demo file
- Final manual test
- Tag `v0.1`
- Record a short demo if useful

Done when:

- A stranger can clone, build, run, open a file, edit, save, and quit using the README
- No known crash bugs
- Remaining issues are documented, not hidden

Commit and tag.

---

## 6. Ten-day schedule

| Day | Focus | Deliverable |
|---|---|---|
| 1 | Setup, spec, terminal shell | App draws text; Ctrl+Q exits; terminal restores |
| 2 | Static UI | Editor area, status bar, gutter, hardcoded content |
| 3 | File load | `lt file.txt` displays real contents |
| 4 | Cursor + scroll | Movement, clamping, scrolling, cursor placement, tests |
| 5 | Editing | Insert, Enter, Backspace, Delete, dirty flag, tests |
| 6 | Save | Ctrl+S, round-trip, error handling |
| 7 | App/input extraction | Modes, `input.rs`, `app.rs`, command mode |
| 8 | View polish | Line numbers, horizontal scroll, theme, small-terminal guard |
| 9 | Cross-platform test | Bug fixes, fmt, clippy, tests, release build |
| 10 | Ship | README, demo, tag, buffer for overruns |

If you have less than 3 hours on a day, do only that day's **deliverable**, not the stretch goals.

---

## 7. Daily workflow

Use the same loop every day:

1. Open the app and run the previous day's build.
2. Write down today's one deliverable.
3. Write failing tests first for editor logic.
4. Implement the smallest thing that passes.
5. Wire one key at a time.
6. Run manually.
7. Test edge cases.
8. `cargo fmt` and `cargo test`.
9. Commit.
10. Write tomorrow's first task before stopping.

Definition of done for every day:

- `cargo check` passes
- `cargo test` passes
- App runs
- Manual check passes
- Commit exists
- No broken code left overnight

Do not start a new feature while the current one is half-working. A working small editor beats a broken ambitious one.

---

## 8. Manual test checklist

Run this on Day 9 and again before shipping.

Terminal lifecycle:

- [ ] Launch from a normal shell
- [ ] Ctrl+Q exits
- [ ] Shell prompt is normal afterward
- [ ] Deliberate panic restores terminal
- [ ] Resize larger
- [ ] Resize smaller
- [ ] Resize to a very small window
- [ ] No panic when terminal width/height is tiny

File handling:

- [ ] Open an empty file
- [ ] Open a file with one line
- [ ] Open a file with many lines
- [ ] Open a file with a trailing newline
- [ ] Open a file without a trailing newline
- [ ] Open a CRLF file
- [ ] Open a missing file
- [ ] Save and reopen; compare with `diff` or `fc`
- [ ] Save failure shows an error, does not crash

Cursor:

- [ ] Left at column 0
- [ ] Right at end of line
- [ ] Up/down through short lines
- [ ] Home / End
- [ ] Cursor at start of file
- [ ] Cursor at end of file
- [ ] Scroll to bottom
- [ ] Scroll to top
- [ ] Long line horizontal scroll
- [ ] Resize while cursor is at the edge

Editing:

- [ ] Type at start, middle, end
- [ ] Enter at start, middle, end
- [ ] Backspace at start of file
- [ ] Backspace at start of line
- [ ] Delete at end of line
- [ ] Delete at end of file
- [ ] Edit an empty line
- [ ] Edit a line with spaces
- [ ] Multi-byte character does not panic
- [ ] Dirty marker appears and clears after save

Modes and commands:

- [ ] Normal to Insert
- [ ] Insert to Normal with Esc
- [ ] Command mode with `:`
- [ ] `:w`
- [ ] `:q` with clean buffer
- [ ] `:q` with dirty buffer
- [ ] `:q!`
- [ ] `:wq`
- [ ] `:e path`
- [ ] Unknown command shows a message

Cross-platform:

- [ ] Windows Terminal
- [ ] Linux terminal
- [ ] macOS terminal if available
- [ ] Ctrl keys are recognized
- [ ] Arrow keys are recognized
- [ ] No duplicate input on Windows
- [ ] Paths with spaces work
- [ ] Windows path separators work

---

## 9. Cross-platform rules

1. Use `crossterm`, not `termion` (termion is Unix-only).
2. Use `ratatui::init()` and `ratatui::restore()`.
3. Filter `KeyEventKind::Press`; Windows also sends release events.
4. Use `PathBuf` and `std::fs`; never hardcode `/` or `\`.
5. Normalize `\r\n` to `\n` on load, or preserve the original ending deliberately.
6. Use Ctrl-based shortcuts. Terminal apps generally do not receive Cmd on macOS.
7. Avoid F-keys and Alt+letter as primary bindings; terminals disagree.
8. Do not bind Ctrl+H, Ctrl+I, or Ctrl+M; they collide with Backspace, Tab, and Enter.
9. For v0, disable wrapping and use horizontal scrolling.
10. Test in Windows Terminal, not only in an IDE terminal.
11. Do not add `cfg!(windows)` branches unless you have a real OS-specific need.
12. If you need config directories or default-app launching, isolate it in `platform.rs`.

---

## 10. Debugging rules

- Read compiler errors from the top, one at a time.
- Run `cargo check` often; don’t wait for a full build.
- A TUI owns stdout. Do not use `println!` for debugging.
- Write debug output to a log file, or use `eprintln!` only when the terminal is not in raw mode.
- If the terminal is left broken on Unix, run `reset`.
- On Windows, close and reopen the terminal tab if it is left in a bad state.
- If a cursor bug appears, print/record:
  - buffer row/col
  - scroll row/col
  - text area rect
  - computed screen x/y
- Most cursor bugs are coordinate-system bugs, not movement bugs.
- If a key seems ignored, check mode, modifiers, and `KeyEventKind`.
- If input duplicates on Windows, you forgot the Press filter.
- If `String::insert` panics, you passed a byte index that is not a char boundary.

When stuck:

1. Reduce the problem to the smallest failing test.
2. Read the docs for the exact type/method.
3. Explain the bug out loud in one paragraph.
4. Ask for an explanation of the error, not a full implementation.

---

## 11. Resources

### Ratatui

- Installation: https://ratatui.rs/installation/
- Quickstart: https://ratatui.rs/quickstart/
- Counter app tutorial: https://ratatui.rs/tutorials/counter-app/
- Layout concepts: https://ratatui.rs/concepts/layout/
- Widgets: https://ratatui.rs/concepts/widgets/
- Rendering: https://ratatui.rs/concepts/rendering/
- Backends: https://ratatui.rs/concepts/backends/
- FAQ (duplicate Windows keys, crossterm versions): https://ratatui.rs/faq/
- Examples: https://github.com/ratatui/ratatui/tree/main/examples
- API docs: https://docs.rs/ratatui/latest/ratatui/
- `Frame`: https://docs.rs/ratatui/latest/ratatui/struct.Frame.html
- `Layout`: https://docs.rs/ratatui/latest/ratatui/layout/struct.Layout.html
- `Paragraph`: https://docs.rs/ratatui/latest/ratatui/widgets/struct.Paragraph.html
- `Terminal`: https://docs.rs/ratatui/latest/ratatui/struct.Terminal.html

### Crossterm

- API docs: https://docs.rs/crossterm/latest/crossterm/
- Event docs: https://docs.rs/crossterm/latest/crossterm/event/index.html
- Examples: https://github.com/crossterm-rs/crossterm/tree/master/examples
- `KeyEvent`: https://docs.rs/crossterm/latest/crossterm/event/struct.KeyEvent.html
- `KeyCode`: https://docs.rs/crossterm/latest/crossterm/event/enum.KeyCode.html

### Rust standard library

- `std::fs`: https://doc.rust-lang.org/std/fs/
- `read_to_string`: https://doc.rust-lang.org/std/fs/fn.read_to_string.html
- `write`: https://doc.rust-lang.org/std/fs/fn.write.html
- `PathBuf`: https://doc.rust-lang.org/std/path/struct.PathBuf.html
- `String`: https://doc.rust-lang.org/std/string/struct.String.html
- `str::split`: https://doc.rust-lang.org/std/primitive.str.html#method.split
- `char_indices`: https://doc.rust-lang.org/std/primitive.str.html#method.char_indices

### Text and Unicode (later)

- `unicode-width`: https://docs.rs/unicode-width/latest/unicode_width/
- `unicode-segmentation`: https://docs.rs/unicode-segmentation/latest/unicode_segmentation/
- `ropey` (large files): https://docs.rs/ropey/latest/ropey/
- `tui-textarea-2` (reference or fallback): https://docs.rs/tui-textarea-2/latest/tui_textarea/
- `tui-textarea-2` repo: https://github.com/srothgan/tui-textarea

### Rust learning

- The Rust Book: https://doc.rust-lang.org/book/
- Rust by Example: https://doc.rust-lang.org/rust-by-example/
- Rustlings: https://github.com/rust-lang/rustlings
- `Option` and `Result`: https://doc.rust-lang.org/book/ch06-00-enums.html
- Error handling: https://doc.rust-lang.org/book/ch09-00-error-handling.html
- Modules: https://doc.rust-lang.org/book/ch07-00-managing-growing-projects-with-packages-crates-and-modules.html

Read examples, then close the tab and re-type the idea from memory. Do not copy-paste.

---

## 12. If you fall behind

Checkpoints:

- End of Day 3: a real file is displayed. If not, cut polish from later days.
- End of Day 4: cursor moves and scrolls correctly. If not, simplify: no Home/End, no goal column.
- End of Day 6: edit and save round-trip works. If not, stop adding features.
- End of Day 7: command mode works. If not, ship with Ctrl+S / Ctrl+Q only.

Cut in this order:

1. Command mode and `:e`
2. Line numbers
3. Horizontal scrolling (temporarily cap long lines, but do not lose data)
4. Theme customization
5. Dirty quit prompt
6. Goal-column behavior

Never cut:

- save
- quit
- terminal restore
- path handling
- basic insert/delete
- cross-platform build

Emergency fallback:

If editing is still broken at the end of Day 7, switch the prototype to `tui-textarea-2` for the deadline, but keep your own editor experiment in a separate branch. Shipping something that works is better than missing the deadline. Do not mix both approaches in the same branch.

---

## 13. Definition of done for v0.1

- [ ] Fresh clone builds with `cargo build --release`
- [ ] `lt file.txt` opens a file
- [ ] `lt` opens an empty buffer
- [ ] Cursor moves correctly
- [ ] Insert, Enter, Backspace, Delete work
- [ ] Ctrl+S saves
- [ ] Ctrl+Q quits
- [ ] Terminal is restored after exit and panic
- [ ] No duplicate keys on Windows
- [ ] Works on Linux and at least one other OS
- [ ] README documents controls and build steps
- [ ] `cargo test` passes
- [ ] `cargo clippy` has no serious warnings
- [ ] No known crash bugs

---

## 14. Start now

First 90 minutes:

- [ ] `cargo new lt`
- [ ] Add `ratatui` and `crossterm`
- [ ] `git init`
- [ ] Write the v0 spec above in your own words
- [ ] Write `main.rs` terminal shell
- [ ] Draw one line
- [ ] Add Ctrl+Q
- [ ] Run it
- [ ] Resize the terminal
- [ ] Verify clean exit
- [ ] Commit

Do not create `app.rs`, `editor.rs`, `ui.rs`, or any other module yet.

First commit message:

```text
chore: terminal shell with clean exit
```

Then follow the milestones in order.

The rule for the next 10 days:

> Build one visible behavior at a time. Keep it compiling. Commit every day. Add a file only when a real responsibility needs it.
