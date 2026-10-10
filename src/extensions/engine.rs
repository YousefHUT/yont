//! Extension Engine — a trait-based plugin system for the editor.
//!
//! Extensions can hook into the editor lifecycle (file open, text edit)
//! and provide syntax highlighting per line. They can be toggled on/off
//! from the sidebar UI.

use ropey::Rope;

use dok::rich_text::Line;

/// A toggleable editor extension (syntax highlighter, auto-complete, etc.).
pub trait Extension {
    /// Unique identifier (e.g., "rust-syntax").
    fn id(&self) -> &str;
    /// Display name (e.g., "Rust Syntax Highlighting").
    fn name(&self) -> &str;
    /// Short description of what the extension does.
    fn description(&self) -> &str;
    /// Whether the extension is currently enabled.
    fn is_enabled(&self) -> bool;
    /// Enable or disable the extension.
    fn set_enabled(&mut self, enabled: bool);

    // ----- Lifecycle hooks (default: no-op) -----

    /// Called when a file is opened into the editor.
    fn on_file_open(&mut self, _path: &std::path::Path, _text: &Rope) {}

    /// Called after every text mutation.
    fn on_text_edit(&mut self, _text: &Rope) {}

    /// Provide a highlighted line for rendering. Returns `None` if the
    /// extension doesn't handle this line (fall back to plain text).
    fn provide_highlights(&self, _line_idx: usize, _text: &Rope) -> Option<Line> {
        None
    }
}

/// Metadata about an extension instance (for UI display).
#[derive(Clone)]
pub struct ExtensionInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    pub enabled: bool,
}

/// Manages a collection of extensions.
pub struct ExtensionManager {
    extensions: Vec<Box<dyn Extension>>,
}

impl ExtensionManager {
    pub fn new() -> Self {
        Self {
            extensions: Vec::new(),
        }
    }

    /// Register a new extension.
    pub fn register(&mut self, ext: Box<dyn Extension>) {
        self.extensions.push(ext);
    }

    /// Enable an extension by id.
    pub fn enable(&mut self, id: &str) {
        for ext in &mut self.extensions {
            if ext.id() == id {
                ext.set_enabled(true);
            }
        }
    }

    /// Disable an extension by id.
    pub fn disable(&mut self, id: &str) {
        for ext in &mut self.extensions {
            if ext.id() == id {
                ext.set_enabled(false);
            }
        }
    }

    /// Toggle an extension by id. Returns the new enabled state.
    pub fn toggle(&mut self, id: &str) -> bool {
        for ext in &mut self.extensions {
            if ext.id() == id {
                let new_state = !ext.is_enabled();
                ext.set_enabled(new_state);
                return new_state;
            }
        }
        false
    }

    /// Get metadata for all extensions (for UI display).
    pub fn get_all_info(&self) -> Vec<ExtensionInfo> {
        self.extensions
            .iter()
            .map(|ext| ExtensionInfo {
                id: ext.id().to_string(),
                name: ext.name().to_string(),
                description: ext.description().to_string(),
                enabled: ext.is_enabled(),
            })
            .collect()
    }

    /// Notify all enabled extensions that a file was opened.
    pub fn on_file_open(&mut self, path: &std::path::Path, text: &Rope) {
        for ext in &mut self.extensions {
            if ext.is_enabled() {
                ext.on_file_open(path, text);
            }
        }
    }

    /// Notify all enabled extensions that the text was edited.
    pub fn on_text_edit(&mut self, text: &Rope) {
        for ext in &mut self.extensions {
            if ext.is_enabled() {
                ext.on_text_edit(text);
            }
        }
    }

    /// Ask enabled extensions for a highlighted line. Returns the first
    /// `Some(line)` result, or `None` if no extension handles this line.
    pub fn provide_highlights(&self, line_idx: usize, text: &Rope) -> Option<Line> {
        for ext in &self.extensions {
            if ext.is_enabled() {
                if let Some(line) = ext.provide_highlights(line_idx, text) {
                    return Some(line);
                }
            }
        }
        None
    }
}

impl Default for ExtensionManager {
    fn default() -> Self {
        Self::new()
    }
}
