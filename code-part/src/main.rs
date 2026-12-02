// Filesystem and input/output and path buffer is now getting integration...
use base64::Engine as _;
use std::fs;
use std::io;
use std::io::Write;
use std::path::PathBuf;

// main libraries for total engine
use ratatui::crossterm::event::{
    self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
    Event, KeyCode, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind,
};
use ratatui::crossterm::execute;
use ratatui::layout::{Alignment, Constraint, Layout, Position, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, Paragraph};
use ratatui::{DefaultTerminal, Frame};
use tui_textarea::{CursorMove, Scrolling, TextArea};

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

// main starting is here
fn main() -> color_eyre::Result<()> {
    color_eyre::install()?;

    let path = std::env::args().nth(1).map(PathBuf::from);
    ratatui::run(|terminal| promixengine(terminal, path))?;
    Ok(())
}

// paste cpu load handler
fn normalize_paste(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

// handling the clipboard bug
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

// text editing engine of promix
fn promixengine(terminal: &mut DefaultTerminal, path: Option<PathBuf>) -> std::io::Result<()> {
    let _terminal_features = TerminalFeatures::enable()?;

    // File path handler
    let (text, mut status) = match &path {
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
            "[USAGE][➤ promix <new/path of that file>".to_string(),
        ),
    };

    let mut textarea = TextArea::from(text.lines());
    // Without this line will not generate there
    textarea.set_line_number_style(Style::default().fg(Color::Rgb(108, 112, 134)));
    textarea.set_cursor_line_style(Style::default().bg(Color::Rgb(49, 50, 60)));

    let mut dirty = false;
    let mut confirm_quit = false;
    let mut show_help = false;
    let mut jump_input: Option<String> = None;
    let mut mouse_anchor: Option<(usize, usize)> = None;
    let mut clipboard = arboard::Clipboard::new().ok();

    loop {
        terminal.draw(|frame| {
            render(
                frame,
                &textarea,
                &path,
                dirty,
                &status,
                confirm_quit,
                show_help,
                jump_input.as_deref(),
            )
        })?;

        match event::read()? {
            Event::Key(key) => {
                if key.kind != KeyEventKind::Press {
                    continue;
                }

                // Jump on line no function
                if jump_input.is_some() {
                    match key.code {
                        KeyCode::Enter => {
                            let input = jump_input.take().unwrap_or_default();
                            let total = textarea.lines().len();
                            match input.parse::<usize>() {
                                Ok(n) if (1..=total).contains(&n) => {
                                    let row = (n - 1).min(u16::MAX as usize) as u16;
                                    textarea.move_cursor(CursorMove::Jump(row, 0));
                                    status = format!("[JUMPED-ON][➤ {n}]");
                                }
                                _ => {
                                    status = if input.is_empty() {
                                        format!("[INVALID][➤ 1-{total}]")
                                    } else {
                                        format!("[INVALID-LINE][➤ No line {input} (1-{total})]")
                                    };
                                }
                            }
                        }
                        KeyCode::Esc => {
                            jump_input = None;
                            status = "[CANCELED][➤ Jump to line]".to_string();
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

                //Now y/n & esc are added
                if confirm_quit {
                    match key.code {
                        KeyCode::Char('y') | KeyCode::Char('Y') => match save(&path, &textarea) {
                            Ok(_) => break Ok(()),            //saved successfylly
                            Err(message) => status = message, //failed stay open
                        },
                        KeyCode::Char('n') | KeyCode::Char('N') => break Ok(()), //Discard changes
                        KeyCode::Esc => {
                            confirm_quit = false;
                            status = "Quit canclled".to_string();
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

                // Ctrl + j handler: ask for a line number on the status bar
                if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('j') {
                    jump_input = Some(String::new());
                    continue;
                }

                // Ctrl + q handler
                if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('q') {
                    if dirty {
                        confirm_quit = true; //grace quit
                    } else {
                        break Ok(()); //Nothing unsaved mode so normal quit
                    }
                    continue;
                }

                // Ctrl + s handler
                if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('s') {
                    match save(&path, &textarea) {
                        Ok(message) => {
                            status = message;
                            dirty = false;
                        }
                        Err(message) => status = message,
                    }
                    continue;
                }

                //Ctrl + a: select all
                if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('a') {
                    textarea.select_all();
                    continue;
                }

                //ctrl + c handler
                if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
                    if textarea.is_selecting() {
                        textarea.copy();
                        copy_to_system(&textarea.yank_text(), clipboard.as_mut());
                        status = "[COPIED]".into();
                    }
                    continue;
                }

                //ctrl+v handler
                if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('v') {
                    if let Some(clipboard) = clipboard.as_mut() {
                        if let Ok(text) = clipboard.get_text() {
                            if textarea.insert_str(normalize_paste(&text)) {
                                dirty = true;
                            }
                        }
                    }
                    continue;
                }

                // ctrl + z handler
                if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('z') {
                    if textarea.undo() {
                        dirty = true;
                        status = "[UNDO][➤ Change reverted".to_string();
                    } else {
                        status = "[UNDO][➤ Nothing to undo".to_string();
                    }
                    continue;
                }

                // ctrl + r handler
                if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('r') {
                    if textarea.redo() {
                        dirty = true;
                        status = "[REDO][➤ Change re-applied".to_string();
                    } else {
                        status = "[REDO][➤ Nothing to redo".to_string();
                    }
                    continue;
                }

                // dirty file marker..
                if textarea.input(key) {
                    dirty = true;
                }
            }

            // paste past and line jump event holder
            Event::Paste(text) => {
                if !confirm_quit
                    && !show_help
                    && jump_input.is_none()
                    && textarea.insert_str(normalize_paste(&text))
                {
                    dirty = true;
                }
            }

            // Mouse/cursor event handler
            Event::Mouse(mouse) => {
                if confirm_quit || show_help || jump_input.is_some() {
                    continue;
                }
                let position = Position::new(mouse.column, mouse.row);
                match mouse.kind {
                    MouseEventKind::Down(MouseButton::Left) => {
                        if let Some((row, col)) = textarea.cursor_at_position(position) {
                            textarea.cancel_selection();
                            textarea.move_cursor(CursorMove::Jump(row as u16, col as u16));
                            mouse_anchor = Some((row, col));
                        } else {
                            mouse_anchor = None;
                        }
                    }
                    MouseEventKind::Drag(MouseButton::Left) => {
                        if let (Some(anchor), Some((row, col))) =
                            (mouse_anchor, textarea.cursor_at_position(position))
                        {
                            textarea
                                .move_cursor(CursorMove::Jump(anchor.0 as u16, anchor.1 as u16));
                            textarea.start_selection();
                            textarea.move_cursor(CursorMove::Jump(row as u16, col as u16));
                        }
                    }
                    MouseEventKind::Up(MouseButton::Left) => mouse_anchor = None,
                    // scrolling feature vertical
                    MouseEventKind::ScrollUp => {
                        textarea.scroll(Scrolling::Delta { rows: -1, cols: 0 });
                    }
                    MouseEventKind::ScrollDown => {
                        textarea.scroll(Scrolling::Delta { rows: 1, cols: 0 });
                    }
                    // scrolling feature horizontal
                    MouseEventKind::ScrollLeft => {
                        textarea.scroll(Scrolling::Delta { rows: 0, cols: -3 });
                    }
                    MouseEventKind::ScrollRight => {
                        textarea.scroll(Scrolling::Delta { rows: 0, cols: 3 });
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

// file save and error holder
fn save(path: &Option<PathBuf>, textarea: &TextArea) -> Result<String, String> {
    let Some(path) = path else {
        return Err("[USAGE][➤ promix <new/path of that file>".to_string());
    };

    fs::write(path, textarea.lines().join("\n"))
        .map_err(|e| format!("[PROMIX][➤ Save Failed: {e}"))?;
    Ok(format!("[PROMIX][➤ Saved {}", path.display()))
}

// ui and render holder area
fn render(
    frame: &mut Frame,
    textarea: &TextArea,
    path: &Option<PathBuf>,
    dirty: bool,
    status: &str,
    confirm_quit: bool,
    show_help: bool,
    jump_input: Option<&str>,
) {
    //warning block
    let [editor_area, bar_area] =
        Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).areas(frame.area());

    // Rounded border for main window
    let editor_block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::default().fg(Color::Rgb(88, 91, 112)));
    let editor_inner = editor_block.inner(editor_area);

    frame.render_widget(editor_block, editor_area);
    frame.render_widget(textarea, editor_inner);

    // Quit confirmation window holder
    if confirm_quit {
        let bg = Color::Rgb(30, 30, 46);
        let fg = Color::Rgb(205, 214, 244);

        let popup_area = centered_rect(35, 8, frame.area());
        frame.render_widget(Clear, popup_area);
        let key_style = Style::default().fg(Color::Rgb(243, 139, 168)).bg(bg);
        let text_style = Style::default().fg(fg).bg(bg);

        let warning_lines = vec![
            Line::from(""),
            Line::from(Span::styled("          [☔][UNSAVED] ", key_style)),
            Line::from(""),
            Line::from(vec![
                Span::styled(" [y][➤ ", key_style),
                Span::styled("   Save & quit ", text_style),
            ]),
            Line::from(vec![
                Span::styled(" [n][➤ ", key_style),
                Span::styled("   Quit without saving ", text_style),
            ]),
            Line::from(vec![
                Span::styled(" [ESC][➤ ", key_style),
                Span::styled(" Cancle  ", text_style),
            ]),
        ];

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

    let _filename = path
        .as_ref()
        .and_then(|p| p.file_name())
        .and_then(|name| name.to_str())
        .unwrap_or("[No name!]");
    let (row, col) = textarea.cursor();
    let cursor_text = format!("Ln {}, Col {}", row + 1, col + 1);
    let right_width = cursor_text.len() as u16;

    let [left_area, right_area] =
        Layout::horizontal([Constraint::Min(1), Constraint::Length(right_width)]).areas(bar_area);
    let mut left_spans = vec![
        Span::styled(
            " [PROMIX][☯] ",
            Style::default().fg(Color::Rgb(17, 17, 27)).bg(accent),
        ),
        //Span::styled(format!(" {filename} "), Style::default().fg(fg).bg(bg)),
    ];

    if dirty {
        left_spans.push(Span::styled(" 🌿", Style::default().fg(yellow).bg(bg)));
    }

    if let Some(input) = jump_input {
        left_spans.push(Span::styled(
            format!(" [JUMP TO][➤ (1-{}): {input}█", textarea.lines().len()),
            Style::default().fg(yellow).bg(bg),
        ));
    } else if !status.is_empty() {
        left_spans.push(Span::styled(
            format!(" {status} "),
            Style::default().fg(dim).bg(bg),
        ));
    }

    // show help inner menu holder
    if show_help {
        let popup_area = centered_rect(45, 13, frame.area());
        frame.render_widget(Clear, popup_area);

        let key_style = Style::default().fg(accent).bg(bg);
        let text_style = Style::default().fg(fg).bg(bg);
        let help_lines = vec![
            Line::from(""),
            Line::from(vec![
                Span::styled(" [Ctrl + h][➤ ", key_style),
                Span::styled(" Open the help menu", text_style),
            ]),
            Line::from(vec![
                Span::styled(" [Ctrl + s][➤ ", key_style),
                Span::styled(" Save written file ", text_style),
            ]),
            Line::from(vec![
                Span::styled(" [Ctrl + q][➤ ", key_style),
                Span::styled(" Quiting promix ", text_style),
            ]),
            Line::from(vec![
                Span::styled(" [Ctrl + a][➤ ", key_style),
                Span::styled(" Select all ", text_style),
            ]),
            Line::from(vec![
                Span::styled(" [Ctrl + j][➤ ", key_style),
                Span::styled(" Jump to line number ", text_style),
            ]),
            Line::from(vec![
                Span::styled(" [Ctrl + c][➤ ", key_style),
                Span::styled(" Copy selection (clipboard)", text_style),
            ]),
            Line::from(vec![
                Span::styled(" [Ctrl + v][➤ ", key_style),
                Span::styled(" Paste selection (clipboard)", text_style),
            ]),
            Line::from(vec![
                Span::styled(" [Ctrl + z][➤ ", key_style),
                Span::styled(" Undo changes", text_style),
            ]),
            Line::from(vec![
                Span::styled(" [Ctrl + r][➤ ", key_style),
                Span::styled(" Redo changes", text_style),
            ]),
            Line::from(""),
            Line::from(vec![
                Span::styled(" [Esc][➤ ", key_style),
                Span::styled("      Close help/cancel ", text_style),
            ]),
            Line::from(vec![
                Span::styled(" [y / n][➤ ", key_style),
                Span::styled("    Save / Discard on quit ", text_style),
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

    let right_line = Line::from(vec![Span::styled(
        cursor_text,
        Style::default().fg(accent).bg(bg),
    )]);

    frame.render_widget(
        Paragraph::new(right_line)
            .alignment(Alignment::Right)
            .style(Style::default().bg(bg)),
        right_area,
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
