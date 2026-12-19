// Filesystem and input/output and path buffer is now getting integration...
use base64::Engine as _;
//Implementing the nucleo for file helper
use nucleo::pattern::{CaseMatching, Normalization};
use nucleo::{Config, Nucleo};
use std::fs;
use std::io;
use std::io::Write;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use time::OffsetDateTime;

// main libraries for total engine
use ratatui::crossterm::event::{
    self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
    Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind,
};
use ratatui::crossterm::execute;
use ratatui::layout::{Alignment, Constraint, Layout, Position, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, Paragraph};
use ratatui::{DefaultTerminal, Frame};
//Ropy entering
mod editor;
use editor::Editor;

// helpers of timer in status bar
fn _current_clock_sort() -> String {
    let now = OffsetDateTime::now_local().unwrap_or_else(|_| OffsetDateTime::now_utc());
    format!("[{:02}:{:02}]", now.hour(), now.minute())
}

fn current_clock_long() -> String {
    let now = OffsetDateTime::now_local().unwrap_or_else(|_| OffsetDateTime::now_utc());
    let hour = now.hour();
    let hour12 = if hour % 12 == 0 { 12 } else { hour % 12 };
    let suffix = if hour < 12 { "AM" } else { "PM" };
    format!("[{:02}:{:02} {}]", hour12, now.minute(), suffix)
}

fn time_until_next_minute() -> Duration {
    let now = OffsetDateTime::now_local().unwrap_or_else(|_| OffsetDateTime::now_utc());
    Duration::from_secs(60 - now.second() as u64)
}

// Timer for the status bar widget after that which will hide
const STATUS_TTL: Duration = Duration::from_secs(4);

struct Status {
    text: String,
    deadline: Option<Instant>,
}

impl Status {
    fn new(text: impl Into<String>) -> Self {
        let text = text.into();
        let deadline = if text.is_empty() {
            None
        } else {
            Some(Instant::now() + STATUS_TTL)
        };
        Self { text, deadline }
    }
    fn set(&mut self, text: impl Into<String>) {
        self.text = text.into();
        self.deadline = if self.text.is_empty() {
            None
        } else {
            Some(Instant::now() + STATUS_TTL)
        };
    }
    fn expire(&mut self) -> bool {
        if let Some(deadline) = self.deadline {
            if Instant::now() >= deadline {
                self.text.clear();
                self.deadline = None;
                return true;
            }
        }
        false
    }
    fn as_str(&self) -> &str {
        &self.text
    }
    fn poll_timeout(&self) -> Duration {
        self.deadline
            .map(|deadline| deadline.saturating_duration_since(Instant::now()))
            .unwrap_or(Duration::from_secs(60))
    }
}

// New structure for clipboard & cursor event handle
struct TerminalFeatures;

impl TerminalFeatures {
    fn enable() -> io::Result<Self> {
        execute!(io::stdout(), EnableBracketedPaste, EnableMouseCapture)?;
        Ok(Self)
    }
}

impl Drop for TerminalFeatures {
    fn drop(&mut self) {
        let _ = execute!(io::stdout(), DisableBracketedPaste, DisableMouseCapture);
    }
}

// Implementing the main logic for nucleo and the fzf like structure
const FINDER_SKIP_DIRS: &[&str] = &[
    ".git",
    ".hg",
    ".svn",
    "target",
    "node_modules",
    ".venv",
    "dist",
    "build",
    "__pycache__",
];

struct PickerItem {
    path: PathBuf,
    display: String,
}

struct Picker {
    nucleo: Nucleo<PickerItem>,
    query: String,
    selected: usize,
    total: usize,
    running: bool,
}

impl Picker {
    fn new(root: &Path) -> Self {
        //'promix .folder' is an explicit opt-in to hidden entries.
        let show_hidden = root
            .file_name()
            .is_some_and(|name| name.to_string_lossy().starts_with('.'));
        let nucleo = Nucleo::new(Config::DEFAULT, Arc::new(|| {}), None, 1);
        let injector = nucleo.injector();
        let mut files = scan_files(root, show_hidden);
        files.sort();
        let total = files.len();
        for path in files {
            let display = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .into_owned();
            injector.push(PickerItem { path, display }, |item, columns| {
                columns[0] = item.display.as_str().into();
            });
        }
        let mut picker = Self {
            nucleo,
            query: String::new(),
            selected: 0,
            total,
            running: false,
        };
        picker.tick();
        picker
    }
    fn tick(&mut self) -> bool {
        let status = self.nucleo.tick(10);
        let mut changed = status.changed;
        let matched = self.matched() as usize;
        if matched == 0 {
            if self.selected != 0 {
                self.selected = 0;
                changed = true;
            }
        } else if self.selected >= matched {
            self.selected = matched - 1;
            changed = true;
        }
        self.running = status.running;
        changed
    }
    fn matched(&self) -> u32 {
        self.nucleo.snapshot().matched_item_count()
    }
    fn refresh(&mut self) {
        self.nucleo.pattern.reparse(
            0,
            &self.query,
            CaseMatching::Smart,
            Normalization::Smart,
            false,
        );
        self.selected = 0;
        self.tick();
    }
    fn push_str(&mut self, text: &str) {
        self.query.push_str(text);
        self.refresh();
    }
    fn pop_char(&mut self) {
        self.query.pop();
        self.refresh();
    }
    fn clear_query(&mut self) {
        self.query.clear();
        self.refresh();
    }
    fn move_selection(&mut self, delta: isize) {
        let matched = self.matched() as isize;
        if matched == 0 {
            return;
        }
        self.selected = (self.selected as isize + delta).clamp(0, matched - 1) as usize;
    }
    fn select_first(&mut self) {
        self.selected = 0;
    }
    fn select_last(&mut self) {
        self.selected = self.matched().saturating_sub(1) as usize;
    }
    fn selected_path(&self) -> Option<PathBuf> {
        self.nucleo
            .snapshot()
            .get_matched_item(self.selected as u32)
            .map(|item| item.data.path.clone())
    }
    fn visible_offset(&self, visible: usize) -> usize {
        if visible == 0 {
            return 0;
        }
        self.selected.saturating_sub(visible / 2)
    }
}

enum PickerAction {
    Stay,
    Close,
    Open(PathBuf),
}

fn handle_picker_key(picker: &mut Picker, key: KeyEvent) -> PickerAction {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    match key.code {
        KeyCode::Esc => PickerAction::Close,
        KeyCode::Enter => picker
            .selected_path()
            .map_or(PickerAction::Stay, PickerAction::Open),
        KeyCode::Up => {
            picker.move_selection(-1);
            PickerAction::Stay
        }
        KeyCode::Down => {
            picker.move_selection(1);
            PickerAction::Stay
        }
        KeyCode::PageUp => {
            picker.move_selection(-10);
            PickerAction::Stay
        }
        KeyCode::PageDown => {
            picker.move_selection(10);
            PickerAction::Stay
        }
        KeyCode::Home => {
            picker.select_first();
            PickerAction::Stay
        }
        KeyCode::End => {
            picker.select_last();
            PickerAction::Stay
        }
        KeyCode::Backspace => {
            picker.pop_char();
            PickerAction::Stay
        }
        KeyCode::Char('o') if ctrl => PickerAction::Close,
        KeyCode::Char('u') if ctrl => {
            picker.clear_query();
            PickerAction::Stay
        }
        KeyCode::Char('n') if ctrl => {
            picker.move_selection(1);
            PickerAction::Stay
        }
        KeyCode::Char('p') if ctrl => {
            picker.move_selection(-1);
            PickerAction::Stay
        }
        KeyCode::Char(c) if !ctrl => {
            picker.push_str(&c.to_string());
            PickerAction::Stay
        }
        _ => PickerAction::Stay,
    }
}

// scan the child folder for files...
// hidden files and folder are now fixed
fn scan_files(root: &Path, show_hidden: bool) -> Vec<PathBuf> {
    fn rec(dir: &Path, out: &mut Vec<PathBuf>, show_hidden: bool) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if !show_hidden && name.starts_with('.') {
                continue;
            }
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_dir() {
                //let name = entry.file_name();
                //let name = name.to_string_lossy();
                if FINDER_SKIP_DIRS.iter().any(|skip| *skip == name.as_ref()) {
                    continue;
                }
                rec(&path, out, show_hidden);
            } else if file_type.is_file() {
                out.push(path);
            }
        }
    }
    let mut files = Vec::new();
    rec(root, &mut files, show_hidden);
    files
}

fn auto_features_for(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|ext| ext.to_str()),
        Some(
            "txt"
                | "md"
                | "markdown"
                | "log"
                | "rs"
                | "js"
                | "ts"
                | "tsx"
                | "jsx"
                | "c"
                | "cpp"
                | "h"
                | "hpp"
                | "go"
                | "py"
                | "json"
                | "html"
                | "css"
                | "toml"
                | "yaml"
                | "yml"
        )
    )
}

fn load_into_editor(path: &Path, editor: &mut Editor) -> Result<String, String> {
    let text =
        fs::read_to_string(path).map_err(|e| format!("[CAN'T OPEN][➤ {}: {e}", path.display()))?;
    *editor = Editor::new(&text);
    let auto = auto_features_for(path);
    editor.set_auto_pairs(auto);
    editor.set_auto_indent(auto);
    editor.set_syntax(path);
    Ok(format!("[OPENED][➤ {}", path.display()))
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// Keep the status bar readable: show parent/file first, then
/// truncate from the left with `…` if it is still too long.
fn shorten_path(path: &Path, max_chars: usize) -> String {
    let full = path.display().to_string();
    if full.chars().count() <= max_chars {
        return full;
    }

    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| full.clone());

    if let Some(parent) = path.parent().and_then(|p| p.file_name()) {
        let short = format!("…/{}/{}", parent.to_string_lossy(), name);
        if short.chars().count() <= max_chars {
            return short;
        }
    }

    // On narrow terminals the bare file name is more useful than a tail.
    if name.chars().count() <= max_chars {
        return name;
    }

    let keep = max_chars.saturating_sub(1);
    let chars: Vec<char> = full.chars().collect();
    let start = chars.len().saturating_sub(keep);
    format!("…{}", chars[start..].iter().collect::<String>())
}

struct Tab {
    editor: Editor,
    path: Option<PathBuf>,
    dirty: bool,
}

impl Tab {
    fn new(editor: Editor, path: Option<PathBuf>) -> Self {
        Self {
            editor,
            path,
            dirty: false,
        }
    }

    fn title(&self) -> String {
        self.path
            .as_ref()
            .and_then(|path| path.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "[No name]".to_string())
    }
}

fn tab_index_for_path(tabs: &[Tab], path: &Path) -> Option<usize> {
    tabs.iter().position(|tab| {
        tab.path
            .as_deref()
            .is_some_and(|open| same_file(open, path))
    })
}

/// Opens a file in the active tab if it is still the empty startup buffer,
/// otherwise opens it in a new tab.
fn open_path_in_tabs(
    tabs: &mut Vec<Tab>,
    active: &mut usize,
    path: PathBuf,
) -> Result<String, String> {
    if let Some(index) = tab_index_for_path(tabs, &path) {
        *active = index;
        return Ok(format!("[TAB][➤ {}]", path.display()));
    }

    if tabs[*active].path.is_none() && !tabs[*active].dirty {
        let message = load_into_editor(&path, &mut tabs[*active].editor)?;
        tabs[*active].path = Some(path);
        return Ok(message);
    }

    let mut editor = Editor::new("");
    let message = load_into_editor(&path, &mut editor)?;
    tabs.push(Tab::new(editor, Some(path)));
    *active = tabs.len() - 1;
    Ok(message)
}

/// Saves every dirty named tab. Returns the indices of dirty tabs that have
/// no file name yet.
fn save_dirty_named_tabs(tabs: &mut [Tab]) -> Result<Vec<usize>, String> {
    let mut unnamed = Vec::new();
    for (index, tab) in tabs.iter_mut().enumerate() {
        if !tab.dirty {
            continue;
        }
        if tab.path.is_none() {
            unnamed.push(index);
            continue;
        }
        save(&tab.path, &tab.editor)?;
        tab.dirty = false;
    }
    Ok(unnamed)
}

/// Creates a file and opens it in the active startup buffer or in a new tab.
fn create_file_in_tabs(
    root: &Path,
    tabs: &mut Vec<Tab>,
    active: &mut usize,
    input: &str,
) -> Result<String, String> {
    let target = create_new_file(root, input)?;

    if let Some(index) = tab_index_for_path(tabs, &target) {
        *active = index;
        return Ok(format!("[NEW FILE][➤ {}]", target.display()));
    }

    if tabs[*active].path.is_none() && !tabs[*active].dirty {
        load_into_editor(&target, &mut tabs[*active].editor)?;
        tabs[*active].path = Some(target.clone());
        tabs[*active].dirty = false;
        return Ok(format!("[NEW FILE][➤ {}]", target.display()));
    }

    let mut editor = Editor::new("");
    load_into_editor(&target, &mut editor)?;
    tabs.push(Tab::new(editor, Some(target.clone())));
    *active = tabs.len() - 1;
    Ok(format!("[NEW FILE][➤ {}]", target.display()))
}

// main starting is here
fn main() -> color_eyre::Result<()> {
    //version argument handler
    let arg = std::env::args().nth(1);
    if matches!(arg.as_deref(), Some("-v") | Some("--version")) {
        println!(
            "[🌿][➤ {} {}]",
            env!("CARGO_PKG_NAME"),
            env!("CARGO_PKG_VERSION")
        );
        return Ok(());
    }
    color_eyre::install()?;

    //.folder and .file handler
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let (root, file, open_picker) = match arg {
        //let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        //let (root, file, open_picker) = match std::env::args().nth(1) {
        // Promix . picker
        None => (cwd, None, true),
        Some(arg) if arg == "." => (cwd, None, true),
        Some(arg) => {
            let path = PathBuf::from(arg);
            if path.is_dir() {
                (path, None, true)
            } else {
                let root = path
                    .parent()
                    .filter(|parent| !parent.as_os_str().is_empty())
                    .map(Path::to_path_buf)
                    .unwrap_or_else(|| PathBuf::from("."));
                (root, Some(path), false)
            }
        }
    };

    let root = fs::canonicalize(&root).unwrap_or(root);
    //let path = std::env::args().nth(1).map(PathBuf::from);
    ratatui::run(|terminal| promixengine(terminal, root, file, open_picker))?;
    Ok(())
}

// paste cpu load handler
fn normalize_paste(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

// handling the clipboard bug
/*
fn copy_to_system(text: &str, clip: Option<&mut arboard::Clipboard>) {
    if let Some(cb) = clip {
        if cb.set_text(text).is_ok() {
            return;
        }
    }
    let b64 = base64::engine::general_purpose::STANDARD.encode(text);
    if b64.len() <= 100_000 {
        let mut out = std::io::stdout();
        let _ = write!(out, "\x1b]52;c;{b64}\x07");
        let _ = out.flush();
    }
}
*/
// Fixing the clipboard fall
// handling the clipboard bug
/// Clipboard that works on desktops, SSH sessions, tmux and headless servers.
///
/// Preference order:
/// 1. Native OS clipboard (`arboard`) when a GUI session exists.
/// 2. OSC 52 terminal escape (works through SSH/tmux when enabled).
/// 3. An in-process buffer, so copy/paste still works with no clipboard at all.
struct AppClipboard {
    native: Option<arboard::Clipboard>,
    internal: Option<String>,
}

impl AppClipboard {
    fn new() -> Self {
        Self {
            native: native_clipboard(),
            internal: None,
        }
    }

    fn copy(&mut self, text: &str) {
        self.internal = Some(text.to_string());

        let mut native_ok = false;
        if let Some(native) = self.native.as_mut() {
            native_ok = native.set_text(text).is_ok();
        }

        // On SSH/tmux the native clipboard is either absent or belongs to the
        // wrong machine, so always ask the terminal to copy as well.
        let remote = std::env::var_os("SSH_CONNECTION").is_some()
            || std::env::var_os("SSH_TTY").is_some()
            || std::env::var_os("TMUX").is_some();
        if !native_ok || remote {
            write_osc52(text);
        }
    }

    fn paste(&mut self) -> Option<String> {
        if let Some(native) = self.native.as_mut()
            && let Ok(text) = native.get_text()
            && !text.is_empty()
        {
            return Some(text);
        }
        self.internal.clone()
    }
}

fn native_clipboard() -> Option<arboard::Clipboard> {
    // Avoid a pointless (and sometimes slow) GUI connection on headless Linux.
    #[cfg(target_os = "linux")]
    if std::env::var_os("DISPLAY").is_none() && std::env::var_os("WAYLAND_DISPLAY").is_none() {
        return None;
    }
    arboard::Clipboard::new().ok()
}

/// Copy through the terminal with OSC 52, so SSH/headless sessions can copy
/// without a GUI clipboard daemon.
fn write_osc52(text: &str) {
    let b64 = base64::engine::general_purpose::STANDARD.encode(text);
    if b64.len() > 100_000 {
        return;
    }

    let mut out = std::io::stdout();
    let _ = write!(out, "\x1b]52;c;{b64}\x07");
    // tmux may block OSC 52 unless passthrough is enabled; send the wrapped
    // form too so both `set-clipboard on` and `allow-passthrough on` work.
    if std::env::var_os("TMUX").is_some() {
        let _ = write!(out, "\x1bPtmux;\x1b\x1b]52;c;{b64}\x07\x1b\\");
    } else if std::env::var_os("STY").is_some() {
        let _ = write!(out, "\x1bP\x1b]52;c;{b64}\x07\x1b\\");
    }
    let _ = out.flush();
}

// Find & replace
#[derive(Clone, Copy, PartialEq, Eq)]
enum FindField {
    Query,
    Replace,
}

struct FindState {
    global: bool,
    exact: bool,
    field: FindField,
    query: String,
    replacement: String,
    matches: Vec<Range<usize>>,
    index: Option<usize>,
}

impl FindState {
    fn new(global: bool, exact: bool) -> Self {
        Self {
            global,
            exact,
            field: FindField::Query,
            query: String::new(),
            replacement: String::new(),
            matches: Vec::new(),
            index: None,
        }
    }

    fn title(&self) -> &'static str {
        match (self.global, self.exact) {
            (true, true) => "GLOBAL-EXACT",
            (true, false) => "GLOBAL",
            (false, true) => "EXACT",
            (false, false) => "FIND",
        }
    }

    fn active_text_mut(&mut self) -> &mut String {
        match self.field {
            FindField::Query => &mut self.query,
            FindField::Replace => &mut self.replacement,
        }
    }
}

/// Rope char indices of every non-overlapping match.
fn find_all(editor: &Editor, query: &str, exact: bool) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    if query.is_empty() {
        return found;
    }

    let pattern = if exact {
        regex::escape(query)
    } else {
        format!("(?i){}", regex::escape(query))
    };
    let Ok(re) = regex::Regex::new(&pattern) else {
        return found;
    };

    let rope = editor.rope();
    for row in 0..rope.len_lines() {
        let line = rope.line(row).to_string();
        let line = line.trim_end_matches(['\n', '\r']);
        let line_start = rope.line_to_char(row);

        for m in re.find_iter(line) {
            let start = line_start + line[..m.start()].chars().count();
            let end = line_start + line[..m.end()].chars().count();
            found.push(start..end);
        }
    }

    found
}

fn refresh_find(editor: &mut Editor, find: &mut FindState) {
    find.matches = find_all(editor, &find.query, find.exact);
    find.index = None;
    editor.set_search_matches(find.matches.clone());
    editor.cancel_selection();
}

fn move_to_match(editor: &mut Editor, m: &Range<usize>) {
    editor.cancel_selection();
    editor.move_cursor_to(m.start);
    editor.start_selection();
    editor.extend_selection_to(m.end);
}

fn first_match_at_or_after(editor: &Editor, find: &FindState, wrap: bool) -> Option<usize> {
    if find.matches.is_empty() {
        return None;
    }
    let (line, col) = editor.cursor();
    let cursor = editor.rope().line_to_char(line) + col;
    match find.matches.iter().position(|m| m.start >= cursor) {
        Some(index) => Some(index),
        None if wrap => Some(0),
        None => None,
    }
}

fn current_match(editor: &Editor, find: &FindState) -> Option<usize> {
    if let Some(selection) = editor.selection_range()
        && let Some(index) = find
            .matches
            .iter()
            .position(|m| m.start == selection.start && m.end == selection.end)
    {
        return Some(index);
    }
    first_match_at_or_after(editor, find, false)
}

// text editing engine of promix
fn promixengine(
    terminal: &mut DefaultTerminal,
    root: PathBuf,
    file: Option<PathBuf>,
    open_picker: bool,
) -> std::io::Result<()> {
    let _terminal_features = TerminalFeatures::enable()?;
    let path = file;

    // File path handler
    let (text, status) = match &path {
        Some(p) => match fs::read_to_string(p) {
            Ok(text) => (text, format!("[OPENED][➤  {}", p.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                (String::new(), format!("[➤] {}", p.display())) // Showing new file name 
            }
            Err(e) => (
                String::new(),
                format!("[CAN'T OPEN][➤ {}: {e}", p.display()),
            ),
        },
        None => (
            String::new(),
            "[PICKER][➤ Type to filter, Enter to open, Esc to close]".to_string(),
        ),
    };
    let mut status = Status::new(status);

    let mut editor = Editor::new(&text);
    let auto_pair_file = path.as_deref().map(auto_features_for).unwrap_or(false);
    editor.set_auto_pairs(auto_pair_file);
    editor.set_auto_indent(auto_pair_file);
    if let Some(open_path) = path.as_deref() {
        editor.set_syntax(open_path);
    }
    let mut tabs = vec![Tab::new(editor, path)];
    let mut active = 0usize;
    let mut picker = open_picker.then(|| Picker::new(&root));

    let mut confirm_quit = false;
    let mut show_help = false;
    let mut jump_input: Option<String> = None;
    let mut new_file_input: Option<String> = None;
    let mut save_as = false;
    let mut quit_after_save = false;
    let mut find: Option<FindState> = None;
    let mut clipboard = AppClipboard::new();

    let mut last_clock = current_clock_long();
    let mut needs_redraw = true;

    loop {
        //status.expire();
        //if let Some(picker) = picker.as_mut() {
        //    picker.tick();
        //}
        if status.expire() {
            needs_redraw = true;
        }
        if let Some(picker) = picker.as_mut()
            && picker.tick()
        {
            needs_redraw = true;
        }
        let clock = current_clock_long();
        if clock != last_clock {
            last_clock = clock;
            needs_redraw = true;
        }

        if needs_redraw {
            let tabs_info: Vec<(String, bool, bool)> = tabs
                .iter()
                .enumerate()
                .map(|(index, tab)| (tab.title(), index == active, tab.dirty))
                .collect();
            terminal.draw(|frame| {
                render(
                    frame,
                    &mut tabs[active],
                    &tabs_info,
                    status.as_str(),
                    confirm_quit,
                    show_help,
                    jump_input.as_deref(),
                    new_file_input.as_deref(),
                    save_as,
                    find.as_ref(),
                    picker.as_ref(),
                )
            })?;
            needs_redraw = false;
        }
        /*
                let tabs_info: Vec<(String, bool, bool)> = tabs
                    .iter()
                    .enumerate()
                    .map(|(index, tab)| (tab.title(), index == active, tab.dirty))
                    .collect();
                terminal.draw(|frame| {
                    render(
                        frame,
                        &mut tabs[active],
                        &tabs_info,
                        status.as_str(),
                        confirm_quit,
                        show_help,
                        jump_input.as_deref(),
                        new_file_input.as_deref(),
                        save_as,
                        find.as_ref(),
                        picker.as_ref(),
                    )
                })?;
        */
        let mut timeout = status.poll_timeout().min(time_until_next_minute());
        if picker.as_ref().is_some_and(|picker| picker.running) {
            timeout = timeout.min(Duration::from_millis(50));
        }
        if !event::poll(timeout)? {
            continue;
        }
        needs_redraw = true;

        match event::read()? {
            Event::Key(key) => {
                if key.kind != KeyEventKind::Press {
                    continue;
                }

                // Ctrl+Q always works, even while the help overlay, a prompt
                // or the file picker has focus.
                if key.modifiers.contains(KeyModifiers::CONTROL)
                    && matches!(key.code, KeyCode::Char('q') | KeyCode::Char('Q'))
                {
                    picker = None;
                    new_file_input = None;
                    save_as = false;
                    quit_after_save = false;
                    jump_input = None;
                    find = None;
                    show_help = false;
                    if tabs.iter().any(|tab| tab.dirty) {
                        confirm_quit = true;
                    } else {
                        break Ok(());
                    }
                    continue;
                }

                // Ctrl+N works from the finder too: close it and ask for a name.
                if picker.is_some()
                    && key.modifiers.contains(KeyModifiers::CONTROL)
                    && key.code == KeyCode::Char('n')
                {
                    picker = None;
                    save_as = false;
                    new_file_input = Some(String::new());
                    status.set("[NEW FILE][➤ Type a name, Enter to create]");
                    continue;
                }

                if let Some(picker_state) = picker.as_mut() {
                    match handle_picker_key(picker_state, key) {
                        PickerAction::Stay => {}
                        PickerAction::Close => {
                            picker = None;
                            status.set("[PICKER][➤ closed]");
                        }
                        PickerAction::Open(selected) => {
                            match open_path_in_tabs(&mut tabs, &mut active, selected) {
                                Ok(message) => {
                                    picker = None;
                                    status.set(message);
                                }
                                Err(message) => status.set(message),
                            }
                        }
                    }
                    continue;
                }

                // File name prompt: Ctrl+N creates a new tab, Ctrl+S on an
                // unnamed tab names and saves the current tab.
                if new_file_input.is_some() {
                    match key.code {
                        KeyCode::Enter => {
                            let input = new_file_input.take().unwrap_or_default();
                            if input.trim().is_empty() {
                                status.set(if save_as {
                                    "[SAVE AS][➤ Name can't be empty"
                                } else {
                                    "[NEW FILE][➤ Name can't be empty"
                                });
                                new_file_input = Some(input);
                                continue;
                            }

                            if save_as {
                                save_as = false;
                                match create_new_file(&root, &input) {
                                    Ok(target) => {
                                        let target_path = Some(target.clone());
                                        match save(&target_path, &tabs[active].editor) {
                                            Ok(message) => {
                                                tabs[active].path = Some(target);
                                                tabs[active].dirty = false;
                                                status.set(message);
                                                if quit_after_save {
                                                    let next = tabs.iter().position(|tab| {
                                                        tab.dirty && tab.path.is_none()
                                                    });
                                                    match next {
                                                        Some(index) => {
                                                            active = index;
                                                            save_as = true;
                                                            new_file_input = Some(String::new());
                                                            status.set(format!(
                                                                "[SAVE AS][➤ Tab {} has no name]",
                                                                active + 1
                                                            ));
                                                        }
                                                        None => break Ok(()),
                                                    }
                                                }
                                            }
                                            Err(message) => status.set(message),
                                        }
                                    }
                                    Err(message) => status.set(message),
                                }
                            } else {
                                match create_file_in_tabs(&root, &mut tabs, &mut active, &input) {
                                    Ok(message) => status.set(message),
                                    Err(message) => status.set(message),
                                }
                            }
                        }
                        KeyCode::Esc => {
                            new_file_input = None;
                            save_as = false;
                            quit_after_save = false;
                            status.set("[CANCELED][➤ File name]");
                        }
                        KeyCode::Backspace => {
                            if let Some(buf) = new_file_input.as_mut() {
                                buf.pop();
                            }
                        }
                        KeyCode::Char(c)
                            if !key.modifiers.contains(KeyModifiers::CONTROL)
                                && !key.modifiers.contains(KeyModifiers::ALT) =>
                        {
                            if let Some(buf) = new_file_input.as_mut() {
                                if buf.len() < 256 {
                                    buf.push(c);
                                }
                            }
                        }
                        _ => {}
                    }
                    continue;
                }

                // Jump on line no function
                if jump_input.is_some() {
                    match key.code {
                        KeyCode::Enter => {
                            let input = jump_input.take().unwrap_or_default();
                            let total = tabs[active].editor.len_lines();
                            match input.parse::<usize>() {
                                Ok(n) if (1..=total).contains(&n) => {
                                    tabs[active].editor.goto_line(n - 1);
                                    status.set(format!("[JUMPED-ON][➤ {n}]"));
                                }
                                _ => {
                                    status.set(if input.is_empty() {
                                        format!("[INVALID][➤ 1-{total}]")
                                    } else {
                                        format!("[INVALID-LINE][➤ No line {input} (1-{total})]")
                                    });
                                }
                            }
                        }
                        KeyCode::Esc => {
                            jump_input = None;
                            status.set("[CANCELED][➤ Jump to line]".to_string());
                        }
                        KeyCode::Backspace => {
                            if let Some(buf) = jump_input.as_mut() {
                                buf.pop();
                            }
                        }
                        KeyCode::Char(c) if c.is_ascii_digit() => {
                            if let Some(buf) = jump_input.as_mut() {
                                if buf.len() < 9 {
                                    buf.push(c);
                                }
                            }
                        }
                        _ => {}
                    }
                    continue;
                }

                // Save all / discard all / cancel.
                if confirm_quit {
                    match key.code {
                        KeyCode::Char('y') | KeyCode::Char('Y') => {
                            match save_dirty_named_tabs(&mut tabs) {
                                Ok(unnamed) if unnamed.is_empty() => break Ok(()),
                                Ok(unnamed) => {
                                    active = unnamed[0];
                                    confirm_quit = false;
                                    save_as = true;
                                    quit_after_save = true;
                                    new_file_input = Some(String::new());
                                    status.set(format!(
                                        "[SAVE AS][➤ Tab {} has no name]",
                                        active + 1
                                    ));
                                }
                                Err(message) => status.set(message),
                            }
                        }
                        KeyCode::Char('n') | KeyCode::Char('N') => break Ok(()), //Discard everything
                        KeyCode::Esc => {
                            confirm_quit = false;
                            status.set("Quit cancelled".to_string());
                        }
                        _ => {}
                    }
                    continue;
                }

                // ctrl + h for help menu
                if show_help {
                    if key.code == KeyCode::Esc
                        || (key.modifiers.contains(KeyModifiers::CONTROL)
                            && key.code == KeyCode::Char('h'))
                    {
                        show_help = false;
                    }
                    continue;
                }
                if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('h') {
                    show_help = true;
                    continue;
                }
                // This is the find & replace keybindngs
                // Find / replace prompt owns the keyboard while it is open.
                if find.is_some() && key.code == KeyCode::Esc {
                    find = None;
                    tabs[active].editor.clear_search_matches();
                    tabs[active].editor.cancel_selection();
                    status.set("[CANCELED][➤ Find");
                    continue;
                }

                if find.is_some() {
                    let mut close_find = false;

                    if let Some(state) = find.as_mut() {
                        match key.code {
                            KeyCode::Enter => {
                                if state.query.is_empty() {
                                    status.set("[FIND][➤ Type something to find first");
                                } else if state.global && state.field == FindField::Replace {
                                    let total = state.matches.len();

                                    // Bottom-up so earlier char offsets stay valid.
                                    for m in state.matches.iter().rev() {
                                        tabs[active].editor.move_cursor_to(m.start);
                                        tabs[active].editor.start_selection();
                                        tabs[active].editor.extend_selection_to(m.end);
                                        tabs[active].editor.insert_str(&state.replacement);
                                    }
                                    tabs[active].editor.cancel_selection();
                                    if total > 0 {
                                        tabs[active].dirty = true;
                                    }
                                    tabs[active].editor.clear_search_matches();
                                    state.matches.clear();
                                    state.index = None;
                                    status.set(if total == 0 {
                                        "[GLOBAL][➤ No matches".to_string()
                                    } else {
                                        format!("[GLOBAL][➤ Replaced {total} occurrence(s)")
                                    });
                                    close_find = true;
                                } else if state.global {
                                    // Global replace: first Enter moves to the replacement field.
                                    state.field = FindField::Replace;
                                    status.set(format!(
                                        "[GLOBAL][➤ {} match(es). Type the replacement",
                                        state.matches.len()
                                    ));
                                } else if state.field == FindField::Query {
                                    let next = match state.index {
                                        Some(i) if !state.matches.is_empty() => {
                                            (i + 1) % state.matches.len()
                                        }
                                        _ => first_match_at_or_after(
                                            &tabs[active].editor,
                                            state,
                                            true,
                                        )
                                        .unwrap_or(0),
                                    };
                                    if state.matches.is_empty() {
                                        status.set("[FIND][➤ No matches");
                                    } else {
                                        let range = state.matches[next].clone();
                                        move_to_match(&mut tabs[active].editor, &range);
                                        state.index = Some(next);
                                        status.set(format!(
                                            "[{}/{}][➤ line {}]",
                                            next + 1,
                                            state.matches.len(),
                                            tabs[active].editor.rope().char_to_line(range.start)
                                                + 1
                                        ));
                                    }
                                } else if let Some(index) =
                                    current_match(&tabs[active].editor, state)
                                {
                                    let range = state.matches[index].clone();
                                    let line =
                                        tabs[active].editor.rope().char_to_line(range.start) + 1;
                                    let replaced_len = range.end - range.start;
                                    let replacement_len = state.replacement.chars().count();

                                    move_to_match(&mut tabs[active].editor, &range);
                                    tabs[active].editor.insert_str(&state.replacement);
                                    tabs[active].dirty = true;

                                    // query from matching itself again.
                                    state.matches.remove(index);
                                    let delta = replacement_len as isize - replaced_len as isize;
                                    if delta != 0 {
                                        for m in &mut state.matches[index..] {
                                            m.start = (m.start as isize + delta) as usize;
                                            m.end = (m.end as isize + delta) as usize;
                                        }
                                    }

                                    tabs[active]
                                        .editor
                                        .set_search_matches(state.matches.clone());
                                    tabs[active].editor.cancel_selection();

                                    if let Some(next) = state.matches.get(index).cloned() {
                                        move_to_match(&mut tabs[active].editor, &next);
                                        state.index = Some(index);
                                        status.set(format!(
                                            "[REPLACED][➤ line {}][{} match(es) left]",
                                            line,
                                            state.matches.len()
                                        ));
                                    } else {
                                        state.index = None;
                                        status.set(format!("[REPLACED][➤ line {}][done]", line));
                                    }
                                } else {
                                    status.set("[FIND][➤ No matches");
                                }
                            }
                            KeyCode::Tab | KeyCode::BackTab => {
                                state.field = match state.field {
                                    FindField::Query => FindField::Replace,
                                    FindField::Replace => FindField::Query,
                                };
                            }
                            KeyCode::Char('e') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                                state.exact = !state.exact;
                                refresh_find(&mut tabs[active].editor, state);
                            }
                            KeyCode::Backspace => {
                                state.active_text_mut().pop();
                                if state.field == FindField::Query {
                                    refresh_find(&mut tabs[active].editor, state);
                                }
                            }
                            KeyCode::Char(c)
                                if !key.modifiers.contains(KeyModifiers::CONTROL)
                                    && !key.modifiers.contains(KeyModifiers::ALT) =>
                            {
                                state.active_text_mut().push(c);
                                if state.field == FindField::Query {
                                    refresh_find(&mut tabs[active].editor, state);
                                }
                            }
                            _ => {}
                        }
                    }

                    if close_find {
                        find = None;
                    }
                    continue;
                }
                if matches!(key.code, KeyCode::F(8))
                    || (key.modifiers.contains(KeyModifiers::CONTROL))
                        && key.code == KeyCode::Char(' ')
                {
                    tabs[active].editor.toggle_select_mode();
                    if tabs[active].editor.select_mode() {
                        status.set("[SELECT][➤ Arrows extend, F8/Ctrl+Space/Esc exits]");
                    } else {
                        status.set("[SELECT][➤ off]");
                    }
                    continue;
                }

                // Tab switching: Ctrl+P previous, Ctrl+Y next (also
                // Ctrl+Tab / Ctrl+Shift+Tab and Ctrl+PgUp / Ctrl+PgDn).
                let tab_delta = if key.modifiers.contains(KeyModifiers::CONTROL) {
                    match key.code {
                        KeyCode::Char('p')
                        | KeyCode::Char('P')
                        | KeyCode::BackTab
                        | KeyCode::PageUp => Some(-1isize),
                        KeyCode::Char('y') | KeyCode::Char('Y') | KeyCode::PageDown => Some(1isize),
                        KeyCode::Tab => {
                            if key.modifiers.contains(KeyModifiers::SHIFT) {
                                Some(-1isize)
                            } else {
                                Some(1isize)
                            }
                        }
                        _ => None,
                    }
                } else {
                    None
                };
                if let Some(delta) = tab_delta {
                    if tabs.len() > 1 {
                        active =
                            ((active as isize + delta).rem_euclid(tabs.len() as isize)) as usize;
                        status.set(format!("[TAB][➤ {}]", tabs[active].title()));
                    }
                    continue;
                }

                // Ctrl+W closes the active tab when it has no unsaved changes.
                if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('w') {
                    if tabs.len() <= 1 {
                        status.set("[TABS][➤ Can't close the last tab]");
                    } else if tabs[active].dirty {
                        status.set("[UNSAVED][➤ Save before closing this tab]");
                    } else {
                        tabs.remove(active);
                        if active >= tabs.len() {
                            active = tabs.len() - 1;
                        }
                        status.set(format!("[TAB][➤ {}]", tabs[active].title()));
                    }
                    continue;
                }

                // Ctrl + f -> find (case-insensitive by default)
                // Ctrl + g -> global find & replace
                if key.modifiers.contains(KeyModifiers::CONTROL)
                    && matches!(key.code, KeyCode::Char('f') | KeyCode::Char('F'))
                {
                    tabs[active].editor.clear_search_matches();
                    tabs[active].editor.cancel_selection();
                    find = Some(FindState::new(false, false));
                    status.set("[FIND][➤ Type to find");
                    continue;
                }

                if key.modifiers.contains(KeyModifiers::CONTROL)
                    && matches!(key.code, KeyCode::Char('g') | KeyCode::Char('G'))
                {
                    tabs[active].editor.clear_search_matches();
                    tabs[active].editor.cancel_selection();
                    find = Some(FindState::new(true, false));
                    status.set("[GLOBAL][➤ Type to find");
                    continue;
                }

                // Ctrl + j handler: ask for a line number on the status bar
                if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('j') {
                    jump_input = Some(String::new());
                    continue;
                }

                // Ctrl + o handler for open file exp
                if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('o') {
                    picker = Some(Picker::new(&root));
                    status.set("[PICKER][➤ Type, Enter to select]");
                    continue;
                }

                //ctrl + n holder: always allowed, opens the new file in a tab.
                if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('n') {
                    save_as = false;
                    quit_after_save = false;
                    new_file_input = Some(String::new());
                    status.set("[NEW FILE][➤ Enter name to create new file]");
                    continue;
                }

                // Ctrl + q handler: warn when any tab has unsaved changes.
                if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('q') {
                    if tabs.iter().any(|tab| tab.dirty) {
                        confirm_quit = true; //grace quit
                    } else {
                        break Ok(()); //Nothing unsaved mode so normal quit
                    }
                    continue;
                }

                // Ctrl + s handler: unnamed buffers ask for a name first.
                if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('s') {
                    if tabs[active].path.is_none() {
                        save_as = true;
                        quit_after_save = false;
                        new_file_input = Some(String::new());
                        status.set("[SAVE AS][➤ Type a file name, Enter to save]");
                    } else {
                        match save(&tabs[active].path, &tabs[active].editor) {
                            Ok(message) => {
                                status.set(message);
                                tabs[active].dirty = false;
                            }
                            Err(message) => status.set(message),
                        }
                    }
                    continue;
                }

                //Ctrl + a: select all
                if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('a') {
                    tabs[active].editor.select_all();
                    continue;
                }

                // Ctrl+C / Ctrl+Insert copy. Headless/SSH sessions fall back to
                // OSC 52 plus an internal buffer automatically.
                let copy_shortcut = key.modifiers.contains(KeyModifiers::CONTROL)
                    && matches!(
                        key.code,
                        KeyCode::Char('c') | KeyCode::Char('C') | KeyCode::Insert
                    );
                if copy_shortcut {
                    if let Some(text) = tabs[active].editor.selected_text() {
                        clipboard.copy(&text);
                        status.set("[COPIED]");
                    }
                    continue;
                }

                // Ctrl+V / Shift+Insert paste. Uses the native clipboard when
                // available, then the internal buffer for headless sessions.
                let paste_shortcut = (key.modifiers.contains(KeyModifiers::CONTROL)
                    && matches!(key.code, KeyCode::Char('v') | KeyCode::Char('V')))
                    || (key.modifiers.contains(KeyModifiers::SHIFT) && key.code == KeyCode::Insert);
                if paste_shortcut {
                    match clipboard.paste() {
                        Some(text) => {
                            if tabs[active].editor.insert_str(&normalize_paste(&text)) {
                                tabs[active].dirty = true;
                            }
                        }
                        None => status.set("[PASTE][➤ No clipboard; use terminal paste]"),
                    }
                    continue;
                }

                // ctrl + z handler
                if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('z') {
                    if tabs[active].editor.undo() {
                        tabs[active].dirty = true;
                        status.set("[UNDO][➤ Change reverted]".to_string());
                    } else {
                        status.set("[UNDO][➤ Nothing to undo]".to_string());
                    }
                    continue;
                }

                // ctrl + r handler
                if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('r') {
                    if tabs[active].editor.redo() {
                        tabs[active].dirty = true;
                        status.set("[REDO][➤ Change re-applied]".to_string());
                    } else {
                        status.set("[REDO][➤ Nothing to redo]".to_string());
                    }
                    continue;
                }

                // dirty file marker..
                if tabs[active].editor.input(key) {
                    tabs[active].dirty = true;
                }
            }

            // paste past and line jump event holder
            Event::Paste(text) => {
                if let Some(active) = picker.as_mut() {
                    let filter = normalize_paste(&text).replace('\n', " ");
                    active.push_str(&filter);
                    continue;
                }
                if let Some(buf) = new_file_input.as_mut() {
                    let filter = normalize_paste(&text).replace('\n', " ");
                    if buf.len() + filter.len() < 256 {
                        buf.push_str(&filter);
                    }
                    continue;
                }
                if !confirm_quit
                    && !show_help
                    && jump_input.is_none()
                    && new_file_input.is_none()
                    && find.is_none()
                    && tabs[active].editor.insert_str(&normalize_paste(&text))
                {
                    tabs[active].dirty = true;
                }
            }

            // Mouse/cursor event handler
            Event::Mouse(mouse) => {
                if confirm_quit
                    || show_help
                    || jump_input.is_some()
                    || new_file_input.is_some()
                    || find.is_some()
                    || picker.is_some()
                {
                    continue;
                }
                let position = Position::new(mouse.column, mouse.row);
                match mouse.kind {
                    MouseEventKind::Down(MouseButton::Left) => {
                        if let Some(char_idx) = tabs[active].editor.char_at_position(position) {
                            tabs[active].editor.cancel_selection();
                            tabs[active].editor.move_cursor_to(char_idx);
                            tabs[active].editor.start_selection();
                        }
                    }
                    MouseEventKind::Drag(MouseButton::Left) => {
                        if let Some(char_idx) = tabs[active].editor.char_at_position(position) {
                            tabs[active].editor.extend_selection_to(char_idx);
                        }
                    }
                    MouseEventKind::Up(MouseButton::Left) => {}
                    // scrolling feature vertical
                    MouseEventKind::ScrollUp => tabs[active].editor.scroll_lines(-1),
                    MouseEventKind::ScrollDown => tabs[active].editor.scroll_lines(1),
                    // scrolling feature horizontal
                    MouseEventKind::ScrollLeft => tabs[active].editor.scroll_cols(-3),
                    MouseEventKind::ScrollRight => tabs[active].editor.scroll_cols(3),
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

// Create a new file inside the folder promix was satted from.
fn create_new_file(root: &Path, input: &str) -> Result<PathBuf, String> {
    let input = input.trim();
    if input.is_empty() {
        return Err("[NEW FILE][➤ Name Can't be empty]".to_string());
    }
    let requested = Path::new(input);
    let target = if requested.is_absolute() {
        requested.to_path_buf()
    } else {
        root.join(requested)
    };
    if target.is_dir() {
        return Err(format!("[NEW FILE][➤ {} is a directory]", target.display()));
    }
    if target.exists() {
        return Ok(target);
    }
    if let Some(parent) = target.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("[NEW FILE][➤ Can't create {}: {e}]", parent.display()))?;
        }
    }
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&target)
        .map_err(|e| format!("[NEW FILE][➤ Can't create {}: {e}]", target.display()))?;
    Ok(target)
}

// file save and error holder
fn save(path: &Option<PathBuf>, editor: &Editor) -> Result<String, String> {
    let Some(path) = path else {
        return Err("[USAGE][➤ promix <new/path of that file>".to_string());
    };

    let file = fs::File::create(path).map_err(|e| format!("[PROMIX][➤ Save Failed: {e}"))?;
    let mut writer = io::BufWriter::new(file);
    editor
        .rope()
        .write_to(&mut writer)
        .map_err(|e| format!("[PROMIX][➤ Save Failed: {e}"))?;
    writer
        .flush()
        .map_err(|e| format!("[PROMIX][➤ Save Failed: {e}"))?;
    Ok(format!("[PROMIX][➤ Saved {}", path.display()))
}

// ui and render holder area
fn render(
    frame: &mut Frame,
    tab: &mut Tab,
    tabs: &[(String, bool, bool)],
    status: &str,
    confirm_quit: bool,
    show_help: bool,
    jump_input: Option<&str>,
    new_file_input: Option<&str>,
    save_as: bool,
    find: Option<&FindState>,
    picker: Option<&Picker>,
) {
    // Tab strip is only shown once a second tab exists.
    let (tab_area, editor_area) = if tabs.len() > 1 {
        let [tab_area, editor_area] =
            Layout::vertical([Constraint::Length(1), Constraint::Min(1)]).areas(frame.area());
        (Some(tab_area), editor_area)
    } else {
        (None, frame.area())
    };
    let [editor_area, bar_area] =
        Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).areas(editor_area);

    if let Some(tab_area) = tab_area {
        let mut spans = Vec::new();
        for (title, is_active, is_dirty) in tabs {
            let marker = if *is_dirty { " 🌿 " } else { " " };
            let style = if *is_active {
                Style::default()
                    .fg(Color::Rgb(17, 17, 27))
                    .bg(Color::Rgb(137, 180, 250))
            } else {
                Style::default()
                    .fg(Color::Rgb(147, 153, 178))
                    .bg(Color::Rgb(30, 30, 46))
            };
            spans.push(Span::styled(format!(" {title}{marker}"), style));
            spans.push(Span::styled(
                "│",
                Style::default().fg(Color::Rgb(88, 91, 112)),
            ));
        }
        frame.render_widget(Paragraph::new(Line::from(spans)), tab_area);
    }

    // Rounded border for main window
    let editor_block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(Color::Rgb(88, 91, 112)));
    let editor_inner = editor_block.inner(editor_area);

    frame.render_widget(editor_block, editor_area);
    tab.editor.render(frame, editor_inner);

    // Quit confirmation window holder
    if confirm_quit {
        let bg = Color::Rgb(30, 30, 46);
        let fg = Color::Rgb(205, 214, 244);

        let key_style = Style::default().fg(Color::Rgb(243, 139, 168)).bg(bg);
        let text_style = Style::default().fg(fg).bg(bg);

        let dirty_tabs: Vec<(usize, &str)> = tabs
            .iter()
            .enumerate()
            .filter(|(_, (_, _, dirty))| *dirty)
            .map(|(index, (title, _, _))| (index, title.as_str()))
            .collect();

        let header = if dirty_tabs.len() == 1 {
            " [☔][UNSAVED] This tab is not saved:".to_string()
        } else {
            format!(" [☔][UNSAVED] {} tabs are not saved:", dirty_tabs.len())
        };
        let mut warning_lines = vec![Line::from(""), Line::from(Span::styled(header, key_style))];
        for (index, title) in dirty_tabs.iter().take(5) {
            warning_lines.push(Line::from(Span::styled(
                format!("   Tab {}: {title}", index + 1),
                text_style,
            )));
        }
        if dirty_tabs.len() > 5 {
            warning_lines.push(Line::from(Span::styled(
                format!("   … and {} more", dirty_tabs.len() - 5),
                text_style,
            )));
        }
        warning_lines.push(Line::from(""));
        warning_lines.push(Line::from(vec![
            Span::styled(" [y][➤ ", key_style),
            Span::styled("   Save all & quit ", text_style),
        ]));
        warning_lines.push(Line::from(vec![
            Span::styled(" [n][➤ ", key_style),
            Span::styled("   Quit without saving ", text_style),
        ]));
        warning_lines.push(Line::from(vec![
            Span::styled(" [ESC][➤ ", key_style),
            Span::styled(" Cancel  ", text_style),
        ]));

        let popup_height = (warning_lines.len() as u16 + 2).min(frame.area().height);
        let popup_area = centered_rect(40, popup_height, frame.area());
        frame.render_widget(Clear, popup_area);

        // warning window holder
        let warning = Paragraph::new(warning_lines)
            .block(
                Block::bordered()
                    .border_type(BorderType::Rounded)
                    .border_style(Style::default().fg(Color::Rgb(243, 139, 168)))
                    .title("][WARNING]["),
            )
            .style(Style::default().bg(bg));
        frame.render_widget(warning, popup_area);
    }

    // Status bar color properties
    let bg = Color::Rgb(30, 30, 46);
    let fg = Color::Rgb(205, 214, 244);
    let dim = Color::Rgb(147, 153, 178);
    let accent = Color::Rgb(137, 180, 250);
    let yellow = Color::Rgb(249, 226, 175);

    let (row, col) = tab.editor.cursor();
    let clock = current_clock_long();
    let cursor_text = format!("[LN ➤ {}][COL ➤ {}]", row + 1, col + 1);

    // right side of status bar bug fix
    let right_line = Line::from(vec![
        Span::styled(cursor_text, Style::default().fg(accent).bg(bg)),
        Span::styled(format!(" {clock} "), Style::default().fg(accent).bg(bg)),
    ]);

    let right_width = (right_line.width() as u16).min(bar_area.width);

    let [left_area, right_area] =
        Layout::horizontal([Constraint::Min(1), Constraint::Length(right_width)]).areas(bar_area);
    let mut left_spans = vec![Span::styled(
        " [PROMIX][☯] ",
        Style::default().fg(Color::Rgb(17, 17, 27)).bg(accent),
    )];

    if tab.dirty {
        left_spans.push(Span::styled(" 🌿", Style::default().fg(yellow).bg(bg)));
    }
    if tab.editor.select_mode() {
        left_spans.push(Span::styled(
            " [SELECT]",
            Style::default().fg(bg).bg(yellow),
        ));
    }

    if let Some(find) = find {
        let (arrow, value) = match find.field {
            FindField::Query => ("", ""),
            FindField::Replace => (" → ", find.replacement.as_str()),
        };
        let count = if find.query.is_empty() {
            String::new()
        } else if let Some(index) = find.index {
            format!(" [{}/{}]", index + 1, find.matches.len())
        } else {
            format!(" [{}×]", find.matches.len())
        };

        left_spans.push(Span::styled(
            format!(
                " [{}][➤ {}{arrow}{value}█]{count}",
                find.title(),
                find.query
            ),
            Style::default().fg(yellow).bg(bg),
        ));
    } else if let Some(input) = new_file_input {
        let label = if save_as { "SAVE AS" } else { "NEW FILE" };
        left_spans.push(Span::styled(
            format!(" [{label}][➤ {input}█]"),
            Style::default().fg(yellow).bg(bg),
        ));
    } else if let Some(input) = jump_input {
        left_spans.push(Span::styled(
            format!(" [JUMP TO][➤ (1-{}): {input}█", tab.editor.len_lines()),
            Style::default().fg(yellow).bg(bg),
        ));
    } else if !status.is_empty() {
        left_spans.push(Span::styled(
            format!(" {status} "),
            Style::default().fg(dim).bg(bg),
        ));
    } else {
        let filename = match tab.path.as_deref() {
            Some(path) => shorten_path(
                path,
                (left_area.width.saturating_sub(22) as usize).clamp(8, 20), //this is the path size helper
            ),
            None => "[No name!]".to_string(),
        };

        left_spans.push(Span::styled(
            format!(" [➤] {filename} "),
            Style::default().fg(dim).bg(bg),
        ));
    }

    // show help inner menu holder
    if show_help {
        let popup_area = centered_rect(52, 26, frame.area());
        frame.render_widget(Clear, popup_area);

        let key_style = Style::default().fg(accent).bg(bg);
        let text_style = Style::default().fg(fg).bg(bg);
        let help_lines = vec![
            Line::from(""),
            Line::from(vec![
                Span::styled(" [TAB][➤ ", key_style),
                Span::styled("       Find/replace field ", text_style),
            ]),
            Line::from(vec![
                Span::styled(" [Esc][➤ ", key_style),
                Span::styled("       Close help/cancel ", text_style),
            ]),
            Line::from(vec![
                Span::styled(" [y/n][➤ ", key_style),
                Span::styled("       Save all / Discard all on quit ", text_style),
            ]),
            Line::from(""),
            Line::from(vec![
                Span::styled(" [Ctrl + h][➤ ", key_style),
                Span::styled("  Open the help menu", text_style),
            ]),
            Line::from(vec![
                Span::styled(" [Ctrl + s][➤ ", key_style),
                Span::styled("  Save (asks name if unnamed) ", text_style),
            ]),
            Line::from(vec![
                Span::styled(" [Ctrl + q][➤ ", key_style),
                Span::styled("  Quit promix ", text_style),
            ]),
            Line::from(vec![
                Span::styled(" [Ctrl + a][➤ ", key_style),
                Span::styled("  Select all ", text_style),
            ]),
            Line::from(vec![
                Span::styled(" [Ctrl + j][➤ ", key_style),
                Span::styled("  Jump to line number ", text_style),
            ]),
            Line::from(vec![
                Span::styled(" [Ctrl + c][➤ ", key_style),
                Span::styled("  Copy selection (clipboard)", text_style),
            ]),
            Line::from(vec![
                Span::styled(" [Ctrl + v][➤ ", key_style),
                Span::styled("  Paste selection (clipboard)", text_style),
            ]),
            Line::from(vec![
                Span::styled(" [Ctrl + z][➤ ", key_style),
                Span::styled("  Undo changes", text_style),
            ]),
            Line::from(vec![
                Span::styled(" [Ctrl + r][➤ ", key_style),
                Span::styled("  Redo changes", text_style),
            ]),
            Line::from(vec![
                Span::styled(" [Ctrl + f][➤ ", key_style),
                Span::styled("  Find (any case) ", text_style),
            ]),
            Line::from(vec![
                Span::styled(" [Ctrl + g][➤ ", key_style),
                Span::styled("  Global replace ", text_style),
            ]),
            Line::from(vec![
                Span::styled(" [Ctrl + e][➤ ", key_style),
                Span::styled("  Toggle exact match ", text_style),
            ]),
            Line::from(vec![
                Span::styled(" [Ctrl + o][➤ ", key_style),
                Span::styled("  Open file in a new tab", text_style),
            ]),
            Line::from(vec![
                Span::styled(" [Ctrl + n][➤ ", key_style),
                Span::styled("  New file in a new tab", text_style),
            ]),
            Line::from(vec![
                Span::styled(" [Ctrl + p][➤ ", key_style),
                Span::styled("  Previous tab", text_style),
            ]),
            Line::from(vec![
                Span::styled(" [Ctrl + y][➤ ", key_style),
                Span::styled("  Next tab", text_style),
            ]),
            Line::from(vec![
                Span::styled(" [Ctrl + w][➤ ", key_style),
                Span::styled("  Close current tab", text_style),
            ]),
            Line::from(""),
            Line::from(vec![
                Span::styled(" [F8/Ctrl + Space][➤ ", key_style),
                Span::styled(" Select mode (TTY)", text_style),
            ]),
        ];

        // help window
        let help = Paragraph::new(help_lines)
            .block(
                Block::bordered()
                    .border_type(BorderType::Rounded)
                    .border_style(Style::default().fg(accent))
                    .title("][KEYBINDINGS]["),
            )
            .style(Style::default().bg(bg));
        frame.render_widget(help, popup_area);
    }

    frame.render_widget(
        Paragraph::new(Line::from(left_spans)).style(Style::default().bg(bg)),
        left_area,
    );

    frame.render_widget(
        Paragraph::new(right_line)
            .alignment(Alignment::Right)
            .style(Style::default().bg(bg)),
        right_area,
    );
    if let Some(picker) = picker {
        let area = frame.area();
        render_picker(frame, picker, area);
    }
}

fn render_picker(frame: &mut Frame, picker: &Picker, area: Rect) {
    let bg = Color::Rgb(30, 30, 46);
    let fg = Color::Rgb(205, 214, 244);
    let dim = Color::Rgb(147, 153, 178);
    let accent = Color::Rgb(137, 180, 250);
    let popup_area = centered_rect(100, 30, area);
    frame.render_widget(Clear, popup_area);

    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(accent))
        .title(format!(
            "][FIND FILE][ {}/{} ][",
            picker.matched(),
            picker.total
        ))
        .style(Style::default().bg(bg));
    let inner = block.inner(popup_area);
    frame.render_widget(block, popup_area);
    let [query_area, list_area, hint_area] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(1),
    ])
    .areas(inner);

    let query_line = Line::from(vec![
        Span::styled(" ➤ ", Style::default().fg(accent).bg(bg)),
        Span::styled(picker.query.clone(), Style::default().fg(fg).bg(bg)),
        Span::styled("█", Style::default().fg(accent).bg(bg)),
    ]);
    frame.render_widget(
        Paragraph::new(query_line).style(Style::default().bg(bg)),
        query_area,
    );
    let visible = list_area.height as usize;
    let matched = picker.matched() as usize;
    let offset = picker.visible_offset(visible).min(matched);
    let end = (offset + visible).min(matched);

    let snapshot = picker.nucleo.snapshot();
    let mut lines = Vec::new();
    for (row, item) in snapshot
        .matched_items(offset as u32..end as u32)
        .enumerate()
    {
        let index = offset + row;
        let (marker, style) = if index == picker.selected {
            (
                " ➤ ",
                Style::default().fg(Color::Rgb(17, 17, 27)).bg(accent),
            )
        } else {
            ("   ", Style::default().fg(fg).bg(bg))
        };
        lines.push(Line::from(Span::styled(
            format!("{marker}{}", item.data.display),
            style,
        )));
    }
    if lines.is_empty() {
        lines.push(Line::from(Span::styled(
            "  No matching files",
            Style::default().fg(dim).bg(bg),
        )));
    }
    frame.render_widget(
        Paragraph::new(lines).style(Style::default().bg(bg)),
        list_area,
    );
    let hint = Line::from(vec![
        Span::styled(" [↑/↓][➤ move] ", Style::default().fg(dim).bg(bg)),
        Span::styled(" [Enter][➤ open] ", Style::default().fg(dim).bg(bg)),
        Span::styled(" [Esc][➤ close]", Style::default().fg(dim).bg(bg)),
    ]);
    frame.render_widget(
        Paragraph::new(hint).style(Style::default().bg(bg)),
        hint_area,
    );
}

// center widow creator function
fn centered_rect(width: u16, height: u16, area: Rect) -> Rect {
    let width = width.min(area.width);
    let height = height.min(area.height);
    Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    }
}
