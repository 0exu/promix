/*
Well guys this is the starting of my coding part where i am declearing the main where the callings will be avaliable and the runner will be created.
This will handle the entire project so be respectfull to this rs file. Now i am using rust for this entire project.
*/
// 1. use cargo for installation any library and rustc for single code compilation and debug
// 2. Please don't use ai code agents this is completely prohibited because they will put huge garbadge to this language
// 3. Always try to commit on newer branch if that is a feature and thing.
// Let's build this thing.... ;-)

use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use ratatui::widgets::Paragraph;
use ratatui::{DefaultTerminal, Frame};
mod check_os; //included chech_os fun from check_os/checkos.rs

fn main() -> color_eyre::Result<()> {
    color_eyre::install()?;
    ratatui::run(checkos)?;
    Ok(())
}

fn checkos(terminal: &mut DefaultTerminal) -> std::io::Result<()> {
    loop {
        terminal.draw(render)?;
        if let Event::Key(key) = event::read()? {
            if key.kind == KeyEventKind::Press
                && key.code == KeyCode::Char('q')
                && key.modifiers.contains(KeyModifiers::CONTROL)
            {
                break Ok(());
            }
        }
    }
}

fn render(frame: &mut Frame) {
    let debug_os = match check_os::checkos::check_os() {
        1 => "Linux distro, Not assuming ubuntu... :)",
        2 => "Windows shit... :-(",
        3 => "MacOs the richy viber... huh!",
        _ => "Okay, I need to research about this one...",
    };
    let starting_engine = format!("Hello from promix, press ctrl+q to quit\n\n{debug_os}");
    let widget = Paragraph::new(starting_engine);
    frame.render_widget(widget, frame.area());
}
