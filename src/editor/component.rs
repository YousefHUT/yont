//! Phase 9 editor component: renders the rope buffer and routes input.

use std::cell::Cell;
use std::path::PathBuf;

use crossterm::event::{KeyCode, KeyModifiers, MouseEventKind};
use ratatui::{
    Frame,
    layout::Rect,
    style::Color,
    widgets::{Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState},
};

use dok::prelude::*;

use crate::editor::buffer::EditorBuffer;
use crate::extensions::{ExtensionManager, TreeSitterExtension};

/// The root editor widget: owns an [`EditorBuffer`] and renders the
/// visible window, scrolling to keep the cursor on screen.
pub struct EditorWidget {
    id: ComponentId,
    pub buffer: EditorBuffer,
    scroll_y: usize,
    scroll_x: usize,
    /// Area from the last render, for mouse hit-testing later.
    last_area: Cell<Option<Rect>>,
    /// Path of the currently open file, if any.
    current_file_path: Option<PathBuf>,
    /// Persistent system clipboard handle — keeps the OS clipboard alive.
    clipboard: Option<arboard::Clipboard>,
    /// Extension manager for syntax highlighting and other plugins.
    extensions: ExtensionManager,
}

impl EditorWidget {
    pub fn new(id: ComponentId, buffer: EditorBuffer) -> Self {
        let mut extensions = ExtensionManager::new();
        // Register the tree-sitter syntax highlighter by default.
        extensions.register(Box::new(TreeSitterExtension::new()));
        Self {
            id,
            buffer,
            scroll_y: 0,
            scroll_x: 0,
            last_area: Cell::new(None),
            current_file_path: None,
            clipboard: arboard::Clipboard::new().ok(),
            extensions,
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
        self.current_file_path = Some(path.to_path_buf());
        // Notify extensions about the file open.
        self.extensions.on_file_open(path, &self.buffer.text);
        Ok(())
    }

    /// Save the buffer to the current file path.
    pub fn save(&self) -> std::io::Result<()> {
        if let Some(path) = &self.current_file_path {
            let mut file = std::fs::File::create(path)?;
            self.buffer.text.write_to(&mut file)?;
        }
        Ok(())
    }

    /// Get mutable access to the extension manager.
    pub fn extensions_mut(&mut self) -> &mut ExtensionManager {
        &mut self.extensions
    }

    /// Get read-only access to the extension manager.
    pub fn extensions(&self) -> &ExtensionManager {
        &self.extensions
    }

    /// Scrolloff margins — keep the cursor away from viewport edges.
    const SCROLLOFF_X: usize = 5;
    const SCROLLOFF_Y: usize = 2;

    /// Ensure the cursor is visible by adjusting both scroll offsets.
    fn ensure_cursor_visible(&mut self, viewport_width: usize, viewport_height: usize) {
        // Vertical follow with scrolloff
        if self.buffer.cursor_y < self.scroll_y + Self::SCROLLOFF_Y {
            self.scroll_y = self.buffer.cursor_y.saturating_sub(Self::SCROLLOFF_Y);
        } else if viewport_height > 0
            && self.buffer.cursor_y >= self.scroll_y + viewport_height - Self::SCROLLOFF_Y
        {
            self.scroll_y = (self.buffer.cursor_y + Self::SCROLLOFF_Y + 1).saturating_sub(viewport_height);
        }
        // Horizontal follow with scrolloff
        if self.buffer.cursor_x < self.scroll_x + Self::SCROLLOFF_X {
            self.scroll_x = self.buffer.cursor_x.saturating_sub(Self::SCROLLOFF_X);
        } else if viewport_width > 0
            && self.buffer.cursor_x >= self.scroll_x + viewport_width - Self::SCROLLOFF_X
        {
            self.scroll_x = (self.buffer.cursor_x + Self::SCROLLOFF_X + 1).saturating_sub(viewport_width);
        }
    }

    /// Map a mouse click (x, y) to a logical cursor position.
    /// Returns (cursor_x, cursor_y) or None if the click is outside the text area.
    fn click_to_cursor(&self, x: u16, y: u16, area: Rect, gutter_width: usize) -> Option<(usize, usize)> {
        let text_x = area.x + gutter_width as u16;
        let text_y = area.y;
        if x < text_x || y < text_y {
            return None;
        }
        let rel_x = (x - text_x) as usize + self.scroll_x;
        let rel_y = (y - text_y) as usize + self.scroll_y;
        if rel_y >= self.buffer.line_count() {
            return None;
        }
        let max_x = self.buffer.line_len(rel_y);
        Some((rel_x.min(max_x), rel_y))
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
                let ctrl = modifiers.contains(KeyModifiers::CONTROL);
                let shift = modifiers.contains(KeyModifiers::SHIFT);
                if ctrl {
                    match code {
                        KeyCode::Char('s') => {
                            return EventResult::message(AppMessage::SaveFile);
                        }
                        KeyCode::Char('z') => {
                            self.buffer.undo();
                            // Sync viewport to restored cursor position.
                            let (w, h) = self
                                .last_area
                                .get()
                                .map(|a| (a.width as usize, a.height as usize))
                                .unwrap_or((80, 24));
                            let gutter = self.buffer.line_count().to_string().len().max(3) + 1;
                            self.ensure_cursor_visible(w.saturating_sub(gutter), h);
                            return EventResult::Consumed(None);
                        }
                        KeyCode::Char('y') => {
                            self.buffer.redo();
                            // Sync viewport to restored cursor position.
                            let (w, h) = self
                                .last_area
                                .get()
                                .map(|a| (a.width as usize, a.height as usize))
                                .unwrap_or((80, 24));
                            let gutter = self.buffer.line_count().to_string().len().max(3) + 1;
                            self.ensure_cursor_visible(w.saturating_sub(gutter), h);
                            return EventResult::Consumed(None);
                        }
                        KeyCode::Char('c') => {
                            // Copy selection to system clipboard.
                            if let Some((start, end)) = self.buffer.get_selection_range() {
                                let text: String = self.buffer.text.slice(start..end).to_string();
                                if let Some(clipboard) = &mut self.clipboard {
                                    let _ = clipboard.set_text(text);
                                }
                            }
                            return EventResult::Consumed(None);
                        }
                        KeyCode::Char('x') => {
                            // Cut selection to system clipboard.
                            if let Some((start, end)) = self.buffer.get_selection_range() {
                                let text: String = self.buffer.text.slice(start..end).to_string();
                                if let Some(clipboard) = &mut self.clipboard {
                                    let _ = clipboard.set_text(text);
                                }
                                self.buffer.delete_selection();
                            }
                            return EventResult::Consumed(None);
                        }
                        KeyCode::Char('v') => {
                            // Paste from system clipboard.
                            if let Some(clipboard) = &mut self.clipboard {
                                if let Ok(text) = clipboard.get_text() {
                                    self.buffer.paste(&text);
                                }
                            }
                            return EventResult::Consumed(None);
                        }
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
                        if ctrl {
                            self.buffer.delete_word_backward();
                        } else {
                            self.buffer.delete_backward();
                        }
                    }
                    KeyCode::Delete => {
                        if ctrl {
                            self.buffer.delete_word_forward();
                        } else {
                            self.buffer.delete_forward();
                        }
                    }
                    KeyCode::Left => self.buffer.move_left(shift),
                    KeyCode::Right => self.buffer.move_right(shift),
                    KeyCode::Up => self.buffer.move_up(shift),
                    KeyCode::Down => self.buffer.move_down(shift),
                    KeyCode::Tab => {
                        if shift {
                            self.buffer.dedent();
                        } else {
                            self.buffer.indent();
                        }
                    }
                    _ => return EventResult::Ignored,
                }
                let gutter = self.buffer.line_count().to_string().len().max(3) + 1;
                let (w, h) = self
                    .last_area
                    .get()
                    .map(|a| (a.width as usize, a.height as usize))
                    .unwrap_or((80, 24));
                self.ensure_cursor_visible(w.saturating_sub(gutter), h);
                // Notify extensions about text edits.
                self.extensions.on_text_edit(&self.buffer.text);
                EventResult::Consumed(None)
            }
            InputEvent::Mouse { kind, x, y, .. } => {
                if !ctx.is_focused(self.id) {
                    return EventResult::Ignored;
                }
                let area = self.last_area.get().unwrap_or(Rect::default());
                let gutter_width = self.buffer.line_count().to_string().len().max(3) + 1;
                let scrollbar_x = area.right().saturating_sub(1);
                let text_x = area.x + gutter_width as u16;
                match kind {
                    MouseEventKind::ScrollDown => {
                        let height = area.height as usize;
                        let total = self.buffer.line_count();
                        let max_scroll = total.saturating_sub(height);
                        self.scroll_y = (self.scroll_y + 3).min(max_scroll);
                        EventResult::handled()
                    }
                    MouseEventKind::ScrollUp => {
                        self.scroll_y = self.scroll_y.saturating_sub(3);
                        EventResult::handled()
                    }
                    // Scrollbar drag: route to Y-axis scroll only
                    MouseEventKind::Down(crossterm::event::MouseButton::Left) if *x == scrollbar_x => {
                        // Start scrollbar drag — scroll proportionally
                        let height = area.height as usize;
                        let total = self.buffer.line_count();
                        if height > 0 && total > height {
                            let rel_y = (*y - area.y) as usize;
                            let max_scroll = total.saturating_sub(height);
                            self.scroll_y = (rel_y * max_scroll / height).min(max_scroll);
                        }
                        EventResult::handled()
                    }
                    MouseEventKind::Drag(crossterm::event::MouseButton::Left) if *x == scrollbar_x => {
                        // Continue scrollbar drag
                        let height = area.height as usize;
                        let total = self.buffer.line_count();
                        if height > 0 && total > height {
                            let rel_y = (*y - area.y) as usize;
                            let max_scroll = total.saturating_sub(height);
                            self.scroll_y = (rel_y * max_scroll / height).min(max_scroll);
                        }
                        EventResult::handled()
                    }
                    // Gutter click/drag: select entire line(s)
                    MouseEventKind::Down(crossterm::event::MouseButton::Left) if *x < text_x => {
                        let rel_y = (*y - area.y) as usize + self.scroll_y;
                        if rel_y < self.buffer.line_count() {
                            self.buffer.cursor_y = rel_y;
                            self.buffer.cursor_x = self.buffer.line_len(rel_y);
                            self.buffer.selection_anchor = Some((0, rel_y));
                            self.ensure_cursor_visible(
                                (area.width as usize).saturating_sub(gutter_width),
                                area.height as usize,
                            );
                            return EventResult::handled();
                        }
                        EventResult::Ignored
                    }
                    MouseEventKind::Drag(crossterm::event::MouseButton::Left) if *x < text_x => {
                        let rel_y = (*y - area.y) as usize + self.scroll_y;
                        if rel_y < self.buffer.line_count() {
                            self.buffer.cursor_y = rel_y;
                            self.buffer.cursor_x = self.buffer.line_len(rel_y);
                            self.ensure_cursor_visible(
                                (area.width as usize).saturating_sub(gutter_width),
                                area.height as usize,
                            );
                            return EventResult::handled();
                        }
                        EventResult::Ignored
                    }
                    // Text area: normal selection
                    MouseEventKind::Down(crossterm::event::MouseButton::Left) => {
                        if let Some((cx, cy)) = self.click_to_cursor(*x, *y, area, gutter_width) {
                            self.buffer.cursor_x = cx;
                            self.buffer.cursor_y = cy;
                            self.buffer.selection_anchor = Some((cx, cy));
                            self.ensure_cursor_visible(
                                (area.width as usize).saturating_sub(gutter_width),
                                area.height as usize,
                            );
                            return EventResult::handled();
                        }
                        EventResult::Ignored
                    }
                    MouseEventKind::Drag(crossterm::event::MouseButton::Left) => {
                        if let Some((cx, cy)) = self.click_to_cursor(*x, *y, area, gutter_width) {
                            self.buffer.cursor_x = cx;
                            self.buffer.cursor_y = cy;
                            self.ensure_cursor_visible(
                                (area.width as usize).saturating_sub(gutter_width),
                                area.height as usize,
                            );
                            return EventResult::handled();
                        }
                        EventResult::Ignored
                    }
                    _ => EventResult::Ignored,
                }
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

        // ---- Horizontal overflow indicators ----
        let text_x = area.x + gutter_width as u16;
        let indicator_style = ratatui::style::Style::default()
            .fg(Color::Yellow)
            .add_modifier(ratatui::style::Modifier::BOLD);
        if self.scroll_x > 0 {
            let line = ratatui::text::Line::from(ratatui::text::Span::styled("<", indicator_style));
            let para = ratatui::widgets::Paragraph::new(line);
            frame.render_widget(para, Rect { x: text_x, y: area.y, width: 1, height: 1 });
        }
        let max_line_len = (0..total).map(|i| self.buffer.line_len(i)).max().unwrap_or(0);
        if (self.scroll_x + width) < max_line_len {
            let line = ratatui::text::Line::from(ratatui::text::Span::styled(">", indicator_style));
            let para = ratatui::widgets::Paragraph::new(line);
            frame.render_widget(para, Rect { x: text_x + width as u16 - 1, y: area.y, width: 1, height: 1 });
        }

        // ---- Scrollbar on the right edge (ratio-scaled thumb) ----
        let show_scrollbar = total > height;
        if show_scrollbar {
            let max_y = total.saturating_sub(height);
            let position_y = if max_y > 0 {
                self.scroll_y * (total.saturating_sub(1)) / max_y
            } else {
                0
            };
            let mut sb_state = ScrollbarState::new(total)
                .position(position_y)
                .viewport_content_length(height);
            frame.render_stateful_widget(
                Scrollbar::new(ScrollbarOrientation::VerticalRight),
                Rect {
                    x: area.x + area.width.saturating_sub(1),
                    y: area.y,
                    width: 1,
                    height: area.height,
                },
                &mut sb_state,
            );
        }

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
