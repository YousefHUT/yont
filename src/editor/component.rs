//! Phase 9 editor component: renders the rope buffer and routes input.

use std::cell::Cell;

use crossterm::event::{KeyCode, KeyModifiers};
use ratatui::{
    Frame,
    layout::Rect,
    style::Color,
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

    /// Load a file from disk into the editor buffer.
    /// Resets cursor and scroll offsets to the beginning.
    pub fn load_file(&mut self, path: &std::path::Path) -> std::io::Result<()> {
        let file = std::fs::File::open(path)?;
        let rope = ropey::Rope::from_reader(file).unwrap_or_default();
        self.buffer = EditorBuffer::from_rope(rope);
        self.scroll_y = 0;
        self.scroll_x = 0;
        Ok(())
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
                // Ctrl-modified keys are reserved for word jumps / shortcuts;
                // only pass genuine Ctrl+Char combos back out.
                let ctrl = modifiers.contains(KeyModifiers::CONTROL);
                let shift = modifiers.contains(KeyModifiers::SHIFT);
                if ctrl {
                    match code {
                        KeyCode::Left => self.buffer.move_word_left(shift),
                        KeyCode::Right => self.buffer.move_word_right(shift),
                        _ => return EventResult::Ignored,
                    }
                    let (w, h) = self
                        .last_area
                        .get()
                        .map(|a| (a.width as usize, a.height as usize))
                        .unwrap_or((80, 24));
                    let gutter = self.buffer.line_count().to_string().len().max(3) + 1;
                    self.ensure_cursor_visible(w.saturating_sub(gutter), h);
                    return EventResult::Consumed(None);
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
                    KeyCode::Left => self.buffer.move_left(shift),
                    KeyCode::Right => self.buffer.move_right(shift),
                    KeyCode::Up => self.buffer.move_up(shift),
                    KeyCode::Down => self.buffer.move_down(shift),
                    _ => return EventResult::Ignored,
                }
                let gutter = self.buffer.line_count().to_string().len().max(3) + 1;
                let (w, h) = self
                    .last_area
                    .get()
                    .map(|a| (a.width as usize, a.height as usize))
                    .unwrap_or((80, 24));
                self.ensure_cursor_visible(w.saturating_sub(gutter), h);
                EventResult::Consumed(None)
            }
            _ => EventResult::Ignored,
        }
    }

    fn draw(&self, frame: &mut Frame, area: Rect, ctx: &UiContext) {
        self.last_area.set(Some(area));

        let height = area.height as usize;
        let total = self.buffer.line_count();
        let gutter_width = total.to_string().len().max(3) + 1;
        let width = (area.width as usize).saturating_sub(gutter_width);

        let sel = self.buffer.get_selection_range();
        let sel_style = dok::theme::Style::new().bg(Color::Blue).fg(Color::White);
        let num_style = dok::theme::Style::new().fg(Color::DarkGray);

        let mut lines: Vec<dok::rich_text::Line> = Vec::new();
        for y in self.scroll_y..(self.scroll_y + height).min(total) {
            // ---- Gutter: right-aligned line number ----
            let num = format!("{:>width$} ", y + 1, width = gutter_width.saturating_sub(1));
            let mut spans = vec![dok::rich_text::Span::styled(num, num_style.clone())];

            // ---- Text: per-char spans with selection highlight ----
            let line = self.buffer.text.line(y);
            let line_start = self.buffer.text.line_to_char(y);
            let visible: Vec<char> = line
                .chars()
                .skip(self.scroll_x)
                .take(width)
                .filter(|c| *c != '\n' && *c != '\r')
                .collect();

            let mut run = String::new();
            let mut run_selected = None::<bool>;
            for (i, c) in visible.iter().enumerate() {
                let char_idx = line_start + self.scroll_x + i;
                let selected = sel.map(|(s, e)| char_idx >= s && char_idx < e).unwrap_or(false);
                match run_selected {
                    Some(prev) if prev == selected => run.push(*c),
                    _ => {
                        if !run.is_empty() {
                            spans.push(if run_selected == Some(true) {
                                dok::rich_text::Span::styled(std::mem::take(&mut run), sel_style.clone())
                            } else {
                                dok::rich_text::Span::new(std::mem::take(&mut run))
                            });
                        }
                        run.push(*c);
                        run_selected = Some(selected);
                    }
                }
            }
            if !run.is_empty() {
                spans.push(if run_selected == Some(true) {
                    dok::rich_text::Span::styled(run, sel_style.clone())
                } else {
                    dok::rich_text::Span::new(run)
                });
            }

            lines.push(dok::rich_text::Line::new(spans));
        }
        // Pad remaining rows so stale glyphs don't linger.
        while lines.len() < height {
            let pad = format!("{:>width$}\n", "~", width = gutter_width.saturating_sub(1));
            lines.push(dok::rich_text::Line::new(vec![
                dok::rich_text::Span::styled(pad, dok::theme::Style::new().fg(Color::DarkGray)),
            ]));
        }

        let ratatui_lines: Vec<ratatui::text::Line<'static>> =
            lines.iter().map(|l| l.to_ratatui()).collect();
        frame.render_widget(Paragraph::new(ratatui_lines), area);

        // Map logical cursor to terminal coordinates, offset by the gutter.
        if ctx.is_focused(self.id) {
            let cx = area.x
                + gutter_width as u16
                + (self.buffer.cursor_x.saturating_sub(self.scroll_x)) as u16;
            let cy = area.y + (self.buffer.cursor_y.saturating_sub(self.scroll_y)) as u16;
            if cx < area.x + area.width && cy < area.y + area.height {
                frame.set_cursor_position((cx, cy));
            }
        }
    }
}
