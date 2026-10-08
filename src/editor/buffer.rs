//! Phase 9 editor core: a rope-backed text buffer with logical cursor math.

use ropey::Rope;

/// A high-performance text buffer with a 0-indexed logical cursor.
///
/// All cursor math is strict and panic-free: every mutation clamps the
/// cursor back into the valid `(x, y)` region afterwards.
pub struct EditorBuffer {
    pub text: Rope,
    /// Logical cursor position (0-indexed).
    pub cursor_x: usize,
    pub cursor_y: usize,
}

impl Default for EditorBuffer {
    fn default() -> Self {
        Self::new()
    }
}

impl EditorBuffer {
    pub fn new() -> Self {
        Self {
            text: Rope::new(),
            cursor_x: 0,
            cursor_y: 0,
        }
    }

    pub fn from_rope(text: Rope) -> Self {
        let mut buf = Self {
            text,
            cursor_x: 0,
            cursor_y: 0,
        };
        buf.clamp_cursor();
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
    // Cursor movement
    // ------------------------------------------------------------------

    pub fn move_left(&mut self) {
        if self.cursor_x > 0 {
            self.cursor_x -= 1;
        } else if self.cursor_y > 0 {
            // Wrap to end of previous line.
            self.cursor_y -= 1;
            self.cursor_x = self.line_len(self.cursor_y);
        }
    }

    pub fn move_right(&mut self) {
        if self.cursor_x < self.line_len(self.cursor_y) {
            self.cursor_x += 1;
        } else if self.cursor_y + 1 < self.text.len_lines() {
            // Wrap to start of next line.
            self.cursor_y += 1;
            self.cursor_x = 0;
        }
    }

    pub fn move_up(&mut self) {
        if self.cursor_y > 0 {
            self.cursor_y -= 1;
            let max_x = self.line_len(self.cursor_y);
            if self.cursor_x > max_x {
                self.cursor_x = max_x;
            }
        }
    }

    pub fn move_down(&mut self) {
        if self.cursor_y + 1 < self.text.len_lines() {
            self.cursor_y += 1;
            let max_x = self.line_len(self.cursor_y);
            if self.cursor_x > max_x {
                self.cursor_x = max_x;
            }
        }
    }

    // ------------------------------------------------------------------
    // Fundamental mutations
    // ------------------------------------------------------------------

    pub fn insert_char(&mut self, c: char) {
        let idx = self.cursor_char_idx();
        self.text.insert_char(idx, c);
        self.cursor_x += 1;
        self.clamp_cursor();
    }

    pub fn insert_newline(&mut self) {
        let idx = self.cursor_char_idx();
        self.text.insert_char(idx, '\n');
        self.cursor_y += 1;
        self.cursor_x = 0;
        self.clamp_cursor();
    }

    /// Backspace: delete the char before the cursor, merging lines at
    /// column 0.
    pub fn delete_backward(&mut self) {
        if self.cursor_x == 0 && self.cursor_y == 0 {
            return;
        }
        let idx = self.cursor_char_idx();
        if self.cursor_x > 0 {
            self.text.remove(idx - 1..idx);
            self.cursor_x -= 1;
        } else {
            // cursor_y > 0: remove the newline ending the previous line.
            let prev_len = self.line_len(self.cursor_y - 1);
            // The newline char sits at index idx - 1.
            self.text.remove(idx - 1..idx);
            self.cursor_y -= 1;
            self.cursor_x = prev_len;
        }
        self.clamp_cursor();
    }

    /// Delete: remove the char under the cursor, merging lines when the
    /// char under the cursor is a newline.
    pub fn delete_forward(&mut self) {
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
        self.clamp_cursor();
    }
}
