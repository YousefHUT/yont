//! yont — a text editor built on the `dok` TUI framework.
//!
//! Phase 12: dynamic application layout — a toggleable left sidebar
//! (Files / Git / Extensions / Settings tabs) wrapping the editor view.

use std::io::{self, Stdout};

use crossterm::{
    event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEventKind, KeyModifiers},
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use ratatui::{
    Frame as RatatuiFrame, Terminal,
    backend::CrosstermBackend,
    layout::{Constraint, Direction, Layout, Rect},
};

use dok::prelude::*;
use dok::layout::{FlexibleGrid, GridRow};
use dok::theme::{BorderStyle, Padding, Style, WidgetStyle};
use ratatui::style::Color;

mod editor;
mod extensions;
mod sidebar;

use editor::{EditorBuffer, EditorWidget};
use extensions::ExtensionsWidget;
use sidebar::FileExplorerWidget;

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

// Well-known component ids.
const ID_BUTTON: ComponentId = ComponentId(1);
const ID_EDITOR: ComponentId = ComponentId(10);
const ID_SIDEBAR_TAB: ComponentId = ComponentId(20);

/// Dynamic layout state for the root application.
struct AppState {
    sidebar_open: bool,
    active_sidebar_tab: usize,
    /// Name of the currently open file, if any.
    current_file: Option<String>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            sidebar_open: false,
            active_sidebar_tab: 0,
            current_file: None,
        }
    }
}

/// Borderless toggle-button style: zero border thickness, zero padding.
fn toggle_button_style() -> WidgetStyle {
    let base = Style::new()
        .border(BorderStyle::None)
        .padding(Padding::ZERO)
        .bg(Color::Reset)
        .fg(Color::Gray);
    WidgetStyle {
        normal: base.clone(),
        hover: base.clone().fg(Color::White).bold(),
        focused: base.fg(Color::Black).bg(Color::Gray).bold(),
    }
}

fn sidebar_tabs() -> Tab {
    Tab::new(
        ID_SIDEBAR_TAB,
        vec![
            ("Files".into(), Box::new(FileExplorerWidget::new(ComponentId(21))) as Box<dyn Component>),
            ("Git".into(), Box::new(Label::new(ComponentId(22), "Git status here")) as Box<dyn Component>),
            ("Ext".into(), Box::new(ExtensionsWidget::new(ComponentId(23), vec![])) as Box<dyn Component>),
        ],
    )
}

/// Build the root layout. `editor` is moved in when provided; its slot is
/// always the editor cell. Ownership moves between rebuilds so the editor
/// buffer survives sidebar toggles.
fn build_grid(sidebar_open: bool, editor: Option<Box<dyn Component>>, active_tab: usize) -> FlexibleGrid {
    let toggle = Box::new(
        Button::new(ID_BUTTON, if sidebar_open { "X" } else { "☰" })
            .with_style(toggle_button_style()),
    ) as Box<dyn Component>;
    let menu_bar = Box::new(MenuBar::new(
        ComponentId(30),
        vec!["File".into(), "Edit".into(), "View".into(), "Help".into()],
    )) as Box<dyn Component>;

    if sidebar_open {
        FlexibleGrid::new(vec![
            GridRow::new(
                Constraint::Length(1),
                vec![Constraint::Length(5), Constraint::Length(20), Constraint::Min(0)],
            )
            .cell(0, toggle)
            .cell(1, menu_bar),
            GridRow::new(
                Constraint::Min(0),
                vec![Constraint::Length(25), Constraint::Min(0)],
            )
            .cell(0, {
                let mut tab = sidebar_tabs();
                tab.set_active(active_tab);
                Box::new(tab) as Box<dyn Component>
            })
            .cell(1, editor.unwrap_or_else(placeholder)),
        ])
    } else {
        FlexibleGrid::new(vec![
            GridRow::new(
                Constraint::Length(1),
                vec![Constraint::Length(5), Constraint::Length(20), Constraint::Min(0)],
            )
            .cell(0, toggle)
            .cell(1, menu_bar),
            GridRow::new(Constraint::Min(0), vec![Constraint::Percentage(100)])
                .cell(0, editor.unwrap_or_else(placeholder)),
        ])
    }
}

fn placeholder() -> Box<dyn Component> {
    Box::new(EditorWidget::new(ID_EDITOR, EditorBuffer::default()))
}

/// Remove and return the child with `id` from the grid, if present.
fn take_child(grid: &mut FlexibleGrid, id: ComponentId) -> Option<Box<dyn Component>> {
    for row in grid.rows.iter_mut() {
        for cell in row.cells.iter_mut() {
            if let Some(child) = cell
                && child.id() == id
            {
                return cell.take();
            }
        }
    }
    None
}

/// Rebuild the root grid for the current state, re-parenting the live
/// editor (and its buffer) into the new layout.
fn rebuild(grid: &mut FlexibleGrid, state: &AppState) {
    let editor = take_child(grid, ID_EDITOR);
    *grid = build_grid(state.sidebar_open, editor, state.active_sidebar_tab);
}

fn run(terminal: &mut Terminal<CrosstermBackend<Stdout>>, file_path: &str) -> io::Result<()> {
    let rope = if file_path.is_empty() {
        ropey::Rope::new()
    } else {
        match std::fs::File::open(file_path) {
            Ok(f) => ropey::Rope::from_reader(f).unwrap_or_default(),
            Err(_) => ropey::Rope::new(), // File doesn't exist yet.
        }
    };

    let mut state = AppState::default();
    let editor: Box<dyn Component> = Box::new(EditorWidget::new(
        ID_EDITOR,
        EditorBuffer::from_rope(rope),
    ));
    let mut grid = build_grid(state.sidebar_open, Some(editor), state.active_sidebar_tab);
    let mut ctx = UiContext {
        focused: Some(ID_EDITOR),
        ..Default::default()
    };

    // Populate the extensions sidebar on boot.
    refresh_extensions_widget(&mut grid);

    loop {
        terminal.draw(|frame: &mut RatatuiFrame| {
            let area: Rect = frame.area();
            // Split off a 1-row status bar at the bottom.
            let rows = Layout::default()
                .direction(Direction::Vertical)
                .constraints([Constraint::Min(0), Constraint::Length(1)])
                .split(area);
            grid.draw(frame, rows[0], &ctx);
            // Status bar: show the currently open file.
            let status = match &state.current_file {
                Some(name) => format!(" {}", name),
                None => " No file".to_string(),
            };
            let status_bar = ratatui::widgets::Paragraph::new(status)
                .style(ratatui::style::Style::default().fg(Color::Black).bg(Color::White));
            frame.render_widget(status_bar, rows[1]);
        })?;

        match event::read()? {
            Event::Key(key) if key.kind == KeyEventKind::Press => {
                if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('q')
                {
                    break;
                }
                if key.code == KeyCode::Esc {
                    break;
                }
                // Global hotkey: Ctrl+B toggles the sidebar (VS Code standard).
                if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('b')
                {
                    state.sidebar_open = !state.sidebar_open;
                    rebuild(&mut grid, &state);
                    continue;
                }
                let input = InputEvent::from(Event::Key(key));
                let result = grid.handle_event(&input, &ctx);
                if let Some(msg) = result.into_message() {
                    handle_message(msg, &mut state, &mut grid, &mut ctx);
                }
            }
            Event::Mouse(m) => {
                ctx.mouse_pos = Some((m.column, m.row));
                let input = InputEvent::from(Event::Mouse(m));
                let result = grid.handle_event(&input, &ctx);
                if let Some(msg) = result.into_message() {
                    handle_message(msg, &mut state, &mut grid, &mut ctx);
                }
            }
            Event::Resize(w, h) => {
                let _ = grid.handle_event(&InputEvent::Resize(w, h), &ctx);
            }
            _ => {}
        }
    }
    Ok(())
}

/// Central message routing for app-level messages.
fn handle_message(
    msg: AppMessage,
    state: &mut AppState,
    grid: &mut FlexibleGrid,
    ctx: &mut UiContext,
) {
    match msg {
        AppMessage::ButtonClicked(id) if id == ID_BUTTON => {
            state.sidebar_open = !state.sidebar_open;
            rebuild(grid, state);
        }
        AppMessage::ToggleSidebar => {
            state.sidebar_open = !state.sidebar_open;
            rebuild(grid, state);
        }
        AppMessage::OpenFile(path) => {
            // Find the editor widget in the grid and load the file.
            if let Some(editor) = find_editor(grid)
                && editor.load_file(&path).is_ok()
            {
                state.current_file = path.file_name().map(|n| n.to_string_lossy().to_string());
                // Focus the editor so the user can start typing immediately.
                ctx.focused = Some(ID_EDITOR);
            }
        }
        AppMessage::SaveFile => {
            if let Some(editor) = find_editor(grid)
                && editor.save().is_ok()
            {
                if let Some(name) = &state.current_file {
                    state.current_file = Some(format!("{} (saved)", name));
                }
            }
        }
        AppMessage::MenuBarClicked(_, idx) => {
            // Menu bar items clicked — wire basic actions for now.
            match idx {
                0 => {
                    // "File" menu — emit SaveFile
                    if let Some(editor) = find_editor(grid)
                        && editor.save().is_ok()
                    {
                        if let Some(name) = &state.current_file {
                            state.current_file = Some(format!("{} (saved)", name));
                        }
                    }
                }
                1 => {
                    // "Edit" menu — placeholder to prove routing works
                }
                _ => {}
            }
        }
        AppMessage::ToggleExtension(id) => {
            // Find the editor widget and toggle the extension.
            if let Some(editor) = find_editor(grid) {
                editor.extensions_mut().toggle(&id);
            }
            // Refresh the Extensions sidebar widget with updated metadata.
            refresh_extensions_widget(grid);
        }
        AppMessage::FocusRequested(id) => {
            ctx.focused = Some(id);
        }
        _ => {}
    }
}

/// Refresh the Extensions sidebar widget with current extension metadata.
fn refresh_extensions_widget(grid: &mut FlexibleGrid) {
    // Collect current info from the editor first.
    let info = find_editor(grid)
        .map(|editor| editor.extensions().get_all_info());
    if let Some(info) = info {
        // Now update the ExtensionsWidget.
        for row in &mut grid.rows {
            for cell in &mut row.cells {
                if let Some(child) = cell
                    && child.id() == ComponentId(23)
                {
                    let any: &mut dyn std::any::Any = child;
                    if let Some(widget) = any.downcast_mut::<ExtensionsWidget>() {
                        widget.update_items(info.clone());
                    }
                }
            }
        }
    }
}

/// Find the editor widget anywhere in the grid tree.
fn find_editor(grid: &mut FlexibleGrid) -> Option<&mut EditorWidget> {
    for row in &mut grid.rows {
        for cell in &mut row.cells {
            if let Some(child) = cell
                && child.id() == ID_EDITOR
            {
                // Downcast via Any: Component: Any, so we can coerce.
                let any: &mut dyn std::any::Any = child;
                return any.downcast_mut::<EditorWidget>();
            }
        }
    }
    None
}

fn main() -> io::Result<()> {
    // Usage: yont [file_path]
    let file_path = std::env::args().nth(1).unwrap_or_default();

    let _guard = TerminalGuard::new()?;
    let backend = CrosstermBackend::new(io::stdout());
    let mut terminal = Terminal::new(backend)?;
    run(&mut terminal, &file_path)
}
