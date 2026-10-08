//! Phase 9 editor component: renders the rope buffer and routes input.

use std::cell::Cell;

use crossterm::event::{KeyCode, KeyModifiers};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Style},
    text::{Line, Span},
    widgets::Paragraph,
};

use dok::prelude::*;

use crate::editor::buffer::EditorBuffer;

/// The root editor widget: owns an [`EditorBuffer`] and renders the
/// visible window, scrolling to keep the cursor on screen.
pub struct EditorWidget {
    id: ComponentId,
    pub buffer: EditorBuffer,
    scroll_y: usize,
    scroll_x: usize,
    /// Area from the last render, for mouse hit-testing later.
    last_area: Cell<Option<Rect>>,
}

impl EditorWidget {
    pub fn new(id: ComponentId, buffer: EditorBuffer) -> Self {
        Self {
            id,
            buffer,
            scroll_y: 0,
            scroll_x: 0,
            last_area: Cell::new(None),
        }
    }

    /// Adjust scroll offsets so the cursor is visible.
    fn ensure_cursor_visible(&mut self, width: usize, height: usize) {
        if self.buffer.cursor_y < self.scroll_y {
            self.scroll_y = self.buffer.cursor_y;
        } else if height > 0 && self.buffer.cursor_y >= self.scroll_y + height {
            self.scroll_y = self.buffer.cursor_y + 1 - height;
        }
        if self.buffer.cursor_x < self.scroll_x {
            self.scroll_x = self.buffer.cursor_x;
        } else if width > 0 && self.buffer.cursor_x >= self.scroll_x + width {
            self.scroll_x = self.buffer.cursor_x + 1 - width;
        }
    }
}

impl Component for EditorWidget {
    fn id(&self) -> ComponentId {
        self.id
    }

    fn handle_event(&mut self, event: &InputEvent, ctx: &UiContext) -> EventResult {
        match event {
            InputEvent::Key { code, modifiers } => {
                if !ctx.is_focused(self.id) {
                    return EventResult::Ignored;
                }
                // Ctrl-modified keys are reserved for the app/shortcuts.
                if modifiers.contains(KeyModifiers::CONTROL) {
                    return EventResult::Ignored;
                }
                match code {
                    KeyCode::Char(c) => {
                        self.buffer.insert_char(*c);
                    }
                    KeyCode::Enter => {
                        self.buffer.insert_newline();
                    }
                    KeyCode::Backspace => {
                        self.buffer.delete_backward();
                    }
                    KeyCode::Delete => {
                        self.buffer.delete_forward();
                    }
                    KeyCode::Left => self.buffer.move_left(),
                    KeyCode::Right => self.buffer.move_right(),
                    KeyCode::Up => self.buffer.move_up(),
                    KeyCode::Down => self.buffer.move_down(),
                    _ => return EventResult::Ignored,
                }
                let (w, h) = self
                    .last_area
                    .get()
                    .map(|a| (a.width as usize, a.height as usize))
                    .unwrap_or((80, 24));
                self.ensure_cursor_visible(w, h);
                EventResult::Consumed(None)
            }
            _ => EventResult::Ignored,
        }
    }

    fn draw(&self, frame: &mut Frame, area: Rect, ctx: &UiContext) {
        self.last_area.set(Some(area));

        let height = area.height as usize;
        let width = area.width as usize;
        let total = self.buffer.line_count();

        let mut lines: Vec<Line> = Vec::new();
        for y in self.scroll_y..(self.scroll_y + height).min(total) {
            let line = self.buffer.text.line(y);
            let mut s: String = line.chars().skip(self.scroll_x).take(width).collect();
            while s.ends_with('\n') || s.ends_with('\r') {
                s.pop();
            }
            lines.push(Line::from(Span::raw(s)));
        }
        // Pad remaining rows so stale glyphs don't linger.
        while lines.len() < height {
            lines.push(Line::from(Span::raw("~".to_string())).style(Style::default().fg(Color::DarkGray)));
        }

        frame.render_widget(Paragraph::new(lines), area);

        // Map logical cursor to terminal coordinates.
        if ctx.is_focused(self.id) {
            let cx = area.x + (self.buffer.cursor_x.saturating_sub(self.scroll_x)) as u16;
            let cy = area.y + (self.buffer.cursor_y.saturating_sub(self.scroll_y)) as u16;
            if cx < area.x + area.width && cy < area.y + area.height {
                frame.set_cursor_position((cx, cy));
            }
        }
    }
}
