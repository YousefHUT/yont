//! yont — a text editor built on the `dok` TUI framework.
//!
//! Phase 8 bootstrap: proves the `dok-lib` linkage by rendering a simple
//! shell that shows the target file path.

use std::io::{self, Stdout};

use crossterm::{
    event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEventKind, KeyModifiers},
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use ratatui::{
    Frame as RatatuiFrame, Terminal,
    backend::CrosstermBackend,
    layout::Rect,
};

use dok::prelude::*;

mod editor;

use editor::{EditorBuffer, EditorWidget};

/// RAII guard: restores the terminal even on panic/early return.
struct TerminalGuard;

impl TerminalGuard {
    fn new() -> io::Result<Self> {
        enable_raw_mode()?;
        execute!(io::stdout(), EnterAlternateScreen, EnableMouseCapture)?;
        Ok(Self)
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen, DisableMouseCapture);
    }
}

fn run(terminal: &mut Terminal<CrosstermBackend<Stdout>>, file_path: &str) -> io::Result<()> {
    let rope = if file_path.is_empty() {
        ropey::Rope::new()
    } else {
        match std::fs::File::open(file_path) {
            Ok(f) => ropey::Rope::from_reader(f).unwrap_or_default(),
            Err(_) => {
                // File doesn't exist yet — start with an empty buffer.
                ropey::Rope::new()
            }
        }
    };

    let mut editor = EditorWidget::new(ComponentId(10), EditorBuffer::from_rope(rope));
    let ctx = UiContext {
        focused: Some(ComponentId(10)),
        ..Default::default()
    };

    loop {
        terminal.draw(|frame: &mut RatatuiFrame| {
            let area: Rect = frame.area();
            editor.draw(frame, area, &ctx);
        })?;

        match event::read()? {
            Event::Key(key) if key.kind == KeyEventKind::Press => {
                if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c')
                {
                    break;
                }
                if key.code == KeyCode::Esc {
                    break;
                }
                let input = InputEvent::from(Event::Key(key));
                let _ = editor.handle_event(&input, &ctx);
            }
            Event::Resize(w, h) => {
                let _ = editor.handle_event(&InputEvent::Resize(w, h), &ctx);
            }
            _ => {}
        }
    }
    Ok(())
}

fn main() -> io::Result<()> {
    // Usage: yont [file_path]
    let file_path = std::env::args().nth(1).unwrap_or_default();

    let _guard = TerminalGuard::new()?;
    let backend = CrosstermBackend::new(io::stdout());
    let mut terminal = Terminal::new(backend)?;
    run(&mut terminal, &file_path)
}
