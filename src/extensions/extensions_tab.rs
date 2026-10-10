//! Extensions sidebar widget — displays installed extensions with toggle checkboxes.

use std::cell::Cell;

use crossterm::event::{KeyCode, MouseButton, MouseEventKind};
use ratatui::{
    Frame,
    layout::Rect,
    style::Color,
    widgets::Paragraph,
};

use dok::prelude::*;

use crate::extensions::engine::ExtensionInfo;

/// Sidebar widget that lists installed extensions with [x]/[ ] toggles.
pub struct ExtensionsWidget {
    id: ComponentId,
    /// Extension metadata mirrored from the ExtensionManager.
    items: Vec<ExtensionInfo>,
    /// Index of the currently selected row.
    selected: usize,
    /// Area from the last render, for mouse hit-testing.
    last_area: Cell<Rect>,
}

impl ExtensionsWidget {
    pub fn new(id: ComponentId, items: Vec<ExtensionInfo>) -> Self {
        Self {
            id,
            items,
            selected: 0,
            last_area: Cell::new(Rect::default()),
        }
    }

    /// Update the displayed extension list (e.g., after a toggle).
    pub fn update_items(&mut self, items: Vec<ExtensionInfo>) {
        self.items = items;
        if self.selected >= self.items.len() {
            self.selected = 0;
        }
    }

    /// Toggle the extension at the given row index. Returns the extension id.
    pub fn toggle_at(&mut self, idx: usize) -> Option<String> {
        if let Some(item) = self.items.get_mut(idx) {
            item.enabled = !item.enabled;
            return Some(item.id.clone());
        }
        None
    }
}

impl Component for ExtensionsWidget {
    fn id(&self) -> ComponentId {
        self.id
    }

    fn handle_event(&mut self, event: &InputEvent, ctx: &UiContext) -> EventResult {
        match event {
            InputEvent::Key { code, .. } => {
                if !ctx.is_focused(self.id) {
                    return EventResult::Ignored;
                }
                match code {
                    KeyCode::Up => {
                        if self.selected > 0 {
                            self.selected -= 1;
                        }
                        EventResult::handled()
                    }
                    KeyCode::Down => {
                        if self.selected + 1 < self.items.len() {
                            self.selected += 1;
                        }
                        EventResult::handled()
                    }
                    KeyCode::Enter | KeyCode::Char(' ') => {
                        let id = self.toggle_at(self.selected);
                        if let Some(id) = id {
                            return EventResult::message(AppMessage::ToggleExtension(id));
                        }
                        EventResult::Ignored
                    }
                    _ => EventResult::Ignored,
                }
            }
            InputEvent::Mouse { kind, x, y, .. } => {
                let area = self.last_area.get();
                match kind {
                    MouseEventKind::Up(MouseButton::Left) => {
                        if area.contains((*x, *y).into()) {
                            let rel_y = (*y - area.y) as usize;
                            if rel_y < self.items.len() {
                                self.selected = rel_y;
                                let id = self.toggle_at(rel_y);
                                if let Some(id) = id {
                                    return EventResult::Consumed(Some(AppMessage::ToggleExtension(id)));
                                }
                            }
                        }
                        EventResult::Ignored
                    }
                    _ => EventResult::Ignored,
                }
            }
            _ => EventResult::Ignored,
        }
    }

    fn draw(&self, frame: &mut Frame, area: Rect, _ctx: &UiContext) {
        self.last_area.set(area);

        let mut lines: Vec<dok::rich_text::Line> = Vec::new();
        for (i, item) in self.items.iter().enumerate().take(area.height as usize) {
            let checkbox = if item.enabled { "[x]" } else { "[ ]" };
            let is_selected = i == self.selected;

            let style = if is_selected {
                dok::theme::Style::new()
                    .fg(Color::Black)
                    .bg(Color::White)
                    .bold()
            } else {
                dok::theme::Style::new().fg(Color::White)
            };

            let text = format!("{} {}", checkbox, item.name);
            lines.push(dok::rich_text::Line::new(vec![
                dok::rich_text::Span::styled(text, style),
            ]));
        }

        let ratatui_lines: Vec<ratatui::text::Line> =
            lines.iter().map(|l| l.to_ratatui()).collect();
        let paragraph = Paragraph::new(ratatui_lines);
        frame.render_widget(paragraph, area);
    }
}
