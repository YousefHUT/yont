//! Interactive file explorer widget for the sidebar.
//!
//! Renders a flattened, expandable directory tree with keyboard navigation.
//! Emits [`AppMessage::OpenFile`] when a file is activated.

use std::cell::Cell;
use std::path::{Path, PathBuf};

use crossterm::event::{KeyCode, MouseEventKind};
use ratatui::{
    Frame,
    layout::Rect,
    style::Color,
    widgets::Paragraph,
};

use dok::prelude::*;

/// A single row in the flattened file tree.
#[derive(Debug, Clone)]
struct FileItem {
    path: PathBuf,
    name: String,
    is_dir: bool,
    depth: usize,
    is_expanded: bool,
}

/// Interactive file explorer — a vertical, scrollable directory tree.
pub struct FileExplorerWidget {
    id: ComponentId,
    items: Vec<FileItem>,
    /// Index of the currently selected row.
    selected: usize,
    /// First visible row (vertical scroll offset).
    scroll_offset: Cell<usize>,
    /// Area from the last render, for scroll clamping.
    last_area: Cell<Rect>,
}

impl FileExplorerWidget {
    pub fn new(id: ComponentId) -> Self {
        let root = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let mut items = Vec::new();
        Self::read_dir(&root, 0, &mut items);
        Self {
            id,
            items,
            selected: 0,
            scroll_offset: Cell::new(0),
            last_area: Cell::new(Rect::default()),
        }
    }

    /// Read a directory and append its entries to `out`.
    fn read_dir(dir: &Path, depth: usize, out: &mut Vec<FileItem>) {
        let mut entries: Vec<_> = match std::fs::read_dir(dir) {
            Ok(entries) => entries.filter_map(|e| e.ok()).collect(),
            Err(_) => return,
        };
        // Sort: directories first, then alphabetically.
        entries.sort_by(|a, b| {
            let a_is_dir = a.path().is_dir();
            let b_is_dir = b.path().is_dir();
            b_is_dir
                .cmp(&a_is_dir)
                .then_with(|| a.file_name().cmp(&b.file_name()))
        });
        for entry in entries {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            let is_dir = path.is_dir();
            out.push(FileItem {
                path: path.clone(),
                name,
                is_dir,
                depth,
                is_expanded: false,
            });
        }
    }

    /// Toggle a directory expanded/collapsed at the given item index.
    fn toggle_dir(&mut self, idx: usize) {
        if idx >= self.items.len() {
            return;
        }
        let is_dir = self.items[idx].is_dir;
        if !is_dir {
            return;
        }
        let was_expanded = self.items[idx].is_expanded;
        let depth = self.items[idx].depth;
        let path = self.items[idx].path.clone();

        if was_expanded {
            // Collapse: remove all descendants.
            let mut remove_count = 0;
            for i in (idx + 1)..self.items.len() {
                if self.items[i].depth > depth {
                    remove_count += 1;
                } else {
                    break;
                }
            }
            for _ in 0..remove_count {
                self.items.remove(idx + 1);
            }
            self.items[idx].is_expanded = false;
        } else {
            // Expand: read children and insert after this item.
            let mut children = Vec::new();
            Self::read_dir(&path, depth + 1, &mut children);
            let mut insert_idx = idx + 1;
            for child in children {
                self.items.insert(insert_idx, child);
                insert_idx += 1;
            }
            self.items[idx].is_expanded = true;
        }
    }
}

impl Component for FileExplorerWidget {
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
                    KeyCode::Enter => {
                        if let Some(item) = self.items.get(self.selected) {
                            if item.is_dir {
                                self.toggle_dir(self.selected);
                                EventResult::handled()
                            } else {
                                EventResult::message(AppMessage::OpenFile(item.path.clone()))
                            }
                        } else {
                            EventResult::Ignored
                        }
                    }
                    _ => EventResult::Ignored,
                }
            }
            InputEvent::Mouse { kind, x, y, .. } => {
                let area = self.last_area.get();
                match kind {
                    MouseEventKind::ScrollDown => {
                        let height = area.height as usize;
                        let total = self.items.len();
                        let max_scroll = total.saturating_sub(height);
                        let mut scroll_offset = self.scroll_offset.get();
                        scroll_offset = (scroll_offset + 3).min(max_scroll);
                        self.scroll_offset.set(scroll_offset);
                        EventResult::handled()
                    }
                    MouseEventKind::ScrollUp => {
                        let mut scroll_offset = self.scroll_offset.get();
                        scroll_offset = scroll_offset.saturating_sub(3);
                        self.scroll_offset.set(scroll_offset);
                        EventResult::handled()
                    }
                    MouseEventKind::Up(crossterm::event::MouseButton::Left) => {
                        if area.contains((*x, *y).into()) {
                            let rel_y = (*y - area.y) as usize;
                            let clicked_idx = self.scroll_offset.get() + rel_y;
                            if clicked_idx < self.items.len() {
                                self.selected = clicked_idx;
                                let item = &self.items[clicked_idx];
                                if item.is_dir {
                                    self.toggle_dir(clicked_idx);
                                    return EventResult::handled();
                                } else {
                                    return EventResult::Consumed(Some(AppMessage::OpenFile(item.path.clone())));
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
        let height = area.height as usize;
        let mut scroll_offset = self.scroll_offset.get();

        // Clamp scroll offset so the selected row stays visible.
        if self.selected < scroll_offset {
            scroll_offset = self.selected;
        } else if height > 0 && self.selected >= scroll_offset + height {
            scroll_offset = self.selected + 1 - height;
        }
        self.scroll_offset.set(scroll_offset);

        let mut lines: Vec<dok::rich_text::Line> = Vec::new();
        for (i, item) in self
            .items
            .iter()
            .enumerate()
            .skip(scroll_offset)
            .take(height)
        {
            let indent = "  ".repeat(item.depth);
            let prefix = if item.is_dir {
                if item.is_expanded {
                    "[-]"
                } else {
                    "[+]"
                }
            } else {
                "   "
            };
            let is_selected = i == self.selected;

            let style = if is_selected {
                dok::theme::Style::new()
                    .fg(Color::Black)
                    .bg(Color::White)
                    .bold()
            } else if item.is_dir {
                dok::theme::Style::new().fg(Color::Cyan)
            } else {
                dok::theme::Style::new().fg(Color::White)
            };

            let text = format!("{}{} {}", indent, prefix, item.name);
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
