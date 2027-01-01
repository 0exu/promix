// Filesystem and input/output and path buffer is now getting integration...
use base64::Engine as _;
//Implementing the nucleo for file helper
use nucleo::pattern::{CaseMatching, Normalization};
use nucleo::{Config, Nucleo};
use std::ffi::OsString;
use std::fs;
use std::io;
use std::io::Write;
use std::ops::Range;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use time::OffsetDateTime;

mod app;
mod editor;
mod git;
mod gitdiff;
mod state;
mod storage;
mod workspace;

// main libraries for total engine
use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, KeyCode, KeyEvent, KeyEventKind, KeyModifiers,
    KeyboardEnhancementFlags, PopKeyboardEnhancementFlags, PushKeyboardEnhancementFlags,
};
#[cfg(not(windows))]
use ratatui::crossterm::event::{DisableBracketedPaste, EnableBracketedPaste};
use ratatui::crossterm::execute;
use ratatui::layout::{Constraint, Layout, Position, Rect};
//Ropy entering
use editor::Editor;
use storage::{FileStamp, LineEnding, TextEncoding};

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

fn format_session_time(secs: u64) -> String {
    let Ok(dt) = OffsetDateTime::from_unix_timestamp(secs as i64) else {
        return "unknown".to_string();
    };
    let offset = OffsetDateTime::now_local()
        .map(|now| now.offset())
        .unwrap_or_else(|_| dt.offset());
    let dt = dt.to_offset(offset);
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        dt.year(),
        u8::from(dt.month()),
        dt.day(),
        dt.hour(),
        dt.minute()
    )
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
        if let Some(deadline) = self.deadline
            && Instant::now() >= deadline
        {
            self.text.clear();
            self.deadline = None;
            return true;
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
struct TerminalFeatures {
    keyboard_enhanced: bool,
}

impl TerminalFeatures {
    fn enable() -> io::Result<Self> {
        // crossterm's Windows console backend never produces Event::Paste, so
        // enabling bracketed paste there only makes terminals inject pasted text
        // as a raw key stream; the input loop coalesces that stream instead.
        #[cfg(not(windows))]
        execute!(io::stdout(), EnableBracketedPaste, EnableMouseCapture)?;
        #[cfg(windows)]
        execute!(io::stdout(), EnableMouseCapture)?;
        // Ask Kitty-compatible terminals to distinguish Ctrl+\, Ctrl+Shift+\, and Ctrl+Shift+O.
        let keyboard_enhanced = execute!(
            io::stdout(),
            PushKeyboardEnhancementFlags(KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES)
        )
        .is_ok();
        Ok(Self { keyboard_enhanced })
    }
}

impl Drop for TerminalFeatures {
    fn drop(&mut self) {
        if self.keyboard_enhanced {
            let _ = execute!(io::stdout(), PopKeyboardEnhancementFlags);
        }
        #[cfg(not(windows))]
        let _ = execute!(io::stdout(), DisableBracketedPaste, DisableMouseCapture);
        #[cfg(windows)]
        let _ = execute!(io::stdout(), DisableMouseCapture);
    }
}

// Recursive binary split tree for vertical + horizontal split
#[derive(Clone, Copy, PartialEq, Eq)]
enum SplitAxis {
    Vertical,   // Left | Right
    Horizontal, // Top / Bottom
}

#[derive(Clone, Copy)]
struct Pane {
    id: usize,
    tab: usize,
    rect: Rect,
    last_scroll: Option<(usize, usize)>,
}

enum SplitNode {
    Leaf(Pane),
    Split {
        axis: SplitAxis,
        first: Box<SplitNode>,
        second: Box<SplitNode>,
    },
}

impl SplitNode {
    fn first_leaf_id(&self) -> usize {
        match self {
            SplitNode::Leaf(p) => p.id,
            SplitNode::Split { first, .. } => first.first_leaf_id(),
        }
    }

    fn find_pane(&self, id: usize) -> Option<&Pane> {
        match self {
            SplitNode::Leaf(p) => (p.id == id).then_some(p),
            SplitNode::Split { first, second, .. } => {
                first.find_pane(id).or_else(|| second.find_pane(id))
            }
        }
    }

    fn find_pane_mut(&mut self, id: usize) -> Option<&mut Pane> {
        match self {
            SplitNode::Leaf(p) => (p.id == id).then_some(p),
            SplitNode::Split { first, second, .. } => {
                first.find_pane_mut(id).or_else(|| second.find_pane_mut(id))
            }
        }
    }

    fn collect_panes(&self, out: &mut Vec<Pane>) {
        match self {
            SplitNode::Leaf(p) => out.push(*p),
            SplitNode::Split { first, second, .. } => {
                first.collect_panes(out);
                second.collect_panes(out);
            }
        }
    }

    fn assign_rects(&mut self, area: Rect) {
        match self {
            SplitNode::Leaf(p) => p.rect = area,
            SplitNode::Split {
                axis,
                first,
                second,
            } => {
                let [a, b] = match axis {
                    SplitAxis::Vertical => {
                        Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)])
                            .areas(area)
                    }
                    SplitAxis::Horizontal => {
                        Layout::vertical([Constraint::Percentage(50), Constraint::Percentage(50)])
                            .areas(area)
                    }
                };
                first.assign_rects(a);
                second.assign_rects(b);
            }
        }
    }

    fn split_leaf(&mut self, target_id: usize, axis: SplitAxis, new_pane: Pane) -> bool {
        match self {
            SplitNode::Leaf(p) if p.id == target_id => {
                let current = *p;
                *self = SplitNode::Split {
                    axis,
                    first: Box::new(SplitNode::Leaf(current)),
                    second: Box::new(SplitNode::Leaf(new_pane)),
                };
                true
            }
            SplitNode::Leaf(_) => false,
            SplitNode::Split { first, second, .. } => {
                first.split_leaf(target_id, axis, new_pane)
                    || second.split_leaf(target_id, axis, new_pane)
            }
        }
    }

    fn remove_leaf(self, target_id: usize) -> (Option<SplitNode>, Option<usize>, bool) {
        match self {
            SplitNode::Leaf(p) if p.id == target_id => (None, None, true),
            SplitNode::Leaf(p) => (Some(SplitNode::Leaf(p)), None, false),
            SplitNode::Split {
                axis,
                first,
                second,
            } => {
                let (new_first, focus1, removed1) = first.remove_leaf(target_id);
                if removed1 {
                    return match new_first {
                        Some(f) => (
                            Some(SplitNode::Split {
                                axis,
                                first: Box::new(f),
                                second,
                            }),
                            focus1,
                            true,
                        ),
                        None => {
                            let next_id = second.first_leaf_id();
                            (Some(*second), Some(next_id), true)
                        }
                    };
                }
                let (new_second, focus2, removed2) = second.remove_leaf(target_id);
                if removed2 {
                    return match new_second {
                        Some(s) => (
                            Some(SplitNode::Split {
                                axis,
                                first: Box::new(match new_first {
                                    Some(f) => f,
                                    None => {
                                        let next_id = s.first_leaf_id();
                                        return (Some(s), Some(next_id), true);
                                    }
                                }),
                                second: Box::new(s),
                            }),
                            focus2,
                            true,
                        ),
                        None => match new_first {
                            Some(f) => {
                                let next_id = f.first_leaf_id();
                                (Some(f), Some(next_id), true)
                            }
                            None => (None, None, true),
                        },
                    };
                }
                match (new_first, new_second) {
                    (Some(f), Some(s)) => (
                        Some(SplitNode::Split {
                            axis,
                            first: Box::new(f),
                            second: Box::new(s),
                        }),
                        None,
                        false,
                    ),
                    _ => (None, None, false),
                }
            }
        }
    }

    fn after_tab_removed(&mut self, removed: usize, new_len: usize) {
        match self {
            SplitNode::Leaf(p) => {
                if p.tab == removed {
                    p.tab = removed.min(new_len.saturating_sub(1));
                } else if p.tab > removed {
                    p.tab -= 1;
                }
            }
            SplitNode::Split { first, second, .. } => {
                first.after_tab_removed(removed, new_len);
                second.after_tab_removed(removed, new_len);
            }
        }
    }
}

struct PaneLayout {
    root: SplitNode,
    active_id: usize,
    next_id: usize,
}

impl PaneLayout {
    fn new() -> Self {
        Self {
            root: SplitNode::Leaf(Pane {
                id: 0,
                tab: 0,
                rect: Rect::default(),
                last_scroll: None,
            }),
            active_id: 0,
            next_id: 1,
        }
    }

    fn pane_count(&self) -> usize {
        let mut all = Vec::new();
        self.root.collect_panes(&mut all);
        all.len()
    }

    fn is_split(&self) -> bool {
        matches!(self.root, SplitNode::Split { .. })
    }

    fn active_pane(&self) -> Option<&Pane> {
        self.root.find_pane(self.active_id)
    }

    fn active_tab(&self) -> usize {
        self.root
            .find_pane(self.active_id)
            .map(|p| p.tab)
            .unwrap_or(0)
    }

    fn active_position(&self) -> usize {
        let mut all = Vec::new();
        self.root.collect_panes(&mut all);
        all.iter().position(|p| p.id == self.active_id).unwrap_or(0)
    }

    fn set_active_tab(&mut self, tab_idx: usize) {
        if let Some(p) = self.root.find_pane_mut(self.active_id) {
            p.tab = tab_idx;
        }
    }

    fn split_active(&mut self, axis: SplitAxis, total_tabs: usize) -> &'static str {
        let current_tab = self.active_tab();
        let next_tab = if total_tabs > 1 {
            (current_tab + 1) % total_tabs
        } else {
            current_tab
        };
        let new_id = self.next_id;
        self.next_id += 1;
        let new_pane = Pane {
            id: new_id,
            tab: next_tab,
            rect: Rect::default(),
            last_scroll: None,
        };
        if self.root.split_leaf(self.active_id, axis, new_pane) {
            self.active_id = new_id;
        }
        match axis {
            SplitAxis::Vertical => "[SPLIT][➤ Vertical split (Alt+Arrows move, Alt+W close)]",
            SplitAxis::Horizontal => "[SPLIT][➤ Horizontal split (Alt+Arrows move, Alt+W close)]",
        }
    }

    fn close_active_pane(&mut self) -> bool {
        if !self.is_split() {
            return false;
        }
        let dummy = SplitNode::Leaf(Pane {
            id: 0,
            tab: 0,
            rect: Rect::default(),
            last_scroll: None,
        });
        let old_root = std::mem::replace(&mut self.root, dummy);
        let (new_root, next_focus, _) = old_root.remove_leaf(self.active_id);
        if let Some(root) = new_root {
            self.root = root;
            if let Some(id) = next_focus {
                self.active_id = id;
            }
            true
        } else {
            false
        }
    }

    fn move_focus_by_key(&mut self, code: KeyCode) -> bool {
        let mut all = Vec::new();
        self.root.collect_panes(&mut all);
        if all.len() <= 1 {
            return false;
        }
        let Some(cur) = all.iter().find(|p| p.id == self.active_id).copied() else {
            return false;
        };
        let cx = cur.rect.x as i32 + (cur.rect.width as i32) / 2;
        let cy = cur.rect.y as i32 + (cur.rect.height as i32) / 2;

        let mut best: Option<(i32, usize)> = None;
        for cand in all {
            if cand.id == cur.id {
                continue;
            }
            let x = cand.rect.x as i32 + (cand.rect.width as i32) / 2;
            let y = cand.rect.y as i32 + (cand.rect.height as i32) / 2;
            let dx = x - cx;
            let dy = y - cy;
            let valid = match code {
                KeyCode::Left => dx < 0 && cand.rect.x < cur.rect.x,
                KeyCode::Right => {
                    dx > 0 && cand.rect.x >= cur.rect.x + cur.rect.width.saturating_sub(1)
                }
                KeyCode::Up => dy < 0 && cand.rect.y < cur.rect.y,
                KeyCode::Down => {
                    dy > 0 && cand.rect.y >= cur.rect.y + cur.rect.height.saturating_sub(1)
                }
                _ => false,
            };
            if !valid {
                continue;
            }
            // Prefer panes along the requested axis with smaller perpendicular offset.
            let score = match code {
                KeyCode::Left | KeyCode::Right => dx.abs() * 2 + dy.abs() * 3,
                KeyCode::Up | KeyCode::Down => dy.abs() * 2 + dx.abs() * 3,
                _ => i32::MAX,
            };
            if best.is_none_or(|(best_score, _)| score < best_score) {
                best = Some((score, cand.id));
            }
        }
        if let Some((_, target_id)) = best {
            self.active_id = target_id;
            return true;
        }
        false
    }

    fn focus_at_position(&mut self, pos: Position) -> Option<usize> {
        let mut all = Vec::new();
        self.root.collect_panes(&mut all);
        for (idx, p) in all.iter().enumerate() {
            if p.rect.contains(pos) && p.id != self.active_id {
                self.active_id = p.id;
                return Some(idx);
            }
        }
        None
    }

    fn after_tab_removed(&mut self, removed: usize, new_len: usize) {
        self.root.after_tab_removed(removed, new_len);
    }
}

// Implementing the main logic for nucleo and the fzf like structure
struct PickerItem {
    path: PathBuf,
    display: String,
}

#[derive(Clone)]
struct FolderEntry {
    path: PathBuf,
    label: String,
}

struct FolderBrowser {
    base_dir: PathBuf,
    query: String,
    entries: Vec<FolderEntry>,
    selected: usize,
    show_hidden: bool,
}

fn user_home_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        if let Some(profile) = std::env::var_os("USERPROFILE") {
            let p = PathBuf::from(profile);
            if p.is_dir() {
                return Some(p);
            }
        }
        if let (Some(drive), Some(path)) =
            (std::env::var_os("HOMEDRIVE"), std::env::var_os("HOMEPATH"))
        {
            let mut combined = drive;
            combined.push(path);
            let p = PathBuf::from(combined);
            if p.is_dir() {
                return Some(p);
            }
        }
    }
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
}

fn is_path_sep(c: char) -> bool {
    c == '/' || c == '\\'
}

fn format_dir_with_sep(dir: &Path) -> String {
    let mut s = dir.display().to_string();
    let sep = std::path::MAIN_SEPARATOR;
    if !s.ends_with('/') && !s.ends_with('\\') {
        s.push(sep);
    }
    s
}

/// Resolve a typed folder query into `(directory_to_list, name_filter)`.
/// Supports `~`, `~/`, `~\`, absolute paths (including Windows drives like `C:\`),
/// and relative paths (`../`, `src/`).
fn parse_folder_query(query: &str, fallback_dir: &Path) -> (PathBuf, String) {
    let trimmed = query;
    if trimmed.is_empty() {
        return (fallback_dir.to_path_buf(), String::new());
    }

    // Expand leading `~`, `~/`, or `~\` cross-platform.
    let expanded = if trimmed == "~" {
        if let Some(home) = user_home_dir() {
            return (home, String::new());
        }
        trimmed.to_string()
    } else if let Some(rest) = trimmed
        .strip_prefix("~/")
        .or_else(|| trimmed.strip_prefix("~\\"))
    {
        if let Some(home) = user_home_dir() {
            let mut base = format_dir_with_sep(&home);
            base.push_str(rest);
            base
        } else {
            trimmed.to_string()
        }
    } else {
        trimmed.to_string()
    };

    if let Some(pos) = expanded.rfind(is_path_sep) {
        let dir_part = &expanded[..=pos];
        let filter_part = &expanded[pos + 1..];
        let candidate = PathBuf::from(dir_part);
        let dir = if candidate.is_absolute() {
            candidate
        } else {
            fallback_dir.join(candidate)
        };
        let resolved = fs::canonicalize(&dir).unwrap_or(dir);
        return (resolved, filter_part.to_string());
    }

    // Handle bare Windows drive letter like `C:`
    #[cfg(windows)]
    if expanded.len() == 2
        && expanded.as_bytes()[1] == b':'
        && expanded.as_bytes()[0].is_ascii_alphabetic()
    {
        return (PathBuf::from(format!("{expanded}\\")), String::new());
    }

    // If the user typed a relative name with no separator yet, filter inside fallback_dir.
    (fallback_dir.to_path_buf(), expanded)
}

fn list_subfolders(dir: &Path, filter: &str, include_hidden: bool) -> Vec<FolderEntry> {
    let show_hidden = include_hidden
        || filter.starts_with('.')
        || dir
            .file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with('.'));
    let filter_lower = filter.to_lowercase();

    let Ok(read_dir) = fs::read_dir(dir) else {
        return Vec::new();
    };

    let mut out = Vec::new();
    // Only show `..` while browsing a directory. During a filter query it is
    // not a match and must not steal the first selection/Enter key.
    if filter.is_empty()
        && let Some(parent) = dir.parent()
    {
        out.push(FolderEntry {
            path: parent.to_path_buf(),
            label: "..".to_string(),
        });
    }

    let mut children = Vec::new();
    for entry in read_dir.flatten() {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if !ft.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if !show_hidden && name.starts_with('.') {
            continue;
        }
        if !filter_lower.is_empty() && !name.to_lowercase().contains(&filter_lower) {
            continue;
        }
        children.push(FolderEntry {
            path: entry.path(),
            label: format!("{name}{}", std::path::MAIN_SEPARATOR),
        });
    }

    children.sort_by_key(|a| a.label.to_lowercase());
    out.extend(children);
    out
}

impl FolderBrowser {
    fn new(start_dir: &Path) -> Self {
        let base_dir = fs::canonicalize(start_dir).unwrap_or_else(|_| start_dir.to_path_buf());
        let mut browser = Self {
            base_dir,
            query: String::new(),
            entries: Vec::new(),
            selected: 0,
            show_hidden: false,
        };
        browser.refresh();
        browser
    }

    fn current_dir(&self) -> PathBuf {
        let (dir, _) = parse_folder_query(&self.query, &self.base_dir);
        dir
    }

    fn refresh(&mut self) {
        let (dir, filter) = parse_folder_query(&self.query, &self.base_dir);
        self.entries = list_subfolders(&dir, &filter, self.show_hidden);
        if self.selected >= self.entries.len() {
            self.selected = self.entries.len().saturating_sub(1);
        }
    }

    fn toggle_hidden(&mut self) {
        self.show_hidden = !self.show_hidden;
        self.selected = 0;
        self.refresh();
    }

    fn push_str(&mut self, text: &str) {
        self.query.push_str(text);
        self.selected = 0;
        self.refresh();
    }

    fn pop_char(&mut self) {
        self.query.pop();
        self.selected = 0;
        self.refresh();
    }

    fn clear_query(&mut self) {
        self.query.clear();
        self.selected = 0;
        self.refresh();
    }

    fn move_selection(&mut self, delta: isize) {
        if self.entries.is_empty() {
            return;
        }
        let max = self.entries.len() as isize - 1;
        self.selected = (self.selected as isize + delta).clamp(0, max) as usize;
    }

    fn select_first(&mut self) {
        self.selected = 0;
    }

    fn select_last(&mut self) {
        self.selected = self.entries.len().saturating_sub(1);
    }

    fn step_into(&mut self, dir: PathBuf) {
        let resolved = fs::canonicalize(&dir).unwrap_or(dir);
        self.base_dir = resolved.clone();
        self.query = format_dir_with_sep(&resolved);
        self.selected = 0;
        self.refresh();
    }

    fn go_up(&mut self) {
        let cur = self.current_dir();
        if let Some(parent) = cur.parent() {
            self.step_into(parent.to_path_buf());
        }
    }

    fn selected_entry(&self) -> Option<&FolderEntry> {
        self.entries.get(self.selected)
    }

    fn visible_offset(&self, visible: usize) -> usize {
        if visible == 0 {
            return 0;
        }
        self.selected.saturating_sub(visible / 2)
    }
}

enum PickerMode {
    Files,
    Folders(FolderBrowser),
}

struct Picker {
    nucleo: Nucleo<PickerItem>,
    query: String,
    selected: usize,
    total: usize,
    running: bool,
    mode: PickerMode,
    root: PathBuf,
    show_hidden: bool,
    file_scan_hidden: bool,
    respect_gitignore: bool,
    scanning: bool,
    truncated: bool,
    scan: Option<workspace::ScanHandle>,
}

impl Picker {
    fn new_with_options(root: &Path, show_hidden: bool, respect_gitignore: bool) -> Self {
        let mut picker = Self {
            nucleo: Nucleo::new(Config::DEFAULT, Arc::new(|| {}), None, 1),
            query: String::new(),
            selected: 0,
            total: 0,
            running: true,
            mode: PickerMode::Files,
            root: root.to_path_buf(),
            show_hidden,
            file_scan_hidden: show_hidden,
            respect_gitignore,
            scanning: true,
            truncated: false,
            scan: Some(workspace::spawn_scan(
                root.to_path_buf(),
                show_hidden,
                respect_gitignore,
            )),
        };
        picker.tick();
        picker
    }

    fn is_folder_mode(&self) -> bool {
        matches!(self.mode, PickerMode::Folders(_))
    }

    fn toggle_mode(&mut self, current_root: &Path) {
        if self.is_folder_mode() {
            let hidden = match &self.mode {
                PickerMode::Folders(fb) => fb.show_hidden,
                PickerMode::Files => self.show_hidden,
            };
            self.mode = PickerMode::Files;
            self.show_hidden = hidden;
            // Hidden toggled while browsing folders must be applied to the
            // file scan when returning; otherwise results keep the old filter.
            if hidden != self.file_scan_hidden {
                self.restart_scan();
            }
        } else {
            let mut fb = FolderBrowser::new(current_root);
            fb.show_hidden = self.show_hidden;
            fb.refresh();
            self.mode = PickerMode::Folders(fb);
        }
    }

    fn restart_scan(&mut self) {
        self.nucleo = Nucleo::new(Config::DEFAULT, Arc::new(|| {}), None, 1);
        self.selected = 0;
        self.total = 0;
        self.scanning = true;
        self.truncated = false;
        self.running = true;
        self.file_scan_hidden = self.show_hidden;
        self.scan = Some(workspace::spawn_scan(
            self.root.clone(),
            self.show_hidden,
            self.respect_gitignore,
        ));
        if !self.query.is_empty() {
            self.reparse(false);
        }
        self.tick();
    }

    fn reparse(&mut self, reset_selection: bool) {
        self.nucleo.pattern.reparse(
            0,
            &self.query,
            CaseMatching::Smart,
            Normalization::Smart,
            false,
        );
        if reset_selection {
            self.selected = 0;
        }
    }

    fn poll_scan(&mut self) -> bool {
        let mut batches: Vec<Vec<PathBuf>> = Vec::new();
        let mut done = false;
        let mut done_truncated = false;
        let mut disconnected = false;
        if let Some(scan) = self.scan.as_ref() {
            loop {
                match scan.rx.try_recv() {
                    Ok(workspace::ScanMessage::Batch(batch)) => batches.push(batch),
                    Ok(workspace::ScanMessage::Done { truncated, .. }) => {
                        done_truncated |= truncated;
                        done = true;
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                }
            }
        }
        if batches.is_empty() && !done && !disconnected {
            return false;
        }
        if done_truncated {
            self.truncated = true;
        }
        if done || disconnected {
            self.scan = None;
            self.scanning = false;
        }
        let root = self.root.clone();
        let mut pushed = false;
        let injector = self.nucleo.injector();
        for batch in batches {
            for path in batch {
                self.total += 1;
                let display = path
                    .strip_prefix(&root)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .into_owned();
                injector.push(PickerItem { path, display }, |item, columns| {
                    columns[0] = item.display.as_str().into();
                });
                pushed = true;
            }
        }
        if pushed && !self.query.is_empty() {
            self.reparse(false);
        }
        true
    }

    fn tick(&mut self) -> bool {
        let mut changed = self.poll_scan();
        if self.is_folder_mode() {
            return changed;
        }
        let status = self.nucleo.tick(10);
        changed |= status.changed;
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
        self.running = status.running || self.scanning;
        changed
    }

    fn matched(&self) -> u32 {
        self.nucleo.snapshot().matched_item_count()
    }

    fn refresh(&mut self) {
        self.reparse(true);
        self.tick();
    }

    fn push_str(&mut self, text: &str) {
        match &mut self.mode {
            PickerMode::Files => {
                self.query.push_str(text);
                self.refresh();
            }
            PickerMode::Folders(fb) => fb.push_str(text),
        }
    }

    fn pop_char(&mut self) {
        match &mut self.mode {
            PickerMode::Files => {
                self.query.pop();
                self.refresh();
            }
            PickerMode::Folders(fb) => fb.pop_char(),
        }
    }

    fn clear_query(&mut self) {
        match &mut self.mode {
            PickerMode::Files => {
                self.query.clear();
                self.refresh();
            }
            PickerMode::Folders(fb) => fb.clear_query(),
        }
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
    SelectRoot(PathBuf),
}

fn is_folder_toggle_key(key: KeyEvent) -> bool {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    //let shift = key.modifiers.contains(KeyModifiers::SHIFT);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    // Primary:  For terminals that steal Ctrl+Shift+O: Ctrl+D or Alt+O.
    (ctrl && matches!(key.code, KeyCode::Char('d') | KeyCode::Char('D')))
        || (alt && matches!(key.code, KeyCode::Char('o') | KeyCode::Char('O')))
}

fn is_vertical_split_key(key: KeyEvent) -> bool {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let shift = key.modifiers.contains(KeyModifiers::SHIFT);
    // Legacy terminals send 0x1C for Ctrl+\, which crossterm maps to Ctrl+4.
    ctrl && !shift && matches!(key.code, KeyCode::Char('\\') | KeyCode::Char('4'))
}

fn is_horizontal_split_key(key: KeyEvent) -> bool {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let shift = key.modifiers.contains(KeyModifiers::SHIFT);
    ctrl && (key.code == KeyCode::Char('|') || (shift && key.code == KeyCode::Char('\\')))
}

fn handle_picker_key(picker: &mut Picker, key: KeyEvent, current_root: &Path) -> PickerAction {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);

    if is_folder_toggle_key(key) {
        picker.toggle_mode(current_root);
        return PickerAction::Stay;
    }

    if alt && matches!(key.code, KeyCode::Char('h') | KeyCode::Char('H')) {
        if picker.is_folder_mode() {
            let hidden = if let PickerMode::Folders(fb) = &mut picker.mode {
                fb.toggle_hidden();
                Some(fb.show_hidden)
            } else {
                None
            };
            if let Some(hidden) = hidden {
                picker.show_hidden = hidden;
            }
        } else {
            picker.show_hidden = !picker.show_hidden;
            picker.restart_scan();
        }
        return PickerAction::Stay;
    }
    if alt
        && !picker.is_folder_mode()
        && matches!(key.code, KeyCode::Char('i') | KeyCode::Char('I'))
    {
        picker.respect_gitignore = !picker.respect_gitignore;
        picker.restart_scan();
        return PickerAction::Stay;
    }

    if let PickerMode::Folders(fb) = &mut picker.mode {
        return match key.code {
            KeyCode::Esc => PickerAction::Close,
            KeyCode::Char(c) if ctrl && c.eq_ignore_ascii_case(&'o') => PickerAction::Close,
            KeyCode::Char(c) if ctrl && c.eq_ignore_ascii_case(&'u') => {
                fb.clear_query();
                PickerAction::Stay
            }
            KeyCode::Up => {
                fb.move_selection(-1);
                PickerAction::Stay
            }
            KeyCode::Down => {
                fb.move_selection(1);
                PickerAction::Stay
            }
            KeyCode::Char(c) if ctrl && c.eq_ignore_ascii_case(&'p') => {
                fb.move_selection(-1);
                PickerAction::Stay
            }
            KeyCode::Char(c) if ctrl && c.eq_ignore_ascii_case(&'n') => {
                fb.move_selection(1);
                PickerAction::Stay
            }
            KeyCode::PageUp => {
                fb.move_selection(-10);
                PickerAction::Stay
            }
            KeyCode::PageDown => {
                fb.move_selection(10);
                PickerAction::Stay
            }
            KeyCode::Home => {
                fb.select_first();
                PickerAction::Stay
            }
            KeyCode::End => {
                fb.select_last();
                PickerAction::Stay
            }
            KeyCode::Right | KeyCode::Tab => {
                if let Some(entry) = fb.selected_entry().cloned() {
                    fb.step_into(entry.path);
                }
                PickerAction::Stay
            }
            KeyCode::Left => {
                fb.go_up();
                PickerAction::Stay
            }
            KeyCode::Enter => {
                if let Some(entry) = fb.selected_entry().cloned() {
                    // Enter always selects the highlighted folder, including
                    // `..` (the parent folder). Use ←, →, or Tab to browse up.
                    PickerAction::SelectRoot(entry.path)
                } else {
                    let cur = fb.current_dir();
                    if cur.is_dir() {
                        PickerAction::SelectRoot(cur)
                    } else {
                        PickerAction::Stay
                    }
                }
            }
            KeyCode::Backspace => {
                fb.pop_char();
                PickerAction::Stay
            }
            KeyCode::Char(c) if !ctrl && !alt => {
                fb.push_str(&c.to_string());
                PickerAction::Stay
            }
            _ => PickerAction::Stay,
        };
    }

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
        KeyCode::Char(c) if ctrl && c.eq_ignore_ascii_case(&'o') => PickerAction::Close,
        KeyCode::Char(c) if ctrl && c.eq_ignore_ascii_case(&'u') => {
            picker.clear_query();
            PickerAction::Stay
        }
        KeyCode::Char(c) if ctrl && c.eq_ignore_ascii_case(&'n') => {
            picker.move_selection(1);
            PickerAction::Stay
        }
        KeyCode::Char(c) if ctrl && c.eq_ignore_ascii_case(&'p') => {
            picker.move_selection(-1);
            PickerAction::Stay
        }
        KeyCode::Char(c) if !ctrl && !alt => {
            picker.push_str(&c.to_string());
            PickerAction::Stay
        }
        _ => PickerAction::Stay,
    }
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

fn configure_editor_for_path(editor: &mut Editor, path: &Path) {
    let auto = auto_features_for(path);
    editor.set_auto_pairs(auto);
    editor.set_auto_indent(auto);
    editor.set_syntax(path);
}

fn is_file_read_only(path: &Path) -> bool {
    fs::metadata(path)
        .map(|m| m.permissions().readonly())
        .unwrap_or(false)
}

fn load_tab(path: &Path) -> Result<Tab, String> {
    // Resolve symlinks once when opening; saving must never follow a path that
    // was later swapped for a symlink.
    let resolved = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let loaded = storage::load(&resolved)
        .map_err(|e| format!("[CAN'T OPEN][➤ {}: {e}]", status_path(path)))?;
    let mut editor = Editor::new(&loaded.text);
    configure_editor_for_path(&mut editor, &resolved);
    editor.set_read_only(is_file_read_only(&resolved));
    Ok(Tab {
        editor,
        path: Some(resolved.clone()),
        dirty: false,
        encoding: loaded.encoding,
        line_ending: loaded.line_ending,
        disk_stamp: storage::file_stamp(&resolved),
        new_file: false,
    })
}

fn empty_tab(path: Option<PathBuf>, new_file: bool) -> Tab {
    let mut editor = Editor::new("");
    if let Some(ref p) = path {
        configure_editor_for_path(&mut editor, p);
    }
    Tab {
        editor,
        path,
        dirty: false,
        encoding: TextEncoding::Utf8,
        line_ending: LineEnding::Lf,
        disk_stamp: None,
        new_file,
    }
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

/// Compact path used inside single-line status messages so the important
/// suffix (error reason, save state, etc.) stays visible on narrow terminals.
fn status_path(path: &Path) -> String {
    shorten_path(path, 24)
}

struct Tab {
    editor: Editor,
    path: Option<PathBuf>,
    dirty: bool,
    encoding: TextEncoding,
    line_ending: LineEnding,
    disk_stamp: Option<FileStamp>,
    new_file: bool,
}

impl Tab {
    fn title(&self) -> String {
        self.path
            .as_ref()
            .and_then(|path| path.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "[No name]".to_string())
    }

    fn save(&mut self, options: storage::SaveOptions) -> Result<String, String> {
        if self.editor.is_read_only() {
            return Err("[READ ONLY][➤ Disable read-only before saving]".to_string());
        }
        let Some(path) = self.path.clone() else {
            return Err("[USAGE][➤ promix <new/path of that file>".to_string());
        };
        if self.disk_changed() {
            return Err(format!(
                "[DISK][➤ {} changed on disk (reload or keep local first)]",
                status_path(&path)
            ));
        }
        let mut opts = options;
        if self.new_file {
            opts.create_parents = true;
        }
        let stamp = storage::save(
            &path,
            &self.editor.text(),
            self.encoding,
            self.line_ending,
            opts,
        )
        .map_err(|e| format!("[PROMIX][➤ Save Failed: {e}]"))?;
        self.disk_stamp = Some(stamp);
        self.new_file = false;
        self.dirty = false;
        Ok(format!("[PROMIX][➤ Saved {}]", status_path(&path)))
    }

    fn reload(&mut self) -> Result<String, String> {
        let Some(path) = self.path.clone() else {
            return Err("[RELOAD][➤ Tab has no file]".to_string());
        };
        let loaded = storage::load(&path)
            .map_err(|e| format!("[CAN'T OPEN][➤ {}: {e}", status_path(&path)))?;
        let cursor = self.editor.cursor_index();
        let mut editor = Editor::new(&loaded.text);
        configure_editor_for_path(&mut editor, &path);
        editor.set_read_only(is_file_read_only(&path));
        editor.set_cursor_index(cursor);
        self.editor = editor;
        self.encoding = loaded.encoding;
        self.line_ending = loaded.line_ending;
        self.disk_stamp = storage::file_stamp(&path);
        self.dirty = false;
        self.new_file = false;
        Ok(format!("[RELOADED][➤ {}]", status_path(&path)))
    }

    fn disk_changed(&self) -> bool {
        let Some(path) = self.path.as_ref() else {
            return false;
        };
        let current = storage::file_stamp(path);
        match (&self.disk_stamp, current) {
            (Some(old), Some(new)) => old != &new,
            (Some(_), None) => true,
            (None, Some(_)) => true,
            (None, None) => false,
        }
    }
}

fn tab_index_for_path(tabs: &[Tab], path: &Path) -> Option<usize> {
    tabs.iter().position(|tab| {
        tab.path
            .as_deref()
            .is_some_and(|open| same_file(open, path))
    })
}

/// Finds a different tab that already has `path` open, so Save As cannot
/// overwrite the file backing another tab without the user closing it first.
fn other_tab_index_for_path(tabs: &[Tab], tab_index: usize, path: &Path) -> Option<usize> {
    tabs.iter().enumerate().find_map(|(index, tab)| {
        (index != tab_index
            && tab
                .path
                .as_deref()
                .is_some_and(|open| same_file(open, path)))
        .then_some(index)
    })
}

/// Opens a file in the active tab if it is still the empty startup buffer,
/// otherwise opens it in a new tab. Failed loads never bind the path.
fn open_path_in_tabs(
    tabs: &mut Vec<Tab>,
    active: &mut usize,
    path: PathBuf,
) -> Result<String, String> {
    if let Some(index) = tab_index_for_path(tabs, &path) {
        *active = index;
        return Ok(format!("[TAB][➤ {}]", status_path(&path)));
    }

    let loaded = load_tab(&path)?;
    let message = format!("[OPENED][➤ {}", status_path(&path));
    if tabs[*active].path.is_none() && !tabs[*active].dirty {
        tabs[*active] = loaded;
        return Ok(message);
    }
    tabs.push(loaded);
    *active = tabs.len() - 1;
    Ok(message)
}

/// Saves every dirty named tab. Returns the indices of dirty tabs that have
/// no file name yet.
fn save_dirty_named_tabs(
    tabs: &mut [Tab],
    options: storage::SaveOptions,
) -> Result<Vec<usize>, String> {
    for tab in tabs.iter() {
        if tab.dirty && tab.path.is_some() && tab.disk_changed() {
            let path = tab.path.as_deref().expect("path checked above");
            return Err(format!(
                "[DISK][➤ {} changed on disk (reload or keep local first)]",
                status_path(path)
            ));
        }
    }
    let mut unnamed = Vec::new();
    for (index, tab) in tabs.iter_mut().enumerate() {
        if !tab.dirty {
            continue;
        }
        if tab.path.is_none() {
            unnamed.push(index);
            continue;
        }
        tab.save(options)?;
    }
    Ok(unnamed)
}

/// Creates a new tab for a workspace file without touching the disk. The file
/// (and any missing parent directories) are created only when it is saved.
fn create_file_in_tabs(
    root: &Path,
    tabs: &mut Vec<Tab>,
    active: &mut usize,
    input: &str,
) -> Result<String, String> {
    let target = workspace::resolve_workspace_path(root, input)?;
    if target.is_dir() {
        return Err(format!("{} is a directory", status_path(&target)));
    }
    if target.exists() {
        return Err(format!(
            "{} already exists — open it with Ctrl+O",
            status_path(&target)
        ));
    }

    if let Some(index) = tabs.iter().position(|tab| {
        tab.path
            .as_deref()
            .is_some_and(|open| same_file(open, &target))
    }) {
        *active = index;
        return Ok(format!("[NEW FILE][➤ {}]", status_path(&target)));
    }

    let tab = empty_tab(Some(target.clone()), true);
    if tabs[*active].path.is_none() && !tabs[*active].dirty {
        tabs[*active] = tab;
    } else {
        tabs.push(tab);
        *active = tabs.len() - 1;
    }
    Ok(format!(
        "[NEW FILE][➤ {} (created on first save)]",
        status_path(&target)
    ))
}

fn normalize_path_lexically(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(prefix) => out.push(prefix.as_os_str()),
            Component::RootDir => out.push(component.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() && !out.has_root() {
                    out.push("..");
                }
            }
            Component::Normal(part) => out.push(part),
        }
    }
    out
}

/// Turn a CLI path into an absolute path, resolving symlinks for existing
/// ancestors while still supporting paths that do not exist yet.
fn absolutize_cli_path(path: &Path, cwd: &Path) -> PathBuf {
    let joined = if path.is_absolute() {
        path.to_path_buf()
    } else {
        cwd.join(path)
    };
    let normalized = normalize_path_lexically(&joined);
    if let Ok(canonical) = fs::canonicalize(&normalized) {
        return canonical;
    }
    let mut suffix: Vec<OsString> = Vec::new();
    let mut cursor = normalized.clone();
    loop {
        if let Ok(canonical) = fs::canonicalize(&cursor) {
            let mut resolved = canonical;
            for part in suffix.iter().rev() {
                resolved.push(part);
            }
            return resolved;
        }
        let Some(name) = cursor.file_name().map(OsString::from) else {
            return normalized;
        };
        let Some(parent) = cursor.parent() else {
            return normalized;
        };
        if parent == cursor {
            return normalized;
        }
        suffix.push(name);
        cursor = parent.to_path_buf();
    }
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
        // Promix . picker
        None => (cwd, None, true),
        Some(arg) => {
            let path = absolutize_cli_path(Path::new(&arg), &cwd);
            if path.is_dir() {
                (path, None, true)
            } else {
                let root = path
                    .parent()
                    .filter(|parent| !parent.as_os_str().is_empty())
                    .map(Path::to_path_buf)
                    .unwrap_or_else(|| cwd.clone());
                (root, Some(path), false)
            }
        }
    };

    let root = fs::canonicalize(&root).unwrap_or(root);
    ratatui::run(|terminal| promixengine(terminal, root, file, open_picker))?;
    Ok(())
}

// paste cpu load handler
fn normalize_paste(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

// handling the clipboard bug
// Fixing the clipboard fall
// handling the clipboard bug
/// Clipboard that works on desktops, SSH sessions, tmux and headless servers.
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

const FIND_DEBOUNCE: Duration = Duration::from_millis(120);
const MAX_FIND_MATCHES: usize = 20_000;
const MAX_FIND_SCAN_CHARS: usize = 4_000_000;

struct FindState {
    global: bool,
    exact: bool,
    regex_mode: bool,
    whole_word: bool,
    field: FindField,
    query: String,
    replacement: String,
    matches: Vec<Range<usize>>,
    index: Option<usize>,
    pending_refresh: bool,
    last_input: Instant,
    truncated: bool,
    error: Option<String>,
}

impl FindState {
    fn new(global: bool, exact: bool) -> Self {
        Self {
            global,
            exact,
            regex_mode: false,
            whole_word: false,
            field: FindField::Query,
            query: String::new(),
            replacement: String::new(),
            matches: Vec::new(),
            index: None,
            pending_refresh: false,
            last_input: Instant::now(),
            truncated: false,
            error: None,
        }
    }

    fn title(&self) -> String {
        let mut title = match (self.global, self.exact) {
            (true, true) => "GLOBAL-EXACT".to_string(),
            (true, false) => "GLOBAL".to_string(),
            (false, true) => "EXACT".to_string(),
            (false, false) => "FIND".to_string(),
        };
        if self.regex_mode {
            title.push_str(".*");
        }
        if self.whole_word {
            title.push_str("\\b");
        }
        title
    }

    fn active_text_mut(&mut self) -> &mut String {
        match self.field {
            FindField::Query => &mut self.query,
            FindField::Replace => &mut self.replacement,
        }
    }

    fn flag_summary(&self) -> String {
        let mut flags = vec![if self.exact { "Aa" } else { "aa" }];
        if self.regex_mode {
            flags.push(".*");
        }
        if self.whole_word {
            flags.push("W");
        }
        flags.join(" ")
    }
}

/// Rope char indices of every non-overlapping match.
fn find_all(
    editor: &Editor,
    query: &str,
    exact: bool,
    regex_mode: bool,
    whole_word: bool,
) -> Result<(Vec<Range<usize>>, bool), String> {
    let re = workspace::build_search_regex(query, exact, regex_mode, whole_word)?;
    let Some(re) = re else {
        return Ok((Vec::new(), false));
    };
    let mut found = Vec::new();
    let mut truncated = false;
    let mut scanned_chars = 0usize;
    let rope = editor.rope();
    for row in 0..rope.len_lines() {
        if scanned_chars >= MAX_FIND_SCAN_CHARS || found.len() >= MAX_FIND_MATCHES {
            truncated = true;
            break;
        }
        let line = rope.line(row).to_string();
        let line = line.trim_end_matches(['\n', '\r']);
        scanned_chars += line.chars().count() + 1;
        let line_start = rope.line_to_char(row);
        let mut byte_pos = 0usize;
        let mut char_pos = 0usize;
        for m in re.find_iter(line) {
            if m.start() == m.end() {
                continue;
            }
            char_pos += line[byte_pos..m.start()].chars().count();
            let start = line_start + char_pos;
            let len = m.as_str().chars().count();
            let end = start + len;
            found.push(start..end);
            char_pos += len;
            byte_pos = m.end();
            if found.len() >= MAX_FIND_MATCHES {
                truncated = true;
                break;
            }
        }
    }
    Ok((found, truncated))
}

fn refresh_find(editor: &mut Editor, find: &mut FindState) {
    find.pending_refresh = false;
    find.error = None;
    match find_all(
        editor,
        &find.query,
        find.exact,
        find.regex_mode,
        find.whole_word,
    ) {
        Ok((matches, truncated)) => {
            find.matches = matches;
            find.truncated = truncated;
        }
        Err(err) => {
            find.matches.clear();
            find.truncated = false;
            find.error = Some(err);
        }
    }
    find.index = None;
    editor.set_search_matches(find.matches.clone());
    editor.cancel_selection();
}

fn schedule_find_refresh(find: &mut FindState) {
    find.pending_refresh = true;
    find.last_input = Instant::now();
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
    first_match_at_or_after(editor, find, true)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AfterSave {
    None,
    Quit,
    CloseTab(usize),
    SaveAll,
}

struct OverwritePrompt {
    tab: usize,
    path: PathBuf,
    save_as: bool,
}

struct ClosePrompt {
    tab: usize,
}

struct ReloadPrompt {
    tab: usize,
}

struct ExternalPrompt {
    tab: usize,
    path: PathBuf,
    dirty: bool,
}

struct ClosedTab {
    path: Option<PathBuf>,
    title: String,
    text: String,
    dirty: bool,
    encoding: TextEncoding,
    line_ending: LineEnding,
}

fn snapshot_closed_tab(tab: Tab) -> ClosedTab {
    ClosedTab {
        title: tab.title(),
        path: tab.path,
        text: tab.editor.text(),
        dirty: tab.dirty,
        encoding: tab.encoding,
        line_ending: tab.line_ending,
    }
}

fn close_tab_at(
    tabs: &mut Vec<Tab>,
    layout: &mut PaneLayout,
    index: usize,
    closed_tabs: &mut Vec<ClosedTab>,
) -> Option<String> {
    if tabs.len() <= 1 || index >= tabs.len() {
        return None;
    }
    let tab = tabs.remove(index);
    let title = tab.title();
    closed_tabs.push(snapshot_closed_tab(tab));
    if closed_tabs.len() > 20 {
        closed_tabs.remove(0);
    }
    layout.after_tab_removed(index, tabs.len());
    Some(format!("[TAB][➤ closed {title}]"))
}

struct ProjectSearchState {
    field: FindField,
    query: String,
    replacement: String,
    exact_case: bool,
    regex_mode: bool,
    whole_word: bool,
    results: Vec<workspace::ProjectMatch>,
    selected: usize,
    scanning: bool,
    searched: bool,
    dirty_query: bool,
    truncated: bool,
    error: Option<String>,
    confirm_replace: bool,
    handle: Option<workspace::ProjectSearchHandle>,
}

impl ProjectSearchState {
    fn new() -> Self {
        Self {
            field: FindField::Query,
            query: String::new(),
            replacement: String::new(),
            exact_case: false,
            regex_mode: false,
            whole_word: false,
            results: Vec::new(),
            selected: 0,
            scanning: false,
            searched: false,
            dirty_query: false,
            truncated: false,
            error: None,
            confirm_replace: false,
            handle: None,
        }
    }

    fn active_text_mut(&mut self) -> &mut String {
        match self.field {
            FindField::Query => &mut self.query,
            FindField::Replace => &mut self.replacement,
        }
    }

    fn start(&mut self, root: &Path, show_hidden: bool, respect_gitignore: bool) {
        self.handle = None;
        self.results.clear();
        self.selected = 0;
        self.scanning = true;
        self.searched = true;
        self.dirty_query = false;
        self.truncated = false;
        self.error = None;
        self.confirm_replace = false;
        self.handle = Some(workspace::spawn_project_search(
            workspace::ProjectSearchRequest {
                root: root.to_path_buf(),
                query: self.query.clone(),
                exact_case: self.exact_case,
                regex_mode: self.regex_mode,
                whole_word: self.whole_word,
                show_hidden,
                respect_gitignore,
            },
        ));
    }

    fn poll(&mut self) -> bool {
        let mut batches = Vec::new();
        let mut done = None;
        if let Some(handle) = self.handle.as_ref() {
            loop {
                match handle.rx.try_recv() {
                    Ok(workspace::ProjectSearchMessage::Batch(batch)) => batches.push(batch),
                    Ok(workspace::ProjectSearchMessage::Done {
                        files_scanned,
                        matches,
                        truncated,
                        canceled,
                        error,
                    }) => {
                        done = Some((files_scanned, matches, truncated, canceled, error));
                        break;
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        if done.is_none() {
                            done = Some((0, 0, false, false, None));
                        }
                        break;
                    }
                }
            }
        }
        if batches.is_empty() && done.is_none() {
            return false;
        }
        for batch in batches {
            self.results.extend(batch);
        }
        if let Some((_files, _matches, truncated, _canceled, error)) = done {
            self.scanning = false;
            self.handle = None;
            self.truncated |= truncated;
            if let Some(err) = error {
                self.error = Some(err);
            }
        }
        if self.selected >= self.results.len() {
            self.selected = self.results.len().saturating_sub(1);
        }
        true
    }

    fn flag_summary(&self) -> String {
        let mut flags = vec![if self.exact_case { "Aa" } else { "aa" }];
        if self.regex_mode {
            flags.push(".*");
        }
        if self.whole_word {
            flags.push("W");
        }
        flags.join(" ")
    }
}

fn project_replace_all(
    state: &mut ProjectSearchState,
    options: storage::SaveOptions,
) -> Result<String, String> {
    let re = workspace::build_search_regex(
        &state.query,
        state.exact_case,
        state.regex_mode,
        state.whole_word,
    )?
    .ok_or_else(|| "query is empty".to_string())?;
    let mut paths: Vec<PathBuf> = Vec::new();
    for result in &state.results {
        if !paths.contains(&result.path) {
            paths.push(result.path.clone());
        }
    }
    let mut changed_files = 0usize;
    let mut total_replacements = 0usize;
    let mut errors = Vec::new();
    for path in paths {
        let path = fs::canonicalize(&path).unwrap_or(path);
        let loaded = match storage::load(&path) {
            Ok(loaded) => loaded,
            Err(err) => {
                errors.push(format!("{}: {err}", status_path(&path)));
                continue;
            }
        };
        // Searches are line-based, so replace line-by-line as well. This keeps
        // `^` / `$` behaving the same way during replacement as in the result
        // list and never touches lines the search did not report.
        let mut replaced = String::with_capacity(loaded.text.len());
        let mut count = 0usize;
        for segment in loaded.text.split_inclusive('\n') {
            let (line, ending) = match segment.strip_suffix('\n') {
                Some(line) => (line, "\n"),
                None => (segment, ""),
            };
            let line_matches = re.find_iter(line).count();
            if line_matches == 0 {
                replaced.push_str(segment);
                continue;
            }
            count += line_matches;
            if state.regex_mode {
                replaced.push_str(&re.replace_all(line, state.replacement.as_str()));
            } else {
                replaced.push_str(&re.replace_all(line, regex::NoExpand(&state.replacement)));
            }
            replaced.push_str(ending);
        }
        if count == 0 || replaced == loaded.text {
            continue;
        }
        match storage::save(
            &path,
            &replaced,
            loaded.encoding,
            loaded.line_ending,
            options,
        ) {
            Ok(_) => {
                changed_files += 1;
                total_replacements += count;
            }
            Err(err) => errors.push(format!("{}: {err}", status_path(&path))),
        }
    }
    if errors.is_empty() {
        Ok(format!(
            "[PROJECT][➤ Replaced {total_replacements} occurrence(s) in {changed_files} file(s)]"
        ))
    } else {
        Ok(format!(
            "[PROJECT][➤ Replaced {total_replacements} in {changed_files}; {} error(s): {}]",
            errors.len(),
            errors.first().cloned().unwrap_or_default()
        ))
    }
}

#[derive(Clone, Debug)]
enum PaletteAction {
    NewFile,
    OpenPicker,
    Save,
    SaveAs,
    SaveAll,
    Reload,
    ToggleReadOnly,
    CycleEncoding,
    CycleLineEnding,
    TogglePreservePermissions,
    ToggleBackups,
    RestoreBackup,
    TrimWhitespace,
    ToggleComment,
    DuplicateLine,
    MoveLineUp,
    MoveLineDown,
    ReopenClosedTab,
    OpenRecent(PathBuf),
    ProjectSearch,
    GitStatus,
    GitDiff,
    ToggleGitMarkers,
    GitStage,
    GitUnstage,
    GitCommit,
    GitStageAll,
    GitUnstageAll,
    GitBranches,
    GitHistory,
    GitDiscard,
    SaveSession,
    ListSessions,
    ClearSession,
    ShowHelp,
    Quit,
}

impl PaletteAction {
    fn requires_git(&self) -> bool {
        matches!(
            self,
            PaletteAction::GitStatus
                | PaletteAction::GitDiff
                | PaletteAction::ToggleGitMarkers
                | PaletteAction::GitStage
                | PaletteAction::GitUnstage
                | PaletteAction::GitCommit
                | PaletteAction::GitStageAll
                | PaletteAction::GitUnstageAll
                | PaletteAction::GitBranches
                | PaletteAction::GitHistory
                | PaletteAction::GitDiscard
        )
    }
}

struct PaletteCommand {
    icon: &'static str,
    label: String,
    action: PaletteAction,
}

struct CommandPalette {
    query: String,
    selected: usize,
    commands: Vec<PaletteCommand>,
}

impl CommandPalette {
    fn new(commands: Vec<PaletteCommand>) -> Self {
        Self {
            query: String::new(),
            selected: 0,
            commands,
        }
    }

    fn filtered_indices(&self) -> Vec<usize> {
        let needle = self.query.to_lowercase();
        if needle.is_empty() {
            return (0..self.commands.len()).collect();
        }
        self.commands
            .iter()
            .enumerate()
            .filter(|(_, cmd)| cmd.label.to_lowercase().contains(&needle))
            .map(|(idx, _)| idx)
            .collect()
    }

    fn move_selection(&mut self, delta: isize) {
        let len = self.filtered_indices().len();
        if len == 0 {
            self.selected = 0;
            return;
        }
        self.selected = (self.selected as isize + delta).clamp(0, len as isize - 1) as usize;
    }

    fn active_command(&self) -> Option<PaletteCommand> {
        let filtered = self.filtered_indices();
        filtered
            .get(self.selected)
            .and_then(|idx| self.commands.get(*idx))
            .map(|cmd| PaletteCommand {
                icon: cmd.icon,
                label: cmd.label.clone(),
                action: cmd.action.clone(),
            })
    }
}

enum PaletteOutcome {
    Stay,
    Close,
    Run(PaletteAction),
}

fn handle_palette_key(palette: &mut CommandPalette, key: KeyEvent) -> PaletteOutcome {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    match key.code {
        KeyCode::Esc => PaletteOutcome::Close,
        KeyCode::Enter => match palette.active_command() {
            Some(cmd) => PaletteOutcome::Run(cmd.action),
            None => PaletteOutcome::Stay,
        },
        KeyCode::Up => {
            palette.move_selection(-1);
            PaletteOutcome::Stay
        }
        KeyCode::Down => {
            palette.move_selection(1);
            PaletteOutcome::Stay
        }
        KeyCode::PageUp => {
            palette.move_selection(-10);
            PaletteOutcome::Stay
        }
        KeyCode::PageDown => {
            palette.move_selection(10);
            PaletteOutcome::Stay
        }
        KeyCode::Backspace => {
            palette.query.pop();
            palette.selected = 0;
            PaletteOutcome::Stay
        }
        KeyCode::Char(c) if (!ctrl && !alt) || (ctrl && alt) => {
            palette.query.push(c);
            palette.selected = 0;
            PaletteOutcome::Stay
        }
        _ => PaletteOutcome::Stay,
    }
}

struct GitPanel {
    selected: usize,
    error: Option<String>,
}

struct GitBranchPanel {
    branches: Vec<git::GitBranch>,
    selected: usize,
    error: Option<String>,
}

struct BranchPrompt {
    name: String,
    error: Option<String>,
}

struct GitHistory {
    commits: Vec<git::GitCommit>,
    selected: usize,
    error: Option<String>,
}

struct SessionPanel {
    sessions: Vec<state::SessionInfo>,
    selected: usize,
    error: Option<String>,
}

struct DiffView {
    title: String,
    lines: Vec<String>,
    scroll: usize,
}

struct CommitPrompt {
    message: String,
    error: Option<String>,
}

fn line_comment_token(path: Option<&Path>) -> &'static str {
    let ext = path
        .and_then(|p| p.extension())
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "py" | "sh" | "bash" | "zsh" | "fish" | "toml" | "yaml" | "yml" | "ps1" | "rb" | "pl"
        | "ini" | "conf" | "cfg" | "mk" | "makefile" => "#",
        "sql" | "lua" | "hs" => "--",
        _ => "//",
    }
}

fn save_options(backup: bool, preserve_permissions: bool) -> storage::SaveOptions {
    storage::SaveOptions {
        create_parents: true,
        backup,
        preserve_permissions,
    }
}

fn refresh_git_state(root: &Path, git_status: &mut Option<git::GitStatus>) {
    *git_status = git::status(root).ok();
}

fn build_palette_commands(recent: &[PathBuf], git_available: bool) -> Vec<PaletteCommand> {
    let command = |icon: &'static str, label: &str, action: PaletteAction| PaletteCommand {
        icon,
        label: label.to_string(),
        action,
    };
    let mut commands = vec![
        command("✚", "New file", PaletteAction::NewFile),
        command("▤", "Open file picker", PaletteAction::OpenPicker),
        command("▣", "Save", PaletteAction::Save),
        command("▧", "Save As", PaletteAction::SaveAs),
        command("▦", "Save All", PaletteAction::SaveAll),
        command("↻", "Reload from disk", PaletteAction::Reload),
        command("⊘", "Toggle read-only", PaletteAction::ToggleReadOnly),
        command(
            "⇄",
            "Cycle encoding (UTF-8 / BOM / UTF-16)",
            PaletteAction::CycleEncoding,
        ),
        command(
            "↵",
            "Cycle line ending (LF / CRLF / CR)",
            PaletteAction::CycleLineEnding,
        ),
        command(
            "◈",
            "Toggle preserve permissions",
            PaletteAction::TogglePreservePermissions,
        ),
        command("▥", "Toggle save backups", PaletteAction::ToggleBackups),
        command("↺", "Restore backup", PaletteAction::RestoreBackup),
        command(
            "⌫",
            "Trim trailing whitespace",
            PaletteAction::TrimWhitespace,
        ),
        command("⌗", "Toggle line comment", PaletteAction::ToggleComment),
        command("⧉", "Duplicate line", PaletteAction::DuplicateLine),
        command("↑", "Move line/selection up", PaletteAction::MoveLineUp),
        command("↓", "Move line/selection down", PaletteAction::MoveLineDown),
        command("↶", "Reopen closed tab", PaletteAction::ReopenClosedTab),
        command(
            "◎",
            "Project search & replace",
            PaletteAction::ProjectSearch,
        ),
        command("⎇", "Git status panel", PaletteAction::GitStatus),
        command("±", "Git diff current file", PaletteAction::GitDiff),
        command(
            "⋮",
            "Toggle Git change markers",
            PaletteAction::ToggleGitMarkers,
        ),
        command("⊕", "Git stage current file", PaletteAction::GitStage),
        command("⊖", "Git unstage current file", PaletteAction::GitUnstage),
        command("⊞", "Git stage all", PaletteAction::GitStageAll),
        command("⊟", "Git unstage all", PaletteAction::GitUnstageAll),
        command("✓", "Git commit...", PaletteAction::GitCommit),
        command("⋔", "Git branches...", PaletteAction::GitBranches),
        command("≡", "Git history...", PaletteAction::GitHistory),
        command("✕", "Git discard current file", PaletteAction::GitDiscard),
        command("⊡", "Save session", PaletteAction::SaveSession),
        command("≣", "List sessions", PaletteAction::ListSessions),
        command("⊗", "Clear saved session", PaletteAction::ClearSession),
        command("⌘", "Show keybindings", PaletteAction::ShowHelp),
        command("⇥", "Quit", PaletteAction::Quit),
    ];
    if !git_available {
        commands.retain(|c| !c.action.requires_git());
    }
    for (idx, path) in recent.iter().enumerate().take(10) {
        commands.push(command(
            "◷",
            &format!("Recent {}: {}", idx + 1, path.display()),
            PaletteAction::OpenRecent(path.clone()),
        ));
    }
    commands
}

struct RestoredSession {
    tabs: Vec<Tab>,
    layout: PaneLayout,
    show_hidden: Option<bool>,
    respect_gitignore: Option<bool>,
}

fn save_session_state(
    root: &Path,
    tabs: &[Tab],
    layout: &PaneLayout,
    show_hidden: bool,
    respect_gitignore: bool,
) -> Result<(), String> {
    let active = layout.active_tab();
    let mut lines = Vec::new();
    let mut active_saved = 0usize;
    for (index, tab) in tabs.iter().enumerate() {
        let Some(path) = tab.path.as_ref() else {
            continue;
        };
        if tab.new_file {
            continue;
        }
        let encoded =
            base64::engine::general_purpose::STANDARD.encode(path.to_string_lossy().as_bytes());
        let (top, left) = tab.editor.scroll_offsets();
        if index == active {
            active_saved = lines.len();
        }
        lines.push(format!(
            "tab\t{encoded}\t{}\t{top}\t{left}\n",
            tab.editor.cursor_index()
        ));
    }
    let root_encoded =
        base64::engine::general_purpose::STANDARD.encode(root.to_string_lossy().as_bytes());
    let mut out = String::from("PROMIX_SESSION_V1\n");
    out.push_str(&format!(
        "prefs\t{}\t{}\n",
        u8::from(show_hidden),
        u8::from(respect_gitignore)
    ));
    out.push_str(&format!(
        "meta\t{root_encoded}\t{}\t{}\n",
        state::session_timestamp(),
        lines.len()
    ));
    out.push_str(&format!("active\t{active_saved}\n"));
    for line in lines {
        out.push_str(&line);
    }
    state::save_session(root, &out)
}

fn restore_session_from_content(content: &str) -> Option<RestoredSession> {
    let mut lines = content.lines();
    if lines.next()? != "PROMIX_SESSION_V1" {
        return None;
    }
    let mut active_saved = 0usize;
    let mut show_hidden = None;
    let mut respect_gitignore = None;
    let mut saved: Vec<(PathBuf, usize, usize, usize)> = Vec::new();
    for line in lines {
        let mut parts = line.split('\t');
        match parts.next() {
            Some("prefs") => {
                show_hidden = parts.next().map(|v| v == "1");
                respect_gitignore = parts.next().map(|v| v == "1");
            }
            Some("active") => {
                active_saved = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0);
            }
            Some("tab") => {
                let Some(encoded) = parts.next() else {
                    continue;
                };
                let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(encoded) else {
                    continue;
                };
                let Ok(text) = String::from_utf8(bytes) else {
                    continue;
                };
                let cursor = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0);
                let top = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0);
                let left = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0);
                saved.push((PathBuf::from(text), cursor, top, left));
            }
            _ => {}
        }
    }
    let mut tabs = Vec::new();
    let mut restored_active = None;
    for (saved_idx, (path, cursor, top, left)) in saved.into_iter().enumerate() {
        if let Ok(mut tab) = load_tab(&path) {
            tab.editor.set_cursor_index(cursor);
            tab.editor.set_scroll_offsets(top, left);
            if saved_idx == active_saved {
                restored_active = Some(tabs.len());
            }
            tabs.push(tab);
        }
    }
    if tabs.is_empty() {
        return None;
    }
    let active = restored_active.unwrap_or(0).min(tabs.len() - 1);
    let mut layout = PaneLayout::new();
    layout.set_active_tab(active);
    Some(RestoredSession {
        tabs,
        layout,
        show_hidden,
        respect_gitignore,
    })
}

fn try_restore_session(root: &Path) -> Option<RestoredSession> {
    let content = state::load_session(root)?;
    restore_session_from_content(&content)
}

fn promixengine(
    terminal: &mut DefaultTerminal,
    root: PathBuf,
    file: Option<PathBuf>,
    open_picker: bool,
) -> std::io::Result<()> {
    app::run(terminal, root, file, open_picker)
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
