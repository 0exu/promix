// Documentation will come after this part
// Filesystem and input/output and path buffer is now getting integration...
use std::fs;
use std::path::PathBuf;

use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use ratatui::layout::{Constraint, Layout};
use ratatui::style::{Color, Style};
use ratatui::widgets::{Block, Paragraph};
use ratatui::{DefaultTerminal, Frame};
use tui_textarea::TextArea;

//included chech_os fun from check_os/checkos.rs
//mod check_os;

fn main() -> color_eyre::Result<()> {
    color_eyre::install()?;

    let path = std::env::args().nth(1).map(PathBuf::from);
    ratatui::run(|terminal| promixengine(terminal, path))?;
    Ok(())
}

fn promixengine(terminal: &mut DefaultTerminal, path: Option<PathBuf>) -> std::io::Result<()> {
    let (text, mut status) = match &path {
        Some(p) => match fs::read_to_string(p) {
            Ok(text) => (text, format!("[Promix] Opened {}", p.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                (String::new(), format!("[Promix] New file: {}", p.display()))
            }
            Err(e) => (
                String::new(),
                format!("[Promix] Cloudn't open {}: {e}", p.display()),
            ),
        },
        None => (
            String::new(),
            "No file path. Usage: promix <file>".to_string(),
        ),
    };

    let mut textarea = TextArea::from(text.lines());
    let mut dirty = false;
    let mut confirm_quit = false;

    loop {
        terminal.draw(|frame| render(frame, &textarea, &status, confirm_quit))?;
        if let Event::Key(key) = event::read()? {
            if key.kind != KeyEventKind::Press {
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

            // dirty file marker..
            if textarea.input(key) {
                dirty = true;
            }
        }
    }
}

fn save(path: &Option<PathBuf>, textarea: &TextArea) -> Result<String, String> {
    let Some(path) = path else {
        return Err("No file path. Start with: promix <file>".to_string());
    };

    fs::write(path, textarea.lines().join("\n"))
        .map_err(|e| format!("[Promix][] Save Failed: {e}"))?;
    Ok(format!("[Promix][] Saved {}", path.display()))
}

fn render(frame: &mut Frame, textarea: &TextArea, status: &str, confirm_quit: bool) {
    let warning_height = if confirm_quit { 3 } else { 0 };
    let [editor, warning_area, bar] = Layout::vertical([
        Constraint::Min(1),
        Constraint::Length(warning_height),
        Constraint::Length(1),
    ])
    .areas(frame.area());

    frame.render_widget(textarea, editor);
    frame.render_widget(Paragraph::new(status), bar);

    if confirm_quit {
        let warning = Paragraph::new(
            "Unsaved changes!   y = save and quit   n = quit without saving   Esc = cancel",
        )
        .block(Block::bordered().title("Warning"))
        .style(Style::default().fg(Color::Red));
        frame.render_widget(warning, warning_area);
    }
}
