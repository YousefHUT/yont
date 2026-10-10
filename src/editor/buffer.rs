//! Phase 9 editor core: a rope-backed text buffer with logical cursor math.

use ropey::Rope;

/// A snapshot of the buffer state for undo/redo — includes cursor and anchor.
#[derive(Clone)]
pub struct HistorySnapshot {
    pub text: Rope,
    pub cursor_x: usize,
    pub cursor_y: usize,
    pub anchor: Option<(usize, usize)>,
}

/// A high-performance text buffer with a 0-indexed logical cursor.
///
/// All cursor math is strict and panic-free: every mutation clamps the
/// cursor back into the valid `(x, y)` region afterwards.
pub struct EditorBuffer {
    pub text: Rope,
    /// Logical cursor position (0-indexed).
    pub cursor_x: usize,
    pub cursor_y: usize,
    /// Anchor (x, y) where the current selection started, if any.
    pub selection_anchor: Option<(usize, usize)>,
    /// Number of spaces per tab stop.
    pub tab_width: usize,
    /// Undo history stack — each entry is a full state snapshot.
    history: Vec<HistorySnapshot>,
    /// Current position within the history stack.
    history_index: usize,
}

/// Word characters: alphanumeric or underscore.
fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

impl Default for EditorBuffer {
    fn default() -> Self {
        Self::new()
    }
}

impl EditorBuffer {
    pub fn new() -> Self {
        let text = Rope::new();
        let mut buf = Self {
            text,
            cursor_x: 0,
            cursor_y: 0,
            selection_anchor: None,
            tab_width: 4,
            history: Vec::new(),
            history_index: 0,
        };
        buf.push_history();
        buf
    }

    pub fn from_rope(text: Rope) -> Self {
        let mut buf = Self {
            text,
            cursor_x: 0,
            cursor_y: 0,
            selection_anchor: None,
            tab_width: 4,
            history: Vec::new(),
            history_index: 0,
        };
        buf.clamp_cursor();
        buf.push_history();
        buf
    }

    /// Number of lines in the buffer (always >= 1, ropey guarantees this).
    pub fn line_count(&self) -> usize {
        self.text.len_lines()
    }

    /// Length (in chars) of line `y`, excluding any trailing line terminator.
    pub fn line_len(&self, y: usize) -> usize {
        if y >= self.text.len_lines() {
            return 0;
        }
        let line = self.text.line(y);
        let mut len = line.len_chars();
        if len > 0 {
            let last = line.char(len - 1);
            if last == '\n' {
                len -= 1;
                if len > 0 && line.char(len - 1) == '\r' {
                    len -= 1;
                }
            }
        }
        len
    }

    /// Clamp `cursor_x`/`cursor_y` into the valid region.
    pub fn clamp_cursor(&mut self) {
        let lines = self.text.len_lines().max(1);
        if self.cursor_y >= lines {
            self.cursor_y = lines - 1;
        }
        let max_x = self.line_len(self.cursor_y);
        if self.cursor_x > max_x {
            self.cursor_x = max_x;
        }
    }

    /// Convert the logical `(cursor_x, cursor_y)` into a 1D char index
    /// into the rope. Never panics; clamps first.
    pub fn cursor_char_idx(&self) -> usize {
        let y = self.cursor_y.min(self.text.len_lines().saturating_sub(1));
        let line_start = self.text.line_to_char(y);
        let x = self.cursor_x.min(self.line_len(y));
        line_start + x
    }

    // ------------------------------------------------------------------
    // Selection & movement
    // ------------------------------------------------------------------

    /// Anchor bookkeeping for every movement command: with `extend`, seed
    /// the anchor at the current cursor position (once); without it, the
    /// selection collapses.
    fn begin_move(&mut self, extend: bool) {
        if extend {
            if self.selection_anchor.is_none() {
                self.selection_anchor = Some((self.cursor_x, self.cursor_y));
            }
        } else {
            self.selection_anchor = None;
        }
    }

    /// Ordered `(start, end)` 1D char indices of the current selection,
    /// or `None` when there is no active selection (or it's empty).
    pub fn get_selection_range(&self) -> Option<(usize, usize)> {
        let (ax, ay) = self.selection_anchor?;
        let a = self
            .text
            .line_to_char(ay.min(self.text.len_lines().saturating_sub(1)))
            + ax.min(self.line_len(ay));
        let b = self.cursor_char_idx();
        if a == b {
            return None;
        }
        Some(if a <= b { (a, b) } else { (b, a) })
    }

    pub fn move_left(&mut self, extend: bool) {
        self.begin_move(extend);
        if self.cursor_x > 0 {
            self.cursor_x -= 1;
        } else if self.cursor_y > 0 {
            // Wrap to end of previous line.
            self.cursor_y -= 1;
            self.cursor_x = self.line_len(self.cursor_y);
        }
    }

    pub fn move_right(&mut self, extend: bool) {
        self.begin_move(extend);
        if self.cursor_x < self.line_len(self.cursor_y) {
            self.cursor_x += 1;
        } else if self.cursor_y + 1 < self.text.len_lines() {
            // Wrap to start of next line.
            self.cursor_y += 1;
            self.cursor_x = 0;
        }
    }

    pub fn move_up(&mut self, extend: bool) {
        self.begin_move(extend);
        if self.cursor_y > 0 {
            self.cursor_y -= 1;
            let max_x = self.line_len(self.cursor_y);
            if self.cursor_x > max_x {
                self.cursor_x = max_x;
            }
        }
    }

    pub fn move_down(&mut self, extend: bool) {
        self.begin_move(extend);
        if self.cursor_y + 1 < self.text.len_lines() {
            self.cursor_y += 1;
            let max_x = self.line_len(self.cursor_y);
            if self.cursor_x > max_x {
                self.cursor_x = max_x;
            }
        }
    }

    /// `Ctrl+Left`: jump to the start of the previous alphanumeric word
    /// (skipping any whitespace/separators in between).
    pub fn move_word_left(&mut self, extend: bool) {
        self.begin_move(extend);
        let mut idx = self.cursor_char_idx();
        // Skip whitespace / non-word chars to the left.
        while idx > 0 && !is_word_char(self.text.char(idx - 1)) {
            idx -= 1;
        }
        // Skip the word chars themselves.
        while idx > 0 && is_word_char(self.text.char(idx - 1)) {
            idx -= 1;
        }
        self.set_cursor_from_char_idx(idx);
    }

    /// `Ctrl+Right`: jump to the end of the next alphanumeric word
    /// (skipping any whitespace/separators in between).
    pub fn move_word_right(&mut self, extend: bool) {
        self.begin_move(extend);
        let mut idx = self.cursor_char_idx();
        let len = self.text.len_chars();
        // Skip whitespace / non-word chars to the right.
        while idx < len && !is_word_char(self.text.char(idx)) {
            idx += 1;
        }
        // Skip the word chars themselves.
        while idx < len && is_word_char(self.text.char(idx)) {
            idx += 1;
        }
        self.set_cursor_from_char_idx(idx);
    }

    /// Convert a 1D char index back to the logical cursor position.
    fn set_cursor_from_char_idx(&mut self, idx: usize) {
        let y = self.text.char_to_line(idx.min(self.text.len_chars()));
        self.cursor_y = y;
        self.cursor_x = idx.min(self.text.len_chars()) - self.text.line_to_char(y);
        // A cursor may sit on the '\n' of a line — pull it back to EOL.
        let max_x = self.line_len(self.cursor_y);
        if self.cursor_x > max_x {
            // e.g. idx pointed at the newline of line y-1's content;
            // clamp keeps us on the same line's tail.
            self.cursor_x = max_x;
        }
        self.clamp_cursor();
    }

    // ------------------------------------------------------------------
    // Selection deletion
    // ------------------------------------------------------------------

    /// Delete the current selection. Returns `true` if a selection was
    /// deleted, `false` if there was no selection.
    pub fn delete_selection(&mut self) -> bool {
        if let Some((start, end)) = self.get_selection_range() {
            self.text.remove(start..end);
            self.set_cursor_from_char_idx(start);
            self.selection_anchor = None;
            self.clamp_cursor();
            true
        } else {
            false
        }
    }

    // ------------------------------------------------------------------
    // Word deletion
    // ------------------------------------------------------------------

    /// Delete the word before the cursor (back to the previous word boundary).
    pub fn delete_word_backward(&mut self) {
        if self.delete_selection() {
            return;
        }
        let mut idx = self.cursor_char_idx();
        if idx == 0 {
            return;
        }
        // Skip whitespace / non-word chars to the left.
        while idx > 0 && !is_word_char(self.text.char(idx - 1)) {
            idx -= 1;
        }
        // Skip the word chars themselves.
        while idx > 0 && is_word_char(self.text.char(idx - 1)) {
            idx -= 1;
        }
        self.text.remove(idx..self.cursor_char_idx());
        self.set_cursor_from_char_idx(idx);
        self.selection_anchor = None;
        self.clamp_cursor();
    }

    /// Delete the word after the cursor (forward to the next word boundary).
    pub fn delete_word_forward(&mut self) {
        if self.delete_selection() {
            return;
        }
        let mut idx = self.cursor_char_idx();
        let len = self.text.len_chars();
        if idx >= len {
            return;
        }
        // Skip word chars to the right.
        while idx < len && is_word_char(self.text.char(idx)) {
            idx += 1;
        }
        // Skip whitespace / non-word chars to the right.
        while idx < len && !is_word_char(self.text.char(idx)) {
            idx += 1;
        }
        self.text.remove(self.cursor_char_idx()..idx);
        self.selection_anchor = None;
        self.clamp_cursor();
    }

    // ------------------------------------------------------------------
    // Undo/Redo history
    // ------------------------------------------------------------------

    /// Push a snapshot of the current state onto the history stack.
    /// Truncates any redo states beyond the current index.
    pub fn push_history(&mut self) {
        // Truncate redo states
        self.history.truncate(self.history_index + 1);
        // Push current state with cursor and anchor
        self.history.push(HistorySnapshot {
            text: self.text.clone(),
            cursor_x: self.cursor_x,
            cursor_y: self.cursor_y,
            anchor: self.selection_anchor,
        });
        self.history_index = self.history.len() - 1;
    }

    /// Undo: restore the previous state including cursor position.
    /// Returns true if undo was performed.
    pub fn undo(&mut self) -> bool {
        if self.history_index > 0 {
            self.history_index -= 1;
            let snapshot = self.history[self.history_index].clone();
            self.text = snapshot.text;
            self.cursor_x = snapshot.cursor_x;
            self.cursor_y = snapshot.cursor_y;
            self.selection_anchor = snapshot.anchor;
            self.clamp_cursor();
            true
        } else {
            false
        }
    }

    /// Redo: restore the next state including cursor position.
    /// Returns true if redo was performed.
    pub fn redo(&mut self) -> bool {
        if self.history_index + 1 < self.history.len() {
            self.history_index += 1;
            let snapshot = self.history[self.history_index].clone();
            self.text = snapshot.text;
            self.cursor_x = snapshot.cursor_x;
            self.cursor_y = snapshot.cursor_y;
            self.selection_anchor = snapshot.anchor;
            self.clamp_cursor();
            true
        } else {
            false
        }
    }

    // ------------------------------------------------------------------
    // Fundamental mutations
    // ------------------------------------------------------------------

    pub fn insert_char(&mut self, c: char) {
        // Delete selection first if one exists.
        self.delete_selection();
        let idx = self.cursor_char_idx();
        self.text.insert_char(idx, c);
        self.cursor_x += 1;
        self.selection_anchor = None;
        self.clamp_cursor();
        self.push_history();
    }

    /// Paste a string into the buffer at the cursor position.
    /// Handles multiline text correctly by inserting the entire string
    /// directly into the Rope and recalculating the logical cursor.
    pub fn paste(&mut self, text: &str) {
        // Delete selection first if one exists.
        self.delete_selection();
        let char_idx = self.cursor_char_idx();
        self.text.insert(char_idx, text);
        // Recalculate logical cursor position after insertion
        let new_idx = char_idx + text.chars().count();
        self.cursor_y = self.text.char_to_line(new_idx);
        self.cursor_x = new_idx - self.text.line_to_char(self.cursor_y);
        self.selection_anchor = None;
        self.clamp_cursor();
        self.push_history();
    }

    pub fn insert_newline(&mut self) {
        // Delete selection first if one exists.
        self.delete_selection();
        let idx = self.cursor_char_idx();
        self.text.insert_char(idx, '\n');
        self.cursor_y += 1;
        self.cursor_x = 0;
        self.selection_anchor = None;
        self.clamp_cursor();
        self.push_history();
    }

    /// Smart backspace: if the preceding characters are spaces and
    /// `cursor_x % tab_width == 0`, delete up to `tab_width` spaces.
    /// Otherwise, delete a single character.
    pub fn delete_backward(&mut self) {
        // Delete selection first if one exists.
        if self.delete_selection() {
            self.push_history();
            return;
        }
        if self.cursor_x == 0 && self.cursor_y == 0 {
            return;
        }
        let idx = self.cursor_char_idx();
        if self.cursor_x > 0 {
            // Smart tab deletion: if preceded by spaces and at a tab stop
            let spaces_to_delete = if self.cursor_x % self.tab_width == 0 {
                // Count preceding spaces
                let mut count = 0;
                for _i in (0..self.cursor_x).rev() {
                    if self.text.char(idx - 1 - count) == ' ' {
                        count += 1;
                    } else {
                        break;
                    }
                }
                count.min(self.tab_width)
            } else {
                0
            };
            if spaces_to_delete > 0 {
                self.text.remove(idx - spaces_to_delete..idx);
                self.cursor_x -= spaces_to_delete;
            } else {
                self.text.remove(idx - 1..idx);
                self.cursor_x -= 1;
            }
        } else {
            // cursor_y > 0: remove the newline ending the previous line.
            let prev_len = self.line_len(self.cursor_y - 1);
            // The newline char sits at index idx - 1.
            self.text.remove(idx - 1..idx);
            self.cursor_y -= 1;
            self.cursor_x = prev_len;
        }
        self.selection_anchor = None;
        self.clamp_cursor();
        self.push_history();
    }

    /// Tab: insert tab_width spaces at cursor, or at the start of each selected line.
    pub fn indent(&mut self) {
        let spaces = " ".repeat(self.tab_width);
        if let Some((start, end)) = self.get_selection_range() {
            // Multi-line selection: indent each line in the selection.
            let start_line = self.text.char_to_line(start);
            let end_line = self.text.char_to_line(end);
            for line_idx in start_line..=end_line {
                let line_start = self.text.line_to_char(line_idx);
                self.text.insert(line_start, &spaces);
            }
            // Move cursor to the end of the last indented line.
            self.cursor_y = end_line;
            self.cursor_x = self.line_len(end_line);
        } else {
            // No selection: insert tab_width spaces at cursor.
            let idx = self.cursor_char_idx();
            self.text.insert(idx, &spaces);
            self.cursor_x += self.tab_width;
        }
        self.selection_anchor = None;
        self.clamp_cursor();
        self.push_history();
    }

    /// Shift+Tab: remove up to tab_width spaces from the start of the relevant line(s).
    pub fn dedent(&mut self) {
        if let Some((start, end)) = self.get_selection_range() {
            // Multi-line selection: dedent each line in the selection.
            let start_line = self.text.char_to_line(start);
            let end_line = self.text.char_to_line(end);
            for line_idx in start_line..=end_line {
                let line_start = self.text.line_to_char(line_idx);
                let line = self.text.line(line_idx);
                let mut remove = 0;
                for c in line.chars().take(self.tab_width) {
                    if c == ' ' {
                        remove += 1;
                    } else {
                        break;
                    }
                }
                if remove > 0 {
                    self.text.remove(line_start..line_start + remove);
                }
            }
            self.cursor_y = start_line;
            self.cursor_x = 0;
        } else {
            // Single line: dedent the current line.
            let line_start = self.text.line_to_char(self.cursor_y);
            let line = self.text.line(self.cursor_y);
            let mut remove = 0;
            for c in line.chars().take(self.tab_width) {
                if c == ' ' {
                    remove += 1;
                } else {
                    break;
                }
            }
            if remove > 0 {
                self.text.remove(line_start..line_start + remove);
                self.cursor_x = self.cursor_x.saturating_sub(remove);
            }
        }
        self.selection_anchor = None;
        self.clamp_cursor();
        self.push_history();
    }

    /// Delete: remove the char under the cursor, merging lines when the
    /// char under the cursor is a newline.
    pub fn delete_forward(&mut self) {
        // Delete selection first if one exists.
        if self.delete_selection() {
            self.push_history();
            return;
        }
        let idx = self.cursor_char_idx();
        if idx >= self.text.len_chars() {
            return;
        }
        let removed = self.text.char(idx);
        self.text.remove(idx..idx + 1);
        if removed == '\n' {
            // Current line merged into the previous one.
            if self.cursor_y > 0 {
                let prev_len = self.line_len(self.cursor_y - 1);
                self.cursor_y -= 1;
                self.cursor_x = prev_len;
            }
        }
        self.selection_anchor = None;
        self.clamp_cursor();
        self.push_history();
    }
}
