//! Tree-sitter syntax highlighting extension for Rust source files.

use ropey::Rope;
use tree_sitter::{Parser, Tree};

use dok::rich_text::{Line, Span};
use dok::theme::Style;
use ratatui::style::Color;

use crate::extensions::engine::Extension;

/// A tree-sitter based syntax highlighter for Rust.
pub struct TreeSitterExtension {
    enabled: bool,
    parser: Parser,
    tree: Option<Tree>,
}

impl TreeSitterExtension {
    pub fn new() -> Self {
        let mut parser = Parser::new();
        parser
            .set_language(tree_sitter_rust::language())
            .expect("Failed to load tree-sitter-rust");
        Self {
            enabled: true,
            parser,
            tree: None,
        }
    }

    /// Map a tree-sitter node type to a color.
    fn color_for_node(kind: &str) -> Option<Color> {
        match kind {
            "function" | "function_item" | "function_modifier" => Some(Color::Yellow),
            "keyword" | "modifier" => Some(Color::Magenta),
            "string" | "string_literal" | "char_literal" => Some(Color::Green),
            "type" | "type_identifier" | "primitive_type" => Some(Color::Cyan),
            "comment" => Some(Color::DarkGray),
            "number" | "integer_literal" | "float_literal" => Some(Color::LightRed),
            "attribute" | "attribute_item" => Some(Color::LightBlue),
            "macro" | "macro_invocation" => Some(Color::LightGreen),
            "lifetime" => Some(Color::LightMagenta),
            _ => None,
        }
    }
}

impl Extension for TreeSitterExtension {
    fn id(&self) -> &str {
        "rust-syntax"
    }

    fn name(&self) -> &str {
        "Rust Syntax Highlighter"
    }

    fn description(&self) -> &str {
        "Provides AST-based syntax highlighting for Rust"
    }

    fn is_enabled(&self) -> bool {
        self.enabled
    }

    fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        if !enabled {
            self.tree = None;
        }
    }

    fn on_file_open(&mut self, _path: &std::path::Path, text: &Rope) {
        // Parse the initial file into the tree.
        self.on_text_edit(text);
    }

    fn on_text_edit(&mut self, text: &Rope) {
        if !self.enabled {
            return;
        }
        let source: String = text.slice(..).to_string();
        self.tree = self.parser.parse(&source, None);
    }

    fn provide_highlights(&self, line_idx: usize, text: &Rope) -> Option<Line> {
        if !self.enabled {
            return None;
        }
        let tree = self.tree.as_ref()?;
        let line_start_byte = text.line_to_byte(line_idx);
        let line_end_byte = text.line_to_byte(line_idx + 1);
        let line_text = text.line(line_idx);
        let line_str: String = line_text.to_string();

        // Collect all nodes intersecting this line's byte range.
        let _cursor = tree.walk();
        let mut spans: Vec<(usize, usize, String)> = Vec::new(); // (start_byte, end_byte, kind)

        // Walk the tree to find all leaf nodes on this line.
        fn walk_line(
            node: tree_sitter::Node,
            line_start: usize,
            line_end: usize,
            spans: &mut Vec<(usize, usize, String)>,
        ) {
            let ns = node.start_byte();
            let ne = node.end_byte();
            if ns < line_end && ne > line_start {
                if node.child_count() == 0 {
                    let s = ns.max(line_start);
                    let e = ne.min(line_end);
                    if s < e {
                        spans.push((s, e, node.kind().to_string()));
                    }
                } else {
                    let mut cursor = node.walk();
                    for child in node.children(&mut cursor) {
                        walk_line(child, line_start, line_end, spans);
                    }
                }
            }
        }

        walk_line(tree.root_node(), line_start_byte, line_end_byte, &mut spans);

        if spans.is_empty() {
            return None;
        }

        // Convert byte offsets to char offsets and create spans.
        let mut result: Vec<Span> = Vec::new();
        let mut last_char_end = 0usize;

        for (start_byte, end_byte, kind) in spans {
            // Convert byte offsets to char offsets using ropey's built-in mapping
            let start_char = text.byte_to_char(start_byte);
            let end_char = text.byte_to_char(end_byte);

            // Add uncolored gap before this span
            if start_char > last_char_end {
                let gap: String = line_str
                    .chars()
                    .skip(last_char_end)
                    .take(start_char - last_char_end)
                    .collect();
                if !gap.is_empty() {
                    result.push(Span::styled(gap, Style::default().fg(Color::White)));
                }
            }

            // Add colored span
            let color = Self::color_for_node(&kind).unwrap_or(Color::White);
            let text: String = line_str
                .chars()
                .skip(start_char)
                .take(end_char - start_char)
                .collect();
            if !text.is_empty() {
                result.push(Span::styled(text, Style::default().fg(color)));
            }
            last_char_end = end_char;
        }

        // Add remaining uncolored text
        if last_char_end < line_str.chars().count() {
            let rest: String = line_str.chars().skip(last_char_end).collect();
            if !rest.is_empty() {
                result.push(Span::styled(rest, Style::default().fg(Color::White)));
            }
        }

        if result.is_empty() {
            None
        } else {
            Some(Line::new(result))
        }
    }
}
