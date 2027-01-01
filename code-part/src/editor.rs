// Rope backend for our promix editor
use std::ops::Range;
use std::time::{Duration, Instant};
// syntax highlighg library
use std::path::Path;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::{Position, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ropey::Rope;
use two_face::re_exports::syntect::easy::HighlightLines;
use two_face::re_exports::syntect::highlighting::{
    FontStyle, HighlightState, Style as SynStyle, Theme,
};
use two_face::re_exports::syntect::parsing::{ParseState, SyntaxSet};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::gitdiff::{GitLineKind, GitMarkers};

const TAB_LEN: usize = 4;
const MAX_UNDO: usize = 100;
const COALESCE_MS: u64 = 500;

const CURSOR_LINE_BG: Color = Color::Rgb(49, 50, 60);
const LINE_NUMBER_FG: Color = Color::Rgb(108, 112, 134);
const SELECTION_BG: Color = Color::LightBlue;
const SEARCH_BG: Color = Color::Rgb(249, 226, 175);
const SEARCH_FG: Color = Color::Rgb(17, 17, 27);
const BRACKET_BG: Color = Color::Rgb(69, 71, 90);
const GIT_ADD_FG: Color = Color::Rgb(166, 227, 161);
const GIT_MOD_FG: Color = Color::Rgb(137, 180, 250);
const GIT_DEL_FG: Color = Color::Rgb(243, 139, 168);
const GIT_ADD_LINE_BG: Color = Color::Rgb(34, 50, 43);
const GIT_MOD_LINE_BG: Color = Color::Rgb(38, 44, 64);
const GIT_MOD_WORD_BG: Color = Color::Rgb(50, 68, 105);

static NEXT_EDITOR_ID: AtomicU64 = AtomicU64::new(1);

// Implementing the syntax highlighting
const SYNTAX_CHECKPOINT: usize = 64;

static SYNTAXES: OnceLock<SyntaxSet> = OnceLock::new();
static THEME: OnceLock<Theme> = OnceLock::new();

fn syntaxes() -> &'static SyntaxSet {
    SYNTAXES.get_or_init(two_face::syntax::extra_newlines)
}

fn theme() -> &'static Theme {
    THEME.get_or_init(|| {
        two_face::theme::extra()
            .get(two_face::theme::EmbeddedThemeName::ColdarkDark)
            .clone()
    })
}

struct SyntaxCache {
    syntax_name: String,
    lines: Vec<Vec<(Range<usize>, Style)>>,
    checkpoints: Vec<Option<(HighlightState, ParseState)>>,
    valid_until: usize,
    resume: Option<(usize, HighlightState, ParseState)>,
}

impl SyntaxCache {
    fn new(syntax_name: String, line_count: usize) -> Self {
        Self {
            syntax_name,
            lines: vec![Vec::new(); line_count],
            checkpoints: vec![None; line_count.div_ceil(SYNTAX_CHECKPOINT)],
            valid_until: 0,
            resume: None,
        }
    }
    fn invalidate_from(&mut self, line: usize, line_count: usize) {
        let line = line.min(line_count);
        self.lines.resize(line_count, Vec::new());
        self.checkpoints
            .resize(line_count.div_ceil(SYNTAX_CHECKPOINT), None);
        if line <= self.valid_until {
            self.resume = None;
        }
        self.valid_until = self.valid_until.min(line);
        let keep = (line / SYNTAX_CHECKPOINT + 1).min(self.checkpoints.len());
        for checkpoint in &mut self.checkpoints[keep..] {
            *checkpoint = None;
        }
    }

    fn reset(&mut self, line_count: usize) {
        self.lines = vec![Vec::new(); line_count];
        self.checkpoints = vec![None; line_count.div_ceil(SYNTAX_CHECKPOINT)];
        self.valid_until = 0;
        self.resume = None;
    }
    fn ensure(&mut self, rope: &Rope, bottom: usize) {
        let line_count = rope.len_lines();
        if self.lines.len() != line_count {
            self.lines.resize(line_count, Vec::new());
            self.checkpoints
                .resize(line_count.div_ceil(SYNTAX_CHECKPOINT), None);
            self.valid_until = self.valid_until.min(line_count);
        }
        let bottom = bottom.min(line_count);
        if self.valid_until >= bottom {
            return;
        }
        let Some(syntax) = syntaxes().find_syntax_by_name(&self.syntax_name) else {
            return;
        };

        let limit = self.valid_until.min(bottom);
        let resume = self
            .resume
            .as_ref()
            .filter(|(state_line, _, _)| *state_line == limit)
            .map(|(state_line, highlight_state, parse_state)| {
                (*state_line, highlight_state.clone(), parse_state.clone())
            });
        let (mut highlighter, mut line) = match resume {
            Some((state_line, highlight_state, parse_state)) => (
                HighlightLines::from_state(theme(), highlight_state, parse_state),
                state_line,
            ),
            None => {
                let mut start_idx = limit / SYNTAX_CHECKPOINT;
                while start_idx > 0 && self.checkpoints[start_idx].is_none() {
                    start_idx -= 1;
                }
                match self.checkpoints[start_idx].clone() {
                    Some((highlight_state, parse_state)) => (
                        HighlightLines::from_state(theme(), highlight_state, parse_state),
                        start_idx * SYNTAX_CHECKPOINT,
                    ),
                    None => (HighlightLines::new(syntax, theme()), 0),
                }
            }
        };

        while line < bottom {
            let text = rope.line(line).to_string();
            let ranges = highlighter
                .highlight_line(&text, syntaxes())
                .unwrap_or_default();
            let mut char_idx = 0;
            let mut styles = Vec::with_capacity(ranges.len());
            for (style, piece) in ranges {
                let start = char_idx;
                char_idx += piece.chars().count();
                if char_idx > start {
                    styles.push((start..char_idx, to_style(style)));
                }
            }
            self.lines[line] = styles;
            line += 1;
            if line % SYNTAX_CHECKPOINT == 0 && line / SYNTAX_CHECKPOINT < self.checkpoints.len() {
                let (highlight_state, parse_state) = highlighter.state();
                self.checkpoints[line / SYNTAX_CHECKPOINT] =
                    Some((highlight_state.clone(), parse_state.clone()));
                highlighter = HighlightLines::from_state(theme(), highlight_state, parse_state);
            }
        }
        self.valid_until = bottom;
        let (highlight_state, parse_state) = highlighter.state();
        self.resume = Some((bottom, highlight_state, parse_state));
    }
}

fn to_style(style: SynStyle) -> Style {
    let mut out = Style::default().fg(Color::Rgb(
        style.foreground.r,
        style.foreground.g,
        style.foreground.b,
    ));
    if style.font_style.contains(FontStyle::BOLD) {
        out = out.add_modifier(Modifier::BOLD);
    }
    if style.font_style.contains(FontStyle::ITALIC) {
        out = out.add_modifier(Modifier::ITALIC);
    }
    if style.font_style.contains(FontStyle::UNDERLINE) {
        out = out.add_modifier(Modifier::UNDERLINED);
    }
    out
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum EditKind {
    Insert,
    Delete,
    Other,
}

struct Snapshot {
    rope: Rope,
    cursor: usize,
    anchor: Option<usize>,
}

pub struct Editor {
    rope: Rope,
    cursor: usize,
    syntax: Option<SyntaxCache>,
    anchor: Option<usize>,
    scroll_top: usize,
    scroll_left: usize,
    preferred_col: Option<usize>,
    viewport_height: usize,
    viewport_width: usize,
    last_area: Rect,
    follow_cursor: bool,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    search_matches: Vec<Range<usize>>,
    last_edit: Option<(EditKind, Instant)>,
    auto_pairs: bool,
    auto_indent: bool,
    select_mode: bool,
    read_only: bool,
    instance_id: u64,
    revision: u64,
    git_gutter: bool,
    git_markers: Option<GitMarkers>,
}

impl Editor {
    pub fn new(text: &str) -> Self {
        Self {
            rope: Rope::from_str(text),
            cursor: 0,
            syntax: None,
            anchor: None,
            scroll_top: 0,
            scroll_left: 0,
            preferred_col: None,
            viewport_height: 1,
            viewport_width: 1,
            last_area: Rect::default(),
            follow_cursor: true,
            undo: Vec::new(),
            redo: Vec::new(),
            search_matches: Vec::new(),
            last_edit: None,
            auto_pairs: true,
            auto_indent: true,
            select_mode: false,
            read_only: false,
            instance_id: NEXT_EDITOR_ID.fetch_add(1, Ordering::Relaxed),
            revision: 0,
            git_gutter: false,
            git_markers: None,
        }
    }

    pub fn instance_id(&self) -> u64 {
        self.instance_id
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn len_bytes(&self) -> usize {
        self.rope.len_bytes()
    }

    pub fn set_git_gutter(&mut self, enabled: bool) {
        self.git_gutter = enabled;
    }

    pub fn git_gutter_enabled(&self) -> bool {
        self.git_gutter
    }

    pub fn set_git_markers(&mut self, markers: GitMarkers) {
        self.git_markers = (!markers.is_empty()).then_some(markers);
    }

    pub fn clear_git_markers(&mut self) {
        self.git_markers = None;
    }

    fn bump_revision(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }

    fn gutter_width(&self) -> usize {
        num_digits(self.len_lines()) + 1 + usize::from(self.git_gutter)
    }

    pub fn set_read_only(&mut self, read_only: bool) {
        self.read_only = read_only;
    }

    pub fn is_read_only(&self) -> bool {
        self.read_only
    }

    pub fn text(&self) -> String {
        self.rope.to_string()
    }

    /// Replace the whole document (used when reloading from disk or restoring
    /// a backup) while keeping editor feature flags.
    pub fn reset_contents(&mut self, text: &str) {
        self.rope = Rope::from_str(text);
        self.cursor = 0;
        self.anchor = None;
        self.scroll_top = 0;
        self.scroll_left = 0;
        self.preferred_col = None;
        self.follow_cursor = true;
        self.undo.clear();
        self.redo.clear();
        self.search_matches.clear();
        self.last_edit = None;
        self.select_mode = false;
        self.git_markers = None;
        self.bump_revision();
        if let Some(cache) = self.syntax.as_mut() {
            cache.reset(self.rope.len_lines());
        }
    }

    pub fn cursor_index(&self) -> usize {
        self.cursor
    }

    pub fn set_cursor_index(&mut self, cursor: usize) {
        self.cursor = cursor.min(self.rope.len_chars());
        self.anchor = None;
        self.preferred_col = None;
        self.follow_cursor = true;
        self.select_mode = false;
    }

    pub fn scroll_offsets(&self) -> (usize, usize) {
        (self.scroll_top, self.scroll_left)
    }

    pub fn set_scroll_offsets(&mut self, top: usize, left: usize) {
        self.scroll_top = top;
        self.scroll_left = left;
        self.follow_cursor = false;
    }

    pub fn goto_line_column(&mut self, line: usize, col: usize) {
        let line = line.min(self.len_lines().saturating_sub(1));
        let col = self.clamp_col(line, col);
        let cursor = self.rope.line_to_char(line) + col;
        self.set_cursor(cursor, false);
    }

    // auto indent enabled (optional pahse but stil enabling)
    pub fn set_auto_pairs(&mut self, enabled: bool) {
        self.auto_pairs = enabled;
    }
    pub fn set_auto_indent(&mut self, enabled: bool) {
        self.auto_indent = enabled;
    }

    pub fn set_syntax(&mut self, path: &Path) {
        let set = syntaxes();
        let extension = path.extension().and_then(|ext| ext.to_str()).unwrap_or("");
        if extension.eq_ignore_ascii_case("txt") {
            self.syntax = None;
            return;
        }
        let syntax = set
            .find_syntax_by_extension(extension)
            .filter(|syntax| syntax.name != "Plain Text")
            .or_else(|| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .and_then(|name| set.find_syntax_by_name(name))
            });
        self.syntax = syntax.map(|syntax| SyntaxCache::new(syntax.name.clone(), self.len_lines()));
    }

    pub fn len_lines(&self) -> usize {
        self.rope.len_lines()
    }

    pub fn rope(&self) -> &Rope {
        &self.rope
    }

    /// Zero-based `(line, char_column)` of the cursor.
    pub fn cursor(&self) -> (usize, usize) {
        let line = self.rope.char_to_line(self.cursor);
        let start = self.rope.line_to_char(line);
        (line, self.cursor - start)
    }

    pub fn selected_text(&self) -> Option<String> {
        self.selection_range()
            .map(|range| self.rope.slice(range).to_string())
    }

    pub fn selection_range(&self) -> Option<Range<usize>> {
        let anchor = self.anchor?;
        if anchor == self.cursor {
            None
        } else {
            Some(anchor.min(self.cursor)..anchor.max(self.cursor))
        }
    }

    pub fn start_selection(&mut self) {
        if self.anchor.is_none() {
            self.anchor = Some(self.cursor);
        }
    }

    pub fn cancel_selection(&mut self) {
        self.anchor = None;
        self.select_mode = false;
    }

    pub fn toggle_select_mode(&mut self) {
        self.select_mode = !self.select_mode;
        if self.select_mode {
            self.start_selection();
        }
        self.preferred_col = None;
    }
    pub fn select_mode(&self) -> bool {
        self.select_mode
    }

    pub fn select_all(&mut self) {
        self.anchor = Some(0);
        self.cursor = self.rope.len_chars();
        self.preferred_col = None;
        self.last_edit = None;
        self.follow_cursor = true;
        self.select_mode = false;
    }

    pub fn goto_line(&mut self, line: usize) {
        let line = line.min(self.len_lines().saturating_sub(1));
        let start = self.rope.line_to_char(line);
        self.set_cursor(start, false);
    }

    pub fn move_cursor_to(&mut self, char_idx: usize) {
        self.set_cursor(char_idx, false);
    }

    pub fn extend_selection_to(&mut self, char_idx: usize) {
        self.set_cursor(char_idx, true);
    }

    pub fn insert_str(&mut self, text: &str) -> bool {
        self.insert_text(text, EditKind::Other)
    }

    //Highlights ranges are char indics into the rope
    pub fn set_search_matches(&mut self, matches: Vec<Range<usize>>) {
        self.search_matches = matches;
    }

    pub fn clear_search_matches(&mut self) {
        self.search_matches.clear();
    }

    pub fn undo(&mut self) -> bool {
        if self.read_only {
            return false;
        }
        let Some(previous) = self.undo.pop() else {
            return false;
        };
        self.redo.push(self.snapshot());
        self.restore(previous);
        true
    }

    pub fn redo(&mut self) -> bool {
        if self.read_only {
            return false;
        }
        let Some(next) = self.redo.pop() else {
            return false;
        };
        self.undo.push(self.snapshot());
        self.restore(next);
        true
    }

    pub fn scroll_lines(&mut self, delta: isize) {
        let max_top = self.len_lines().saturating_sub(self.viewport_height.max(1));
        self.scroll_top = (self.scroll_top as isize + delta).clamp(0, max_top as isize) as usize;
        self.follow_cursor = false;
    }

    pub fn scroll_cols(&mut self, delta: isize) {
        self.scroll_left = (self.scroll_left as isize + delta).max(0) as usize;
        self.follow_cursor = false;
    }

    /// Map a terminal position (absolute) to a char index in the rope.
    /// `last_area` is the editor's inner area from the most recent render.
    pub fn char_at_position(&self, position: Position) -> Option<usize> {
        self.char_at_position_with_scroll(
            self.last_area,
            self.scroll_top,
            self.scroll_left,
            position,
        )
    }

    /// Map a terminal position to a char index using an explicit inner rect and scroll offset.
    pub fn char_at_position_with_scroll(
        &self,
        area: Rect,
        scroll_top: usize,
        scroll_left: usize,
        position: Position,
    ) -> Option<usize> {
        if area.width == 0 || area.height == 0 || !area.contains(position) {
            return None;
        }

        let gutter_width = self.gutter_width();
        let row = (position.y - area.y) as usize;
        let line = (scroll_top + row).min(self.len_lines().saturating_sub(1));
        let x = (position.x - area.x) as usize;

        if x < gutter_width {
            return Some(self.rope.line_to_char(line));
        }

        let target = scroll_left + x - gutter_width;
        Some(self.rope.line_to_char(line) + self.char_col_at_cell(line, target))
    }

    /// Handle one key press. Returns `true` when the rope changed.
    pub fn input(&mut self, key: KeyEvent) -> bool {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        let extend = shift || self.select_mode;

        match key.code {
            // AltGr often arrives as Ctrl+Alt on Windows; allow that, but do
            // not leak plain Alt+character chords into the buffer.
            KeyCode::Char(c) if (!ctrl && !alt) || (ctrl && alt) => self.type_char(c),
            KeyCode::Enter => self.newline_with_indent(),
            KeyCode::Tab => self.insert_tab(),
            KeyCode::Backspace if ctrl => self.delete_word_backward(),
            KeyCode::Delete if ctrl => self.delete_word_forward(),
            KeyCode::Backspace => self.backspace(),
            KeyCode::Delete => self.delete_forward(),
            KeyCode::Left if ctrl => {
                self.move_word_backward(extend);
                false
            }
            KeyCode::Right if ctrl => {
                self.move_word_forward(extend);
                false
            }
            KeyCode::Left => {
                self.move_horizontal(-1, extend);
                false
            }
            KeyCode::Right => {
                self.move_horizontal(1, extend);
                false
            }
            KeyCode::Up => {
                self.move_vertical(-1, extend || ctrl);
                false
            }
            KeyCode::Down => {
                self.move_vertical(1, extend || ctrl);
                false
            }
            KeyCode::Home if ctrl => {
                self.set_cursor(0, extend);
                false
            }
            KeyCode::End if ctrl => {
                self.set_cursor(self.rope.len_chars(), extend);
                false
            }
            KeyCode::Home => {
                self.move_line_start(extend);
                false
            }
            KeyCode::End => {
                self.move_line_end(extend);
                false
            }
            KeyCode::PageUp => {
                self.move_vertical(-(self.viewport_height.max(1) as isize), extend);
                false
            }
            KeyCode::PageDown => {
                self.move_vertical(self.viewport_height.max(1) as isize, extend);
                false
            }
            KeyCode::Esc => {
                self.cancel_selection();
                false
            }
            _ => false,
        }
    }

    /// Render an inactive split pane that shares the active pane's tab without
    /// clobbering the active pane's viewport dimensions, scroll offsets, or `last_area`.
    /// Returns the `(scroll_top, scroll_left)` actually used to draw this pane.
    pub fn render_shared(&mut self, frame: &mut Frame, area: Rect) -> (usize, usize) {
        let saved = (
            self.scroll_top,
            self.scroll_left,
            self.viewport_width,
            self.viewport_height,
            self.last_area,
            self.follow_cursor,
        );
        self.render(frame, area);
        let rendered = (self.scroll_top, self.scroll_left);
        (
            self.scroll_top,
            self.scroll_left,
            self.viewport_width,
            self.viewport_height,
            self.last_area,
            self.follow_cursor,
        ) = saved;
        rendered
    }

    /// Render the editor into `area` and draw the block cursor as part of the
    /// text (so popups naturally cover it).
    pub fn render(&mut self, frame: &mut Frame, area: Rect) {
        if area.width == 0 || area.height == 0 {
            return;
        }

        let gutter_width = self.gutter_width();
        let content_width = (area.width as usize).saturating_sub(gutter_width);
        let height = area.height as usize;

        let size_changed = self.viewport_width != content_width || self.viewport_height != height;
        self.viewport_width = content_width;
        self.viewport_height = height;
        self.last_area = area;

        if self.follow_cursor || size_changed {
            self.ensure_cursor_visible(content_width, height);
            self.follow_cursor = false;
        }

        let max_top = self.len_lines().saturating_sub(height);
        self.scroll_top = self.scroll_top.min(max_top);

        let top = self.scroll_top;
        let bottom = (top + height).min(self.len_lines());
        let (cursor_line, cursor_col) = self.cursor();
        let selection = self.selection_range();
        let bracket_pair = self.matching_bracket_pair();

        if let Some(cache) = self.syntax.as_mut() {
            cache.ensure(&self.rope, bottom);
        }

        let mut lines: Vec<Line<'static>> = Vec::with_capacity(height);
        for line_idx in top..bottom {
            let syntax = self
                .syntax
                .as_ref()
                .and_then(|cache| cache.lines.get(line_idx))
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            lines.push(self.render_line(
                line_idx,
                gutter_width,
                content_width,
                cursor_line,
                cursor_col,
                selection.as_ref(),
                bracket_pair,
                syntax,
            ));
        }

        frame.render_widget(Paragraph::new(lines), area);
    }

    fn content_line_count(&self) -> usize {
        let lines = self.rope.len_lines();
        if lines == 0 {
            return 1;
        }
        if self.rope.len_chars() > 0 && self.rope.char(self.rope.len_chars() - 1) == '\n' {
            lines.saturating_sub(1).max(1)
        } else {
            lines
        }
    }

    fn selected_line_bounds(&self) -> (usize, usize) {
        if let Some(range) = self.selection_range() {
            let start_line = self.rope.char_to_line(range.start);
            let end_line = if range.end > range.start && self.rope.char(range.end - 1) == '\n' {
                self.rope.char_to_line(range.end - 1)
            } else {
                self.rope.char_to_line(range.end)
            };
            let end = (end_line + 1).min(self.content_line_count());
            (
                start_line.min(self.content_line_count()),
                end.max(start_line + 1),
            )
        } else {
            let (line, _) = self.cursor();
            (line, (line + 1).min(self.content_line_count()))
        }
    }

    fn line_block_range(&self, start_line: usize, end_line_excl: usize) -> Range<usize> {
        let start = self
            .rope
            .line_to_char(start_line.min(self.rope.len_lines() - 1));
        let end = if end_line_excl < self.rope.len_lines() {
            self.rope.line_to_char(end_line_excl)
        } else {
            self.rope.len_chars()
        };
        start..end
    }

    fn replace_range_edit(
        &mut self,
        range: Range<usize>,
        replacement: &str,
        new_cursor: usize,
        new_anchor: Option<usize>,
    ) -> bool {
        if self.read_only {
            return false;
        }
        let old = self.rope.slice(range.clone()).to_string();
        if old == replacement {
            return false;
        }
        self.begin_edit(EditKind::Other);
        self.rope.remove(range.clone());
        self.rope.insert(range.start, replacement);
        self.cursor = new_cursor.min(self.rope.len_chars());
        self.anchor = new_anchor.map(|a| a.min(self.rope.len_chars()));
        self.preferred_col = None;
        self.select_mode = false;
        self.last_edit = Some((EditKind::Other, Instant::now()));
        self.follow_cursor = true;
        self.bump_revision();
        if let Some(cache) = self.syntax.as_mut() {
            let line = self
                .rope
                .char_to_line(range.start.min(self.rope.len_chars()));
            let count = self.rope.len_lines();
            cache.invalidate_from(line.saturating_sub(1), count);
        }
        true
    }

    fn replace_document_text(&mut self, new_text: &str) -> bool {
        if self.read_only || self.rope == new_text {
            return false;
        }
        self.begin_edit(EditKind::Other);
        self.rope = Rope::from_str(new_text);
        self.cursor = self.cursor.min(self.rope.len_chars());
        self.anchor = self.anchor.map(|a| a.min(self.rope.len_chars()));
        self.preferred_col = None;
        self.select_mode = false;
        self.last_edit = Some((EditKind::Other, Instant::now()));
        self.follow_cursor = true;
        self.bump_revision();
        if let Some(cache) = self.syntax.as_mut() {
            cache.reset(self.rope.len_lines());
        }
        true
    }

    pub fn toggle_line_comment(&mut self, token: &str) -> bool {
        if self.read_only || token.is_empty() {
            return false;
        }
        let (start_line, end_line_excl) = self.selected_line_bounds();
        let range = self.line_block_range(start_line, end_line_excl);
        let block = self.rope.slice(range.clone()).to_string();
        let has_trailing_newline = block.ends_with('\n');
        let body = if has_trailing_newline {
            &block[..block.len() - 1]
        } else {
            block.as_str()
        };
        let mut lines: Vec<String> = body.split('\n').map(str::to_string).collect();
        let non_empty: Vec<&String> = lines.iter().filter(|l| !l.trim().is_empty()).collect();
        if non_empty.is_empty() {
            return false;
        }
        let all_commented = non_empty.iter().all(|line| {
            let trimmed = line.trim_start();
            trimmed.strip_prefix(token).is_some_and(|rest| {
                rest.is_empty() || rest.starts_with(' ') || rest.starts_with('\t')
            })
        });
        for line in &mut lines {
            if line.trim().is_empty() {
                continue;
            }
            let indent_len = line.len() - line.trim_start().len();
            let indent = &line[..indent_len];
            let rest = &line[indent_len..];
            *line = if all_commented {
                let after = rest.strip_prefix(token).unwrap_or(rest);
                let after = after.strip_prefix(' ').unwrap_or(after);
                format!("{indent}{after}")
            } else {
                format!("{indent}{token} {rest}")
            };
        }
        let mut new_block = lines.join("\n");
        if has_trailing_newline {
            new_block.push('\n');
        }
        let relative_cursor = self.cursor.saturating_sub(range.start);
        let new_cursor = range.start + relative_cursor.min(new_block.chars().count());
        self.replace_range_edit(range, &new_block, new_cursor, None)
    }

    pub fn duplicate_line(&mut self) -> bool {
        if self.read_only {
            return false;
        }
        let (start_line, end_line_excl) = self.selected_line_bounds();
        let range = self.line_block_range(start_line, end_line_excl);
        let block = self.rope.slice(range.clone()).to_string();
        if block.is_empty() {
            return false;
        }
        let had_newline = block.ends_with('\n');
        let new_block = if had_newline {
            format!("{block}{block}")
        } else {
            format!("{block}\n{block}")
        };
        let added = block.chars().count() + usize::from(!had_newline);
        let new_cursor = self.cursor + added;
        self.replace_range_edit(range, &new_block, new_cursor, None)
    }

    pub fn move_lines(&mut self, up: bool) -> bool {
        if self.read_only {
            return false;
        }
        let (start_line, end_line_excl) = self.selected_line_bounds();
        let content_lines = self.content_line_count();
        if up && start_line == 0 {
            return false;
        }
        if !up && end_line_excl >= content_lines {
            return false;
        }
        let (_, old_col) = self.cursor();
        let text = self.rope.to_string();
        let mut lines: Vec<String> = text.split('\n').map(str::to_string).collect();
        let block: Vec<String> = lines.drain(start_line..end_line_excl).collect();
        let insert_at = if up { start_line - 1 } else { start_line + 1 };
        lines.splice(insert_at..insert_at, block);
        let new_text = lines.join("\n");
        let new_start = insert_at;
        if !self.replace_document_text(&new_text) {
            return false;
        }
        let target_line = new_start.min(self.len_lines().saturating_sub(1));
        let target_col = old_col.min(self.line_content_len(target_line));
        self.cursor = self.rope.line_to_char(target_line) + target_col;
        self.anchor = None;
        true
    }

    pub fn trim_trailing_whitespace(&mut self) -> bool {
        if self.read_only {
            return false;
        }
        let old = self.rope.to_string();
        let mut new_text = String::with_capacity(old.len());
        for part in old.split_inclusive('\n') {
            if let Some(line) = part.strip_suffix('\n') {
                new_text.push_str(line.trim_end_matches([' ', '\t']));
                new_text.push('\n');
            } else {
                new_text.push_str(part.trim_end_matches([' ', '\t']));
            }
        }
        self.replace_document_text(&new_text)
    }

    fn matching_bracket_pair(&self) -> Option<(usize, usize)> {
        if self.rope.len_chars() == 0 {
            return None;
        }
        let mut probe = Vec::with_capacity(2);
        probe.push(self.cursor);
        if self.cursor > 0 {
            probe.push(self.cursor - 1);
        }
        for idx in probe {
            if idx < self.rope.len_chars()
                && let Some(pair) = self.match_bracket_at(idx)
            {
                return Some(pair);
            }
        }
        None
    }

    fn match_bracket_at(&self, idx: usize) -> Option<(usize, usize)> {
        let c = self.rope.char(idx);
        let (open, close) = match c {
            '(' => ('(', ')'),
            ')' => ('(', ')'),
            '[' => ('[', ']'),
            ']' => ('[', ']'),
            '{' => ('{', '}'),
            '}' => ('{', '}'),
            _ => return None,
        };
        let len = self.rope.len_chars();
        let max_scan = 100_000usize;
        if c == open {
            let mut depth = 0usize;
            let mut scanned = 0usize;
            let mut i = idx;
            while i < len && scanned < max_scan {
                let ch = self.rope.char(i);
                if ch == open {
                    depth += 1;
                } else if ch == close {
                    depth -= 1;
                    if depth == 0 {
                        return Some((idx, i));
                    }
                }
                i += 1;
                scanned += 1;
            }
        } else {
            let mut depth = 0usize;
            let mut scanned = 0usize;
            let mut i = idx;
            loop {
                let ch = self.rope.char(i);
                if ch == close {
                    depth += 1;
                } else if ch == open {
                    depth -= 1;
                    if depth == 0 {
                        return Some((i, idx));
                    }
                }
                if i == 0 || scanned >= max_scan {
                    break;
                }
                i -= 1;
                scanned += 1;
            }
        }
        None
    }

    // Editing
    fn insert_tab(&mut self) -> bool {
        let (line, col) = self.cursor();
        let x = self.display_col_of_char(line, col);
        let spaces = TAB_LEN - (x % TAB_LEN);
        self.insert_text(&" ".repeat(spaces), EditKind::Other)
    }

    fn insert_text(&mut self, text: &str, kind: EditKind) -> bool {
        if self.read_only {
            return false;
        }
        if text.is_empty() && self.selection_range().is_none() {
            return false;
        }
        self.begin_edit(kind);
        self.select_mode = false;
        self.delete_selection_inner();
        self.rope.insert(self.cursor, text);
        self.cursor += text.chars().count();
        self.anchor = None;
        self.preferred_col = None;
        self.last_edit = Some((kind, Instant::now()));
        self.follow_cursor = true;
        self.bump_revision();
        true
    }

    fn type_char(&mut self, c: char) -> bool {
        if self.auto_pairs {
            if self.selection_range().is_some()
                && let Some(close) = matching_close(c)
            {
                return self.wrap_selection(c, close);
            }
            if is_closer(c) && self.next_char() == Some(c) {
                self.set_cursor(self.cursor + 1, false);
                return false;
            }
            if let Some(close) = matching_close(c)
                && should_pair(c, self.prev_char(), self.next_char())
            {
                let inserted = self.insert_text(&format!("{c}{close}"), EditKind::Other);
                if inserted {
                    self.cursor -= 1;
                    self.follow_cursor = true;
                }
                return inserted;
            }
        }
        self.insert_text(&c.to_string(), EditKind::Insert)
    }

    fn wrap_selection(&mut self, open: char, close: char) -> bool {
        if self.read_only {
            return false;
        }
        let Some(range) = self.selection_range() else {
            return false;
        };
        let selected = self.rope.slice(range.clone()).to_string();
        self.begin_edit(EditKind::Other);
        self.select_mode = false;
        let wrapped = format!("{open}{selected}{close}");
        self.rope.remove(range.clone());
        self.rope.insert(range.start, &wrapped);

        self.cursor = range.start + wrapped.chars().count();
        self.anchor = None;
        self.preferred_col = None;
        self.last_edit = Some((EditKind::Other, Instant::now()));
        self.follow_cursor = true;
        self.bump_revision();
        true
    }

    fn prev_char(&self) -> Option<char> {
        if self.cursor == 0 {
            None
        } else {
            Some(self.rope.char(self.cursor - 1))
        }
    }

    fn next_char(&self) -> Option<char> {
        if self.cursor >= self.rope.len_chars() {
            None
        } else {
            Some(self.rope.char(self.cursor))
        }
    }

    fn newline_with_indent(&mut self) -> bool {
        if !self.auto_indent {
            return self.insert_text("\n", EditKind::Other);
        }
        let before = self.line_before_cursor();
        let after = self.line_after_cursor();
        let base = leading_indent(&before);

        let before_trim = before.trim_end();
        let after_trim = after.trim_start();
        let opens =
            before_trim.ends_with('(') || before_trim.ends_with('[') || before_trim.ends_with('{');
        let closes = after_trim.starts_with(')')
            || after_trim.starts_with(']')
            || after_trim.starts_with('}');
        let inner = if opens {
            format!("{base}{}", " ".repeat(TAB_LEN))
        } else {
            base.clone()
        };
        if opens && closes {
            let text = format!("\n{inner}\n{base}");
            let inserted = self.insert_text(&text, EditKind::Other);
            if inserted {
                let back = format!("\n{base}").chars().count();
                self.cursor -= back;
                self.follow_cursor = true;
            }
            inserted
        } else if opens {
            self.insert_text(&format!("\n{inner}"), EditKind::Other)
        } else if closes {
            self.insert_text(&format!("\n{}", dedent(&base)), EditKind::Other)
        } else {
            self.insert_text(&format!("\n{base}"), EditKind::Other)
        }
    }

    fn backspace(&mut self) -> bool {
        if self.read_only {
            return false;
        }
        self.select_mode = false;
        if self.selection_range().is_some() {
            self.begin_edit(EditKind::Delete);
            return self.delete_selection_inner();
        }
        if self.cursor == 0 {
            return false;
        }

        if self.auto_pairs
            && let (Some(open), Some(close)) = (self.prev_char(), self.next_char())
            && matching_close(open) == Some(close)
        {
            self.begin_edit(EditKind::Delete);
            self.rope.remove(self.cursor - 1..self.cursor + 1);
            self.cursor -= 1;
            self.anchor = None;
            self.preferred_col = None;
            self.last_edit = Some((EditKind::Delete, Instant::now()));
            self.bump_revision();
            return true;
        }

        self.begin_edit(EditKind::Delete);
        let start = if self.cursor >= 2
            && self.rope.char(self.cursor - 1) == '\n'
            && self.rope.char(self.cursor - 2) == '\r'
        {
            self.cursor - 2
        } else {
            self.cursor - 1
        };
        self.rope.remove(start..self.cursor);
        self.cursor = start;
        self.anchor = None;
        self.preferred_col = None;
        self.last_edit = Some((EditKind::Delete, Instant::now()));
        self.bump_revision();
        true
    }

    fn delete_forward(&mut self) -> bool {
        if self.read_only {
            return false;
        }
        self.select_mode = false;
        if self.selection_range().is_some() {
            self.begin_edit(EditKind::Delete);
            return self.delete_selection_inner();
        }
        if self.cursor >= self.rope.len_chars() {
            return false;
        }

        self.begin_edit(EditKind::Delete);
        let end = if self.rope.char(self.cursor) == '\r'
            && self.cursor + 1 < self.rope.len_chars()
            && self.rope.char(self.cursor + 1) == '\n'
        {
            self.cursor + 2
        } else {
            self.cursor + 1
        };
        self.rope.remove(self.cursor..end);
        self.anchor = None;
        self.preferred_col = None;
        self.last_edit = Some((EditKind::Delete, Instant::now()));
        self.bump_revision();
        true
    }

    fn delete_word_backward(&mut self) -> bool {
        if self.read_only {
            return false;
        }
        self.select_mode = false;
        if self.selection_range().is_some() {
            self.begin_edit(EditKind::Delete);
            return self.delete_selection_inner();
        }
        if self.cursor == 0 {
            return false;
        }

        let mut start = self.cursor;
        while start > 0 && !Self::is_word_char(self.rope.char(start - 1)) {
            start -= 1;
        }
        while start > 0 && Self::is_word_char(self.rope.char(start - 1)) {
            start -= 1;
        }
        if start == self.cursor {
            start -= 1;
        }

        self.begin_edit(EditKind::Other);
        self.invalidate_syntax_from_char(start);
        self.rope.remove(start..self.cursor);
        self.cursor = start;
        self.anchor = None;
        self.preferred_col = None;
        self.last_edit = Some((EditKind::Other, Instant::now()));
        self.bump_revision();
        true
    }

    fn delete_word_forward(&mut self) -> bool {
        if self.read_only {
            return false;
        }
        self.select_mode = false;
        if self.selection_range().is_some() {
            self.begin_edit(EditKind::Delete);
            return self.delete_selection_inner();
        }
        let len = self.rope.len_chars();
        if self.cursor >= len {
            return false;
        }

        let mut end = self.cursor;
        while end < len && Self::is_word_char(self.rope.char(end)) {
            end += 1;
        }
        while end < len && !Self::is_word_char(self.rope.char(end)) {
            end += 1;
        }
        if end == self.cursor {
            end += 1;
        }

        self.begin_edit(EditKind::Other);
        self.rope.remove(self.cursor..end);
        self.anchor = None;
        self.preferred_col = None;
        self.last_edit = Some((EditKind::Other, Instant::now()));
        self.bump_revision();
        true
    }

    fn delete_selection_inner(&mut self) -> bool {
        let Some(range) = self.selection_range() else {
            return false;
        };
        self.rope.remove(range.clone());
        self.cursor = range.start;
        self.anchor = None;
        self.bump_revision();
        true
    }

    fn invalidate_syntax_from_char(&mut self, char_idx: usize) {
        if self.syntax.is_some() {
            let line = self.rope.char_to_line(char_idx.min(self.rope.len_chars()));
            let line_count = self.rope.len_lines();
            if let Some(cache) = self.syntax.as_mut() {
                cache.invalidate_from(line, line_count);
            }
        }
    }

    fn begin_edit(&mut self, kind: EditKind) {
        if self.syntax.is_some() {
            let start = self
                .anchor
                .map_or(self.cursor, |anchor| anchor.min(self.cursor));
            let line = self.rope.char_to_line(start.min(self.rope.len_chars()));
            let line_count = self.rope.len_lines();
            if let Some(cache) = self.syntax.as_mut() {
                cache.invalidate_from(line.saturating_sub(1), line_count);
            }
        }
        let now = Instant::now();
        let coalesce = matches!(
            self.last_edit,
            Some((last_kind, last_time))
                if last_kind == kind
                    && kind != EditKind::Other
                    && now.duration_since(last_time) < Duration::from_millis(COALESCE_MS)
        );

        if !coalesce {
            self.undo.push(self.snapshot());
            if self.undo.len() > MAX_UNDO {
                self.undo.remove(0);
            }
            self.redo.clear();
        }
        self.last_edit = Some((kind, now));
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            rope: self.rope.clone(),
            cursor: self.cursor,
            anchor: self.anchor,
        }
    }

    fn restore(&mut self, snapshot: Snapshot) {
        self.rope = snapshot.rope;
        self.cursor = snapshot.cursor.min(self.rope.len_chars());
        self.anchor = snapshot
            .anchor
            .map(|anchor| anchor.min(self.rope.len_chars()));
        self.preferred_col = None;
        self.last_edit = None;
        self.follow_cursor = true;
        self.select_mode = false;
        self.bump_revision();
        if let Some(cache) = self.syntax.as_mut() {
            cache.reset(self.rope.len_lines());
        }
    }

    // Movement
    fn set_cursor(&mut self, cursor: usize, extend: bool) {
        let cursor = cursor.min(self.rope.len_chars());
        if extend {
            if self.anchor.is_none() {
                self.anchor = Some(self.cursor);
            }
        } else {
            self.anchor = None;
            self.select_mode = false;
        }
        self.cursor = cursor;
        self.preferred_col = None;
        self.last_edit = None;
        self.follow_cursor = true;
    }

    fn move_horizontal(&mut self, delta: isize, extend: bool) {
        let mut cursor = self.cursor;
        for _ in 0..delta.unsigned_abs() {
            if delta < 0 {
                if cursor == 0 {
                    break;
                }
                let previous = cursor - 1;
                let c = self.rope.char(previous);
                if c == '\r' || c == '\n' {
                    let line = self.rope.char_to_line(previous);
                    cursor = self.line_end_char(line);
                } else {
                    cursor = previous;
                }
            } else {
                if cursor >= self.rope.len_chars() {
                    break;
                }
                let c = self.rope.char(cursor);
                if c == '\r' || c == '\n' {
                    let line = self.rope.char_to_line(cursor);
                    cursor = self.rope.line_to_char(line + 1);
                } else {
                    cursor += 1;
                }
            }
        }
        self.set_cursor(cursor, extend);
    }

    fn move_vertical(&mut self, delta: isize, extend: bool) {
        let (line, col) = self.cursor();
        let desired = self.preferred_col.unwrap_or(col);
        let last_line = self.len_lines().saturating_sub(1);
        let target_line = (line as isize + delta).clamp(0, last_line as isize) as usize;
        let target_col = self.clamp_col(target_line, desired);
        let cursor = self.rope.line_to_char(target_line) + target_col;
        self.set_cursor(cursor, extend);
        // Keep the *desired* column, even when the target line is shorter.
        self.preferred_col = Some(desired);
    }

    fn move_word_forward(&mut self, extend: bool) {
        let len = self.rope.len_chars();
        let mut index = self.cursor;
        while index < len && Self::is_word_char(self.rope.char(index)) {
            index += 1;
        }
        while index < len && !Self::is_word_char(self.rope.char(index)) {
            index += 1;
        }
        self.set_cursor(index, extend);
    }

    fn move_word_backward(&mut self, extend: bool) {
        let mut index = self.cursor;
        while index > 0 && !Self::is_word_char(self.rope.char(index - 1)) {
            index -= 1;
        }
        while index > 0 && Self::is_word_char(self.rope.char(index - 1)) {
            index -= 1;
        }
        self.set_cursor(index, extend);
    }

    fn move_line_start(&mut self, extend: bool) {
        let (line, _) = self.cursor();
        let start = self.rope.line_to_char(line);
        self.set_cursor(start, extend);
    }

    fn move_line_end(&mut self, extend: bool) {
        let (line, _) = self.cursor();
        let end = self.line_end_char(line);
        self.set_cursor(end, extend);
    }

    fn is_word_char(c: char) -> bool {
        c.is_alphanumeric() || c == '_'
    }

    // Line/column helpers
    fn line_content_len(&self, line: usize) -> usize {
        let slice = self.rope.line(line);
        let mut len = slice.len_chars();
        while len > 0 {
            match slice.char(len - 1) {
                '\n' | '\r' => len -= 1,
                _ => break,
            }
        }
        len
    }

    fn line_end_char(&self, line: usize) -> usize {
        self.rope.line_to_char(line) + self.line_content_len(line)
    }

    fn clamp_col(&self, line: usize, col: usize) -> usize {
        col.min(self.line_content_len(line))
    }

    fn line_before_cursor(&self) -> String {
        let (line, col) = self.cursor();
        let start = self.rope.line_to_char(line);
        self.rope.slice(start..start + col).to_string()
    }

    fn line_after_cursor(&self) -> String {
        let (line, col) = self.cursor();
        let start = self.rope.line_to_char(line);
        let end = start + self.line_content_len(line);
        self.rope.slice(start + col..end).to_string()
    }

    /// Display width (terminal cells) from the line start to `char_col`.
    fn display_col_of_char(&self, line: usize, char_col: usize) -> usize {
        let slice = self.rope.line(line);
        let mut x = 0usize;
        for (index, c) in slice.chars().enumerate() {
            if index >= char_col || c == '\n' || c == '\r' {
                break;
            }
            x += if c == '\t' {
                TAB_LEN - (x % TAB_LEN)
            } else {
                UnicodeWidthChar::width(c).unwrap_or(0)
            };
        }
        x
    }

    /// Display width of the single character at `char_col` (1 for EOL).
    fn display_width_at(&self, line: usize, char_col: usize) -> usize {
        if char_col >= self.line_content_len(line) {
            return 1;
        }
        let c = self.rope.line(line).char(char_col);
        if c == '\t' {
            let x = self.display_col_of_char(line, char_col);
            TAB_LEN - (x % TAB_LEN)
        } else {
            UnicodeWidthChar::width(c).unwrap_or(0).max(1)
        }
    }

    /// Char column under a display-cell offset (used by mouse clicks).
    fn char_col_at_cell(&self, line: usize, target: usize) -> usize {
        let slice = self.rope.line(line);
        let content_len = self.line_content_len(line);
        let mut x = 0usize;
        for (index, c) in slice.chars().enumerate() {
            if index >= content_len || c == '\n' || c == '\r' {
                break;
            }
            let width = if c == '\t' {
                TAB_LEN - (x % TAB_LEN)
            } else {
                UnicodeWidthChar::width(c).unwrap_or(0)
            };
            if target < x + width {
                return index;
            }
            x += width;
        }
        content_len
    }

    fn ensure_cursor_visible(&mut self, content_width: usize, height: usize) {
        let height = height.max(1);
        let (line, col) = self.cursor();
        let cursor_x = self.display_col_of_char(line, col);

        if line < self.scroll_top {
            self.scroll_top = line;
        } else if line >= self.scroll_top + height {
            self.scroll_top = line + 1 - height;
        }
        let max_top = self.len_lines().saturating_sub(height);
        self.scroll_top = self.scroll_top.min(max_top);

        if content_width == 0 {
            self.scroll_left = cursor_x;
            return;
        }

        let cursor_width = self.display_width_at(line, col);
        if cursor_x < self.scroll_left {
            self.scroll_left = cursor_x;
        } else if cursor_x + cursor_width > self.scroll_left + content_width {
            self.scroll_left = cursor_x + cursor_width - content_width;
        }
        if cursor_x < self.scroll_left {
            self.scroll_left = cursor_x;
        }
    }

    // Rendering
    #[allow(clippy::too_many_arguments)]
    fn render_line(
        &self,
        line_idx: usize,
        gutter_width: usize,
        content_width: usize,
        cursor_line: usize,
        cursor_col: usize,
        selection: Option<&Range<usize>>,
        bracket_pair: Option<(usize, usize)>,
        syntax: &[(Range<usize>, Style)],
    ) -> Line<'static> {
        let is_cursor_line = line_idx == cursor_line;
        let gutter_style = if is_cursor_line {
            Style::default().fg(LINE_NUMBER_FG).bg(CURSOR_LINE_BG)
        } else {
            Style::default().fg(LINE_NUMBER_FG)
        };
        let git = self.git_markers.as_ref();
        let git_kind = git.and_then(|markers| markers.kind(line_idx));
        let git_changed = git.and_then(|markers| markers.changed_ranges(line_idx));
        let git_deletion = git.and_then(|markers| markers.deletion(line_idx));
        let line_bg = if is_cursor_line {
            Some(CURSOR_LINE_BG)
        } else {
            git_kind.and_then(git_kind_bg)
        };
        let mut spans = Vec::with_capacity(4);
        if self.git_gutter {
            let digits = gutter_width.saturating_sub(2);
            spans.push(Span::styled(
                format!("{:>width$}", line_idx + 1, width = digits),
                gutter_style,
            ));
            let (sign, color) = match git_kind {
                Some(GitLineKind::Added) => ('+', GIT_ADD_FG),
                Some(GitLineKind::Modified) => ('~', GIT_MOD_FG),
                Some(GitLineKind::None) | None => match git_deletion {
                    Some(deletion) if deletion.top => ('‾', GIT_DEL_FG),
                    Some(_) => ('_', GIT_DEL_FG),
                    None => (' ', LINE_NUMBER_FG),
                },
            };
            let sign_style = if sign == ' ' {
                gutter_style
            } else if is_cursor_line {
                Style::default().fg(color).bg(CURSOR_LINE_BG)
            } else {
                Style::default().fg(color)
            };
            let mut sign_text = String::with_capacity(2);
            sign_text.push(sign);
            sign_text.push(' ');
            spans.push(Span::styled(sign_text, sign_style));
        } else {
            let number = format!("{:>width$} ", line_idx + 1, width = gutter_width - 1);
            spans.push(Span::styled(number, gutter_style));
        }

        let slice = self.rope.line(line_idx);
        let line_start = self.rope.line_to_char(line_idx);
        let content_len = self.line_content_len(line_idx);
        let line_end = line_start + content_len;

        //check limited to the current line
        let first = self.search_matches.partition_point(|m| m.end <= line_start);
        let last = self.search_matches.partition_point(|m| m.start < line_end);
        let line_matches = &self.search_matches[first..last];

        let cursor_x = if is_cursor_line {
            self.display_col_of_char(line_idx, cursor_col)
        } else {
            0
        };
        let cursor_visible = is_cursor_line
            && content_width > 0
            && cursor_x >= self.scroll_left
            && cursor_x < self.scroll_left + content_width;

        let mut buf = String::new();
        let mut buf_style: Option<Style> = None;
        let mut x = 0usize;
        let mut emitted = 0usize;
        let mut char_idx = 0usize;
        let mut syntax_idx = 0usize;
        let mut changed_idx = 0usize;

        for c in slice.chars() {
            if char_idx >= content_len || c == '\n' || c == '\r' {
                break;
            }
            while syntax_idx < syntax.len() && syntax[syntax_idx].0.end <= char_idx {
                syntax_idx += 1;
            }
            if let Some(ranges) = git_changed {
                while changed_idx < ranges.len() && ranges[changed_idx].end <= char_idx {
                    changed_idx += 1;
                }
            }
            let in_changed = git_changed.is_some_and(|ranges| {
                changed_idx < ranges.len() && ranges[changed_idx].start <= char_idx
            });

            let width = if c == '\t' {
                TAB_LEN - (x % TAB_LEN)
            } else {
                UnicodeWidthChar::width(c).unwrap_or(0)
            };

            // Characters completely left of the horizontal scroll offset.
            if x + width <= self.scroll_left {
                x += width;
                char_idx += 1;
                continue;
            }
            let absolute_idx = line_start + char_idx;
            let mut style = Style::default();
            if let Some(bg) = line_bg {
                style = style.bg(bg);
            }
            if in_changed {
                style = style.bg(GIT_MOD_WORD_BG);
            }
            if let Some((range, syntax_style)) = syntax.get(syntax_idx)
                && range.contains(&char_idx)
            {
                style = style.patch(*syntax_style);
            }
            if bracket_pair
                .is_some_and(|(open, close)| absolute_idx == open || absolute_idx == close)
            {
                style = style.bg(BRACKET_BG);
            }
            if line_matches
                .iter()
                .any(|m| m.start <= absolute_idx && absolute_idx < m.end)
            {
                style = style.fg(SEARCH_FG).bg(SEARCH_BG);
            }
            if let Some(selection) = selection
                && absolute_idx >= selection.start
                && absolute_idx < selection.end
            {
                style = style.bg(SELECTION_BG);
            }
            if cursor_visible && char_idx == cursor_col {
                style = style.add_modifier(Modifier::REVERSED);
            }

            // A tab or wide char that is partially scrolled off the left edge.
            if x < self.scroll_left {
                let visible = x + width - self.scroll_left;
                if visible > content_width.saturating_sub(emitted) {
                    break;
                }
                if buf_style != Some(style) {
                    flush_span(&mut buf, &mut buf_style, &mut spans);
                    buf_style = Some(style);
                }
                buf.push_str(&" ".repeat(visible));
                emitted += visible;
                x += width;
                char_idx += 1;
                continue;
            }

            if emitted + width > content_width {
                break;
            }

            let unit = if c == '\t' {
                " ".repeat(width)
            } else {
                c.to_string()
            };

            if buf_style != Some(style) {
                flush_span(&mut buf, &mut buf_style, &mut spans);
                buf_style = Some(style);
            }
            buf.push_str(&unit);
            emitted += width;
            x += width;
            char_idx += 1;
        }

        // The cursor sits on the line ending (or the line is empty), so draw a
        // reversed space at the end of the visible content.
        if is_cursor_line && cursor_col == content_len && cursor_visible && emitted < content_width
        {
            let mut style = Style::default()
                .bg(CURSOR_LINE_BG)
                .add_modifier(Modifier::REVERSED);
            if let Some(selection) = selection
                && line_end >= selection.start
                && line_end < selection.end
            {
                style = style.bg(SELECTION_BG);
            }
            if buf_style != Some(style) {
                flush_span(&mut buf, &mut buf_style, &mut spans);
                buf_style = Some(style);
            }
            buf.push(' ');
            emitted += 1;
        }

        // Show how many baseline lines were removed at this position as a
        // compact inline decoration at the end of the anchor line.
        if let Some(deletion) = git_deletion
            && deletion.count > 0
        {
            let hint = format!(" ⋯ -{}", deletion.count);
            let hint_width = UnicodeWidthStr::width(hint.as_str());
            if emitted + hint_width <= content_width {
                let mut style = Style::default().fg(GIT_DEL_FG);
                if let Some(bg) = line_bg {
                    style = style.bg(bg);
                }
                if buf_style != Some(style) {
                    flush_span(&mut buf, &mut buf_style, &mut spans);
                    buf_style = Some(style);
                }
                buf.push_str(&hint);
                emitted += hint_width;
            }
        }

        // Paint the rest of the line so the cursor-line highlight and
        // multi-line selections both reach the right edge.
        if emitted < content_width {
            let selection_fill = selection
                .map(|selection| selection.start <= line_end && selection.end > line_end)
                .unwrap_or(false);
            let fill_style = if selection_fill {
                Some(Style::default().bg(SELECTION_BG))
            } else {
                line_bg.map(|bg| Style::default().bg(bg))
            };
            if let Some(fill_style) = fill_style {
                if buf_style != Some(fill_style) {
                    flush_span(&mut buf, &mut buf_style, &mut spans);
                    buf_style = Some(fill_style);
                }
                buf.push_str(&" ".repeat(content_width - emitted));
            }
        }

        flush_span(&mut buf, &mut buf_style, &mut spans);
        Line::from(spans)
    }
}

fn matching_close(c: char) -> Option<char> {
    match c {
        '(' => Some(')'),
        '[' => Some(']'),
        '{' => Some('}'),
        '<' => Some('>'),
        '"' => Some('"'),
        '\'' => Some('\''),
        _ => None,
    }
}

fn is_closer(c: char) -> bool {
    matches!(c, ')' | ']' | '}' | '>' | '"' | '\'')
}

fn should_pair(c: char, prev: Option<char>, _next: Option<char>) -> bool {
    match c {
        '\'' => !prev.is_some_and(|p| p.is_alphanumeric()),
        '<' => false,
        _ => true,
    }
}

//'<' => next.map_or(true, |n| n.is_alphabetic() || n == '>'),

fn leading_indent(text: &str) -> String {
    text.chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .collect()
}

fn dedent(indent: &str) -> String {
    if let Some(stripped) = indent.strip_suffix('\t') {
        stripped.to_string()
    } else {
        let spaces = indent.chars().rev().take_while(|c| *c == ' ').count();
        let remove = spaces.min(TAB_LEN);
        indent[..indent.len() - remove].to_string()
    }
}

fn git_kind_bg(kind: GitLineKind) -> Option<Color> {
    match kind {
        GitLineKind::Added => Some(GIT_ADD_LINE_BG),
        GitLineKind::Modified => Some(GIT_MOD_LINE_BG),
        GitLineKind::None => None,
    }
}

fn flush_span(buf: &mut String, style: &mut Option<Style>, spans: &mut Vec<Span<'static>>) {
    if let Some(style) = *style
        && !buf.is_empty()
    {
        spans.push(Span::styled(std::mem::take(buf), style));
    }
}

fn num_digits(mut n: usize) -> usize {
    let mut digits = 1;
    while n >= 10 {
        n /= 10;
        digits += 1;
    }
    digits
}
