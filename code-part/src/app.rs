use std::collections::{HashMap, VecDeque};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use ratatui::crossterm::event::{
    Event, KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEventKind,
};
use ratatui::layout::{Alignment, Constraint, Layout, Position, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, Paragraph};
use ratatui::{DefaultTerminal, Frame};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use super::*;

const DISK_POLL: Duration = Duration::from_millis(500);
const GIT_POLL: Duration = Duration::from_secs(10);
const GIT_DIFF_DEBOUNCE: Duration = Duration::from_millis(200);
const GIT_DIFF_POLL: Duration = Duration::from_millis(10);
const MOUSE_SCROLL_LINES: isize = 2;
const MOUSE_SCROLL_COLS: isize = 4;
const DIFF_SCROLL_LINES: isize = 3;
const PICKER_SCROLL_ITEMS: isize = 2;
// Windows terminals deliver pasted text as a burst of key events instead of a
// single Event::Paste (crossterm's Windows backend has no bracketed-paste parser).
// Coalesce such bursts so pasted text bypasses auto-pairs/auto-indent and is
// inserted once, with one undo step and one redraw.
const PASTE_BURST_IDLE: Duration = Duration::from_millis(20);
const PASTE_BURST_FALLBACK_KEYS: usize = 8;
// crossterm's `use-dev-tty` event source skips buffered parser events when the
// timeout is exactly zero, so use the smallest practical non-zero poll there.
const PASTE_DRAIN_POLL: Duration = Duration::from_millis(1);
const BG: Color = Color::Rgb(30, 30, 46);
const FG: Color = Color::Rgb(205, 214, 244);
const DIM: Color = Color::Rgb(147, 153, 178);
const ACCENT: Color = Color::Rgb(137, 180, 250);
const YELLOW: Color = Color::Rgb(249, 226, 175);
const RED: Color = Color::Rgb(243, 139, 168);
const GREEN: Color = Color::Rgb(166, 227, 161);
const BORDER: Color = Color::Rgb(88, 91, 112);

fn is_ctrl_letter(key: KeyEvent, letter: char) -> bool {
    key.modifiers.contains(KeyModifiers::CONTROL)
        && matches!(key.code, KeyCode::Char(c) if c.eq_ignore_ascii_case(&letter))
}

fn is_ctrl_shift_letter(key: KeyEvent, letter: char) -> bool {
    key.modifiers.contains(KeyModifiers::CONTROL)
        && key.modifiers.contains(KeyModifiers::SHIFT)
        && matches!(key.code, KeyCode::Char(c) if c.eq_ignore_ascii_case(&letter))
}

fn is_alt_letter(key: KeyEvent, letter: char) -> bool {
    key.modifiers.contains(KeyModifiers::ALT)
        && matches!(key.code, KeyCode::Char(c) if c.eq_ignore_ascii_case(&letter))
}

fn is_alt_shift_letter(key: KeyEvent, letter: char) -> bool {
    key.modifiers.contains(KeyModifiers::ALT)
        && key.modifiers.contains(KeyModifiers::SHIFT)
        && matches!(key.code, KeyCode::Char(c) if c.eq_ignore_ascii_case(&letter))
}

fn is_palette_key(key: KeyEvent) -> bool {
    key.code == KeyCode::F(1) || is_ctrl_shift_letter(key, 'p') || is_alt_letter(key, 'p')
}

fn is_project_search_key(key: KeyEvent) -> bool {
    key.code == KeyCode::F(3) || is_ctrl_shift_letter(key, 'f')
}

fn is_git_panel_key(key: KeyEvent) -> bool {
    is_ctrl_shift_letter(key, 'g') || is_alt_letter(key, 'g')
}

fn is_reload_key(key: KeyEvent) -> bool {
    key.code == KeyCode::F(5) || is_ctrl_shift_letter(key, 'r')
}

fn is_save_all_key(key: KeyEvent) -> bool {
    is_ctrl_shift_letter(key, 's') || is_alt_letter(key, 's')
}

fn is_reopen_key(key: KeyEvent) -> bool {
    // Ctrl+T is the legacy-terminal form of Ctrl+Shift+T (the terminal
    // collapses the Shift modifier for control chords).
    is_ctrl_shift_letter(key, 't') || is_ctrl_letter(key, 't')
}

/// Translate a key event that can represent one character of streamed paste input.
fn paste_text_char(key: &KeyEvent) -> Option<char> {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    match key.code {
        // AltGr arrives as Ctrl+Alt on Windows; plain Ctrl/Alt chords are commands.
        KeyCode::Char(c) if (!ctrl && !alt) || (ctrl && alt) => Some(c),
        // LF bytes reach the event loop as Ctrl+J when bracketed paste is off.
        KeyCode::Char('j' | 'J') if ctrl && !alt => Some('\n'),
        KeyCode::Enter => Some('\n'),
        KeyCode::Tab if !ctrl && !alt => Some('\t'),
        _ => None,
    }
}

/// Decide whether a queued key burst is terminal paste input rather than typing.
/// A clipboard match is definitive; the length fallback covers large pastes if
/// the clipboard is temporarily unavailable or split across reads.
fn pasted_burst_is_paste(text: &str, key_count: usize, clipboard: Option<&str>) -> bool {
    if key_count < 2 {
        return false;
    }
    let normalized = normalize_paste(text);
    let clipboard_matches = clipboard.is_some_and(|clip| {
        let clip = normalize_paste(clip);
        clip == normalized || (normalized.chars().count() >= 4 && clip.contains(&normalized))
    });
    clipboard_matches || key_count >= PASTE_BURST_FALLBACK_KEYS
}

/// Absorb one event into a potential paste burst. Returns false when the event
/// cannot be part of the text burst and was queued for normal handling.
fn absorb_paste_event(
    event: Event,
    burst_text: &mut String,
    replay_keys: &mut Vec<KeyEvent>,
    key_count: &mut usize,
    pending_events: &mut VecDeque<Event>,
) -> bool {
    match event {
        Event::Key(key) if key.kind == KeyEventKind::Press => {
            let Some(ch) = paste_text_char(&key) else {
                pending_events.push_back(Event::Key(key));
                return false;
            };
            burst_text.push(ch);
            *key_count += 1;
            // Only short bursts can be classified as normal typing, so there is
            // no need to retain every key event from a huge paste for replay.
            if replay_keys.len() < PASTE_BURST_FALLBACK_KEYS {
                replay_keys.push(key);
            }
            true
        }
        Event::Key(_) => true,
        other => {
            pending_events.push_back(other);
            false
        }
    }
}

struct GitDiffSchedule {
    desired: Option<gitdiff::DiffKey>,
    pending: Option<gitdiff::DiffKey>,
    pending_at: Option<Instant>,
    in_flight: Option<gitdiff::DiffKey>,
    applied: Option<gitdiff::DiffKey>,
}

fn git_baseline_changed(old: Option<&git::GitStatus>, new: Option<&git::GitStatus>) -> bool {
    match (old, new) {
        (None, None) => false,
        (Some(old), Some(new)) => {
            if old.repo_root != new.repo_root || old.branch != new.branch {
                return true;
            }
            // Only index-side entries affect the cached `git show :<path>`
            // baseline. Worktree-only status changes (e.g. saving a file) do
            // not require refetching every open tab's baseline.
            let mut old_iter = old
                .entries
                .iter()
                .filter(|entry| entry.index_status != ' ' && entry.index_status != '?');
            let mut new_iter = new
                .entries
                .iter()
                .filter(|entry| entry.index_status != ' ' && entry.index_status != '?');
            loop {
                match (old_iter.next(), new_iter.next()) {
                    (None, None) => return false,
                    (Some(a), Some(b)) if a.rel == b.rel && a.index_status == b.index_status => {}
                    _ => return true,
                }
            }
        }
        _ => true,
    }
}

fn path_is_in_repo(repo_root: &Path, path: &Path) -> bool {
    if path.starts_with(repo_root) {
        return true;
    }
    let Ok(root) = fs::canonicalize(repo_root) else {
        return false;
    };
    if let Ok(path) = fs::canonicalize(path) {
        return path.starts_with(&root);
    }
    if let (Some(parent), Some(name)) = (path.parent(), path.file_name())
        && let Ok(parent) = fs::canonicalize(parent)
    {
        return parent.join(name).starts_with(&root);
    }
    false
}

struct App {
    root: PathBuf,
    tabs: Vec<Tab>,
    layout: PaneLayout,
    picker: Option<Picker>,
    status: Status,
    confirm_quit: bool,
    show_help: bool,
    help_scroll: u16,
    jump_input: Option<String>,
    new_file_input: Option<String>,
    prompt_error: Option<String>,
    save_as: bool,
    after_save: AfterSave,
    find: Option<FindState>,
    project_search: Option<ProjectSearchState>,
    palette: Option<CommandPalette>,
    git_status: Option<git::GitStatus>,
    git_decorations: bool,
    git_baseline_epoch: u64,
    git_diff_worker: gitdiff::DiffWorker,
    git_diff_schedules: HashMap<u64, GitDiffSchedule>,
    git_panel: Option<GitPanel>,
    git_branches: Option<GitBranchPanel>,
    branch_prompt: Option<BranchPrompt>,
    git_history: Option<GitHistory>,
    git_discard_prompt: Option<git::GitEntry>,
    session_panel: Option<SessionPanel>,
    diff_view: Option<DiffView>,
    commit_prompt: Option<CommitPrompt>,
    overwrite_prompt: Option<OverwritePrompt>,
    close_prompt: Option<ClosePrompt>,
    reload_prompt: Option<ReloadPrompt>,
    external_prompt: Option<ExternalPrompt>,
    closed_tabs: Vec<ClosedTab>,
    recent_files: Vec<PathBuf>,
    clipboard: AppClipboard,
    backup_enabled: bool,
    preserve_permissions: bool,
    show_hidden: bool,
    respect_gitignore: bool,
    needs_redraw: bool,
    last_disk_check: Instant,
    last_git_check: Instant,
    quit: bool,
}

impl App {
    fn new(root: PathBuf, file: Option<PathBuf>, open_picker: bool) -> Self {
        let default_hidden = root
            .file_name()
            .is_some_and(|name| name.to_string_lossy().starts_with('.'));
        let mut show_hidden = default_hidden;
        let mut respect_gitignore = true;
        let mut recent_files = state::load_recent();
        let mut restored_from_session = false;
        let (tabs, layout, status_text) = if let Some(path) = file {
            match fs::metadata(&path) {
                Ok(meta) if meta.is_file() => match load_tab(&path) {
                    Ok(tab) => {
                        let message = format!("[OPENED][➤ {}]", status_path(&path));
                        state::remember_recent(&mut recent_files, &path);
                        (vec![tab], PaneLayout::new(), message)
                    }
                    Err(message) => (vec![empty_tab(None, false)], PaneLayout::new(), message),
                },
                Ok(_) => (
                    vec![empty_tab(None, false)],
                    PaneLayout::new(),
                    format!("[CAN'T OPEN][➤ {}: not a regular file]", status_path(&path)),
                ),
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    let message = format!(
                        "[NEW FILE][➤ {} (not on disk yet; save to create)]",
                        status_path(&path)
                    );
                    (
                        vec![empty_tab(Some(path), true)],
                        PaneLayout::new(),
                        message,
                    )
                }
                Err(e) => (
                    vec![empty_tab(None, false)],
                    PaneLayout::new(),
                    format!("[CAN'T OPEN][➤ {}: {e}]", status_path(&path)),
                ),
            }
        } else if let Some(restored) = try_restore_session(&root) {
            restored_from_session = true;
            show_hidden = restored.show_hidden.unwrap_or(show_hidden);
            respect_gitignore = restored.respect_gitignore.unwrap_or(true);
            for tab in &restored.tabs {
                if let Some(path) = tab.path.as_ref() {
                    state::remember_recent(&mut recent_files, path);
                }
            }
            let message = format!("[SESSION][➤ restored {} tab(s)]", restored.tabs.len());
            (restored.tabs, restored.layout, message)
        } else {
            let message = if open_picker {
                "[PICKER][➤ Type to filter, Alt+O / Ctrl+D folders, Alt+H hidden, Alt+I ignore]"
                    .to_string()
            } else {
                String::new()
            };
            (vec![empty_tab(None, false)], PaneLayout::new(), message)
        };
        let mut git_status = None;
        refresh_git_state(&root, &mut git_status);
        let picker = (open_picker && !restored_from_session)
            .then(|| Picker::new_with_options(&root, show_hidden, respect_gitignore));
        let now = Instant::now();
        Self {
            root,
            tabs,
            layout,
            picker,
            status: Status::new(status_text),
            confirm_quit: false,
            show_help: false,
            help_scroll: 0,
            jump_input: None,
            new_file_input: None,
            prompt_error: None,
            save_as: false,
            after_save: AfterSave::None,
            find: None,
            project_search: None,
            palette: None,
            git_status,
            git_decorations: true,
            git_baseline_epoch: 1,
            git_diff_worker: gitdiff::DiffWorker::spawn(),
            git_diff_schedules: HashMap::new(),
            git_panel: None,
            git_branches: None,
            branch_prompt: None,
            git_history: None,
            git_discard_prompt: None,
            session_panel: None,
            diff_view: None,
            commit_prompt: None,
            overwrite_prompt: None,
            close_prompt: None,
            reload_prompt: None,
            external_prompt: None,
            closed_tabs: Vec::new(),
            recent_files,
            clipboard: AppClipboard::new(),
            backup_enabled: true,
            preserve_permissions: true,
            show_hidden,
            respect_gitignore,
            needs_redraw: true,
            last_disk_check: now,
            last_git_check: now,
            quit: false,
        }
    }

    fn run_loop(&mut self, terminal: &mut DefaultTerminal) -> io::Result<()> {
        let mut last_clock = current_clock_long();
        let mut pending_events: VecDeque<Event> = VecDeque::new();
        loop {
            if self.tick() {
                self.needs_redraw = true;
            }
            let clock = current_clock_long();
            if clock != last_clock {
                last_clock = clock;
                self.needs_redraw = true;
            }
            if self.needs_redraw {
                terminal.draw(|frame| render_app(frame, self))?;
                self.needs_redraw = false;
            }
            let next_event = if let Some(event) = pending_events.pop_front() {
                event
            } else {
                let timeout = self.next_timeout().min(time_until_next_minute());
                if !event::poll(timeout)? {
                    continue;
                }
                event::read()?
            };
            self.needs_redraw = true;
            match next_event {
                Event::Key(key) if key.kind == KeyEventKind::Press => {
                    self.handle_press_key(key, &mut pending_events)?;
                }
                Event::Paste(text) => self.handle_paste(&text),
                Event::Mouse(mouse) => self.handle_mouse(mouse),
                _ => {}
            }
            if self.quit {
                self.save_session_now();
                return Ok(());
            }
        }
    }

    fn handle_press_key(
        &mut self,
        first: KeyEvent,
        pending_events: &mut VecDeque<Event>,
    ) -> io::Result<()> {
        let Some(first_char) = paste_text_char(&first) else {
            self.handle_key(first);
            return Ok(());
        };
        // Never reorder a key ahead of events already waiting to be handled.
        if !pending_events.is_empty() {
            self.handle_key(first);
            return Ok(());
        }

        let mut burst_text = String::new();
        burst_text.push(first_char);
        let mut replay_keys = Vec::with_capacity(PASTE_BURST_FALLBACK_KEYS);
        replay_keys.push(first);
        let mut key_count = 1usize;
        let mut stopped = false;

        // Drain already-queued key events; pasted text arrives as a contiguous
        // burst, while normal typing usually leaves only the single key here.
        while event::poll(PASTE_DRAIN_POLL)? {
            let event = event::read()?;
            if !absorb_paste_event(
                event,
                &mut burst_text,
                &mut replay_keys,
                &mut key_count,
                pending_events,
            ) {
                stopped = true;
                break;
            }
        }
        if key_count < 2 {
            self.handle_key(first);
            return Ok(());
        }

        // Large pastes can arrive in chunks; keep gathering while keys are still
        // flowing, skipping key-release events from the console.
        if !stopped {
            loop {
                if !event::poll(PASTE_BURST_IDLE)? {
                    break;
                }
                let event = event::read()?;
                if !absorb_paste_event(
                    event,
                    &mut burst_text,
                    &mut replay_keys,
                    &mut key_count,
                    pending_events,
                ) {
                    break;
                }
            }
        }

        // Only short bursts need clipboard comparison; longer bursts are already
        // recognized as paste and avoid an unnecessary OS clipboard round-trip.
        let clipboard = if key_count < PASTE_BURST_FALLBACK_KEYS {
            self.clipboard.paste()
        } else {
            None
        };
        if pasted_burst_is_paste(&burst_text, key_count, clipboard.as_deref()) {
            self.handle_paste(&burst_text);
        } else {
            debug_assert_eq!(replay_keys.len(), key_count);
            for key in replay_keys {
                self.handle_key(key);
            }
        }
        Ok(())
    }

    fn next_timeout(&self) -> Duration {
        let mut timeout = self.status.poll_timeout();
        timeout = timeout.min(Duration::from_millis(500));
        if self.picker.as_ref().is_some_and(|picker| picker.running) {
            timeout = timeout.min(Duration::from_millis(50));
        }
        if self
            .project_search
            .as_ref()
            .is_some_and(|search| search.scanning)
        {
            timeout = timeout.min(Duration::from_millis(50));
        }
        if let Some(find) = self.find.as_ref()
            && find.pending_refresh
        {
            let remaining = FIND_DEBOUNCE.saturating_sub(find.last_input.elapsed());
            timeout = timeout.min(remaining.max(Duration::from_millis(5)));
        }
        if let Some(diff_timeout) = self.git_diff_timeout() {
            timeout = timeout.min(diff_timeout);
        }
        timeout
    }

    fn git_diff_timeout(&self) -> Option<Duration> {
        // The worker is strictly serial and only one request is dispatched at
        // a time, so while it is busy we only need to poll for its response.
        if self
            .git_diff_schedules
            .values()
            .any(|schedule| schedule.in_flight.is_some())
        {
            return Some(GIT_DIFF_POLL);
        }
        let now = Instant::now();
        let mut timeout: Option<Duration> = None;
        let mut pending_due = false;
        for schedule in self.git_diff_schedules.values() {
            if schedule.in_flight.is_none()
                && let (Some(pending), Some(deadline)) = (&schedule.pending, schedule.pending_at)
                && schedule.desired.as_ref() == Some(pending)
            {
                let remaining = deadline.saturating_duration_since(now);
                if remaining.is_zero() {
                    pending_due = true;
                } else {
                    timeout = Some(timeout.map_or(remaining, |current| current.min(remaining)));
                }
            }
        }
        if pending_due {
            timeout = Some(Duration::from_millis(1));
        }
        timeout
    }

    fn apply_git_status(&mut self, new: Option<git::GitStatus>) -> bool {
        self.apply_git_status_with(new, false)
    }

    fn apply_git_status_with(
        &mut self,
        new: Option<git::GitStatus>,
        invalidate_baseline: bool,
    ) -> bool {
        let baseline_changed =
            invalidate_baseline || git_baseline_changed(self.git_status.as_ref(), new.as_ref());
        let status_changed = self.git_status != new;
        self.git_status = new;
        if baseline_changed {
            self.git_baseline_epoch = self.git_baseline_epoch.wrapping_add(1);
        }
        status_changed
    }

    fn tick(&mut self) -> bool {
        let mut redraw = self.status.expire();
        if let Some(picker) = self.picker.as_mut()
            && picker.tick()
        {
            redraw = true;
        }
        if let Some(search) = self.project_search.as_mut()
            && search.poll()
        {
            redraw = true;
        }
        if let Some(find) = self.find.as_ref()
            && find.pending_refresh
            && find.last_input.elapsed() >= FIND_DEBOUNCE
        {
            let active = self.layout.active_tab();
            if let Some(find) = self.find.as_mut() {
                let editor = &mut self.tabs[active].editor;
                refresh_find(editor, find);
            }
            redraw = true;
        }
        if self.last_disk_check.elapsed() >= DISK_POLL {
            self.last_disk_check = Instant::now();
            if !self.has_modal() {
                let active = self.layout.active_tab();
                let mut found = None;
                if active < self.tabs.len() && self.tabs[active].disk_changed() {
                    found = Some(active);
                }
                if found.is_none() {
                    for (index, tab) in self.tabs.iter().enumerate() {
                        if index != active && tab.disk_changed() {
                            found = Some(index);
                            break;
                        }
                    }
                }
                if let Some(index) = found
                    && let Some(path) = self.tabs[index].path.clone()
                {
                    let dirty = self.tabs[index].dirty;
                    self.external_prompt = Some(ExternalPrompt {
                        tab: index,
                        path: path.clone(),
                        dirty,
                    });
                    self.status.set(format!(
                        "[DISK][➤ {} changed on disk (r reload / k keep local)]",
                        status_path(&path)
                    ));
                    redraw = true;
                }
            }
        }
        if self.last_git_check.elapsed() >= GIT_POLL {
            self.last_git_check = Instant::now();
            let new = git::status(&self.root).ok();
            if self.apply_git_status(new) {
                if let Some(panel) = self.git_panel.as_mut() {
                    let len = self
                        .git_status
                        .as_ref()
                        .map(|status| status.entries.len())
                        .unwrap_or(0);
                    if len == 0 {
                        panel.selected = 0;
                    } else if panel.selected >= len {
                        panel.selected = len - 1;
                    }
                }
                redraw = true;
            }
        }
        redraw |= self.sync_git_diff();
        redraw
    }

    fn sync_git_diff(&mut self) -> bool {
        let mut redraw = false;
        let now = Instant::now();

        while let Some(response) = self.git_diff_worker.try_recv() {
            let key = response.key;
            let Some(schedule) = self.git_diff_schedules.get_mut(&key.editor_id) else {
                continue;
            };
            if schedule.in_flight.as_ref() == Some(&key) {
                schedule.in_flight = None;
            }
            if schedule.desired.as_ref() != Some(&key) {
                continue;
            }
            let Some(tab) = self
                .tabs
                .iter_mut()
                .find(|tab| tab.editor.instance_id() == key.editor_id)
            else {
                continue;
            };
            if tab.editor.revision() != key.revision
                || !tab.path.as_ref().is_some_and(|path| path == &key.path)
            {
                continue;
            }
            match response.markers {
                Some(markers) => tab.editor.set_git_markers(markers),
                None => tab.editor.clear_git_markers(),
            }
            schedule.applied = Some(key);
            schedule.pending = None;
            schedule.pending_at = None;
            redraw = true;
        }

        let repo_root = self
            .git_status
            .as_ref()
            .map(|status| status.repo_root.clone());
        let epoch = self.git_baseline_epoch;
        let mut desired_keys: Vec<gitdiff::DiffKey> = Vec::new();
        for tab in self.tabs.iter_mut() {
            let enabled = self.git_decorations
                && match (tab.path.as_deref(), repo_root.as_ref()) {
                    (Some(path), Some(root)) => path_is_in_repo(root, path),
                    _ => false,
                };
            if tab.editor.git_gutter_enabled() != enabled {
                tab.editor.set_git_gutter(enabled);
                if !enabled {
                    tab.editor.clear_git_markers();
                }
                redraw = true;
            }
            if !enabled {
                continue;
            }
            let Some(path) = tab.path.clone() else {
                continue;
            };
            let Some(root) = repo_root.as_ref() else {
                continue;
            };
            desired_keys.push(gitdiff::DiffKey {
                editor_id: tab.editor.instance_id(),
                revision: tab.editor.revision(),
                epoch,
                repo_root: root.clone(),
                path,
            });
        }
        self.git_diff_schedules
            .retain(|editor_id, _| desired_keys.iter().any(|key| key.editor_id == *editor_id));
        for key in &desired_keys {
            let schedule = self
                .git_diff_schedules
                .entry(key.editor_id)
                .or_insert_with(|| GitDiffSchedule {
                    desired: None,
                    pending: None,
                    pending_at: None,
                    in_flight: None,
                    applied: None,
                });
            if schedule.desired.as_ref() == Some(key) {
                continue;
            }
            let previous = schedule.desired.replace(key.clone());
            let immediate = schedule.applied.is_none()
                || previous.as_ref().is_some_and(|prev| {
                    prev.epoch != key.epoch
                        || prev.path != key.path
                        || prev.repo_root != key.repo_root
                        || prev.editor_id != key.editor_id
                });
            if schedule.in_flight.as_ref() == Some(key) || schedule.applied.as_ref() == Some(key) {
                schedule.pending = None;
                schedule.pending_at = None;
            } else {
                schedule.pending = Some(key.clone());
                schedule.pending_at = Some(if immediate {
                    now
                } else {
                    now + GIT_DIFF_DEBOUNCE
                });
            }
        }

        // Dispatch one debounced snapshot at a time, active tab first, so a
        // session with many large files never queues redundant buffers or
        // blocks input/redraw while the background worker is busy.
        if self
            .git_diff_schedules
            .values()
            .any(|schedule| schedule.in_flight.is_some())
        {
            return redraw;
        }
        let active_editor_id = self
            .tabs
            .get(self.layout.active_tab())
            .map(|tab| tab.editor.instance_id());
        let mut order: Vec<u64> = desired_keys.iter().map(|key| key.editor_id).collect();
        if let Some(active_id) = active_editor_id
            && let Some(position) = order.iter().position(|id| *id == active_id)
        {
            order.swap(0, position);
        }
        for editor_id in order {
            let due_key = match self.git_diff_schedules.get(&editor_id) {
                Some(schedule) if schedule.in_flight.is_none() => {
                    match (&schedule.pending, schedule.pending_at) {
                        (Some(key), Some(deadline))
                            if now >= deadline && schedule.desired.as_ref() == Some(key) =>
                        {
                            Some(key.clone())
                        }
                        _ => None,
                    }
                }
                _ => None,
            };
            let Some(key) = due_key else {
                continue;
            };
            let Some(tab_index) = self
                .tabs
                .iter()
                .position(|tab| tab.editor.instance_id() == key.editor_id)
            else {
                continue;
            };
            if self.tabs[tab_index].editor.len_bytes() > gitdiff::MAX_DIFF_BYTES {
                self.tabs[tab_index].editor.clear_git_markers();
                if let Some(schedule) = self.git_diff_schedules.get_mut(&editor_id) {
                    schedule.applied = Some(key);
                    schedule.pending = None;
                    schedule.pending_at = None;
                }
                redraw = true;
                // This snapshot needed no worker work; try the next tab.
                continue;
            }
            let text = self.tabs[tab_index].editor.text();
            self.git_diff_worker.submit(key.clone(), text);
            if let Some(schedule) = self.git_diff_schedules.get_mut(&editor_id) {
                schedule.in_flight = Some(key);
                schedule.pending = None;
                schedule.pending_at = None;
            }
            break;
        }
        redraw
    }

    fn persist_session_now(&self) -> Result<(), String> {
        save_session_state(
            &self.root,
            &self.tabs,
            &self.layout,
            self.show_hidden,
            self.respect_gitignore,
        )
    }

    fn save_session_now(&mut self) {
        let _ = self.persist_session_now();
    }

    fn save_opts(&self) -> storage::SaveOptions {
        save_options(self.backup_enabled, self.preserve_permissions)
    }

    fn refresh_git(&mut self) {
        self.refresh_git_inner(false);
    }

    /// Refresh status after an action that mutates the Git index, forcing all
    /// cached index baselines to be re-read even if porcelain status is unchanged.
    fn refresh_git_invalidate(&mut self) {
        self.refresh_git_inner(true);
    }

    fn refresh_git_inner(&mut self, invalidate_baseline: bool) {
        let new = git::status(&self.root).ok();
        self.apply_git_status_with(new, invalidate_baseline);
        self.last_git_check = Instant::now();
        let len = self
            .git_status
            .as_ref()
            .map(|status| status.entries.len())
            .unwrap_or(0);
        if let Some(panel) = self.git_panel.as_mut() {
            if len == 0 {
                panel.selected = 0;
            } else if panel.selected >= len {
                panel.selected = len - 1;
            }
        }
    }

    fn has_modal(&self) -> bool {
        self.confirm_quit
            || self.show_help
            || self.picker.is_some()
            || self.jump_input.is_some()
            || self.new_file_input.is_some()
            || self.find.is_some()
            || self.project_search.is_some()
            || self.palette.is_some()
            || self.git_panel.is_some()
            || self.git_branches.is_some()
            || self.branch_prompt.is_some()
            || self.git_history.is_some()
            || self.git_discard_prompt.is_some()
            || self.session_panel.is_some()
            || self.diff_view.is_some()
            || self.commit_prompt.is_some()
            || self.overwrite_prompt.is_some()
            || self.close_prompt.is_some()
            || self.reload_prompt.is_some()
            || self.external_prompt.is_some()
    }

    fn begin_save_as(&mut self, tab_index: usize, after: AfterSave, message: impl Into<String>) {
        self.layout.set_active_tab(tab_index);
        self.save_as = true;
        self.after_save = after;
        self.new_file_input = Some(String::new());
        self.prompt_error = None;
        self.status.set(message);
    }

    fn begin_new_file_prompt(&mut self) {
        self.save_as = false;
        self.after_save = AfterSave::None;
        self.new_file_input = Some(String::new());
        self.prompt_error = None;
        self.status
            .set("[NEW FILE][➤ Enter name to create new file]");
    }

    fn request_quit(&mut self) {
        self.picker = None;
        self.new_file_input = None;
        self.prompt_error = None;
        self.save_as = false;
        self.after_save = AfterSave::None;
        self.jump_input = None;
        self.find = None;
        self.project_search = None;
        self.palette = None;
        self.git_panel = None;
        self.git_branches = None;
        self.branch_prompt = None;
        self.git_history = None;
        self.git_discard_prompt = None;
        self.session_panel = None;
        self.diff_view = None;
        self.commit_prompt = None;
        self.overwrite_prompt = None;
        self.close_prompt = None;
        self.reload_prompt = None;
        self.external_prompt = None;
        self.show_help = false;
        if self.tabs.iter().any(|tab| tab.dirty) {
            self.confirm_quit = true;
            self.status
                .set("[UNSAVED][➤ y save all / n discard all / Esc cancel]");
        } else {
            self.quit = true;
        }
    }
}

pub fn run(
    terminal: &mut DefaultTerminal,
    root: PathBuf,
    file: Option<PathBuf>,
    open_picker: bool,
) -> io::Result<()> {
    let _terminal_features = TerminalFeatures::enable()?;
    let mut app = App::new(root, file, open_picker);
    app.run_loop(terminal)
}
impl App {
    fn handle_key(&mut self, key: KeyEvent) {
        if is_ctrl_letter(key, 'q') {
            self.request_quit();
            return;
        }
        if self.external_prompt.is_some() {
            self.handle_external_key(key);
            return;
        }
        if self.git_discard_prompt.is_some() {
            self.handle_git_discard_key(key);
            return;
        }
        if self.overwrite_prompt.is_some() {
            self.handle_overwrite_key(key);
            return;
        }
        if self.close_prompt.is_some() {
            self.handle_close_prompt_key(key);
            return;
        }
        if self.reload_prompt.is_some() {
            self.handle_reload_prompt_key(key);
            return;
        }
        if self.confirm_quit {
            self.handle_confirm_quit_key(key);
            return;
        }
        if self.show_help {
            match key.code {
                KeyCode::Esc => self.show_help = false,
                KeyCode::Char('h') if is_ctrl_letter(key, 'h') => self.show_help = false,
                KeyCode::Up | KeyCode::Char('k') => {
                    self.help_scroll = self.help_scroll.saturating_sub(1);
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    self.help_scroll = self.help_scroll.saturating_add(1);
                }
                KeyCode::PageUp => {
                    self.help_scroll = self.help_scroll.saturating_sub(10);
                }
                KeyCode::PageDown => {
                    self.help_scroll = self.help_scroll.saturating_add(10);
                }
                KeyCode::Home => self.help_scroll = 0,
                KeyCode::End => self.help_scroll = u16::MAX / 2,
                _ => {}
            }
            return;
        }
        if self.palette.is_some() {
            self.handle_palette_key_event(key);
            return;
        }
        if self.project_search.is_some() {
            self.handle_project_search_key(key);
            return;
        }
        if self.commit_prompt.is_some() {
            self.handle_commit_key(key);
            return;
        }
        if self.branch_prompt.is_some() {
            self.handle_branch_prompt_key(key);
            return;
        }
        if self.diff_view.is_some() {
            self.handle_diff_key(key);
            return;
        }
        if self.git_history.is_some() {
            self.handle_git_history_key(key);
            return;
        }
        if self.git_branches.is_some() {
            self.handle_git_branches_key(key);
            return;
        }
        if self.session_panel.is_some() {
            self.handle_session_panel_key(key);
            return;
        }
        if self.git_panel.is_some() {
            self.handle_git_panel_key(key);
            return;
        }
        if self.new_file_input.is_some() {
            self.handle_name_input_key(key);
            return;
        }
        if self.jump_input.is_some() {
            self.handle_jump_key(key);
            return;
        }
        if self.find.is_some() {
            self.handle_find_key(key);
            return;
        }
        if self.picker.is_some() {
            self.handle_picker_key_event(key);
            return;
        }

        if is_ctrl_letter(key, 'h') {
            self.show_help = true;
            self.help_scroll = 0;
            return;
        }
        if is_palette_key(key) {
            self.open_palette();
            return;
        }
        if is_project_search_key(key) {
            self.project_search = Some(ProjectSearchState::new());
            self.status
                .set("[PROJECT][➤ Type query, Enter search, Tab replace, Ctrl+E/R/B flags]");
            return;
        }
        if is_reopen_key(key) {
            self.reopen_closed_tab();
            return;
        }
        if is_reload_key(key) {
            self.reload_active_tab();
            return;
        }
        if is_save_all_key(key) {
            self.continue_save_all();
            return;
        }

        if is_horizontal_split_key(key) {
            self.status.set(
                self.layout
                    .split_active(SplitAxis::Horizontal, self.tabs.len()),
            );
            return;
        }
        if is_vertical_split_key(key) {
            self.status.set(
                self.layout
                    .split_active(SplitAxis::Vertical, self.tabs.len()),
            );
            return;
        }

        if is_alt_shift_letter(key, 'u') {
            self.move_active_line(true);
            return;
        }
        if is_alt_shift_letter(key, 'd') {
            self.move_active_line(false);
            return;
        }
        if is_alt_letter(key, 'c') {
            self.toggle_active_comment();
            return;
        }
        if is_alt_letter(key, 'd') {
            self.duplicate_active_line();
            return;
        }
        if is_alt_letter(key, 't') {
            self.trim_active_whitespace();
            return;
        }
        if key.modifiers.contains(KeyModifiers::ALT)
            && matches!(key.code, KeyCode::Up | KeyCode::Down)
            && key.modifiers.contains(KeyModifiers::SHIFT)
        {
            self.move_active_line(key.code == KeyCode::Up);
            return;
        }

        if key.modifiers.contains(KeyModifiers::ALT)
            && matches!(key.code, KeyCode::Char('w') | KeyCode::Char('W'))
        {
            if self.layout.close_active_pane() {
                self.status.set(format!(
                    "[SPLIT][➤ Closed pane ({} left)]",
                    self.layout.pane_count()
                ));
                self.save_session_now();
            } else {
                self.status.set("[SPLIT][➤ Only 1 pane open]");
            }
            return;
        }

        if key.modifiers.contains(KeyModifiers::ALT) && self.layout.move_focus_by_key(key.code) {
            let title = self.tabs[self.layout.active_tab()].title();
            self.status.set(format!(
                "[PANE {}][➤ {title}]",
                self.layout.active_position() + 1
            ));
            return;
        }

        if matches!(key.code, KeyCode::F(8))
            || (key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char(' '))
        {
            let active = self.layout.active_tab();
            self.tabs[active].editor.toggle_select_mode();
            if self.tabs[active].editor.select_mode() {
                self.status
                    .set("[SELECT][➤ Arrows extend, F8/Ctrl+Space/Esc exits]");
            } else {
                self.status.set("[SELECT][➤ off]");
            }
            return;
        }

        let tab_delta = if key.code == KeyCode::BackTab {
            Some(-1isize)
        } else if key.modifiers.contains(KeyModifiers::CONTROL) {
            match key.code {
                KeyCode::Char(c) if c.eq_ignore_ascii_case(&'p') => Some(-1isize),
                KeyCode::Char(c) if c.eq_ignore_ascii_case(&'y') => Some(1isize),
                KeyCode::PageUp => Some(-1isize),
                KeyCode::PageDown => Some(1isize),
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
            if self.tabs.len() > 1 {
                let active = self.layout.active_tab();
                let next =
                    ((active as isize + delta).rem_euclid(self.tabs.len() as isize)) as usize;
                self.layout.set_active_tab(next);
                self.status
                    .set(format!("[TAB][➤ {}]", self.tabs[next].title()));
                self.save_session_now();
            }
            return;
        }

        if is_ctrl_letter(key, 'w') {
            let active = self.layout.active_tab();
            if self.tabs.len() <= 1 && self.layout.is_split() {
                self.layout.close_active_pane();
                self.status.set("[SPLIT][➤ Closed split pane]");
            } else if self.tabs.len() <= 1 {
                self.status.set("[TABS][➤ Can't close the last tab]");
            } else if self.tabs[active].dirty {
                self.close_prompt = Some(ClosePrompt { tab: active });
            } else if let Some(message) = close_tab_at(
                &mut self.tabs,
                &mut self.layout,
                active,
                &mut self.closed_tabs,
            ) {
                self.status.set(message);
                self.save_session_now();
            }
            return;
        }

        if is_git_panel_key(key) {
            self.open_git_status_panel();
            return;
        }
        if is_ctrl_letter(key, 'f') {
            let active = self.layout.active_tab();
            self.tabs[active].editor.clear_search_matches();
            self.tabs[active].editor.cancel_selection();
            self.find = Some(FindState::new(false, false));
            self.status
                .set("[FIND][➤ Type to find, Tab replace, Ctrl+E/R/B flags, Alt+Enter all]");
            return;
        }
        if is_ctrl_letter(key, 'g') {
            let active = self.layout.active_tab();
            self.tabs[active].editor.clear_search_matches();
            self.tabs[active].editor.cancel_selection();
            self.find = Some(FindState::new(true, false));
            self.status
                .set("[GLOBAL][➤ Type to find, Tab replace, Enter replaces all, Alt+Enter all]");
            return;
        }
        if is_ctrl_letter(key, 'j') {
            self.jump_input = Some(String::new());
            return;
        }
        if is_ctrl_letter(key, 'o') {
            self.picker = Some(Picker::new_with_options(
                &self.root,
                self.show_hidden,
                self.respect_gitignore,
            ));
            self.status.set(
                "[PICKER][➤ Type to filter, Alt+O / Ctrl+D folders, Alt+H hidden, Alt+I ignore]",
            );
            return;
        }
        if is_ctrl_letter(key, 'n') {
            self.begin_new_file_prompt();
            return;
        }
        if is_ctrl_letter(key, 's') {
            self.request_save_active();
            return;
        }
        if is_ctrl_letter(key, 'a') {
            let active = self.layout.active_tab();
            self.tabs[active].editor.select_all();
            return;
        }

        let copy_shortcut = key.modifiers.contains(KeyModifiers::CONTROL)
            && (matches!(key.code, KeyCode::Insert)
                || matches!(key.code, KeyCode::Char(c) if c.eq_ignore_ascii_case(&'c')));
        if copy_shortcut {
            let active = self.layout.active_tab();
            if let Some(text) = self.tabs[active].editor.selected_text() {
                self.clipboard.copy(&text);
                self.status.set("[COPIED]");
            }
            return;
        }

        let paste_shortcut = (key.modifiers.contains(KeyModifiers::CONTROL)
            && matches!(key.code, KeyCode::Char(c) if c.eq_ignore_ascii_case(&'v')))
            || (key.modifiers.contains(KeyModifiers::SHIFT) && key.code == KeyCode::Insert);
        if paste_shortcut {
            match self.clipboard.paste() {
                Some(text) => {
                    let active = self.layout.active_tab();
                    if self.tabs[active].editor.insert_str(&normalize_paste(&text)) {
                        self.tabs[active].dirty = true;
                    }
                }
                None => self
                    .status
                    .set("[PASTE][➤ No clipboard; use terminal paste]"),
            }
            return;
        }

        if is_ctrl_letter(key, 'z') {
            let active = self.layout.active_tab();
            if self.tabs[active].editor.undo() {
                self.tabs[active].dirty = true;
                self.status.set("[UNDO][➤ Change reverted]");
            } else {
                self.status.set("[UNDO][➤ Nothing to undo]");
            }
            return;
        }
        if is_ctrl_letter(key, 'r') {
            let active = self.layout.active_tab();
            if self.tabs[active].editor.redo() {
                self.tabs[active].dirty = true;
                self.status.set("[REDO][➤ Change re-applied]");
            } else {
                self.status.set("[REDO][➤ Nothing to redo]");
            }
            return;
        }

        let active = self.layout.active_tab();
        if self.tabs[active].editor.input(key) {
            self.tabs[active].dirty = true;
        }
    }

    fn handle_picker_key_event(&mut self, key: KeyEvent) {
        if is_ctrl_letter(key, 'n')
            && !self
                .picker
                .as_ref()
                .is_some_and(|picker| picker.is_folder_mode())
        {
            self.picker = None;
            self.begin_new_file_prompt();
            return;
        }
        let action = {
            let Some(picker) = self.picker.as_mut() else {
                return;
            };
            let action = handle_picker_key(picker, key, &self.root);
            self.show_hidden = picker.show_hidden;
            self.respect_gitignore = picker.respect_gitignore;
            action
        };
        match action {
            PickerAction::Stay => {
                if is_folder_toggle_key(key) {
                    let folder_mode = self
                        .picker
                        .as_ref()
                        .is_some_and(|picker| picker.is_folder_mode());
                    if folder_mode {
                        self.status
                            .set("[FOLDERS][➤ Type path (~/), / Tab, Enter choose]");
                    } else {
                        self.status.set(
                            "[PICKER][➤ Type to filter, Alt+O / Ctrl+D folders, Alt+H hidden, Alt+I ignore]",
                        );
                    }
                } else if is_alt_letter(key, 'h') {
                    self.status.set(format!(
                        "[PICKER][➤ hidden files {}]",
                        if self.show_hidden { "on" } else { "off" }
                    ));
                } else if is_alt_letter(key, 'i') {
                    self.status.set(format!(
                        "[PICKER][➤ .gitignore filtering {}]",
                        if self.respect_gitignore { "on" } else { "off" }
                    ));
                }
            }
            PickerAction::Close => {
                self.picker = None;
                self.status.set("[PICKER][➤ closed]");
            }
            PickerAction::Open(path) => {
                let mut active = self.layout.active_tab();
                match open_path_in_tabs(&mut self.tabs, &mut active, path.clone()) {
                    Ok(message) => {
                        self.layout.set_active_tab(active);
                        state::remember_recent(&mut self.recent_files, &path);
                        self.picker = None;
                        self.status.set(message);
                        self.save_session_now();
                    }
                    Err(message) => self.status.set(message),
                }
            }
            PickerAction::SelectRoot(new_root) => {
                let resolved = fs::canonicalize(&new_root).unwrap_or(new_root);
                self.root = resolved;
                self.refresh_git();
                self.picker = Some(Picker::new_with_options(
                    &self.root,
                    self.show_hidden,
                    self.respect_gitignore,
                ));
                self.status
                    .set(format!("[ROOT][➤ {}]", status_path(&self.root)));
            }
        }
    }

    fn handle_paste(&mut self, text: &str) {
        if self.external_prompt.is_some()
            || self.overwrite_prompt.is_some()
            || self.close_prompt.is_some()
            || self.reload_prompt.is_some()
            || self.confirm_quit
            || self.show_help
            || self.git_discard_prompt.is_some()
            || (self.git_branches.is_some() && self.branch_prompt.is_none())
            || self.git_history.is_some()
            || self.session_panel.is_some()
        {
            return;
        }
        let normalized = normalize_paste(text);
        if let Some(prompt) = self.branch_prompt.as_mut() {
            let filtered = normalized.replace('\n', " ");
            if prompt.name.chars().count() + filtered.chars().count() < 200 {
                prompt.name.push_str(&filtered);
                prompt.error = None;
            }
            return;
        }
        if let Some(prompt) = self.commit_prompt.as_mut() {
            let filtered = normalized.replace('\n', " ");
            if prompt.message.chars().count() + filtered.chars().count() < 2000 {
                prompt.message.push_str(&filtered);
            }
            return;
        }
        if let Some(palette) = self.palette.as_mut() {
            palette.query.push_str(&normalized.replace('\n', " "));
            palette.selected = 0;
            return;
        }
        if let Some(search) = self.project_search.as_mut() {
            if search.confirm_replace {
                return;
            }
            let filtered = normalized.replace('\n', " ");
            if search.field == FindField::Query {
                search.query.push_str(&filtered);
                search.dirty_query = true;
            } else {
                search.replacement.push_str(&filtered);
            }
            return;
        }
        if let Some(find) = self.find.as_mut() {
            let filtered = normalized.replace('\n', " ");
            find.active_text_mut().push_str(&filtered);
            if find.field == FindField::Query {
                schedule_find_refresh(find);
            }
            return;
        }
        if let Some(buf) = self.new_file_input.as_mut() {
            let filtered = normalized.replace('\n', " ");
            if buf.len() + filtered.len() < 256 {
                buf.push_str(&filtered);
                self.prompt_error = None;
            }
            return;
        }
        if let Some(buf) = self.jump_input.as_mut() {
            let digits: String = normalized
                .chars()
                .filter(|c| c.is_ascii_digit())
                .take(9usize.saturating_sub(buf.len()))
                .collect();
            buf.push_str(&digits);
            return;
        }
        if let Some(picker) = self.picker.as_mut() {
            let filtered = normalized.replace('\n', " ");
            picker.push_str(&filtered);
            return;
        }
        if self.diff_view.is_some() || self.git_panel.is_some() {
            return;
        }
        let active = self.layout.active_tab();
        if self.tabs[active].editor.insert_str(&normalized) {
            self.tabs[active].dirty = true;
        }
    }

    fn handle_modal_scroll(&mut self, kind: MouseEventKind) -> bool {
        let (vertical, horizontal) = match kind {
            MouseEventKind::ScrollUp => (-1isize, false),
            MouseEventKind::ScrollDown => (1, false),
            MouseEventKind::ScrollLeft | MouseEventKind::ScrollRight => (0, true),
            _ => return false,
        };
        if let Some(view) = self.diff_view.as_mut() {
            if !horizontal {
                let max_scroll = view.lines.len().saturating_sub(1) as isize;
                view.scroll = (view.scroll as isize + vertical * DIFF_SCROLL_LINES)
                    .clamp(0, max_scroll) as usize;
            }
            return true;
        }
        if let Some(picker) = self.picker.as_mut() {
            if !horizontal {
                let delta = vertical * PICKER_SCROLL_ITEMS;
                if picker.is_folder_mode() {
                    if let PickerMode::Folders(fb) = &mut picker.mode {
                        fb.move_selection(delta);
                    }
                } else {
                    picker.move_selection(delta);
                }
            }
            return true;
        }
        false
    }

    fn handle_mouse(&mut self, mouse: event::MouseEvent) {
        if self.handle_modal_scroll(mouse.kind) || self.has_modal() {
            return;
        }
        let position = Position::new(mouse.column, mouse.row);
        let mut switched_pane = false;
        if self.layout.is_split()
            && matches!(mouse.kind, MouseEventKind::Down(MouseButton::Left))
            && let Some(idx) = self.layout.focus_at_position(position)
        {
            switched_pane = true;
            let title = self.tabs[self.layout.active_tab()].title();
            self.status.set(format!("[PANE {}][➤ {title}]", idx + 1));
        }
        let active = self.layout.active_tab();
        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                let char_idx = if switched_pane {
                    if let Some(pane) = self.layout.active_pane()
                        && let Some((scroll_top, scroll_left)) = pane.last_scroll
                    {
                        let inner = Block::bordered()
                            .border_type(BorderType::Rounded)
                            .inner(pane.rect);
                        self.tabs[active].editor.char_at_position_with_scroll(
                            inner,
                            scroll_top,
                            scroll_left,
                            position,
                        )
                    } else {
                        self.tabs[active].editor.char_at_position(position)
                    }
                } else {
                    self.tabs[active].editor.char_at_position(position)
                };
                if let Some(char_idx) = char_idx {
                    self.tabs[active].editor.cancel_selection();
                    self.tabs[active].editor.move_cursor_to(char_idx);
                    self.tabs[active].editor.start_selection();
                }
            }
            MouseEventKind::Drag(MouseButton::Left) => {
                if let Some(char_idx) = self.tabs[active].editor.char_at_position(position) {
                    self.tabs[active].editor.extend_selection_to(char_idx);
                }
            }
            MouseEventKind::Up(MouseButton::Left) => {}
            MouseEventKind::ScrollUp => self.tabs[active].editor.scroll_lines(-MOUSE_SCROLL_LINES),
            MouseEventKind::ScrollDown => self.tabs[active].editor.scroll_lines(MOUSE_SCROLL_LINES),
            MouseEventKind::ScrollLeft => self.tabs[active].editor.scroll_cols(-MOUSE_SCROLL_COLS),
            MouseEventKind::ScrollRight => self.tabs[active].editor.scroll_cols(MOUSE_SCROLL_COLS),
            _ => {}
        }
    }
}
impl App {
    fn handle_confirm_quit_key(&mut self, key: KeyEvent) {
        let plain = !key.modifiers.contains(KeyModifiers::CONTROL)
            && !key.modifiers.contains(KeyModifiers::ALT);
        match key.code {
            KeyCode::Char(c) if plain && c.eq_ignore_ascii_case(&'y') => {
                self.confirm_quit = false;
                let opts = self.save_opts();
                match save_dirty_named_tabs(&mut self.tabs, opts) {
                    Ok(unnamed) if unnamed.is_empty() => {
                        self.quit = true;
                    }
                    Ok(unnamed) => {
                        self.begin_save_as(
                            unnamed[0],
                            AfterSave::Quit,
                            format!("[SAVE AS][➤ Tab {} has no name]", unnamed[0] + 1),
                        );
                    }
                    Err(message) => self.status.set(message),
                }
            }
            KeyCode::Char(c) if plain && c.eq_ignore_ascii_case(&'n') => {
                self.confirm_quit = false;
                self.quit = true;
            }
            KeyCode::Esc => {
                self.confirm_quit = false;
                self.status.set("[QUIT][➤ cancelled]");
            }
            _ => {}
        }
    }

    fn handle_external_key(&mut self, key: KeyEvent) {
        let plain = !key.modifiers.contains(KeyModifiers::CONTROL)
            && !key.modifiers.contains(KeyModifiers::ALT);
        let reload = key.code == KeyCode::Enter
            || matches!(key.code, KeyCode::Char(c) if plain && c.eq_ignore_ascii_case(&'r'));
        let keep = key.code == KeyCode::Esc
            || matches!(key.code, KeyCode::Char(c) if plain && c.eq_ignore_ascii_case(&'k'));
        if reload {
            let prompt = self.external_prompt.take().unwrap();
            if prompt.tab >= self.tabs.len() {
                return;
            }
            let result = self.tabs[prompt.tab].reload();
            match result {
                Ok(message) => {
                    self.status.set(message);
                    self.save_session_now();
                }
                Err(message) => {
                    self.status.set(message);
                    self.external_prompt = Some(prompt);
                }
            }
        } else if keep {
            let prompt = self.external_prompt.take().unwrap();
            if prompt.tab < self.tabs.len() {
                self.tabs[prompt.tab].disk_stamp = storage::file_stamp(&prompt.path);
                // Keeping the local buffer after an external change leaves it
                // out of sync with the file on disk. Mark it dirty so saving
                // overwrites the disk version and closing still warns.
                self.tabs[prompt.tab].dirty = true;
                self.status.set(format!(
                    "[DISK][➤ kept local buffer for {}]",
                    status_path(&prompt.path)
                ));
            }
        }
    }

    fn handle_overwrite_key(&mut self, key: KeyEvent) {
        let plain = !key.modifiers.contains(KeyModifiers::CONTROL)
            && !key.modifiers.contains(KeyModifiers::ALT);
        let confirm = key.code == KeyCode::Enter
            || matches!(key.code, KeyCode::Char(c) if plain && c.eq_ignore_ascii_case(&'y'));
        let cancel = key.code == KeyCode::Esc
            || matches!(key.code, KeyCode::Char(c) if plain && c.eq_ignore_ascii_case(&'n'));
        if confirm {
            let prompt = self.overwrite_prompt.take().unwrap();
            self.save_as = false;
            match self.perform_save_to(prompt.tab, &prompt.path, prompt.save_as) {
                Ok(message) => self.on_save_success(prompt.tab, &prompt.path, message),
                Err(message) => {
                    self.after_save = AfterSave::None;
                    self.status.set(message);
                }
            }
        } else if cancel {
            self.overwrite_prompt = None;
            self.save_as = false;
            self.after_save = AfterSave::None;
            self.status.set("[SAVE AS][➤ canceled]");
        }
    }

    fn handle_close_prompt_key(&mut self, key: KeyEvent) {
        let plain = !key.modifiers.contains(KeyModifiers::CONTROL)
            && !key.modifiers.contains(KeyModifiers::ALT);
        match key.code {
            KeyCode::Char(c) if plain && c.eq_ignore_ascii_case(&'y') => {
                let prompt = self.close_prompt.take().unwrap();
                let index = prompt.tab;
                if index >= self.tabs.len() {
                    return;
                }
                if self.tabs[index].path.is_none() {
                    self.begin_save_as(
                        index,
                        AfterSave::CloseTab(index),
                        format!("[SAVE AS][➤ Save tab {} to close]", index + 1),
                    );
                    return;
                }
                let path = self.tabs[index].path.clone().unwrap();
                if self.tabs[index].disk_changed() {
                    let dirty = self.tabs[index].dirty;
                    self.external_prompt = Some(ExternalPrompt {
                        tab: index,
                        path: path.clone(),
                        dirty,
                    });
                    self.status.set(format!(
                        "[DISK][➤ {} changed on disk before save (r reload / k keep local)]",
                        status_path(&path)
                    ));
                    return;
                }
                match self.perform_save_to(index, &path, false) {
                    Ok(message) => {
                        self.after_save = AfterSave::CloseTab(index);
                        self.on_save_success(index, &path, message);
                    }
                    Err(message) => self.status.set(message),
                }
            }
            KeyCode::Char(c) if plain && c.eq_ignore_ascii_case(&'n') => {
                let prompt = self.close_prompt.take().unwrap();
                if let Some(message) = close_tab_at(
                    &mut self.tabs,
                    &mut self.layout,
                    prompt.tab,
                    &mut self.closed_tabs,
                ) {
                    self.status.set(message);
                    self.save_session_now();
                }
            }
            KeyCode::Esc => {
                self.close_prompt = None;
                self.status.set("[TAB][➤ close cancelled]");
            }
            _ => {}
        }
    }

    fn handle_reload_prompt_key(&mut self, key: KeyEvent) {
        let plain = !key.modifiers.contains(KeyModifiers::CONTROL)
            && !key.modifiers.contains(KeyModifiers::ALT);
        let confirm = key.code == KeyCode::Enter
            || matches!(key.code, KeyCode::Char(c) if plain && c.eq_ignore_ascii_case(&'y'));
        let cancel = key.code == KeyCode::Esc
            || matches!(key.code, KeyCode::Char(c) if plain && c.eq_ignore_ascii_case(&'n'));
        if confirm {
            let prompt = self.reload_prompt.take().unwrap();
            if prompt.tab < self.tabs.len() {
                match self.tabs[prompt.tab].reload() {
                    Ok(message) => {
                        self.status.set(message);
                        self.save_session_now();
                    }
                    Err(message) => self.status.set(message),
                }
            }
        } else if cancel {
            self.reload_prompt = None;
            self.status.set("[RELOAD][➤ cancelled]");
        }
    }

    fn handle_name_input_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Enter => {
                let input = self.new_file_input.take().unwrap_or_default();
                if input.trim().is_empty() {
                    self.prompt_error = Some("Name can't be empty".to_string());
                    self.status.set(if self.save_as {
                        "[SAVE AS][➤ Name can't be empty]"
                    } else {
                        "[NEW FILE][➤ Name can't be empty]"
                    });
                    self.new_file_input = Some(input);
                    return;
                }
                self.prompt_error = None;
                if self.save_as {
                    let active = self.layout.active_tab();
                    match workspace::resolve_workspace_path(&self.root, &input) {
                        Ok(target) => {
                            if target.is_dir() {
                                let error = format!("{} is a directory", status_path(&target));
                                self.prompt_error = Some(error.clone());
                                self.status.set(format!("[SAVE AS][➤ {error}]"));
                                self.new_file_input = Some(input);
                                return;
                            }
                            if let Some(other) =
                                other_tab_index_for_path(&self.tabs, active, &target)
                            {
                                let error = format!(
                                    "{} is open in tab {}",
                                    status_path(&target),
                                    other + 1
                                );
                                self.prompt_error = Some(error.clone());
                                self.status.set(format!("[SAVE AS][➤ {error}]"));
                                self.new_file_input = Some(input);
                                return;
                            }
                            if target.exists() {
                                self.save_as = false;
                                self.overwrite_prompt = Some(OverwritePrompt {
                                    tab: active,
                                    path: target,
                                    save_as: true,
                                });
                            } else {
                                self.save_as = false;
                                match self.perform_save_to(active, &target, true) {
                                    Ok(message) => {
                                        self.on_save_success(active, &target, message);
                                    }
                                    Err(message) => {
                                        self.save_as = true;
                                        let reason = message
                                            .strip_prefix("[PROMIX][➤ Save Failed: ")
                                            .and_then(|text| text.strip_suffix(']'))
                                            .unwrap_or(&message)
                                            .to_string();
                                        self.prompt_error = Some(reason);
                                        self.new_file_input = Some(input);
                                        self.status.set(message);
                                    }
                                }
                            }
                        }
                        Err(error) => {
                            self.prompt_error = Some(error.clone());
                            self.status.set(format!("[SAVE AS][➤ {error}]"));
                            self.new_file_input = Some(input);
                        }
                    }
                } else {
                    let mut active = self.layout.active_tab();
                    match create_file_in_tabs(&self.root, &mut self.tabs, &mut active, &input) {
                        Ok(message) => {
                            self.layout.set_active_tab(active);
                            self.status.set(message);
                        }
                        Err(reason) => {
                            let message = format!("[NEW FILE][➤ {reason}]");
                            self.prompt_error = Some(reason);
                            self.status.set(message);
                            self.new_file_input = Some(input);
                        }
                    }
                }
            }
            KeyCode::Esc => {
                self.new_file_input = None;
                self.prompt_error = None;
                self.save_as = false;
                self.after_save = AfterSave::None;
                self.status.set("[CANCELED][➤ File name]");
            }
            KeyCode::Backspace => {
                self.prompt_error = None;
                if let Some(buf) = self.new_file_input.as_mut() {
                    buf.pop();
                }
            }
            KeyCode::Char(c)
                if !key.modifiers.contains(KeyModifiers::CONTROL)
                    && !key.modifiers.contains(KeyModifiers::ALT) =>
            {
                self.prompt_error = None;
                if let Some(buf) = self.new_file_input.as_mut()
                    && buf.len() < 256
                {
                    buf.push(c);
                }
            }
            _ => {}
        }
    }

    fn handle_jump_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Enter => {
                let input = self.jump_input.take().unwrap_or_default();
                let active = self.layout.active_tab();
                let total = self.tabs[active].editor.len_lines();
                match input.parse::<usize>() {
                    Ok(n) if (1..=total).contains(&n) => {
                        self.tabs[active].editor.goto_line(n - 1);
                        self.status.set(format!("[JUMPED-ON][➤ {n}]"));
                    }
                    _ => {
                        self.status.set(if input.is_empty() {
                            format!("[INVALID][➤ 1-{total}]")
                        } else {
                            format!("[INVALID-LINE][➤ No line {input} (1-{total})]")
                        });
                    }
                }
            }
            KeyCode::Esc => {
                self.jump_input = None;
                self.status.set("[CANCELED][➤ Jump to line]");
            }
            KeyCode::Backspace => {
                if let Some(buf) = self.jump_input.as_mut() {
                    buf.pop();
                }
            }
            KeyCode::Char(c)
                if c.is_ascii_digit()
                    && !key.modifiers.contains(KeyModifiers::CONTROL)
                    && !key.modifiers.contains(KeyModifiers::ALT) =>
            {
                if let Some(buf) = self.jump_input.as_mut()
                    && buf.len() < 9
                {
                    buf.push(c);
                }
            }
            _ => {}
        }
    }
}
impl App {
    fn handle_find_key(&mut self, key: KeyEvent) {
        if key.code == KeyCode::Esc {
            let active = self.layout.active_tab();
            self.find = None;
            self.tabs[active].editor.clear_search_matches();
            self.tabs[active].editor.cancel_selection();
            self.status.set("[CANCELED][➤ Find]");
            return;
        }
        if is_ctrl_letter(key, 'e') {
            let flag = if let Some(state) = self.find.as_mut() {
                state.exact = !state.exact;
                schedule_find_refresh(state);
                state.exact
            } else {
                return;
            };
            self.status.set(format!(
                "[FIND][➤ case-sensitive {}]",
                if flag { "on" } else { "off" }
            ));
            return;
        }
        if is_ctrl_letter(key, 'r') {
            let flag = if let Some(state) = self.find.as_mut() {
                state.regex_mode = !state.regex_mode;
                schedule_find_refresh(state);
                state.regex_mode
            } else {
                return;
            };
            self.status.set(format!(
                "[FIND][➤ regex {}]",
                if flag { "on" } else { "off" }
            ));
            return;
        }
        if is_ctrl_letter(key, 'b') {
            let flag = if let Some(state) = self.find.as_mut() {
                state.whole_word = !state.whole_word;
                schedule_find_refresh(state);
                state.whole_word
            } else {
                return;
            };
            self.status.set(format!(
                "[FIND][➤ whole word {}]",
                if flag { "on" } else { "off" }
            ));
            return;
        }
        let active = self.layout.active_tab();
        if key.modifiers.contains(KeyModifiers::ALT) && key.code == KeyCode::Enter {
            let pending = self
                .find
                .as_ref()
                .is_some_and(|state| state.pending_refresh);
            if pending && let Some(state) = self.find.as_mut() {
                refresh_find(&mut self.tabs[active].editor, state);
            }
            self.find_replace_all();
            return;
        }
        match key.code {
            KeyCode::Enter => {
                let mut global_replace = false;
                let mut replaced = false;
                let mut status_message: Option<String> = None;
                {
                    let editor = &mut self.tabs[active].editor;
                    let Some(state) = self.find.as_mut() else {
                        return;
                    };
                    if state.pending_refresh {
                        refresh_find(editor, state);
                    }
                    if state.query.is_empty() {
                        status_message = Some("[FIND][➤ Type something to find first]".to_string());
                    } else if state.global && state.field == FindField::Replace {
                        global_replace = true;
                    } else if state.global {
                        state.field = FindField::Replace;
                        status_message = Some(format!(
                            "[GLOBAL][➤ {} match(es). Type replacement, Enter replaces all",
                            state.matches.len()
                        ));
                    } else if state.field == FindField::Query {
                        let next = match state.index {
                            Some(index) if !state.matches.is_empty() => {
                                (index + 1) % state.matches.len()
                            }
                            _ => first_match_at_or_after(editor, state, true).unwrap_or(0),
                        };
                        if state.matches.is_empty() {
                            status_message = Some("[FIND][➤ No matches]".to_string());
                        } else {
                            let range = state.matches[next].clone();
                            move_to_match(editor, &range);
                            state.index = Some(next);
                            let line = editor.rope().char_to_line(range.start) + 1;
                            status_message = Some(format!(
                                "[{}/{}][➤ line {}]",
                                next + 1,
                                state.matches.len(),
                                line
                            ));
                        }
                    } else if let Some(index) = current_match(editor, state) {
                        if editor.is_read_only() {
                            status_message =
                                Some("[READ ONLY][➤ Disable read-only to replace]".to_string());
                        } else {
                            let range = state.matches[index].clone();
                            let line = editor.rope().char_to_line(range.start) + 1;
                            let replaced_len = range.end - range.start;
                            let replacement_len = state.replacement.chars().count();
                            move_to_match(editor, &range);
                            editor.insert_str(&state.replacement);
                            replaced = true;
                            state.matches.remove(index);
                            let delta = replacement_len as isize - replaced_len as isize;
                            if delta != 0 {
                                for m in &mut state.matches[index..] {
                                    m.start = (m.start as isize + delta) as usize;
                                    m.end = (m.end as isize + delta) as usize;
                                }
                            }
                            editor.set_search_matches(state.matches.clone());
                            editor.cancel_selection();
                            if let Some(next) = state.matches.get(index).cloned() {
                                move_to_match(editor, &next);
                                state.index = Some(index);
                                status_message = Some(format!(
                                    "[REPLACED][➤ line {}][{} match(es) left]",
                                    line,
                                    state.matches.len()
                                ));
                            } else {
                                state.index = None;
                                status_message = Some(format!("[REPLACED][➤ line {}][done]", line));
                            }
                        }
                    } else {
                        status_message = Some("[FIND][➤ No matches]".to_string());
                    }
                }
                if replaced {
                    self.tabs[active].dirty = true;
                }
                if let Some(message) = status_message {
                    self.status.set(message);
                }
                if global_replace {
                    self.find_replace_all();
                }
            }
            KeyCode::Tab | KeyCode::BackTab => {
                if let Some(state) = self.find.as_mut() {
                    state.field = match state.field {
                        FindField::Query => FindField::Replace,
                        FindField::Replace => FindField::Query,
                    };
                }
            }
            KeyCode::Backspace => {
                if let Some(state) = self.find.as_mut() {
                    state.active_text_mut().pop();
                    if state.field == FindField::Query {
                        schedule_find_refresh(state);
                    }
                }
            }
            KeyCode::Char(c)
                if !key.modifiers.contains(KeyModifiers::CONTROL)
                    && !key.modifiers.contains(KeyModifiers::ALT) =>
            {
                if let Some(state) = self.find.as_mut() {
                    state.active_text_mut().push(c);
                    if state.field == FindField::Query {
                        schedule_find_refresh(state);
                    }
                }
            }
            _ => {}
        }
    }

    fn find_replace_all(&mut self) {
        let active = self.layout.active_tab();
        if self.tabs[active].editor.is_read_only() {
            self.status
                .set("[READ ONLY][➤ Disable read-only to replace]");
            return;
        }
        let Some((matches, replacement, truncated)) = self.find.as_ref().map(|state| {
            (
                state.matches.clone(),
                state.replacement.clone(),
                state.truncated,
            )
        }) else {
            return;
        };
        if matches.is_empty() {
            self.status.set("[FIND][➤ No matches]");
            return;
        }
        let mut total = 0usize;
        for m in matches.iter().rev() {
            self.tabs[active].editor.move_cursor_to(m.start);
            self.tabs[active].editor.start_selection();
            self.tabs[active].editor.extend_selection_to(m.end);
            if self.tabs[active].editor.insert_str(&replacement) {
                total += 1;
            }
        }
        self.tabs[active].editor.cancel_selection();
        self.tabs[active].editor.clear_search_matches();
        if total > 0 {
            self.tabs[active].dirty = true;
        }
        self.find = None;
        let suffix = if truncated {
            " (match limit reached)"
        } else {
            ""
        };
        self.status.set(format!(
            "[GLOBAL][➤ Replaced {total} occurrence(s){suffix}]"
        ));
    }
}
impl App {
    fn handle_project_search_key(&mut self, key: KeyEvent) {
        if self
            .project_search
            .as_ref()
            .is_some_and(|state| state.confirm_replace)
        {
            let plain = !key.modifiers.contains(KeyModifiers::CONTROL)
                && !key.modifiers.contains(KeyModifiers::ALT);
            let confirm = key.code == KeyCode::Enter
                || matches!(key.code, KeyCode::Char(c) if plain && c.eq_ignore_ascii_case(&'y'));
            let cancel = key.code == KeyCode::Esc
                || matches!(key.code, KeyCode::Char(c) if plain && c.eq_ignore_ascii_case(&'n'));
            if confirm {
                self.apply_project_replace();
            } else if cancel && let Some(state) = self.project_search.as_mut() {
                state.confirm_replace = false;
            }
            return;
        }
        if key.code == KeyCode::Esc {
            self.project_search = None;
            self.status.set("[PROJECT][➤ closed]");
            return;
        }
        if is_ctrl_letter(key, 'e') {
            self.project_toggle_flag(0);
            return;
        }
        if is_ctrl_letter(key, 'r') {
            self.project_toggle_flag(1);
            return;
        }
        if is_ctrl_letter(key, 'b') {
            self.project_toggle_flag(2);
            return;
        }
        match key.code {
            KeyCode::Enter => {
                let field = self.project_search.as_ref().map(|state| state.field);
                match field {
                    Some(FindField::Query) => {
                        let (empty, should_start, has_results) = {
                            let Some(state) = self.project_search.as_ref() else {
                                return;
                            };
                            (
                                state.query.is_empty(),
                                state.dirty_query || !state.searched,
                                !state.results.is_empty(),
                            )
                        };
                        if empty {
                            self.status.set("[PROJECT][➤ Type a query first]");
                        } else if should_start {
                            self.start_project_search();
                        } else if has_results {
                            self.open_project_result();
                        } else {
                            self.status.set("[PROJECT][➤ No matches]");
                        }
                    }
                    Some(FindField::Replace) => {
                        let action = {
                            let Some(state) = self.project_search.as_ref() else {
                                return;
                            };
                            if state.query.is_empty() {
                                0
                            } else if state.dirty_query || !state.searched {
                                1
                            } else if state.results.is_empty() {
                                2
                            } else {
                                3
                            }
                        };
                        match action {
                            0 => self.status.set("[PROJECT][➤ Type a query first]"),
                            1 => self.start_project_search(),
                            2 => self.status.set("[PROJECT][➤ No matches]"),
                            3 => {
                                if let Some(state) = self.project_search.as_mut() {
                                    state.confirm_replace = true;
                                    state.error = None;
                                }
                            }
                            _ => {}
                        }
                    }
                    None => {}
                }
            }
            KeyCode::Tab | KeyCode::BackTab => {
                let should_start = if let Some(state) = self.project_search.as_mut() {
                    state.field = match state.field {
                        FindField::Query => FindField::Replace,
                        FindField::Replace => FindField::Query,
                    };
                    !state.query.is_empty()
                        && (state.dirty_query || !state.searched)
                        && state.field == FindField::Replace
                } else {
                    false
                };
                if should_start {
                    self.start_project_search();
                }
            }
            KeyCode::Backspace => {
                if let Some(state) = self.project_search.as_mut() {
                    state.active_text_mut().pop();
                    if state.field == FindField::Query {
                        state.dirty_query = true;
                    }
                }
            }
            KeyCode::Char(c)
                if !key.modifiers.contains(KeyModifiers::CONTROL)
                    && !key.modifiers.contains(KeyModifiers::ALT) =>
            {
                if let Some(state) = self.project_search.as_mut() {
                    state.active_text_mut().push(c);
                    if state.field == FindField::Query {
                        state.dirty_query = true;
                    }
                }
            }
            KeyCode::Up => {
                if let Some(state) = self.project_search.as_mut() {
                    state.selected = state.selected.saturating_sub(1);
                }
            }
            KeyCode::Down => {
                if let Some(state) = self.project_search.as_mut()
                    && !state.results.is_empty()
                {
                    state.selected = (state.selected + 1).min(state.results.len() - 1);
                }
            }
            KeyCode::PageUp => {
                if let Some(state) = self.project_search.as_mut() {
                    state.selected = state.selected.saturating_sub(10);
                }
            }
            KeyCode::PageDown => {
                if let Some(state) = self.project_search.as_mut()
                    && !state.results.is_empty()
                {
                    state.selected = (state.selected + 10).min(state.results.len() - 1);
                }
            }
            KeyCode::Home => {
                if let Some(state) = self.project_search.as_mut() {
                    state.selected = 0;
                }
            }
            KeyCode::End => {
                if let Some(state) = self.project_search.as_mut() {
                    state.selected = state.results.len().saturating_sub(1);
                }
            }
            _ => {}
        }
    }

    fn project_toggle_flag(&mut self, which: u8) {
        let restart = if let Some(state) = self.project_search.as_mut() {
            match which {
                0 => state.exact_case = !state.exact_case,
                1 => state.regex_mode = !state.regex_mode,
                _ => state.whole_word = !state.whole_word,
            }
            state.dirty_query = true;
            state.searched && !state.query.is_empty()
        } else {
            return;
        };
        if restart {
            self.start_project_search();
        }
    }

    fn start_project_search(&mut self) {
        let root = self.root.clone();
        let hidden = self.show_hidden;
        let respect = self.respect_gitignore;
        let started = if let Some(state) = self.project_search.as_mut() {
            if state.query.is_empty() {
                state.error = Some("query is empty".to_string());
                false
            } else {
                state.start(&root, hidden, respect);
                true
            }
        } else {
            false
        };
        if started {
            self.status.set("[PROJECT][➤ Searching...]");
        }
    }

    fn apply_project_replace(&mut self) {
        let opts = self.save_opts();
        let touched: Vec<PathBuf> = self
            .project_search
            .as_ref()
            .map(|state| {
                let mut paths = Vec::new();
                for result in &state.results {
                    if !paths.contains(&result.path) {
                        paths.push(result.path.clone());
                    }
                }
                paths
            })
            .unwrap_or_default();
        let result = {
            let Some(state) = self.project_search.as_mut() else {
                return;
            };
            state.confirm_replace = false;
            project_replace_all(state, opts)
        };
        match result {
            Ok(message) => {
                self.status.set(message);
                for tab in self.tabs.iter_mut() {
                    if tab.dirty || tab.new_file {
                        continue;
                    }
                    if let Some(path) = tab.path.as_ref()
                        && touched.iter().any(|p| same_file(p, path))
                    {
                        let _ = tab.reload();
                    }
                }
                self.refresh_git();
                self.save_session_now();
                let root = self.root.clone();
                let hidden = self.show_hidden;
                let respect = self.respect_gitignore;
                if let Some(state) = self.project_search.as_mut()
                    && !state.query.is_empty()
                {
                    state.start(&root, hidden, respect);
                }
            }
            Err(error) => self.status.set(format!("[PROJECT][➤ {error}]")),
        }
    }

    fn open_project_result(&mut self) {
        let Some(result) = self
            .project_search
            .as_ref()
            .and_then(|state| state.results.get(state.selected))
            .cloned()
        else {
            self.status.set("[PROJECT][➤ No result selected]");
            return;
        };
        self.project_search = None;
        let line = result.line;
        let mut active = self.layout.active_tab();
        match open_path_in_tabs(&mut self.tabs, &mut active, result.path.clone()) {
            Ok(_) => {
                self.layout.set_active_tab(active);
                state::remember_recent(&mut self.recent_files, &result.path);
                self.tabs[active].editor.goto_line_column(line, 0);
                self.status.set(format!(
                    "[PROJECT][➤ {}:{}]",
                    status_path(&result.path),
                    line + 1
                ));
                self.save_session_now();
            }
            Err(message) => self.status.set(message),
        }
    }

    fn open_palette(&mut self) {
        let commands = build_palette_commands(&self.recent_files, self.git_status.is_some());
        self.palette = Some(CommandPalette::new(commands));
    }

    fn handle_palette_key_event(&mut self, key: KeyEvent) {
        let outcome = match self.palette.as_mut() {
            Some(palette) => handle_palette_key(palette, key),
            None => return,
        };
        match outcome {
            PaletteOutcome::Stay => {}
            PaletteOutcome::Close => self.palette = None,
            PaletteOutcome::Run(action) => {
                self.palette = None;
                self.execute_palette_action(action);
            }
        }
    }

    fn selected_git_entry(&self) -> Option<git::GitEntry> {
        let panel = self.git_panel.as_ref()?;
        let status = self.git_status.as_ref()?;
        status.entries.get(panel.selected).cloned()
    }

    fn handle_git_panel_key(&mut self, key: KeyEvent) {
        let plain = !key.modifiers.contains(KeyModifiers::CONTROL)
            && !key.modifiers.contains(KeyModifiers::ALT);
        if key.code == KeyCode::Esc
            || (plain && matches!(key.code, KeyCode::Char(c) if c.eq_ignore_ascii_case(&'q')))
        {
            self.git_panel = None;
            return;
        }
        let len = self
            .git_status
            .as_ref()
            .map(|status| status.entries.len())
            .unwrap_or(0);
        match key.code {
            KeyCode::Char('r') if plain => {
                self.refresh_git_invalidate();
            }
            KeyCode::Up => {
                if let Some(panel) = self.git_panel.as_mut() {
                    panel.selected = panel.selected.saturating_sub(1);
                }
            }
            KeyCode::Down => {
                if let Some(panel) = self.git_panel.as_mut()
                    && len > 0
                {
                    panel.selected = (panel.selected + 1).min(len - 1);
                }
            }
            KeyCode::PageUp => {
                if let Some(panel) = self.git_panel.as_mut() {
                    panel.selected = panel.selected.saturating_sub(10);
                }
            }
            KeyCode::PageDown => {
                if let Some(panel) = self.git_panel.as_mut()
                    && len > 0
                {
                    panel.selected = (panel.selected + 10).min(len - 1);
                }
            }
            KeyCode::Home => {
                if let Some(panel) = self.git_panel.as_mut() {
                    panel.selected = 0;
                }
            }
            KeyCode::End => {
                if let Some(panel) = self.git_panel.as_mut() {
                    panel.selected = len.saturating_sub(1);
                }
            }
            KeyCode::Enter => {
                if let Some(entry) = self.selected_git_entry()
                    && self.open_path_action(entry.path)
                {
                    self.git_panel = None;
                }
            }
            KeyCode::Char('d') if plain => {
                if let Some(entry) = self.selected_git_entry() {
                    self.open_git_diff_entry(&entry);
                }
            }
            KeyCode::Char('s') if plain => {
                if let Some(entry) = self.selected_git_entry() {
                    self.stage_git_entry(&entry);
                }
            }
            KeyCode::Char('S') if plain => self.stage_all_git(),
            KeyCode::Char('u') if plain => {
                if let Some(entry) = self.selected_git_entry() {
                    self.unstage_git_entry(&entry);
                }
            }
            KeyCode::Char('U') if plain => self.unstage_all_git(),
            KeyCode::Char('x') if plain => self.open_git_discard_for_selected(),
            KeyCode::Char('c') if plain => {
                self.open_commit_prompt();
            }
            KeyCode::Char('b') if plain => {
                self.open_git_branches();
            }
            KeyCode::Char('l') if plain => {
                self.open_git_history();
            }
            _ => {}
        }
    }

    fn git_repo_root(&mut self) -> Option<PathBuf> {
        self.refresh_git();
        self.git_status
            .as_ref()
            .map(|status| status.repo_root.clone())
    }

    fn stage_all_git(&mut self) {
        let Some(repo_root) = self.git_repo_root() else {
            self.status
                .set("[GIT][➤ Not a git repository or git unavailable]");
            return;
        };
        match git::stage_all(&repo_root) {
            Ok(message) => {
                self.status.set(message);
                if let Some(panel) = self.git_panel.as_mut() {
                    panel.error = None;
                }
                self.refresh_git_invalidate();
            }
            Err(error) => {
                self.status.set(format!("[GIT][➤ {error}]"));
                if let Some(panel) = self.git_panel.as_mut() {
                    panel.error = Some(error);
                }
            }
        }
    }

    fn unstage_all_git(&mut self) {
        let Some(repo_root) = self.git_repo_root() else {
            self.status
                .set("[GIT][➤ Not a git repository or git unavailable]");
            return;
        };
        match git::unstage_all(&repo_root) {
            Ok(message) => {
                self.status.set(message);
                if let Some(panel) = self.git_panel.as_mut() {
                    panel.error = None;
                }
                self.refresh_git_invalidate();
            }
            Err(error) => {
                self.status.set(format!("[GIT][➤ {error}]"));
                if let Some(panel) = self.git_panel.as_mut() {
                    panel.error = Some(error);
                }
            }
        }
    }

    fn open_git_discard_for_active(&mut self) {
        let active = self.layout.active_tab();
        let Some(path) = self.tabs[active].path.clone() else {
            self.status.set("[GIT][➤ Current tab has no file]");
            return;
        };
        self.refresh_git();
        let Some(status) = self.git_status.clone() else {
            self.status
                .set("[GIT][➤ Not a git repository or git unavailable]");
            return;
        };
        let entry = status
            .entries
            .iter()
            .find(|entry| same_file(&entry.path, &path))
            .cloned();
        match entry {
            Some(entry) => self.open_git_discard_prompt(entry),
            None => self.status.set("[GIT][➤ No changes for current file]"),
        }
    }

    fn open_git_discard_for_selected(&mut self) {
        if let Some(entry) = self.selected_git_entry() {
            self.open_git_discard_prompt(entry);
        }
    }

    fn open_git_discard_prompt(&mut self, entry: git::GitEntry) {
        let rel = entry.rel.clone();
        self.git_discard_prompt = Some(entry);
        self.status.set(format!(
            "[GIT][➤ Discard changes to {rel}? y/Enter confirm, n/Esc cancel]"
        ));
    }

    fn handle_git_discard_key(&mut self, key: KeyEvent) {
        let plain = !key.modifiers.contains(KeyModifiers::CONTROL)
            && !key.modifiers.contains(KeyModifiers::ALT);
        if key.code == KeyCode::Esc
            || (plain && matches!(key.code, KeyCode::Char('n') | KeyCode::Char('N')))
        {
            self.git_discard_prompt = None;
            self.status.set("[GIT][➤ discard cancelled]");
            return;
        }
        if key.code == KeyCode::Enter
            || (plain && matches!(key.code, KeyCode::Char('y') | KeyCode::Char('Y')))
        {
            let Some(entry) = self.git_discard_prompt.take() else {
                return;
            };
            let Some(repo_root) = self
                .git_status
                .as_ref()
                .map(|status| status.repo_root.clone())
            else {
                self.status
                    .set("[GIT][➤ Not a git repository or git unavailable]");
                return;
            };
            match git::discard(&repo_root, &entry) {
                Ok(message) => {
                    self.status.set(message);
                    if let Some(panel) = self.git_panel.as_mut() {
                        panel.error = None;
                    }
                    self.refresh_git_invalidate();
                }
                Err(error) => {
                    self.status.set(format!("[GIT][➤ {error}]"));
                    if let Some(panel) = self.git_panel.as_mut() {
                        panel.error = Some(error);
                    }
                }
            }
        }
    }

    fn open_git_branches(&mut self) {
        let Some(repo_root) = self.git_repo_root() else {
            self.status
                .set("[GIT][➤ Not a git repository or git unavailable]");
            return;
        };
        match git::branches(&repo_root) {
            Ok(branches) => {
                let selected = branches.iter().position(|b| b.current).unwrap_or(0);
                let count = branches.len();
                self.git_branches = Some(GitBranchPanel {
                    branches,
                    selected,
                    error: None,
                });
                self.status.set(format!(
                    "[GIT][➤ {count} branch(es) · Enter switch · n new · r refresh · Esc close]"
                ));
            }
            Err(error) => self.status.set(format!("[GIT][➤ {error}]")),
        }
    }

    fn reload_git_branches(&mut self) {
        if self.git_branches.is_none() {
            return;
        }
        self.refresh_git();
        let Some(repo_root) = self
            .git_status
            .as_ref()
            .map(|status| status.repo_root.clone())
        else {
            if let Some(panel) = self.git_branches.as_mut() {
                panel.error = Some("not a git repository".to_string());
            }
            return;
        };
        match git::branches(&repo_root) {
            Ok(branches) => {
                let current = branches.iter().position(|b| b.current).unwrap_or(0);
                if let Some(panel) = self.git_branches.as_mut() {
                    let selected_name = panel.branches.get(panel.selected).map(|b| b.name.clone());
                    panel.branches = branches;
                    panel.selected = selected_name
                        .and_then(|name| panel.branches.iter().position(|b| b.name == name))
                        .unwrap_or(current)
                        .min(panel.branches.len().saturating_sub(1));
                    panel.error = None;
                }
            }
            Err(error) => {
                if let Some(panel) = self.git_branches.as_mut() {
                    panel.error = Some(error);
                }
            }
        }
    }

    fn handle_git_branches_key(&mut self, key: KeyEvent) {
        let plain = !key.modifiers.contains(KeyModifiers::CONTROL)
            && !key.modifiers.contains(KeyModifiers::ALT);
        if key.code == KeyCode::Esc
            || (plain && matches!(key.code, KeyCode::Char(c) if c.eq_ignore_ascii_case(&'q')))
        {
            self.git_branches = None;
            return;
        }
        let len = self
            .git_branches
            .as_ref()
            .map(|panel| panel.branches.len())
            .unwrap_or(0);
        match key.code {
            KeyCode::Up => {
                if let Some(panel) = self.git_branches.as_mut() {
                    panel.selected = panel.selected.saturating_sub(1);
                }
            }
            KeyCode::Down => {
                if let Some(panel) = self.git_branches.as_mut()
                    && len > 0
                {
                    panel.selected = (panel.selected + 1).min(len - 1);
                }
            }
            KeyCode::PageUp => {
                if let Some(panel) = self.git_branches.as_mut() {
                    panel.selected = panel.selected.saturating_sub(10);
                }
            }
            KeyCode::PageDown => {
                if let Some(panel) = self.git_branches.as_mut()
                    && len > 0
                {
                    panel.selected = (panel.selected + 10).min(len - 1);
                }
            }
            KeyCode::Home => {
                if let Some(panel) = self.git_branches.as_mut() {
                    panel.selected = 0;
                }
            }
            KeyCode::End => {
                if let Some(panel) = self.git_branches.as_mut() {
                    panel.selected = len.saturating_sub(1);
                }
            }
            KeyCode::Char('r') if plain => self.reload_git_branches(),
            KeyCode::Char('n') if plain => {
                self.branch_prompt = Some(BranchPrompt {
                    name: String::new(),
                    error: None,
                });
                self.status
                    .set("[GIT][➤ Type new branch name, Enter create, Esc cancel]");
            }
            KeyCode::Enter => {
                let Some(branch) = self
                    .git_branches
                    .as_ref()
                    .and_then(|panel| panel.branches.get(panel.selected))
                    .cloned()
                else {
                    return;
                };
                if branch.current {
                    self.status
                        .set(format!("[GIT][➤ Already on branch {}]", branch.name));
                    return;
                }
                let Some(repo_root) = self
                    .git_status
                    .as_ref()
                    .map(|status| status.repo_root.clone())
                else {
                    return;
                };
                match git::switch_branch(&repo_root, &branch.name) {
                    Ok(message) => {
                        self.status.set(message);
                        self.refresh_git_invalidate();
                        self.reload_git_branches();
                    }
                    Err(error) => {
                        self.status.set(format!("[GIT][➤ {error}]"));
                        if let Some(panel) = self.git_branches.as_mut() {
                            panel.error = Some(error);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn handle_branch_prompt_key(&mut self, key: KeyEvent) {
        if key.code == KeyCode::Esc {
            self.branch_prompt = None;
            self.status.set("[GIT][➤ branch creation cancelled]");
            return;
        }
        match key.code {
            KeyCode::Enter => {
                let name = self
                    .branch_prompt
                    .as_ref()
                    .map(|prompt| prompt.name.trim().to_string())
                    .unwrap_or_default();
                if name.is_empty() {
                    if let Some(prompt) = self.branch_prompt.as_mut() {
                        prompt.error = Some("branch name can't be empty".to_string());
                    }
                    return;
                }
                let Some(repo_root) = self
                    .git_status
                    .as_ref()
                    .map(|status| status.repo_root.clone())
                    .or_else(|| git::repo_root(&self.root).ok())
                else {
                    if let Some(prompt) = self.branch_prompt.as_mut() {
                        prompt.error = Some("not a git repository".to_string());
                    }
                    return;
                };
                match git::create_branch(&repo_root, &name) {
                    Ok(message) => {
                        self.branch_prompt = None;
                        self.status.set(message);
                        self.refresh_git_invalidate();
                        self.reload_git_branches();
                        if let Some(panel) = self.git_branches.as_mut() {
                            panel.selected = panel
                                .branches
                                .iter()
                                .position(|branch| branch.current)
                                .unwrap_or(0);
                        }
                    }
                    Err(error) => {
                        if let Some(prompt) = self.branch_prompt.as_mut() {
                            prompt.error = Some(error);
                        }
                    }
                }
            }
            KeyCode::Backspace => {
                if let Some(prompt) = self.branch_prompt.as_mut() {
                    prompt.name.pop();
                    prompt.error = None;
                }
            }
            KeyCode::Char(c)
                if !key.modifiers.contains(KeyModifiers::CONTROL)
                    && !key.modifiers.contains(KeyModifiers::ALT) =>
            {
                if let Some(prompt) = self.branch_prompt.as_mut()
                    && prompt.name.chars().count() < 200
                {
                    prompt.name.push(c);
                    prompt.error = None;
                }
            }
            _ => {}
        }
    }

    fn open_git_history(&mut self) {
        let Some(repo_root) = self.git_repo_root() else {
            self.status
                .set("[GIT][➤ Not a git repository or git unavailable]");
            return;
        };
        match git::history(&repo_root) {
            Ok(commits) => {
                let count = commits.len();
                self.git_history = Some(GitHistory {
                    commits,
                    selected: 0,
                    error: None,
                });
                self.status.set(format!(
                    "[GIT][➤ history: {count} commit(s) · Enter view diff · r refresh · Esc close]"
                ));
            }
            Err(error) => self.status.set(format!("[GIT][➤ {error}]")),
        }
    }

    fn reload_git_history(&mut self) {
        if self.git_history.is_none() {
            return;
        }
        self.refresh_git();
        let Some(repo_root) = self
            .git_status
            .as_ref()
            .map(|status| status.repo_root.clone())
        else {
            if let Some(panel) = self.git_history.as_mut() {
                panel.error = Some("not a git repository".to_string());
            }
            return;
        };
        match git::history(&repo_root) {
            Ok(commits) => {
                if let Some(panel) = self.git_history.as_mut() {
                    panel.commits = commits;
                    panel.selected = panel.selected.min(panel.commits.len().saturating_sub(1));
                    panel.error = None;
                }
            }
            Err(error) => {
                if let Some(panel) = self.git_history.as_mut() {
                    panel.error = Some(error);
                }
            }
        }
    }

    fn handle_git_history_key(&mut self, key: KeyEvent) {
        let plain = !key.modifiers.contains(KeyModifiers::CONTROL)
            && !key.modifiers.contains(KeyModifiers::ALT);
        if key.code == KeyCode::Esc
            || (plain && matches!(key.code, KeyCode::Char(c) if c.eq_ignore_ascii_case(&'q')))
        {
            self.git_history = None;
            return;
        }
        let len = self
            .git_history
            .as_ref()
            .map(|panel| panel.commits.len())
            .unwrap_or(0);
        match key.code {
            KeyCode::Up => {
                if let Some(panel) = self.git_history.as_mut() {
                    panel.selected = panel.selected.saturating_sub(1);
                }
            }
            KeyCode::Down => {
                if let Some(panel) = self.git_history.as_mut()
                    && len > 0
                {
                    panel.selected = (panel.selected + 1).min(len - 1);
                }
            }
            KeyCode::PageUp => {
                if let Some(panel) = self.git_history.as_mut() {
                    panel.selected = panel.selected.saturating_sub(10);
                }
            }
            KeyCode::PageDown => {
                if let Some(panel) = self.git_history.as_mut()
                    && len > 0
                {
                    panel.selected = (panel.selected + 10).min(len - 1);
                }
            }
            KeyCode::Home => {
                if let Some(panel) = self.git_history.as_mut() {
                    panel.selected = 0;
                }
            }
            KeyCode::End => {
                if let Some(panel) = self.git_history.as_mut() {
                    panel.selected = len.saturating_sub(1);
                }
            }
            KeyCode::Char('r') if plain => self.reload_git_history(),
            KeyCode::Enter => {
                let Some(commit) = self
                    .git_history
                    .as_ref()
                    .and_then(|panel| panel.commits.get(panel.selected))
                    .cloned()
                else {
                    return;
                };
                let Some(repo_root) = self
                    .git_status
                    .as_ref()
                    .map(|status| status.repo_root.clone())
                else {
                    return;
                };
                match git::show_commit(&repo_root, &commit.hash) {
                    Ok(text) => {
                        let lines: Vec<String> = text.lines().map(str::to_string).collect();
                        self.diff_view = Some(DiffView {
                            title: format!("commit · {} · {}", commit.hash, commit.subject),
                            lines,
                            scroll: 0,
                        });
                        if let Some(panel) = self.git_history.as_mut() {
                            panel.error = None;
                        }
                    }
                    Err(error) => {
                        self.status.set(format!("[GIT][➤ {error}]"));
                        if let Some(panel) = self.git_history.as_mut() {
                            panel.error = Some(error);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn open_session_panel(&mut self) {
        let sessions = state::list_sessions();
        let count = sessions.len();
        self.session_panel = Some(SessionPanel {
            sessions,
            selected: 0,
            error: None,
        });
        if count == 0 {
            self.status.set("[SESSION][➤ No saved sessions]");
        } else {
            self.status.set(format!(
                "[SESSION][➤ {count} saved · Enter restore · d delete · r refresh · Esc close]"
            ));
        }
    }

    fn reload_session_panel(&mut self) {
        let sessions = state::list_sessions();
        if let Some(panel) = self.session_panel.as_mut() {
            panel.sessions = sessions;
            panel.selected = panel.selected.min(panel.sessions.len().saturating_sub(1));
            panel.error = None;
        }
    }

    fn restore_session_info(&mut self, info: &state::SessionInfo) {
        let Some(content) = state::load_session_file(&info.path) else {
            if let Some(panel) = self.session_panel.as_mut() {
                panel.error = Some("could not read session file".to_string());
            }
            return;
        };
        let Some(restored) = restore_session_from_content(&content) else {
            if let Some(panel) = self.session_panel.as_mut() {
                panel.error = Some("session has no restorable tabs".to_string());
            }
            return;
        };
        if let Some(root) = info.root.as_ref().filter(|root| root.is_dir()) {
            self.root = root.clone();
        }
        self.show_hidden = restored.show_hidden.unwrap_or(self.show_hidden);
        self.respect_gitignore = restored.respect_gitignore.unwrap_or(self.respect_gitignore);
        self.tabs = restored.tabs;
        self.layout = restored.layout;
        self.session_panel = None;
        self.git_panel = None;
        self.git_branches = None;
        self.branch_prompt = None;
        self.git_history = None;
        self.git_discard_prompt = None;
        self.diff_view = None;
        self.commit_prompt = None;
        let paths: Vec<PathBuf> = self
            .tabs
            .iter()
            .filter_map(|tab| tab.path.clone())
            .collect();
        for path in paths {
            state::remember_recent(&mut self.recent_files, &path);
        }
        self.refresh_git();
        let count = self.tabs.len();
        self.status
            .set(format!("[SESSION][➤ restored {count} tab(s)]"));
        self.save_session_now();
    }

    fn handle_session_panel_key(&mut self, key: KeyEvent) {
        let plain = !key.modifiers.contains(KeyModifiers::CONTROL)
            && !key.modifiers.contains(KeyModifiers::ALT);
        if key.code == KeyCode::Esc
            || (plain && matches!(key.code, KeyCode::Char(c) if c.eq_ignore_ascii_case(&'q')))
        {
            self.session_panel = None;
            return;
        }
        let len = self
            .session_panel
            .as_ref()
            .map(|panel| panel.sessions.len())
            .unwrap_or(0);
        match key.code {
            KeyCode::Up => {
                if let Some(panel) = self.session_panel.as_mut() {
                    panel.selected = panel.selected.saturating_sub(1);
                }
            }
            KeyCode::Down => {
                if let Some(panel) = self.session_panel.as_mut()
                    && len > 0
                {
                    panel.selected = (panel.selected + 1).min(len - 1);
                }
            }
            KeyCode::PageUp => {
                if let Some(panel) = self.session_panel.as_mut() {
                    panel.selected = panel.selected.saturating_sub(10);
                }
            }
            KeyCode::PageDown => {
                if let Some(panel) = self.session_panel.as_mut()
                    && len > 0
                {
                    panel.selected = (panel.selected + 10).min(len - 1);
                }
            }
            KeyCode::Home => {
                if let Some(panel) = self.session_panel.as_mut() {
                    panel.selected = 0;
                }
            }
            KeyCode::End => {
                if let Some(panel) = self.session_panel.as_mut() {
                    panel.selected = len.saturating_sub(1);
                }
            }
            KeyCode::Char('r') if plain => self.reload_session_panel(),
            KeyCode::Char('d') if plain => {
                let info = self
                    .session_panel
                    .as_ref()
                    .and_then(|panel| panel.sessions.get(panel.selected))
                    .cloned();
                if let Some(info) = info {
                    state::remove_session_file(&info.path);
                    self.status.set("[SESSION][➤ deleted]");
                    self.reload_session_panel();
                }
            }
            KeyCode::Enter => {
                let info = self
                    .session_panel
                    .as_ref()
                    .and_then(|panel| panel.sessions.get(panel.selected))
                    .cloned();
                if let Some(info) = info {
                    self.restore_session_info(&info);
                }
            }
            _ => {}
        }
    }

    fn open_git_diff_entry(&mut self, entry: &git::GitEntry) {
        let Some(status) = self.git_status.clone() else {
            self.status
                .set("[GIT][➤ Not a git repository or git unavailable]");
            return;
        };
        match git::diff(&status.repo_root, entry) {
            Ok(text) => {
                self.diff_view = Some(DiffView {
                    title: format!("diff · {}", entry.rel),
                    lines: text.lines().map(str::to_string).collect(),
                    scroll: 0,
                });
                if let Some(panel) = self.git_panel.as_mut() {
                    panel.error = None;
                }
            }
            Err(error) => {
                self.status.set(format!("[GIT][➤ {error}]"));
                if let Some(panel) = self.git_panel.as_mut() {
                    panel.error = Some(error);
                }
            }
        }
    }

    fn stage_git_entry(&mut self, entry: &git::GitEntry) {
        let Some(status) = self.git_status.clone() else {
            self.status
                .set("[GIT][➤ Not a git repository or git unavailable]");
            return;
        };
        match git::stage(&status.repo_root, &entry.path) {
            Ok(message) => {
                self.status.set(message);
                if let Some(panel) = self.git_panel.as_mut() {
                    panel.error = None;
                }
                self.refresh_git_invalidate();
            }
            Err(error) => {
                self.status.set(format!("[GIT][➤ {error}]"));
                if let Some(panel) = self.git_panel.as_mut() {
                    panel.error = Some(error);
                }
            }
        }
    }

    fn unstage_git_entry(&mut self, entry: &git::GitEntry) {
        let Some(status) = self.git_status.clone() else {
            self.status
                .set("[GIT][➤ Not a git repository or git unavailable]");
            return;
        };
        match git::unstage(&status.repo_root, entry) {
            Ok(message) => {
                self.status.set(message);
                if let Some(panel) = self.git_panel.as_mut() {
                    panel.error = None;
                }
                self.refresh_git_invalidate();
            }
            Err(error) => {
                self.status.set(format!("[GIT][➤ {error}]"));
                if let Some(panel) = self.git_panel.as_mut() {
                    panel.error = Some(error);
                }
            }
        }
    }

    fn handle_diff_key(&mut self, key: KeyEvent) {
        let close = key.code == KeyCode::Esc
            || matches!(key.code, KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) && !key.modifiers.contains(KeyModifiers::ALT) && c.eq_ignore_ascii_case(&'q'));
        if close {
            self.diff_view = None;
            return;
        }
        let Some(view) = self.diff_view.as_mut() else {
            return;
        };
        match key.code {
            KeyCode::Up => view.scroll = view.scroll.saturating_sub(1),
            KeyCode::Down => view.scroll = view.scroll.saturating_add(1),
            KeyCode::PageUp => view.scroll = view.scroll.saturating_sub(20),
            KeyCode::PageDown => view.scroll = view.scroll.saturating_add(20),
            KeyCode::Home => view.scroll = 0,
            KeyCode::End => view.scroll = view.lines.len().saturating_sub(1),
            _ => {}
        }
        let max_scroll = view.lines.len().saturating_sub(1);
        if view.scroll > max_scroll {
            view.scroll = max_scroll;
        }
    }

    fn open_commit_prompt(&mut self) {
        self.refresh_git();
        if self.git_status.is_some() {
            self.commit_prompt = Some(CommitPrompt {
                message: String::new(),
                error: None,
            });
            self.status
                .set("[GIT][➤ Type commit message, Enter commit, Esc cancel]");
        } else {
            self.status
                .set("[GIT][➤ Not a git repository or git unavailable]");
        }
    }

    fn handle_commit_key(&mut self, key: KeyEvent) {
        if key.code == KeyCode::Esc {
            self.commit_prompt = None;
            self.status.set("[GIT][➤ commit cancelled]");
            return;
        }
        match key.code {
            KeyCode::Enter => {
                let message = self
                    .commit_prompt
                    .as_ref()
                    .map(|prompt| prompt.message.trim().to_string())
                    .unwrap_or_default();
                if message.is_empty() {
                    if let Some(prompt) = self.commit_prompt.as_mut() {
                        prompt.error = Some("commit message can't be empty".to_string());
                    }
                    return;
                }
                let Some(repo_root) = self
                    .git_status
                    .as_ref()
                    .map(|status| status.repo_root.clone())
                else {
                    if let Some(prompt) = self.commit_prompt.as_mut() {
                        prompt.error = Some("not a git repository".to_string());
                    }
                    return;
                };
                match git::commit(&repo_root, &message) {
                    Ok(output) => {
                        self.commit_prompt = None;
                        self.status.set(output);
                        self.refresh_git();
                        self.save_session_now();
                    }
                    Err(error) => {
                        if let Some(prompt) = self.commit_prompt.as_mut() {
                            prompt.error = Some(error);
                        }
                    }
                }
            }
            KeyCode::Backspace => {
                if let Some(prompt) = self.commit_prompt.as_mut() {
                    prompt.message.pop();
                    prompt.error = None;
                }
            }
            KeyCode::Char(c)
                if !key.modifiers.contains(KeyModifiers::CONTROL)
                    && !key.modifiers.contains(KeyModifiers::ALT) =>
            {
                if let Some(prompt) = self.commit_prompt.as_mut()
                    && prompt.message.chars().count() < 2000
                {
                    prompt.message.push(c);
                    prompt.error = None;
                }
            }
            _ => {}
        }
    }
}
impl App {
    fn perform_save_to(
        &mut self,
        tab_index: usize,
        path: &Path,
        save_as: bool,
    ) -> Result<String, String> {
        if tab_index >= self.tabs.len() {
            return Err("[PROMIX][➤ Save Failed: invalid tab]".to_string());
        }
        if save_as && let Some(other) = other_tab_index_for_path(&self.tabs, tab_index, path) {
            return Err(format!(
                "[PROMIX][➤ Save Failed: {} is open in tab {}]",
                status_path(path),
                other + 1
            ));
        }
        let opts = self.save_opts();
        let tab = &mut self.tabs[tab_index];
        if tab.editor.is_read_only() {
            return Err("[READ ONLY][➤ Disable read-only before saving]".to_string());
        }
        let mut options = opts;
        options.create_parents = true;
        let text = tab.editor.text();
        let stamp = storage::save(path, &text, tab.encoding, tab.line_ending, options)
            .map_err(|error| format!("[PROMIX][➤ Save Failed: {error}]"))?;
        tab.path = Some(path.to_path_buf());
        tab.disk_stamp = Some(stamp);
        tab.new_file = false;
        tab.dirty = false;
        if save_as {
            configure_editor_for_path(&mut tab.editor, path);
        }
        Ok(format!("[PROMIX][➤ Saved {}]", status_path(path)))
    }

    fn on_save_success(&mut self, tab_index: usize, path: &Path, message: String) {
        let _ = tab_index;
        self.status.set(message);
        if path.exists() {
            state::remember_recent(&mut self.recent_files, path);
        }
        self.save_as = false;
        self.refresh_git();
        self.save_session_now();
        let after = std::mem::replace(&mut self.after_save, AfterSave::None);
        match after {
            AfterSave::None => {}
            AfterSave::CloseTab(index) => {
                if let Some(message) = close_tab_at(
                    &mut self.tabs,
                    &mut self.layout,
                    index,
                    &mut self.closed_tabs,
                ) {
                    self.status.set(message);
                }
                self.save_session_now();
            }
            AfterSave::Quit => {
                if let Some(next) = self
                    .tabs
                    .iter()
                    .position(|tab| tab.dirty && tab.path.is_none())
                {
                    self.begin_save_as(
                        next,
                        AfterSave::Quit,
                        format!("[SAVE AS][➤ Tab {} has no name]", next + 1),
                    );
                } else {
                    self.quit = true;
                }
            }
            AfterSave::SaveAll => self.continue_save_all(),
        }
    }

    fn request_save_active(&mut self) {
        let active = self.layout.active_tab();
        if self.tabs[active].path.is_none() {
            self.begin_save_as(
                active,
                AfterSave::None,
                "[SAVE AS][➤ Type a file name, Enter to save]",
            );
            return;
        }
        let path = self.tabs[active].path.clone().unwrap();
        if self.tabs[active].disk_changed() {
            let dirty = self.tabs[active].dirty;
            self.external_prompt = Some(ExternalPrompt {
                tab: active,
                path: path.clone(),
                dirty,
            });
            self.status.set(format!(
                "[DISK][➤ {} changed on disk before save (r reload / k keep local)]",
                status_path(&path)
            ));
            return;
        }
        match self.perform_save_to(active, &path, false) {
            Ok(message) => self.on_save_success(active, &path, message),
            Err(message) => self.status.set(message),
        }
    }

    fn continue_save_all(&mut self) {
        let opts = self.save_opts();
        match save_dirty_named_tabs(&mut self.tabs, opts) {
            Ok(unnamed) if unnamed.is_empty() => {
                self.refresh_git();
                self.save_session_now();
                self.status.set("[PROMIX][➤ Saved all]");
            }
            Ok(unnamed) => {
                self.begin_save_as(
                    unnamed[0],
                    AfterSave::SaveAll,
                    format!("[SAVE AS][➤ Save all: tab {} has no name]", unnamed[0] + 1),
                );
            }
            Err(message) => {
                self.after_save = AfterSave::None;
                self.save_as = false;
                self.status.set(message);
            }
        }
    }

    fn reload_active_tab(&mut self) {
        let active = self.layout.active_tab();
        if self.tabs[active].dirty {
            self.reload_prompt = Some(ReloadPrompt { tab: active });
            self.status
                .set("[RELOAD][➤ Unsaved changes; y reload from disk / n cancel]");
            return;
        }
        match self.tabs[active].reload() {
            Ok(message) => {
                self.status.set(message);
                self.save_session_now();
            }
            Err(message) => self.status.set(message),
        }
    }

    fn open_path_action(&mut self, path: PathBuf) -> bool {
        let mut active = self.layout.active_tab();
        match open_path_in_tabs(&mut self.tabs, &mut active, path.clone()) {
            Ok(message) => {
                self.layout.set_active_tab(active);
                state::remember_recent(&mut self.recent_files, &path);
                self.status.set(message);
                self.save_session_now();
                true
            }
            Err(message) => {
                self.status.set(message);
                false
            }
        }
    }

    fn reopen_closed_tab(&mut self) {
        let Some(closed) = self.closed_tabs.pop() else {
            self.status.set("[TAB][➤ No recently closed tab]");
            return;
        };
        let path = closed.path.clone();
        let exists = path.as_ref().is_some_and(|p| p.exists());
        let mut editor = Editor::new(&closed.text);
        if let Some(p) = path.as_ref() {
            configure_editor_for_path(&mut editor, p);
            editor.set_read_only(is_file_read_only(p));
        }
        let mut dirty = closed.dirty;
        if !dirty
            && let Some(p) = path.as_ref()
            && let Ok(loaded) = storage::load(p)
            && loaded.text != closed.text
        {
            dirty = true;
        }
        let title = closed.title;
        let tab = Tab {
            editor,
            path: path.clone(),
            dirty,
            encoding: closed.encoding,
            line_ending: closed.line_ending,
            disk_stamp: path.as_ref().and_then(|p| storage::file_stamp(p)),
            new_file: path.is_some() && !exists,
        };
        self.tabs.push(tab);
        let index = self.tabs.len() - 1;
        self.layout.set_active_tab(index);
        self.status.set(format!("[TAB][➤ reopened {title}]"));
        self.save_session_now();
    }

    fn toggle_active_read_only(&mut self) {
        let active = self.layout.active_tab();
        let read_only = !self.tabs[active].editor.is_read_only();
        self.tabs[active].editor.set_read_only(read_only);
        self.status.set(format!(
            "[READ ONLY][➤ {}]",
            if read_only { "on" } else { "off" }
        ));
    }

    fn cycle_active_encoding(&mut self) {
        let active = self.layout.active_tab();
        if self.tabs[active].editor.is_read_only() {
            self.status
                .set("[READ ONLY][➤ Disable read-only before changing encoding]");
            return;
        }
        let encoding = self.tabs[active].encoding.cycle();
        self.tabs[active].encoding = encoding;
        self.tabs[active].dirty = true;
        self.status
            .set(format!("[ENCODING][➤ {}]", encoding.label()));
    }

    fn cycle_active_line_ending(&mut self) {
        let active = self.layout.active_tab();
        if self.tabs[active].editor.is_read_only() {
            self.status
                .set("[READ ONLY][➤ Disable read-only before changing line endings]");
            return;
        }
        let line_ending = self.tabs[active].line_ending.cycle();
        self.tabs[active].line_ending = line_ending;
        self.tabs[active].dirty = true;
        self.status
            .set(format!("[LINE ENDING][➤ {}]", line_ending.label()));
    }

    fn restore_active_backup(&mut self) {
        let active = self.layout.active_tab();
        if self.tabs[active].editor.is_read_only() {
            self.status
                .set("[READ ONLY][➤ Disable read-only before restoring backup]");
            return;
        }
        let Some(path) = self.tabs[active].path.clone() else {
            self.status.set("[BACKUP][➤ Tab has no file]");
            return;
        };
        let backup = storage::backup_path(&path);
        if !backup.exists() {
            self.status
                .set(format!("[BACKUP][➤ No backup at {}]", status_path(&backup)));
            return;
        }
        match storage::load(&backup) {
            Ok(loaded) => {
                self.tabs[active].editor.reset_contents(&loaded.text);
                self.tabs[active].encoding = loaded.encoding;
                self.tabs[active].line_ending = loaded.line_ending;
                self.tabs[active].dirty = true;
                self.status
                    .set(format!("[BACKUP][➤ Restored {}]", status_path(&backup)));
            }
            Err(error) => self.status.set(format!(
                "[BACKUP][➤ Can't load {}: {error}]",
                status_path(&backup)
            )),
        }
    }

    fn trim_active_whitespace(&mut self) {
        let active = self.layout.active_tab();
        if self.tabs[active].editor.trim_trailing_whitespace() {
            self.tabs[active].dirty = true;
            self.status.set("[EDIT][➤ Trimmed trailing whitespace]");
        } else {
            self.status.set("[EDIT][➤ No trailing whitespace to trim]");
        }
    }

    fn toggle_active_comment(&mut self) {
        let active = self.layout.active_tab();
        let token = line_comment_token(self.tabs[active].path.as_deref());
        if self.tabs[active].editor.toggle_line_comment(token) {
            self.tabs[active].dirty = true;
            self.status.set("[EDIT][➤ Toggled line comment]");
        } else {
            self.status.set("[EDIT][➤ No commentable lines]");
        }
    }

    fn duplicate_active_line(&mut self) {
        let active = self.layout.active_tab();
        if self.tabs[active].editor.duplicate_line() {
            self.tabs[active].dirty = true;
            self.status.set("[EDIT][➤ Duplicated line]");
        } else {
            self.status.set("[EDIT][➤ Can't duplicate line]");
        }
    }

    fn move_active_line(&mut self, up: bool) {
        let active = self.layout.active_tab();
        if self.tabs[active].editor.move_lines(up) {
            self.tabs[active].dirty = true;
            self.status.set(if up {
                "[EDIT][➤ Moved line up]"
            } else {
                "[EDIT][➤ Moved line down]"
            });
        }
    }

    fn open_git_status_panel(&mut self) {
        self.refresh_git();
        if self.git_status.is_some() {
            self.git_panel = Some(GitPanel {
                selected: 0,
                error: None,
            });
            self.status.set(
                "[GIT][➤ Enter open · d diff · s/S stage · u/U unstage · c commit · b branches · l history · r refresh]",
            );
        } else {
            self.status
                .set("[GIT][➤ Not a git repository or git unavailable]");
        }
    }

    fn open_git_diff_for_active(&mut self) {
        let active = self.layout.active_tab();
        let Some(path) = self.tabs[active].path.clone() else {
            self.status.set("[GIT][➤ Current tab has no file]");
            return;
        };
        self.refresh_git();
        let Some(status) = self.git_status.clone() else {
            self.status
                .set("[GIT][➤ Not a git repository or git unavailable]");
            return;
        };
        let entry = status
            .entries
            .iter()
            .find(|entry| same_file(&entry.path, &path))
            .cloned();
        if let Some(entry) = entry {
            self.open_git_diff_entry(&entry);
        } else {
            self.status.set("[GIT][➤ No changes for current file]");
        }
    }

    fn stage_active_file(&mut self) {
        let active = self.layout.active_tab();
        let Some(path) = self.tabs[active].path.clone() else {
            self.status.set("[GIT][➤ Current tab has no file]");
            return;
        };
        if self.tabs[active].new_file || !path.exists() {
            self.status.set("[GIT][➤ Save the file before staging]");
            return;
        }
        self.refresh_git();
        let Some(status) = self.git_status.clone() else {
            self.status
                .set("[GIT][➤ Not a git repository or git unavailable]");
            return;
        };
        let canonical_path = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
        let canonical_root =
            fs::canonicalize(&status.repo_root).unwrap_or_else(|_| status.repo_root.clone());
        if !canonical_path.starts_with(&canonical_root) {
            self.status
                .set("[GIT][➤ Current file is outside the git repository]");
            return;
        }
        match git::stage(&status.repo_root, &path) {
            Ok(message) => {
                self.status.set(message);
                self.refresh_git_invalidate();
            }
            Err(error) => self.status.set(format!("[GIT][➤ {error}]")),
        }
    }

    fn unstage_active_file(&mut self) {
        let active = self.layout.active_tab();
        let Some(path) = self.tabs[active].path.clone() else {
            self.status.set("[GIT][➤ Current tab has no file]");
            return;
        };
        self.refresh_git();
        let Some(status) = self.git_status.clone() else {
            self.status
                .set("[GIT][➤ Not a git repository or git unavailable]");
            return;
        };
        let entry = status
            .entries
            .iter()
            .find(|entry| same_file(&entry.path, &path))
            .cloned();
        match entry {
            Some(entry) if entry.has_staged() => self.unstage_git_entry(&entry),
            _ => self
                .status
                .set("[GIT][➤ No staged changes for current file]"),
        }
    }

    fn execute_palette_action(&mut self, action: PaletteAction) {
        match action {
            PaletteAction::NewFile => self.begin_new_file_prompt(),
            PaletteAction::OpenPicker => {
                self.picker = Some(Picker::new_with_options(
                    &self.root,
                    self.show_hidden,
                    self.respect_gitignore,
                ));
                self.status.set(
                    "[PICKER][➤ Type to filter, Alt+O / Ctrl+D folders, Alt+H hidden, Alt+I ignore]",
                );
            }
            PaletteAction::Save => self.request_save_active(),
            PaletteAction::SaveAs => {
                let active = self.layout.active_tab();
                self.begin_save_as(
                    active,
                    AfterSave::None,
                    "[SAVE AS][➤ Type a file name, Enter to save]",
                );
            }
            PaletteAction::SaveAll => self.continue_save_all(),
            PaletteAction::Reload => self.reload_active_tab(),
            PaletteAction::ToggleReadOnly => self.toggle_active_read_only(),
            PaletteAction::CycleEncoding => self.cycle_active_encoding(),
            PaletteAction::CycleLineEnding => self.cycle_active_line_ending(),
            PaletteAction::TogglePreservePermissions => {
                self.preserve_permissions = !self.preserve_permissions;
                self.status.set(format!(
                    "[SAVE][➤ preserve permissions {}]",
                    if self.preserve_permissions {
                        "on"
                    } else {
                        "off"
                    }
                ));
            }
            PaletteAction::ToggleBackups => {
                self.backup_enabled = !self.backup_enabled;
                self.status.set(format!(
                    "[SAVE][➤ backups {}]",
                    if self.backup_enabled { "on" } else { "off" }
                ));
            }
            PaletteAction::RestoreBackup => self.restore_active_backup(),
            PaletteAction::TrimWhitespace => self.trim_active_whitespace(),
            PaletteAction::ToggleComment => self.toggle_active_comment(),
            PaletteAction::DuplicateLine => self.duplicate_active_line(),
            PaletteAction::MoveLineUp => self.move_active_line(true),
            PaletteAction::MoveLineDown => self.move_active_line(false),
            PaletteAction::ReopenClosedTab => self.reopen_closed_tab(),
            PaletteAction::OpenRecent(path) => {
                self.open_path_action(path);
            }
            PaletteAction::ProjectSearch => {
                self.project_search = Some(ProjectSearchState::new());
                self.status
                    .set("[PROJECT][➤ Type query, Enter search, Tab replace, Ctrl+E/R/B flags]");
            }
            PaletteAction::GitStatus => self.open_git_status_panel(),
            PaletteAction::GitDiff => self.open_git_diff_for_active(),
            PaletteAction::ToggleGitMarkers => {
                self.git_decorations = !self.git_decorations;
                self.status.set(if self.git_decorations {
                    "[GIT][➤ Change markers on]"
                } else {
                    "[GIT][➤ Change markers off]"
                });
            }
            PaletteAction::GitStage => self.stage_active_file(),
            PaletteAction::GitUnstage => self.unstage_active_file(),
            PaletteAction::GitCommit => self.open_commit_prompt(),
            PaletteAction::GitStageAll => self.stage_all_git(),
            PaletteAction::GitUnstageAll => self.unstage_all_git(),
            PaletteAction::GitBranches => self.open_git_branches(),
            PaletteAction::GitHistory => self.open_git_history(),
            PaletteAction::GitDiscard => self.open_git_discard_for_active(),
            PaletteAction::SaveSession => {
                let count = self
                    .tabs
                    .iter()
                    .filter(|tab| tab.path.is_some() && !tab.new_file)
                    .count();
                match self.persist_session_now() {
                    Ok(()) => self
                        .status
                        .set(format!("[SESSION][➤ saved {count} tab(s)]")),
                    Err(error) => self
                        .status
                        .set(format!("[SESSION][➤ save failed: {error}]")),
                }
            }
            PaletteAction::ListSessions => self.open_session_panel(),
            PaletteAction::ClearSession => {
                state::clear_session(&self.root);
                self.status.set("[SESSION][➤ cleared]");
            }
            PaletteAction::ShowHelp => {
                self.show_help = true;
                self.help_scroll = 0;
            }
            PaletteAction::Quit => self.request_quit(),
        }
    }
}
fn render_app(frame: &mut Frame, app: &mut App) {
    let (tab_area, editor_area) = if app.tabs.len() > 1 {
        let [tab_area, editor_area] =
            Layout::vertical([Constraint::Length(1), Constraint::Min(1)]).areas(frame.area());
        (Some(tab_area), editor_area)
    } else {
        (None, frame.area())
    };
    let [editor_area, bar_area] =
        Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).areas(editor_area);

    if let Some(tab_area) = tab_area {
        let active = app.layout.active_tab();
        let mut spans = Vec::new();
        for (index, tab) in app.tabs.iter().enumerate() {
            let marker = if tab.dirty { " 🌿 " } else { " " };
            let style = if index == active {
                Style::default().fg(Color::Rgb(17, 17, 27)).bg(ACCENT)
            } else {
                Style::default().fg(DIM).bg(BG)
            };
            spans.push(Span::styled(format!(" {}{}", tab.title(), marker), style));
            spans.push(Span::styled("│", Style::default().fg(BORDER)));
        }
        frame.render_widget(Paragraph::new(Line::from(spans)), tab_area);
    }

    {
        let tabs_vec = &mut app.tabs;
        let layout = &mut app.layout;
        layout.root.assign_rects(editor_area);
        let mut panes = Vec::new();
        layout.root.collect_panes(&mut panes);
        if panes.len() > 1 {
            let active_id = layout.active_id;
            let active_tab = layout.active_tab();
            for (idx, pane) in panes.iter().enumerate() {
                if pane.id == active_id {
                    continue;
                }
                let dirty = if tabs_vec[pane.tab].dirty {
                    " 🌿"
                } else {
                    ""
                };
                let title = format!(" {} {}{} ", idx + 1, tabs_vec[pane.tab].title(), dirty);
                let block = Block::bordered()
                    .border_type(BorderType::Rounded)
                    .border_style(Style::default().fg(BORDER))
                    .title(title);
                let inner = block.inner(pane.rect);
                frame.render_widget(block, pane.rect);
                let last_scroll = if pane.tab == active_tab {
                    Some(tabs_vec[pane.tab].editor.render_shared(frame, inner))
                } else {
                    tabs_vec[pane.tab].editor.render(frame, inner);
                    None
                };
                if let Some(p) = layout.root.find_pane_mut(pane.id) {
                    p.last_scroll = last_scroll;
                }
            }
            if let Some((idx, pane)) = panes.iter().enumerate().find(|(_, p)| p.id == active_id) {
                let dirty = if tabs_vec[pane.tab].dirty {
                    " 🌿"
                } else {
                    ""
                };
                let title = format!(" {} {}{} ", idx + 1, tabs_vec[pane.tab].title(), dirty);
                let block = Block::bordered()
                    .border_type(BorderType::Rounded)
                    .border_style(Style::default().fg(ACCENT))
                    .title(title);
                let inner = block.inner(pane.rect);
                frame.render_widget(block, pane.rect);
                tabs_vec[pane.tab].editor.render(frame, inner);
                if let Some(p) = layout.root.find_pane_mut(pane.id) {
                    p.last_scroll = None;
                }
            }
        } else {
            let tab_idx = layout.active_tab();
            let editor_block = Block::bordered()
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(BORDER));
            let editor_inner = editor_block.inner(editor_area);
            frame.render_widget(editor_block, editor_area);
            tabs_vec[tab_idx].editor.render(frame, editor_inner);
            if let Some(p) = layout.root.find_pane_mut(layout.active_id) {
                p.last_scroll = None;
            }
        }
    }

    render_status_bar(frame, app, bar_area);

    if let Some(picker) = app.picker.as_ref() {
        render_picker(frame, picker, frame.area());
    }
    if app.confirm_quit {
        render_confirm_quit(frame, app);
    }
    if app.show_help {
        render_help(frame, frame.area(), &mut app.help_scroll);
    }
    if let Some(prompt) = app.external_prompt.as_ref() {
        render_external_prompt(frame, prompt);
    }
    if let Some(prompt) = app.overwrite_prompt.as_ref() {
        render_overwrite_prompt(frame, prompt);
    }
    if let Some(prompt) = app.close_prompt.as_ref() {
        let title = app
            .tabs
            .get(prompt.tab)
            .map(|tab| tab.title())
            .unwrap_or_else(|| "[No name]".to_string());
        render_close_prompt(frame, &title);
    }
    if let Some(prompt) = app.reload_prompt.as_ref() {
        let title = app
            .tabs
            .get(prompt.tab)
            .map(|tab| tab.title())
            .unwrap_or_else(|| "[No name]".to_string());
        render_reload_prompt(frame, &title);
    }
    if let Some(search) = app.project_search.as_ref() {
        render_project_search(frame, app, search, frame.area());
    }
    if let Some(palette) = app.palette.as_ref() {
        render_palette(frame, palette, frame.area());
    }
    if app.git_panel.is_some() {
        render_git_panel(frame, app, frame.area());
    }
    if app.git_branches.is_some() {
        render_git_branches(frame, app, frame.area());
    }
    if app.git_history.is_some() {
        render_git_history(frame, app, frame.area());
    }
    if app.session_panel.is_some() {
        render_session_panel(frame, app, frame.area());
    }
    if let Some(view) = app.diff_view.as_ref() {
        render_diff_view(frame, view, frame.area());
    }
    if let Some(prompt) = app.commit_prompt.as_ref() {
        render_commit_prompt(frame, prompt);
    }
    if app.branch_prompt.is_some() {
        render_branch_prompt(frame, app);
    }
    if app.git_discard_prompt.is_some() {
        render_git_discard_prompt(frame, app);
    }
}

fn tail_chars(text: &str, max_chars: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= max_chars {
        return text.to_string();
    }
    if max_chars <= 1 {
        return "…".chars().take(max_chars).collect();
    }
    let mut out = String::from("…");
    out.extend(&chars[chars.len() - (max_chars - 1)..]);
    out
}

fn head_chars(text: &str, max_chars: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= max_chars {
        return text.to_string();
    }
    if max_chars <= 1 {
        return "…".chars().take(max_chars).collect();
    }
    let mut out: String = chars[..max_chars - 1].iter().collect();
    out.push('…');
    out
}

fn render_status_bar(frame: &mut Frame, app: &App, bar_area: Rect) {
    let active_index = app.layout.active_tab();
    let tab = &app.tabs[active_index];
    let (row, col) = tab.editor.cursor();
    let clock = current_clock_long();
    let cursor_text = format!("[LN ➤ {}][COL ➤ {}]", row + 1, col + 1);
    let mut right_spans = Vec::new();
    if let Some(status) = app.git_status.as_ref() {
        let label = if status.entries.is_empty() {
            format!(" [{}] ", status.branch)
        } else {
            format!(" [{} ±{}] ", status.branch, status.entries.len())
        };
        right_spans.push(Span::styled(label, Style::default().fg(GREEN).bg(BG)));
    }
    right_spans.push(Span::styled(
        cursor_text,
        Style::default().fg(ACCENT).bg(BG),
    ));
    right_spans.push(Span::styled(
        format!(" {clock} "),
        Style::default().fg(ACCENT).bg(BG),
    ));
    let prompt_active =
        app.new_file_input.is_some() || app.jump_input.is_some() || app.find.is_some();
    let right_line = if prompt_active {
        Line::from("")
    } else {
        Line::from(right_spans)
    };
    let right_width = (right_line.width() as u16).min(bar_area.width);
    let [left_area, right_area] =
        Layout::horizontal([Constraint::Min(1), Constraint::Length(right_width)]).areas(bar_area);

    let mut left_spans = vec![Span::styled(
        " [PROMIX][☯] ",
        Style::default().fg(Color::Rgb(17, 17, 27)).bg(ACCENT),
    )];
    if tab.dirty {
        left_spans.push(Span::styled(" 🌿", Style::default().fg(YELLOW).bg(BG)));
    }
    if tab.editor.select_mode() {
        left_spans.push(Span::styled(
            " [SELECT]",
            Style::default().fg(BG).bg(YELLOW),
        ));
    }
    if tab.editor.is_read_only() {
        left_spans.push(Span::styled(" [RO]", Style::default().fg(BG).bg(RED)));
    }
    left_spans.push(Span::styled(
        format!(" [{}|{}]", tab.encoding.label(), tab.line_ending.label()),
        Style::default().fg(DIM).bg(BG),
    ));

    if let Some(find) = app.find.as_ref() {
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
        let extra = if let Some(error) = find.error.as_ref() {
            format!(" [ERR: {error}]")
        } else if find.truncated {
            " [limit]".to_string()
        } else {
            String::new()
        };
        left_spans.push(Span::styled(
            format!(
                " [{}][{}][➤ {}{arrow}{value}█]{count}{extra}",
                find.title(),
                find.flag_summary(),
                find.query
            ),
            Style::default().fg(YELLOW).bg(BG),
        ));
    } else if let Some(input) = app.new_file_input.as_ref() {
        let label = if app.save_as { "SAVE AS" } else { "NEW FILE" };
        let base_width: usize = left_spans.iter().map(|span| span.width()).sum();
        let available = (left_area.width as usize).saturating_sub(base_width);
        let error_text = app
            .prompt_error
            .as_ref()
            .map(|error| format!("  ! {error}"))
            .unwrap_or_default();
        let overhead = format!(" [{label}][➤ █]").chars().count();
        let min_input = 12usize.min(available.saturating_sub(overhead));
        let max_error = available
            .saturating_sub(overhead)
            .saturating_sub(min_input)
            .max(12);
        let error_text = head_chars(&error_text, max_error);
        let input_max = available
            .saturating_sub(overhead)
            .saturating_sub(error_text.chars().count())
            .max(min_input);
        let shown_input = tail_chars(input, input_max);
        left_spans.push(Span::styled(
            format!(" [{label}][➤ {shown_input}█]{error_text}"),
            Style::default().fg(YELLOW).bg(BG),
        ));
    } else if let Some(input) = app.jump_input.as_ref() {
        let range = format!("(1-{})", tab.editor.len_lines());
        let base_width: usize = left_spans.iter().map(|span| span.width()).sum();
        let available = (left_area.width as usize).saturating_sub(base_width);
        let overhead = format!(" [JUMP TO][➤ {range}: █").chars().count();
        let shown_input = tail_chars(input, available.saturating_sub(overhead).max(8));
        left_spans.push(Span::styled(
            format!(" [JUMP TO][➤ {range}: {shown_input}█"),
            Style::default().fg(YELLOW).bg(BG),
        ));
    } else if !app.status.as_str().is_empty() {
        left_spans.push(Span::styled(
            format!(" {} ", app.status.as_str()),
            Style::default().fg(DIM).bg(BG),
        ));
    } else {
        let filename = match tab.path.as_deref() {
            Some(path) => shorten_path(
                path,
                (left_area.width.saturating_sub(32) as usize).clamp(8, 24),
            ),
            None => "[No name!]".to_string(),
        };
        left_spans.push(Span::styled(
            format!(" [➤] {filename} "),
            Style::default().fg(DIM).bg(BG),
        ));
    }

    frame.render_widget(
        Paragraph::new(Line::from(left_spans)).style(Style::default().bg(BG)),
        left_area,
    );
    frame.render_widget(
        Paragraph::new(right_line)
            .alignment(Alignment::Right)
            .style(Style::default().bg(BG)),
        right_area,
    );
}

fn render_confirm_quit(frame: &mut Frame, app: &App) {
    let key_style = Style::default().fg(RED).bg(BG);
    let text_style = Style::default().fg(FG).bg(BG);
    let dirty_tabs: Vec<(usize, String)> = app
        .tabs
        .iter()
        .enumerate()
        .filter(|(_, tab)| tab.dirty)
        .map(|(index, tab)| (index, tab.title()))
        .collect();
    let header = if dirty_tabs.len() == 1 {
        " [☔][UNSAVED] This tab is not saved:".to_string()
    } else {
        format!(" [☔][UNSAVED] {} tabs are not saved:", dirty_tabs.len())
    };
    let mut lines = vec![Line::from(""), Line::from(Span::styled(header, key_style))];
    for (index, title) in dirty_tabs.iter().take(5) {
        lines.push(Line::from(Span::styled(
            format!("   Tab {}: {title}", index + 1),
            text_style,
        )));
    }
    if dirty_tabs.len() > 5 {
        lines.push(Line::from(Span::styled(
            format!("   … and {} more", dirty_tabs.len() - 5),
            text_style,
        )));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::styled(" [y][➤ ", key_style),
        Span::styled("   Save all & quit ", text_style),
    ]));
    lines.push(Line::from(vec![
        Span::styled(" [n][➤ ", key_style),
        Span::styled("   Quit without saving ", text_style),
    ]));
    lines.push(Line::from(vec![
        Span::styled(" [ESC][➤ ", key_style),
        Span::styled(" Cancel  ", text_style),
    ]));
    let popup_height = (lines.len() as u16 + 2).min(frame.area().height);
    render_lines_dialog(
        frame,
        centered_rect(44, popup_height, frame.area()),
        "][WARNING][",
        RED,
        lines,
    );
}

fn wrap_words_for_width(text: &str, first_width: usize, cont_width: usize) -> Vec<String> {
    let cont_width = cont_width.max(1);
    let mut limit = first_width.max(1);
    let mut out: Vec<String> = Vec::new();
    let mut current = String::new();
    for word in text.split_whitespace() {
        let word_width = UnicodeWidthStr::width(word);
        if current.is_empty() {
            if word_width <= limit {
                current.push_str(word);
            } else {
                let mut part = String::new();
                for ch in word.chars() {
                    let char_width = UnicodeWidthChar::width(ch).unwrap_or(0);
                    if !part.is_empty()
                        && UnicodeWidthStr::width(part.as_str()) + char_width > limit
                    {
                        out.push(std::mem::take(&mut part));
                        limit = cont_width;
                    }
                    part.push(ch);
                }
                current = part;
            }
        } else if UnicodeWidthStr::width(current.as_str()) + 1 + word_width <= limit {
            current.push(' ');
            current.push_str(word);
        } else {
            out.push(std::mem::take(&mut current));
            limit = cont_width;
            if word_width <= limit {
                current.push_str(word);
            } else {
                let mut part = String::new();
                for ch in word.chars() {
                    let char_width = UnicodeWidthChar::width(ch).unwrap_or(0);
                    if !part.is_empty()
                        && UnicodeWidthStr::width(part.as_str()) + char_width > limit
                    {
                        out.push(std::mem::take(&mut part));
                    }
                    part.push(ch);
                }
                current = part;
            }
        }
    }
    if !current.is_empty() || out.is_empty() {
        out.push(current);
    }
    out
}

fn help_entry_lines(
    key: &str,
    text: &str,
    width: usize,
    key_style: Style,
    text_style: Style,
) -> Vec<Line<'static>> {
    let key_width = UnicodeWidthStr::width(key);
    let cont_width = width.saturating_sub(2).max(1);
    let first_width = width.saturating_sub(key_width + 1);
    let mut lines = Vec::new();
    if first_width < 4 {
        lines.push(Line::from(Span::styled(key.to_string(), key_style)));
        for chunk in wrap_words_for_width(text, cont_width, cont_width) {
            lines.push(Line::from(vec![
                Span::styled("  ".to_string(), text_style),
                Span::styled(chunk, text_style),
            ]));
        }
        return lines;
    }
    let mut chunks = wrap_words_for_width(text, first_width, cont_width);
    let first = chunks.remove(0);
    lines.push(Line::from(vec![
        Span::styled(key.to_string(), key_style),
        Span::styled(format!(" {first}"), text_style),
    ]));
    for chunk in chunks {
        lines.push(Line::from(vec![
            Span::styled("  ".to_string(), text_style),
            Span::styled(chunk, text_style),
        ]));
    }
    lines
}

fn render_help(frame: &mut Frame, area: Rect, scroll: &mut u16) {
    let key_style = Style::default().fg(RED).bg(BG);
    let text_style = Style::default().fg(FG).bg(BG);
    let entries = [
        (" [F1 / Alt+P]", "Palette (Ctrl+Shift+P)"),
        (" [Esc]", "Close dialog / cancel prompt"),
        (" [y/n]", "Confirm save/discard in dialogs"),
        (" [Ctrl+s]", "Save active file (ask name)"),
        (" [Alt+s]", "Save all dirty tabs"),
        (" [Ctrl+q]", "Quit (warn if unsaved)"),
        (" [Ctrl+o]", "Open file picker"),
        (" [Ctrl+n]", "New file (save to create)"),
        (" [Ctrl+w]", "Close tab (confirm dirty)"),
        (" [Ctrl+t]", "Reopen closed tab"),
        (" [F5]", "Reload from disk"),
        (" [Ctrl+f]", "Find & replace"),
        (" [Ctrl+g]", "Global find & replace"),
        (" [Ctrl+e/r/b]", "Case/regex/whole-word"),
        (" [Alt+Enter]", "Find: replace all"),
        (" [F3]", "Project search & replace"),
        (" [Ctrl+j]", "Jump to line"),
        (" [Ctrl+a]", "Select all"),
        (" [Ctrl+c/v]", "Copy & paste"),
        (" [Ctrl+z/r]", "Undo & redo"),
        (" [Alt+c]", "Toggle line comment"),
        (" [Alt+d]", "Duplicate line/selection"),
        (" [Alt+t]", "Trim trailing whitespace"),
        (" [Alt+Shift+↑/↓]", "Move line/selection"),
        (" [Ctrl+p/y]", "Previous / next tab"),
        (" [F8 / Ctrl+Space]", "TTY selection mode"),
        (" [Ctrl+\\]", "Vertical split"),
        (" [Ctrl+Shift+\\]", "Horizontal split"),
        (" [Alt+Arrows]", "Move focus across panes"),
        (" [Alt+w]", "Close focused split pane"),
        (" [Alt+H/I]", "Picker: hidden/.gitignore"),
        (" [Alt+G]", "Git panel (Ctrl+Shift+G)"),
        (" [Git panel]", "d/s/u/c · x discard · b/l · S/U all · r"),
    ];

    let popup_width = area.width.clamp(1, 124);
    let inner_width = popup_width.saturating_sub(2) as usize;
    // Keep one spare column on the right so text never touches the border.
    let content_width = inner_width.saturating_sub(1);
    let sep_width: u16 = if content_width >= 30 {
        3
    } else if content_width >= 1 {
        1
    } else {
        0
    };
    let usable_width = content_width.saturating_sub(sep_width as usize);
    let left_width = usable_width / 2;
    let right_width = usable_width - left_width;

    let total = entries.len();
    let mut best_split = total / 2;
    let mut best_max = usize::MAX;
    let min_per_col = 4.min(total / 2);
    for split in min_per_col..=total.saturating_sub(min_per_col) {
        let left_rows: usize = entries[..split]
            .iter()
            .map(|(key, text)| help_entry_lines(key, text, left_width, key_style, text_style).len())
            .sum();
        let right_rows: usize = entries[split..]
            .iter()
            .map(|(key, text)| {
                help_entry_lines(key, text, right_width, key_style, text_style).len()
            })
            .sum();
        let max_rows = left_rows.max(right_rows);
        if max_rows < best_max
            || (max_rows == best_max && split.abs_diff(total / 2) < best_split.abs_diff(total / 2))
        {
            best_max = max_rows;
            best_split = split;
        }
    }

    let mut left_lines = Vec::new();
    for (key, text) in &entries[..best_split] {
        left_lines.extend(help_entry_lines(
            key, text, left_width, key_style, text_style,
        ));
    }
    let mut right_lines = Vec::new();
    for (key, text) in &entries[best_split..] {
        right_lines.extend(help_entry_lines(
            key,
            text,
            right_width,
            key_style,
            text_style,
        ));
    }
    let max_rows = left_lines.len().max(right_lines.len());

    let popup_height = (max_rows.saturating_add(4))
        .min(area.height as usize)
        .max(1) as u16;
    let popup_area = centered_rect(popup_width, popup_height, area);
    let inner_height = popup_area.height.saturating_sub(2) as usize;
    let padding = usize::from(inner_height >= max_rows + 2);
    let visible_rows = inner_height
        .saturating_sub(padding * 2)
        .max(1)
        .min(max_rows.max(1));
    let max_scroll = max_rows.saturating_sub(visible_rows);
    let scroll_value = (*scroll as usize).min(max_scroll);
    *scroll = scroll_value.min(u16::MAX as usize) as u16;

    let title = if max_scroll > 0 {
        format!(
            "][KEYBINDINGS][ {}-{}/{} ↑/↓ ][",
            scroll_value + 1,
            (scroll_value + visible_rows).min(max_rows),
            max_rows
        )
    } else {
        "][KEYBINDINGS][".to_string()
    };
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(ACCENT))
        .title(title)
        .style(Style::default().bg(BG));
    let inner = block.inner(popup_area);
    frame.render_widget(Clear, popup_area);
    frame.render_widget(block, popup_area);

    let content_height = (visible_rows as u16).min(inner.height);
    if content_height == 0 || inner.width == 0 {
        return;
    }
    let content = Rect {
        x: inner.x,
        y: inner.y + padding as u16,
        width: inner.width.saturating_sub(1),
        height: content_height,
    };
    let [left_area, sep_area, right_area] = Layout::horizontal([
        Constraint::Length(left_width as u16),
        Constraint::Length(sep_width),
        Constraint::Length(right_width as u16),
    ])
    .areas(content);

    let separator = if sep_width == 3 {
        Line::from(vec![
            Span::styled(" ", Style::default().bg(BG)),
            Span::styled("│", Style::default().fg(BORDER).bg(BG)),
            Span::styled(" ", Style::default().bg(BG)),
        ])
    } else {
        Line::from(Span::styled("│", Style::default().fg(BORDER).bg(BG)))
    };
    let separator_lines = vec![separator; max_rows];
    let scroll_pair = (scroll_value.min(u16::MAX as usize) as u16, 0);
    frame.render_widget(
        Paragraph::new(left_lines)
            .style(Style::default().bg(BG))
            .scroll(scroll_pair),
        left_area,
    );
    frame.render_widget(
        Paragraph::new(separator_lines)
            .style(Style::default().bg(BG))
            .scroll(scroll_pair),
        sep_area,
    );
    frame.render_widget(
        Paragraph::new(right_lines)
            .style(Style::default().bg(BG))
            .scroll(scroll_pair),
        right_area,
    );
}

fn render_external_prompt(frame: &mut Frame, prompt: &ExternalPrompt) {
    let mut lines = vec![
        Line::from(""),
        Line::from(Span::styled(
            format!(" {} changed on disk.", shorten_path(&prompt.path, 58)),
            Style::default().fg(YELLOW).bg(BG),
        )),
        Line::from(Span::styled(
            if prompt.dirty {
                " Local buffer has unsaved changes."
            } else {
                " Buffer is clean; reload to pick up changes."
            },
            Style::default().fg(FG).bg(BG),
        )),
        Line::from(""),
        Line::from(Span::styled(
            " [r / Enter][➤ Reload from disk]    [k / Esc][➤ Keep local buffer]",
            Style::default().fg(RED).bg(BG),
        )),
    ];
    let height = (lines.len() as u16 + 2).min(frame.area().height);
    render_lines_dialog(
        frame,
        centered_rect(74, height, frame.area()),
        "][EXTERNAL CHANGE][",
        YELLOW,
        lines.split_off(0),
    );
}

fn render_overwrite_prompt(frame: &mut Frame, prompt: &OverwritePrompt) {
    let lines = vec![
        Line::from(""),
        Line::from(Span::styled(
            format!(" {} already exists.", shorten_path(&prompt.path, 58)),
            Style::default().fg(YELLOW).bg(BG),
        )),
        Line::from(""),
        Line::from(Span::styled(
            " [y / Enter][➤ Overwrite]    [n / Esc][➤ Cancel]",
            Style::default().fg(RED).bg(BG),
        )),
    ];
    render_lines_dialog(
        frame,
        centered_rect(74, 7, frame.area()),
        "][OVERWRITE FILE][",
        YELLOW,
        lines,
    );
}

fn render_close_prompt(frame: &mut Frame, title: &str) {
    let lines = vec![
        Line::from(""),
        Line::from(Span::styled(
            format!(" Tab “{title}” has unsaved changes."),
            Style::default().fg(YELLOW).bg(BG),
        )),
        Line::from(""),
        Line::from(Span::styled(
            " [y][➤ Save & close]   [n][➤ Discard & close]   [Esc][➤ Cancel]",
            Style::default().fg(RED).bg(BG),
        )),
    ];
    render_lines_dialog(
        frame,
        centered_rect(74, 7, frame.area()),
        "][UNSAVED TAB][",
        YELLOW,
        lines,
    );
}

fn render_reload_prompt(frame: &mut Frame, title: &str) {
    let lines = vec![
        Line::from(""),
        Line::from(Span::styled(
            format!(" Tab “{title}” has unsaved changes."),
            Style::default().fg(YELLOW).bg(BG),
        )),
        Line::from(""),
        Line::from(Span::styled(
            " Reloading will discard those changes.  [y / Enter][➤ Reload]   [n / Esc][➤ Cancel]",
            Style::default().fg(RED).bg(BG),
        )),
    ];
    render_lines_dialog(
        frame,
        centered_rect(78, 7, frame.area()),
        "][RELOAD FROM DISK][",
        YELLOW,
        lines,
    );
}

fn render_commit_prompt(frame: &mut Frame, prompt: &CommitPrompt) {
    let mut lines = vec![
        Line::from(""),
        Line::from(vec![
            Span::styled(" ➤ ", Style::default().fg(ACCENT).bg(BG)),
            Span::styled(
                format!("{}█", prompt.message),
                Style::default().fg(FG).bg(BG),
            ),
        ]),
    ];
    if let Some(error) = prompt.error.as_ref() {
        lines.push(Line::from(Span::styled(
            format!(" ! {error}"),
            Style::default().fg(RED).bg(BG),
        )));
    } else {
        lines.push(Line::from(""));
    }
    lines.push(Line::from(Span::styled(
        " [Enter][➤ Commit]   [Esc][➤ Cancel]",
        Style::default().fg(DIM).bg(BG),
    )));
    render_lines_dialog(
        frame,
        centered_rect(76, 8, frame.area()),
        "][GIT COMMIT][",
        ACCENT,
        lines,
    );
}

fn render_lines_dialog(
    frame: &mut Frame,
    area: Rect,
    title: &str,
    border: Color,
    lines: Vec<Line<'static>>,
) {
    frame.render_widget(Clear, area);
    let paragraph = Paragraph::new(lines)
        .block(
            Block::bordered()
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(border))
                .title(title),
        )
        .style(Style::default().bg(BG));
    frame.render_widget(paragraph, area);
}
fn hint_row_width(hints: &[&'static str]) -> usize {
    hints.iter().map(|hint| UnicodeWidthStr::width(*hint)).sum()
}

fn hint_line(hints: &[&'static str]) -> Line<'static> {
    Line::from(
        hints
            .iter()
            .map(|hint| Span::styled(*hint, Style::default().fg(DIM).bg(BG)))
            .collect::<Vec<_>>(),
    )
}

fn wrap_hint_lines(hints: &[&'static str], width: usize) -> Vec<Line<'static>> {
    let width = width.max(1);
    let mut rows: Vec<Vec<&'static str>> = vec![Vec::new()];
    let mut row_width = 0usize;
    for &hint in hints {
        let hint_width = UnicodeWidthStr::width(hint);
        if rows.last().is_some_and(|row| !row.is_empty()) && row_width + hint_width > width {
            rows.push(Vec::new());
            row_width = 0;
        }
        if let Some(row) = rows.last_mut() {
            row.push(hint);
        }
        row_width += hint_width;
    }
    rows.into_iter().map(|items| hint_line(&items)).collect()
}

fn picker_footer_lines(folder_mode: bool, width: usize) -> Vec<Line<'static>> {
    let width = width.max(1);
    let (primary, alt): (&[&'static str], &[&'static str]) = if folder_mode {
        (
            &[" [Enter][➤ Select 🖿 ] ", " [Esc][➤ close]"],
            &[" [Alt+O / Ctrl+D][➤ Files 🗁 ] ", " [Alt+H][➤ hidden] "],
        )
    } else {
        (
            &[" [↑/↓][➤ move] ", " [Enter][➤ open] ", " [Esc][➤ close]"],
            &[
                " [Alt+O / Ctrl+D][➤ Folders] ",
                " [Alt+H][➤ hidden] ",
                " [Alt+I][➤ .gitignore] ",
            ],
        )
    };
    let mut lines = wrap_hint_lines(primary, width);
    if hint_row_width(alt) <= width {
        lines.push(hint_line(alt));
    } else if !folder_mode {
        // Keep hidden and .gitignore side by side, wrapping only before them.
        let folders = &alt[..1];
        let toggles = &alt[1..];
        if hint_row_width(toggles) <= width {
            lines.extend(wrap_hint_lines(folders, width));
            lines.push(hint_line(toggles));
        } else {
            lines.extend(wrap_hint_lines(alt, width));
        }
    } else {
        lines.extend(wrap_hint_lines(alt, width));
    }
    lines
}

fn render_picker_divider(frame: &mut Frame, popup: Rect, row: u16, color: Color) {
    if popup.width < 2 || row < popup.y || row >= popup.y.saturating_add(popup.height) {
        return;
    }
    let line = format!("├{}┤", "─".repeat((popup.width - 2) as usize));
    let area = Rect {
        x: popup.x,
        y: row,
        width: popup.width,
        height: 1,
    };
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            line,
            Style::default().fg(color).bg(BG),
        )))
        .style(Style::default().bg(BG)),
        area,
    );
}

fn render_picker(frame: &mut Frame, picker: &Picker, area: Rect) {
    let popup_area = centered_rect(100, 30, area);
    let inner_width = popup_area.width.saturating_sub(2) as usize;
    frame.render_widget(Clear, popup_area);

    if let PickerMode::Folders(fb) = &picker.mode {
        let cur = fb.current_dir();
        let hidden = if picker.show_hidden { "on" } else { "off" };
        let title_prefix = "][FIND FOLDER][ ";
        let title_suffix = format!(" ][ {} ][ hidden:{} ][", fb.entries.len(), hidden);
        let max_title_width = popup_area.width.saturating_sub(2) as usize;
        let fixed_title_width =
            UnicodeWidthStr::width(title_prefix) + UnicodeWidthStr::width(title_suffix.as_str());
        let path_limit = max_title_width
            .saturating_sub(fixed_title_width)
            .clamp(1, 48);
        let title = format!(
            "{}{}{}",
            title_prefix,
            shorten_path(&cur, path_limit),
            title_suffix
        );
        let block = Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(YELLOW))
            .title(title)
            .style(Style::default().bg(BG));
        let inner = block.inner(popup_area);
        frame.render_widget(block, popup_area);
        let hint_lines = picker_footer_lines(true, inner_width);
        let hint_rows = hint_lines.len() as u16;
        let [query_area, list_area, divider_area, hint_area] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Min(1),
            Constraint::Length(1),
            Constraint::Length(hint_rows),
        ])
        .areas(inner);
        let query_line = Line::from(vec![
            Span::styled(" ➤ ", Style::default().fg(YELLOW).bg(BG)),
            Span::styled(fb.query.clone(), Style::default().fg(FG).bg(BG)),
            Span::styled("█", Style::default().fg(YELLOW).bg(BG)),
        ]);
        frame.render_widget(
            Paragraph::new(query_line).style(Style::default().bg(BG)),
            query_area,
        );
        let visible = list_area.height as usize;
        let offset = fb.visible_offset(visible).min(fb.entries.len());
        let end = (offset + visible).min(fb.entries.len());
        let mut lines = Vec::new();
        for (row, entry) in fb.entries[offset..end].iter().enumerate() {
            let index = offset + row;
            let (marker, style) = if index == fb.selected {
                (
                    " ➤ ",
                    Style::default().fg(Color::Rgb(17, 17, 27)).bg(YELLOW),
                )
            } else {
                ("   ", Style::default().fg(FG).bg(BG))
            };
            lines.push(Line::from(Span::styled(
                format!("{marker}{}", entry.label),
                style,
            )));
        }
        if lines.is_empty() {
            lines.push(Line::from(Span::styled(
                "  No matching folders",
                Style::default().fg(DIM).bg(BG),
            )));
        }
        frame.render_widget(
            Paragraph::new(lines).style(Style::default().bg(BG)),
            list_area,
        );
        render_picker_divider(frame, popup_area, divider_area.y, YELLOW);
        frame.render_widget(
            Paragraph::new(hint_lines).style(Style::default().bg(BG)),
            hint_area,
        );
        return;
    }

    let state_note = if picker.scanning {
        " scanning…"
    } else if picker.truncated {
        " limit reached"
    } else {
        ""
    };
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(ACCENT))
        .title(format!(
            "][FIND FILE][ {}/{} ][{}][ hidden:{} gi:{} ][",
            picker.matched(),
            picker.total,
            state_note,
            if picker.show_hidden { "on" } else { "off" },
            if picker.respect_gitignore {
                "on"
            } else {
                "off"
            }
        ))
        .style(Style::default().bg(BG));
    let inner = block.inner(popup_area);
    frame.render_widget(block, popup_area);
    let hint_lines = picker_footer_lines(false, inner_width);
    let hint_rows = hint_lines.len() as u16;
    let [query_area, list_area, divider_area, hint_area] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(1),
        Constraint::Length(hint_rows),
    ])
    .areas(inner);
    let query_line = Line::from(vec![
        Span::styled(" ➤ ", Style::default().fg(ACCENT).bg(BG)),
        Span::styled(picker.query.clone(), Style::default().fg(FG).bg(BG)),
        Span::styled("█", Style::default().fg(ACCENT).bg(BG)),
    ]);
    frame.render_widget(
        Paragraph::new(query_line).style(Style::default().bg(BG)),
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
                Style::default().fg(Color::Rgb(17, 17, 27)).bg(ACCENT),
            )
        } else {
            ("   ", Style::default().fg(FG).bg(BG))
        };
        lines.push(Line::from(Span::styled(
            format!("{marker}{}", item.data.display),
            style,
        )));
    }
    if lines.is_empty() {
        let message = if picker.scanning {
            "  Scanning workspace…"
        } else {
            "  No matching files"
        };
        lines.push(Line::from(Span::styled(
            message,
            Style::default().fg(DIM).bg(BG),
        )));
    }
    frame.render_widget(
        Paragraph::new(lines).style(Style::default().bg(BG)),
        list_area,
    );
    render_picker_divider(frame, popup_area, divider_area.y, ACCENT);
    frame.render_widget(
        Paragraph::new(hint_lines).style(Style::default().bg(BG)),
        hint_area,
    );
}

fn render_project_search(frame: &mut Frame, app: &App, search: &ProjectSearchState, area: Rect) {
    let popup = centered_rect(112, 34, area);
    frame.render_widget(Clear, popup);
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(YELLOW))
        .title(format!(
            "][PROJECT SEARCH][ {} results ][ {} ]",
            search.results.len(),
            if search.scanning {
                "scanning…"
            } else {
                "idle"
            }
        ))
        .style(Style::default().bg(BG));
    let inner = block.inner(popup);
    frame.render_widget(block, popup);
    let [query_area, replace_area, info_area, list_area, hint_area] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(1),
    ])
    .areas(inner);

    let query_marker = if search.field == FindField::Query {
        "█"
    } else {
        ""
    };
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(
                " Query:   ",
                Style::default()
                    .fg(if search.field == FindField::Query {
                        ACCENT
                    } else {
                        DIM
                    })
                    .bg(BG),
            ),
            Span::styled(search.query.clone(), Style::default().fg(FG).bg(BG)),
            Span::styled(query_marker, Style::default().fg(ACCENT).bg(BG)),
        ]))
        .style(Style::default().bg(BG)),
        query_area,
    );
    let replace_marker = if search.field == FindField::Replace {
        "█"
    } else {
        ""
    };
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(
                " Replace: ",
                Style::default()
                    .fg(if search.field == FindField::Replace {
                        ACCENT
                    } else {
                        DIM
                    })
                    .bg(BG),
            ),
            Span::styled(search.replacement.clone(), Style::default().fg(FG).bg(BG)),
            Span::styled(replace_marker, Style::default().fg(ACCENT).bg(BG)),
        ]))
        .style(Style::default().bg(BG)),
        replace_area,
    );
    let info = if let Some(error) = search.error.as_ref() {
        format!(" ! {error}")
    } else {
        let mut info = format!(
            " flags: {}   exact:{} regex:{} whole-word:{}",
            search.flag_summary(),
            search.exact_case,
            search.regex_mode,
            search.whole_word
        );
        if search.truncated {
            info.push_str("   (result limit reached)");
        }
        info
    };
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            info,
            Style::default().fg(DIM).bg(BG),
        )))
        .style(Style::default().bg(BG)),
        info_area,
    );

    let visible = list_area.height as usize;
    let selected = search.selected.min(search.results.len().saturating_sub(1));
    let offset = if visible == 0 {
        0
    } else if selected >= visible {
        selected + 1 - visible
    } else {
        0
    };
    let end = (offset + visible).min(search.results.len());
    let mut lines = Vec::new();
    for (index, result) in search.results.iter().enumerate().take(end).skip(offset) {
        let rel = result
            .path
            .strip_prefix(&app.root)
            .unwrap_or(&result.path)
            .display();
        let preview: String = result.preview.trim().chars().take(100).collect::<String>();
        let text = format!(" {}:{}  {}", rel, result.line + 1, preview);
        let style = if index == selected {
            Style::default().fg(Color::Rgb(17, 17, 27)).bg(YELLOW)
        } else {
            Style::default().fg(FG).bg(BG)
        };
        lines.push(Line::from(Span::styled(text, style)));
    }
    if lines.is_empty() {
        let message = if search.scanning {
            "  Searching workspace…"
        } else if search.searched {
            "  No matches"
        } else {
            "  Type a query and press Enter to search"
        };
        lines.push(Line::from(Span::styled(
            message,
            Style::default().fg(DIM).bg(BG),
        )));
    }
    frame.render_widget(
        Paragraph::new(lines).style(Style::default().bg(BG)),
        list_area,
    );

    let hint = if search.confirm_replace {
        Line::from(Span::styled(
            format!(
                " [y / Enter][➤ Replace all in {} file(s)]   [n / Esc][➤ Cancel]",
                search
                    .results
                    .iter()
                    .map(|r| &r.path)
                    .collect::<std::collections::HashSet<_>>()
                    .len()
            ),
            Style::default().fg(RED).bg(BG),
        ))
    } else {
        Line::from(vec![
            Span::styled(
                " [Enter][➤ search / open / confirm] ",
                Style::default().fg(DIM).bg(BG),
            ),
            Span::styled(" [Tab][➤ Query/Replace] ", Style::default().fg(DIM).bg(BG)),
            Span::styled(
                " [Ctrl+E/R/B][➤ case/regex/word] ",
                Style::default().fg(DIM).bg(BG),
            ),
            Span::styled(" [↑/↓][➤ select] ", Style::default().fg(DIM).bg(BG)),
            Span::styled(" [Esc][➤ close]", Style::default().fg(DIM).bg(BG)),
        ])
    };
    frame.render_widget(
        Paragraph::new(hint).style(Style::default().bg(BG)),
        hint_area,
    );
}

fn render_palette(frame: &mut Frame, palette: &CommandPalette, area: Rect) {
    let popup = centered_rect(90, 26, area);
    frame.render_widget(Clear, popup);
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(ACCENT))
        .title("][COMMAND PALETTE][ F1 / Ctrl+Shift+P ][")
        .style(Style::default().bg(BG));
    let inner = block.inner(popup);
    frame.render_widget(block, popup);
    let [query_area, list_area, hint_area] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(1),
    ])
    .areas(inner);
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(" ➤ ", Style::default().fg(ACCENT).bg(BG)),
            Span::styled(palette.query.clone(), Style::default().fg(FG).bg(BG)),
            Span::styled("█", Style::default().fg(ACCENT).bg(BG)),
        ]))
        .style(Style::default().bg(BG)),
        query_area,
    );
    let filtered = palette.filtered_indices();
    let visible = list_area.height as usize;
    let selected = palette.selected.min(filtered.len().saturating_sub(1));
    let offset = if visible == 0 {
        0
    } else if selected >= visible {
        selected + 1 - visible
    } else {
        0
    };
    let end = (offset + visible).min(filtered.len());
    let mut lines = Vec::new();
    for (row, command_index) in filtered
        .iter()
        .enumerate()
        .skip(offset)
        .take(end.saturating_sub(offset))
    {
        let command = &palette.commands[*command_index];
        let style = if row == selected {
            Style::default().fg(Color::Rgb(17, 17, 27)).bg(ACCENT)
        } else {
            Style::default().fg(FG).bg(BG)
        };
        lines.push(Line::from(Span::styled(
            format!(
                " {} [{}][➤ {}]",
                if row == selected { "➤" } else { " " },
                command.icon,
                command.label
            ),
            style,
        )));
    }
    if lines.is_empty() {
        lines.push(Line::from(Span::styled(
            "  No matching commands",
            Style::default().fg(DIM).bg(BG),
        )));
    }
    frame.render_widget(
        Paragraph::new(lines).style(Style::default().bg(BG)),
        list_area,
    );
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(" [↑/↓][➤ move] ", Style::default().fg(DIM).bg(BG)),
            Span::styled(" [Enter][➤ run] ", Style::default().fg(DIM).bg(BG)),
            Span::styled(" [Esc][➤ close]", Style::default().fg(DIM).bg(BG)),
        ]))
        .style(Style::default().bg(BG)),
        hint_area,
    );
}

fn render_git_panel(frame: &mut Frame, app: &App, area: Rect) {
    let popup = centered_rect(104, 32, area);
    frame.render_widget(Clear, popup);
    let Some(panel) = app.git_panel.as_ref() else {
        return;
    };
    let (title, entries) = match app.git_status.as_ref() {
        Some(status) => (
            format!(
                "][GIT][ {} ][ {} change(s) ]",
                status.branch,
                status.changed_count()
            ),
            status.entries.clone(),
        ),
        None => ("][GIT][ unavailable ]".to_string(), Vec::new()),
    };
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(ACCENT))
        .title(title)
        .style(Style::default().bg(BG));
    let inner = block.inner(popup);
    frame.render_widget(block, popup);
    let hint_lines = wrap_hint_lines(
        &[
            " [Enter][➤ open] ",
            " [d][➤ diff] ",
            " [s/S][➤ stage/all] ",
            " [u/U][➤ unstage/all] ",
            " [x][➤ discard] ",
            " [c][➤ commit] ",
            " [b][➤ branches] ",
            " [l][➤ history] ",
            " [r][➤ refresh] ",
            " [Esc][➤ close]",
        ],
        inner.width as usize,
    );
    let hint_rows = hint_lines.len() as u16;
    let [error_area, list_area, hint_area] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(hint_rows),
    ])
    .areas(inner);
    let error_line = match panel.error.as_ref() {
        Some(error) => Line::from(Span::styled(
            format!(" ! {error}"),
            Style::default().fg(RED).bg(BG),
        )),
        None => Line::from(Span::styled(
            " Changes in working tree (staged + unstaged)",
            Style::default().fg(DIM).bg(BG),
        )),
    };
    frame.render_widget(
        Paragraph::new(error_line).style(Style::default().bg(BG)),
        error_area,
    );
    let visible = list_area.height as usize;
    let selected = panel.selected.min(entries.len().saturating_sub(1));
    let offset = if visible == 0 {
        0
    } else if selected >= visible {
        selected + 1 - visible
    } else {
        0
    };
    let end = (offset + visible).min(entries.len());
    let mut lines = Vec::new();
    for (index, entry) in entries.iter().enumerate().take(end).skip(offset) {
        let style = if index == selected {
            Style::default().fg(Color::Rgb(17, 17, 27)).bg(ACCENT)
        } else {
            Style::default().fg(FG).bg(BG)
        };
        lines.push(Line::from(Span::styled(
            format!(
                " {} {}",
                if index == selected { "➤" } else { " " },
                entry.label()
            ),
            style,
        )));
    }
    if lines.is_empty() {
        let message = if app.git_status.is_some() {
            "  Working tree clean"
        } else {
            "  Not a git repository or git is unavailable"
        };
        lines.push(Line::from(Span::styled(
            message,
            Style::default().fg(DIM).bg(BG),
        )));
    }
    frame.render_widget(
        Paragraph::new(lines).style(Style::default().bg(BG)),
        list_area,
    );
    frame.render_widget(
        Paragraph::new(hint_lines).style(Style::default().bg(BG)),
        hint_area,
    );
}

fn render_list_lines(
    lines: &[String],
    selected: usize,
    empty: &str,
    list_area: Rect,
) -> Vec<Line<'static>> {
    let visible = list_area.height as usize;
    let selected = selected.min(lines.len().saturating_sub(1));
    let offset = if visible == 0 {
        0
    } else if selected >= visible {
        selected + 1 - visible
    } else {
        0
    };
    let end = (offset + visible).min(lines.len());
    let mut out = Vec::new();
    for (index, text) in lines.iter().enumerate().take(end).skip(offset) {
        let style = if index == selected {
            Style::default().fg(Color::Rgb(17, 17, 27)).bg(ACCENT)
        } else {
            Style::default().fg(FG).bg(BG)
        };
        out.push(Line::from(Span::styled(
            format!(" {} {}", if index == selected { "➤" } else { " " }, text),
            style,
        )));
    }
    if out.is_empty() {
        out.push(Line::from(Span::styled(
            format!("  {empty}"),
            Style::default().fg(DIM).bg(BG),
        )));
    }
    out
}

fn render_git_branches(frame: &mut Frame, app: &App, area: Rect) {
    let popup = centered_rect(88, 28, area);
    frame.render_widget(Clear, popup);
    let Some(panel) = app.git_branches.as_ref() else {
        return;
    };
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(ACCENT))
        .title(format!("][GIT BRANCHES][ {} ][", panel.branches.len()))
        .style(Style::default().bg(BG));
    let inner = block.inner(popup);
    frame.render_widget(block, popup);
    let hint_lines = wrap_hint_lines(
        &[
            " [Enter][➤ switch] ",
            " [n][➤ new branch] ",
            " [r][➤ refresh] ",
            " [Esc][➤ close]",
        ],
        inner.width as usize,
    );
    let hint_rows = hint_lines.len() as u16;
    let [note_area, list_area, hint_area] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(hint_rows),
    ])
    .areas(inner);
    let note = match panel.error.as_ref() {
        Some(error) => Line::from(Span::styled(
            format!(" ! {error}"),
            Style::default().fg(RED).bg(BG),
        )),
        None => Line::from(Span::styled(
            " Branches (* = current)",
            Style::default().fg(DIM).bg(BG),
        )),
    };
    frame.render_widget(
        Paragraph::new(note).style(Style::default().bg(BG)),
        note_area,
    );
    let rows: Vec<String> = panel
        .branches
        .iter()
        .map(|branch| format!("{} {}", if branch.current { "*" } else { " " }, branch.name))
        .collect();
    let lines = render_list_lines(&rows, panel.selected, "No branches", list_area);
    frame.render_widget(
        Paragraph::new(lines).style(Style::default().bg(BG)),
        list_area,
    );
    frame.render_widget(
        Paragraph::new(hint_lines).style(Style::default().bg(BG)),
        hint_area,
    );
}

fn render_git_history(frame: &mut Frame, app: &App, area: Rect) {
    let popup = centered_rect(118, 34, area);
    frame.render_widget(Clear, popup);
    let Some(panel) = app.git_history.as_ref() else {
        return;
    };
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(ACCENT))
        .title(format!(
            "][GIT HISTORY][ {} commit(s) ][",
            panel.commits.len()
        ))
        .style(Style::default().bg(BG));
    let inner = block.inner(popup);
    frame.render_widget(block, popup);
    let hint_lines = wrap_hint_lines(
        &[
            " [Enter][➤ view commit] ",
            " [r][➤ refresh] ",
            " [Esc][➤ close]",
        ],
        inner.width as usize,
    );
    let hint_rows = hint_lines.len() as u16;
    let [note_area, list_area, hint_area] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(hint_rows),
    ])
    .areas(inner);
    let note = match panel.error.as_ref() {
        Some(error) => Line::from(Span::styled(
            format!(" ! {error}"),
            Style::default().fg(RED).bg(BG),
        )),
        None => Line::from(Span::styled(
            " Commit history (newest first)",
            Style::default().fg(DIM).bg(BG),
        )),
    };
    frame.render_widget(
        Paragraph::new(note).style(Style::default().bg(BG)),
        note_area,
    );
    let rows: Vec<String> = panel.commits.iter().map(git::GitCommit::label).collect();
    let lines = render_list_lines(&rows, panel.selected, "No commits yet", list_area);
    frame.render_widget(
        Paragraph::new(lines).style(Style::default().bg(BG)),
        list_area,
    );
    frame.render_widget(
        Paragraph::new(hint_lines).style(Style::default().bg(BG)),
        hint_area,
    );
}

fn render_session_panel(frame: &mut Frame, app: &App, area: Rect) {
    let popup = centered_rect(104, 30, area);
    frame.render_widget(Clear, popup);
    let Some(panel) = app.session_panel.as_ref() else {
        return;
    };
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(ACCENT))
        .title(format!("][SESSIONS][ {} ][", panel.sessions.len()))
        .style(Style::default().bg(BG));
    let inner = block.inner(popup);
    frame.render_widget(block, popup);
    let hint_lines = wrap_hint_lines(
        &[
            " [Enter][➤ restore] ",
            " [d][➤ delete] ",
            " [r][➤ refresh] ",
            " [Esc][➤ close]",
        ],
        inner.width as usize,
    );
    let hint_rows = hint_lines.len() as u16;
    let [note_area, list_area, hint_area] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(hint_rows),
    ])
    .areas(inner);
    let note = match panel.error.as_ref() {
        Some(error) => Line::from(Span::styled(
            format!(" ! {error}"),
            Style::default().fg(RED).bg(BG),
        )),
        None => Line::from(Span::styled(
            " Saved workspace sessions (newest first)",
            Style::default().fg(DIM).bg(BG),
        )),
    };
    frame.render_widget(
        Paragraph::new(note).style(Style::default().bg(BG)),
        note_area,
    );
    let rows: Vec<String> = panel
        .sessions
        .iter()
        .map(|info| {
            let when = info
                .saved_at
                .map(format_session_time)
                .unwrap_or_else(|| "unknown".to_string());
            let root = info.root.as_deref().map(status_path).unwrap_or_else(|| {
                info.path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "session".to_string())
            });
            format!("{} tab(s) · {when} · {root}", info.tab_count)
        })
        .collect();
    let lines = render_list_lines(&rows, panel.selected, "No saved sessions", list_area);
    frame.render_widget(
        Paragraph::new(lines).style(Style::default().bg(BG)),
        list_area,
    );
    frame.render_widget(
        Paragraph::new(hint_lines).style(Style::default().bg(BG)),
        hint_area,
    );
}

fn render_branch_prompt(frame: &mut Frame, app: &App) {
    let Some(prompt) = app.branch_prompt.as_ref() else {
        return;
    };
    let mut lines = vec![
        Line::from(""),
        Line::from(vec![
            Span::styled(" ➤ ", Style::default().fg(ACCENT).bg(BG)),
            Span::styled(format!("{}█", prompt.name), Style::default().fg(FG).bg(BG)),
        ]),
    ];
    if let Some(error) = prompt.error.as_ref() {
        lines.push(Line::from(Span::styled(
            format!(" ! {error}"),
            Style::default().fg(RED).bg(BG),
        )));
    } else {
        lines.push(Line::from(""));
    }
    lines.push(Line::from(Span::styled(
        " [Enter][➤ Create branch]   [Esc][➤ Cancel]",
        Style::default().fg(DIM).bg(BG),
    )));
    render_lines_dialog(
        frame,
        centered_rect(72, 8, frame.area()),
        "][GIT NEW BRANCH][",
        ACCENT,
        lines,
    );
}

fn render_git_discard_prompt(frame: &mut Frame, app: &App) {
    let Some(entry) = app.git_discard_prompt.as_ref() else {
        return;
    };
    let kind = if entry.is_untracked() {
        "Delete untracked file"
    } else {
        "Discard working tree changes"
    };
    let lines = vec![
        Line::from(""),
        Line::from(Span::styled(
            format!(" {kind}: {}", entry.rel),
            Style::default().fg(YELLOW).bg(BG),
        )),
        Line::from(Span::styled(
            " This cannot be undone.",
            Style::default().fg(DIM).bg(BG),
        )),
        Line::from(vec![
            Span::styled(" [y/Enter][➤ ", Style::default().fg(RED).bg(BG)),
            Span::styled("Confirm ", Style::default().fg(FG).bg(BG)),
            Span::styled(" [n/Esc][➤ ", Style::default().fg(DIM).bg(BG)),
            Span::styled("Cancel", Style::default().fg(FG).bg(BG)),
        ]),
    ];
    render_lines_dialog(
        frame,
        centered_rect(76, 8, frame.area()),
        "][GIT DISCARD][",
        RED,
        lines,
    );
}

fn render_diff_view(frame: &mut Frame, view: &DiffView, area: Rect) {
    let popup = centered_rect(114, 36, area);
    frame.render_widget(Clear, popup);
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(ACCENT))
        .title(format!(
            "][{}][ {} line(s) ][",
            view.title,
            view.lines.len()
        ))
        .style(Style::default().bg(BG));
    let inner = block.inner(popup);
    frame.render_widget(block, popup);
    let [list_area, hint_area] =
        Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).areas(inner);
    let visible = list_area.height as usize;
    let offset = view.scroll.min(view.lines.len());
    let end = (offset + visible).min(view.lines.len());
    let mut lines = Vec::new();
    for line in &view.lines[offset..end] {
        let style = if line.starts_with('+') && !line.starts_with("+++") {
            Style::default().fg(GREEN).bg(BG)
        } else if line.starts_with('-') && !line.starts_with("---") {
            Style::default().fg(RED).bg(BG)
        } else if line.starts_with("@@")
            || line.starts_with("===")
            || line.starts_with("diff --git")
        {
            Style::default().fg(ACCENT).bg(BG)
        } else {
            Style::default().fg(FG).bg(BG)
        };
        lines.push(Line::from(Span::styled(line.clone(), style)));
    }
    if lines.is_empty() {
        lines.push(Line::from(Span::styled(
            "  No diff available",
            Style::default().fg(DIM).bg(BG),
        )));
    }
    frame.render_widget(
        Paragraph::new(lines).style(Style::default().bg(BG)),
        list_area,
    );
    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(
                " [↑/↓ PgUp/PgDn Home/End][➤ scroll] ",
                Style::default().fg(DIM).bg(BG),
            ),
            Span::styled(" [Esc][➤ close]", Style::default().fg(DIM).bg(BG)),
        ]))
        .style(Style::default().bg(BG)),
        hint_area,
    );
}
