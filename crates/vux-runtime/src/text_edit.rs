//! Production Pure-Vector UTF-8 Text Editing Engine (`VUX-SPEC-10`, `EPIC-V3-02`).
//!
//! Guarantees:
//! - 100% UTF-8 char-boundary safety (Arabic, CJK, multi-codepoint Emoji never slice mid-char).
//! - Real Parley `Cursor::from_point` click-to-caret & drag-selection hit-testing.
//! - Selection ranges (`anchor..focus`), word navigation (`Ctrl+Left/Right`), `Home`/`End`,
//!   `Delete`/`Ctrl+Backspace`/`Ctrl+Delete`, multiline `Up`/`Down`, `Ctrl+A`, `Ctrl+C/V/X`,
//!   and bounded `>= 128`-step Undo/Redo (`Ctrl+Z` / `Ctrl+Shift+Z` / `Ctrl+Y`).
//! - 100% Pure-Vector IME composition (`ImePreedit`) with analytical wavy Bezier underline —
//!   zero native OS edit controls (`DIR-01`, `DIR-05`).

use serde::{Deserialize, Serialize};
use vello_cpu::kurbo::BezPath;

/// Maximum bounded Undo/Redo history depth per text editor buffer.
pub const MAX_UNDO_DEPTH: usize = 128;

/// Active OS IME preedit composition state (pure Unicode text, rendered as vectors).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImePreedit {
    pub text: String,
    /// Optional byte range `(start, end)` inside `preedit.text` highlighted by the IME.
    pub cursor_range: Option<(usize, usize)>,
}

/// Undo/redo state snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditSnapshot {
    pub value: String,
    pub anchor: usize,
    pub focus: usize,
}

/// UTF-8 safe byte-clamping helper: rounds `byte_idx` down to a valid char boundary.
#[inline]
pub fn clamp_char_boundary(s: &str, byte_idx: usize) -> usize {
    let mut idx = byte_idx.min(s.len());
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

/// Returns the byte offset of the previous Unicode scalar before `byte_idx`.
#[inline]
pub fn prev_char_boundary(s: &str, byte_idx: usize) -> usize {
    let idx = clamp_char_boundary(s, byte_idx);
    if idx == 0 {
        return 0;
    }
    s[..idx].char_indices().next_back().map_or(0, |(i, _)| i)
}

/// Returns the byte offset of the next Unicode scalar after `byte_idx`.
#[inline]
pub fn next_char_boundary(s: &str, byte_idx: usize) -> usize {
    let idx = clamp_char_boundary(s, byte_idx);
    if idx >= s.len() {
        return s.len();
    }
    let ch_len = s[idx..].chars().next().map_or(0, char::len_utf8);
    (idx + ch_len).min(s.len())
}

/// Converts a character count index (`0..=chars().count()`) to a valid UTF-8 byte index.
#[inline]
pub fn char_index_to_byte(s: &str, char_idx: usize) -> usize {
    s.char_indices()
        .nth(char_idx)
        .map_or(s.len(), |(b, _)| b)
}

/// Converts a UTF-8 byte index to a character count index (`0..=chars().count()`).
#[inline]
pub fn byte_index_to_char(s: &str, byte_idx: usize) -> usize {
    let clamped = clamp_char_boundary(s, byte_idx);
    s[..clamped].chars().count()
}

/// Full-featured pure-vector text editing buffer shared by `Input`, `Textarea`, and `Combobox`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextBuffer {
    pub value: String,
    /// Last programmatic prop value supplied by `Element` / `view()` (distinguishes uncontrolled edits from resets).
    #[serde(default)]
    pub prop_value: String,
    /// Selection anchor in valid UTF-8 byte offset (`0..=value.len()`).
    pub anchor: usize,
    /// Caret / selection focus in valid UTF-8 byte offset (`0..=value.len()`).
    pub focus: usize,
    pub multiline: bool,
    /// Masks rendered text as analytical dots (`•`) and blocks clipboard copy/cut.
    pub masked: bool,
    pub read_only: bool,
    pub max_len: Option<usize>,
    pub scroll_x: f32,
    pub scroll_y: f32,
    pub preedit: Option<ImePreedit>,
    #[serde(default)]
    undo_stack: Vec<EditSnapshot>,
    #[serde(default)]
    redo_stack: Vec<EditSnapshot>,
}

impl Default for TextBuffer {
    fn default() -> Self {
        Self::single_line("")
    }
}

impl TextBuffer {
    pub fn single_line(initial: impl Into<String>) -> Self {
        let value = sanitize_single_line(&initial.into());
        let end = value.len();
        Self {
            prop_value: value.clone(),
            value,
            anchor: end,
            focus: end,
            multiline: false,
            masked: false,
            read_only: false,
            max_len: None,
            scroll_x: 0.0,
            scroll_y: 0.0,
            preedit: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }

    pub fn multiline(initial: impl Into<String>) -> Self {
        let value = sanitize_multiline(&initial.into());
        let end = value.len();
        Self {
            prop_value: value.clone(),
            value,
            anchor: end,
            focus: end,
            multiline: true,
            masked: false,
            read_only: false,
            max_len: None,
            scroll_x: 0.0,
            scroll_y: 0.0,
            preedit: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }

    /// Synchronizes external `value` and character-offset `caret` cleanly without clobbering
    /// active selection or undo history when content has not changed.
    pub fn sync_from_value_and_char_caret(&mut self, value: &str, char_caret: usize) {
        if self.value != value {
            self.value = value.to_string();
            let b = char_index_to_byte(&self.value, char_caret);
            self.anchor = b;
            self.focus = b;
            self.preedit = None;
        } else {
            self.clamp_indices();
        }
    }

    pub fn clamp_indices(&mut self) {
        self.anchor = clamp_char_boundary(&self.value, self.anchor);
        self.focus = clamp_char_boundary(&self.value, self.focus);
        if !self.scroll_x.is_finite() || self.scroll_x < 0.0 {
            self.scroll_x = 0.0;
        }
        if !self.scroll_y.is_finite() || self.scroll_y < 0.0 {
            self.scroll_y = 0.0;
        }
    }

    /// Caret position as a Unicode scalar count (`0..=value.chars().count()`).
    pub fn caret_char_index(&self) -> usize {
        byte_index_to_char(&self.value, self.focus)
    }

    /// Ordered selection byte range `(start, end)` with `start <= end`.
    pub fn selection_range(&self) -> (usize, usize) {
        let a = clamp_char_boundary(&self.value, self.anchor);
        let f = clamp_char_boundary(&self.value, self.focus);
        if a <= f { (a, f) } else { (f, a) }
    }

    pub fn has_selection(&self) -> bool {
        let (a, b) = self.selection_range();
        a < b
    }

    pub fn selected_text(&self) -> Option<&str> {
        let (a, b) = self.selection_range();
        if a < b { Some(&self.value[a..b]) } else { None }
    }

    fn push_undo(&mut self) {
        self.clamp_indices();
        let snap = EditSnapshot {
            value: self.value.clone(),
            anchor: self.anchor,
            focus: self.focus,
        };
        if self.undo_stack.last() != Some(&snap) {
            if self.undo_stack.len() >= MAX_UNDO_DEPTH {
                self.undo_stack.remove(0);
            }
            self.undo_stack.push(snap);
        }
        self.redo_stack.clear();
    }

    pub fn set_caret_byte(&mut self, byte_idx: usize, extend_selection: bool) {
        let b = clamp_char_boundary(&self.value, byte_idx);
        self.focus = b;
        if !extend_selection {
            self.anchor = b;
        }
    }

    pub fn select_all(&mut self) {
        self.anchor = 0;
        self.focus = self.value.len();
    }

    /// Selects the word containing `byte_idx` (double-click behavior).
    pub fn select_word_at(&mut self, byte_idx: usize) {
        let b = clamp_char_boundary(&self.value, byte_idx);
        if self.value.is_empty() {
            self.anchor = 0;
            self.focus = 0;
            return;
        }
        let target_is_word = self.value[b..]
            .chars()
            .next()
            .or_else(|| self.value[..b].chars().next_back())
            .is_some_and(is_word_char);

        let mut start = b;
        while start > 0 {
            let prev = prev_char_boundary(&self.value, start);
            let ch = self.value[prev..start].chars().next().unwrap_or(' ');
            if is_word_char(ch) != target_is_word {
                break;
            }
            start = prev;
        }
        let mut end = b;
        while end < self.value.len() {
            let next = next_char_boundary(&self.value, end);
            let ch = self.value[end..next].chars().next().unwrap_or(' ');
            if is_word_char(ch) != target_is_word {
                break;
            }
            end = next;
        }
        self.anchor = start;
        self.focus = end;
    }

    /// Selects the full logical line containing `byte_idx` (triple-click behavior).
    pub fn select_line_at(&mut self, byte_idx: usize) {
        let b = clamp_char_boundary(&self.value, byte_idx);
        let start = self.value[..b].rfind('\n').map_or(0, |i| i + 1);
        let end = self.value[b..].find('\n').map_or(self.value.len(), |i| b + i);
        self.anchor = start;
        self.focus = end;
    }

    /// Inserts sanitized text at the caret (replacing any active selection). Returns `true` if modified.
    pub fn insert_text(&mut self, raw: &str) -> bool {
        if self.read_only {
            return false;
        }
        let clean = if self.multiline {
            sanitize_multiline(raw)
        } else {
            sanitize_single_line(raw)
        };
        if clean.is_empty() {
            return false;
        }
        self.clamp_indices();
        let (a, b) = self.selection_range();
        let mut to_insert = clean;
        if let Some(limit) = self.max_len {
            let remaining_chars = limit.saturating_sub(
                self.value[..a].chars().count() + self.value[b..].chars().count(),
            );
            to_insert = to_insert.chars().take(remaining_chars).collect();
            if to_insert.is_empty() && a == b {
                return false;
            }
        }
        self.push_undo();
        self.preedit = None;
        self.value.replace_range(a..b, &to_insert);
        let next = a + to_insert.len();
        self.anchor = next;
        self.focus = next;
        true
    }

    /// Inserts a newline in multiline buffers. Returns `true` if inserted.
    pub fn insert_newline(&mut self) -> bool {
        if !self.multiline || self.read_only {
            return false;
        }
        self.insert_text("\n")
    }

    /// Deletes active selection or the character before caret (`Backspace`).
    pub fn delete_backward(&mut self) -> bool {
        if self.read_only {
            return false;
        }
        self.clamp_indices();
        let (a, b) = self.selection_range();
        if a < b {
            self.push_undo();
            self.value.replace_range(a..b, "");
            self.anchor = a;
            self.focus = a;
            return true;
        }
        if a == 0 {
            return false;
        }
        let prev = prev_char_boundary(&self.value, a);
        self.push_undo();
        self.value.replace_range(prev..a, "");
        self.anchor = prev;
        self.focus = prev;
        true
    }

    /// Deletes active selection or the character after caret (`Delete`).
    pub fn delete_forward(&mut self) -> bool {
        if self.read_only {
            return false;
        }
        self.clamp_indices();
        let (a, b) = self.selection_range();
        if a < b {
            self.push_undo();
            self.value.replace_range(a..b, "");
            self.anchor = a;
            self.focus = a;
            return true;
        }
        if a >= self.value.len() {
            return false;
        }
        let next = next_char_boundary(&self.value, a);
        self.push_undo();
        self.value.replace_range(a..next, "");
        self.anchor = a;
        self.focus = a;
        true
    }

    /// Deletes from previous word boundary to caret (`Ctrl+Backspace`).
    pub fn delete_word_backward(&mut self) -> bool {
        if self.read_only {
            return false;
        }
        if self.has_selection() {
            return self.delete_backward();
        }
        let start = self.find_word_left(self.focus);
        if start == self.focus {
            return false;
        }
        self.anchor = start;
        self.delete_backward()
    }

    /// Deletes from caret to next word boundary (`Ctrl+Delete`).
    pub fn delete_word_forward(&mut self) -> bool {
        if self.read_only {
            return false;
        }
        if self.has_selection() {
            return self.delete_forward();
        }
        let end = self.find_word_right(self.focus);
        if end == self.focus {
            return false;
        }
        self.anchor = end;
        self.delete_forward()
    }

    pub fn move_left(&mut self, extend: bool) {
        self.clamp_indices();
        if !extend && self.has_selection() {
            let (a, _) = self.selection_range();
            self.anchor = a;
            self.focus = a;
            return;
        }
        let prev = prev_char_boundary(&self.value, self.focus);
        self.focus = prev;
        if !extend {
            self.anchor = prev;
        }
    }

    pub fn move_right(&mut self, extend: bool) {
        self.clamp_indices();
        if !extend && self.has_selection() {
            let (_, b) = self.selection_range();
            self.anchor = b;
            self.focus = b;
            return;
        }
        let next = next_char_boundary(&self.value, self.focus);
        self.focus = next;
        if !extend {
            self.anchor = next;
        }
    }

    pub fn move_word_left(&mut self, extend: bool) {
        self.clamp_indices();
        let target = self.find_word_left(self.focus);
        self.focus = target;
        if !extend {
            self.anchor = target;
        }
    }

    pub fn move_word_right(&mut self, extend: bool) {
        self.clamp_indices();
        let target = self.find_word_right(self.focus);
        self.focus = target;
        if !extend {
            self.anchor = target;
        }
    }

    pub fn move_home(&mut self, extend: bool) {
        self.clamp_indices();
        let line_start = if self.multiline {
            self.value[..self.focus].rfind('\n').map_or(0, |i| i + 1)
        } else {
            0
        };
        self.focus = line_start;
        if !extend {
            self.anchor = line_start;
        }
    }

    pub fn move_end(&mut self, extend: bool) {
        self.clamp_indices();
        let line_end = if self.multiline {
            self.value[self.focus..]
                .find('\n')
                .map_or(self.value.len(), |i| self.focus + i)
        } else {
            self.value.len()
        };
        self.focus = line_end;
        if !extend {
            self.anchor = line_end;
        }
    }

    pub fn move_doc_start(&mut self, extend: bool) {
        self.focus = 0;
        if !extend {
            self.anchor = 0;
        }
    }

    pub fn move_doc_end(&mut self, extend: bool) {
        self.focus = self.value.len();
        if !extend {
            self.anchor = self.focus;
        }
    }

    /// Moves caret one logical line up in multiline mode, preserving column scalar offset.
    pub fn move_up(&mut self, extend: bool) {
        if !self.multiline {
            self.move_home(extend);
            return;
        }
        self.clamp_indices();
        let cur_line_start = self.value[..self.focus].rfind('\n').map_or(0, |i| i + 1);
        if cur_line_start == 0 {
            self.focus = 0;
        } else {
            let col = self.value[cur_line_start..self.focus].chars().count();
            let prev_line_end = cur_line_start - 1;
            let prev_line_start = self.value[..prev_line_end]
                .rfind('\n')
                .map_or(0, |i| i + 1);
            let prev_slice = &self.value[prev_line_start..prev_line_end];
            let offset = char_index_to_byte(prev_slice, col.min(prev_slice.chars().count()));
            self.focus = prev_line_start + offset;
        }
        if !extend {
            self.anchor = self.focus;
        }
    }

    /// Moves caret one logical line down in multiline mode, preserving column scalar offset.
    pub fn move_down(&mut self, extend: bool) {
        if !self.multiline {
            self.move_end(extend);
            return;
        }
        self.clamp_indices();
        let cur_line_start = self.value[..self.focus].rfind('\n').map_or(0, |i| i + 1);
        let col = self.value[cur_line_start..self.focus].chars().count();
        let Some(rel_nl) = self.value[self.focus..].find('\n') else {
            self.focus = self.value.len();
            if !extend {
                self.anchor = self.focus;
            }
            return;
        };
        let next_line_start = self.focus + rel_nl + 1;
        let next_line_end = self.value[next_line_start..]
            .find('\n')
            .map_or(self.value.len(), |i| next_line_start + i);
        let next_slice = &self.value[next_line_start..next_line_end];
        let offset = char_index_to_byte(next_slice, col.min(next_slice.chars().count()));
        self.focus = next_line_start + offset;
        if !extend {
            self.anchor = self.focus;
        }
    }

    /// Copies the active selection (returns `None` if masked or empty selection).
    pub fn copy_selection(&self) -> Option<String> {
        if self.masked {
            return None;
        }
        self.selected_text().map(String::from)
    }

    /// Cuts the active selection and returns the cut string (returns `None` if read-only/masked/empty).
    pub fn cut_selection(&mut self) -> Option<String> {
        if self.read_only || self.masked {
            return None;
        }
        let s = self.selected_text()?.to_string();
        self.delete_backward();
        Some(s)
    }

    /// Pastes text into the buffer (replacing active selection).
    pub fn paste(&mut self, clip: &str) -> bool {
        self.insert_text(clip)
    }

    pub fn undo(&mut self) -> bool {
        if self.read_only {
            return false;
        }
        let Some(prev) = self.undo_stack.pop() else {
            return false;
        };
        self.redo_stack.push(EditSnapshot {
            value: self.value.clone(),
            anchor: self.anchor,
            focus: self.focus,
        });
        self.value = prev.value;
        self.anchor = prev.anchor;
        self.focus = prev.focus;
        self.preedit = None;
        self.clamp_indices();
        true
    }

    pub fn redo(&mut self) -> bool {
        if self.read_only {
            return false;
        }
        let Some(next) = self.redo_stack.pop() else {
            return false;
        };
        if self.undo_stack.len() >= MAX_UNDO_DEPTH {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(EditSnapshot {
            value: self.value.clone(),
            anchor: self.anchor,
            focus: self.focus,
        });
        self.value = next.value;
        self.anchor = next.anchor;
        self.focus = next.focus;
        self.preedit = None;
        self.clamp_indices();
        true
    }

    /// Updates active pure-vector IME composition string without committing to `value`.
    pub fn set_preedit(&mut self, text: String, cursor_range: Option<(usize, usize)>) {
        if text.is_empty() {
            self.preedit = None;
        } else {
            let clamped = cursor_range.map(|(a, b)| {
                let ca = clamp_char_boundary(&text, a);
                let cb = clamp_char_boundary(&text, b);
                if ca <= cb { (ca, cb) } else { (cb, ca) }
            });
            self.preedit = Some(ImePreedit {
                text,
                cursor_range: clamped,
            });
        }
    }

    /// Commits IME text cleanly into `value` and clears preedit state.
    pub fn commit_preedit(&mut self, text: &str) -> bool {
        self.preedit = None;
        self.insert_text(text)
    }

    pub fn clear_preedit(&mut self) {
        self.preedit = None;
    }

    /// Produces the visual text string for Parley shaping + optional byte span of active IME
    /// preedit inside the returned visual string (handling password masking transparently).
    pub fn visual_text_and_preedit_span(&self) -> (String, Option<(usize, usize)>) {
        if self.masked {
            let n = self.value.chars().count();
            let mut masked: String = core::iter::repeat_n('\u{2022}', n).collect();
            if let Some(pe) = &self.preedit {
                let start = masked.len();
                let pn = pe.text.chars().count();
                for _ in 0..pn {
                    masked.push('\u{2022}');
                }
                let end = masked.len();
                return (masked, Some((start, end)));
            }
            return (masked, None);
        }
        let Some(pe) = &self.preedit else {
            return (self.value.clone(), None);
        };
        let (a, b) = self.selection_range();
        let mut out = String::with_capacity(self.value.len() + pe.text.len());
        out.push_str(&self.value[..a]);
        let pe_start = out.len();
        out.push_str(&pe.text);
        let pe_end = out.len();
        out.push_str(&self.value[b..]);
        (out, Some((pe_start, pe_end)))
    }

    /// Maps a UTF-8 byte index in `self.value` into the corresponding byte index inside
    /// [`Self::visual_text_and_preedit_span`] (accounts for `•` password encoding & active preedit).
    pub fn value_byte_to_visual_byte(&self, byte_idx: usize) -> usize {
        let clamped = clamp_char_boundary(&self.value, byte_idx);
        if self.masked {
            self.value[..clamped].chars().count() * '\u{2022}'.len_utf8()
        } else if let Some(pe) = &self.preedit {
            let (a, b) = self.selection_range();
            if clamped <= a {
                clamped
            } else if clamped <= b {
                a + pe.text.len()
            } else {
                a + pe.text.len() + (clamped - b)
            }
        } else {
            clamped
        }
    }

    fn find_word_left(&self, from: usize) -> usize {
        let mut i = clamp_char_boundary(&self.value, from);
        while i > 0 {
            let prev = prev_char_boundary(&self.value, i);
            let ch = self.value[prev..i].chars().next().unwrap_or(' ');
            if is_word_char(ch) {
                break;
            }
            i = prev;
        }
        while i > 0 {
            let prev = prev_char_boundary(&self.value, i);
            let ch = self.value[prev..i].chars().next().unwrap_or(' ');
            if !is_word_char(ch) {
                break;
            }
            i = prev;
        }
        i
    }

    fn find_word_right(&self, from: usize) -> usize {
        let mut i = clamp_char_boundary(&self.value, from);
        while i < self.value.len() {
            let next = next_char_boundary(&self.value, i);
            let ch = self.value[i..next].chars().next().unwrap_or(' ');
            if !is_word_char(ch) {
                break;
            }
            i = next;
        }
        while i < self.value.len() {
            let next = next_char_boundary(&self.value, i);
            let ch = self.value[i..next].chars().next().unwrap_or(' ');
            if is_word_char(ch) {
                break;
            }
            i = next;
        }
        i
    }
}

#[inline]
fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn sanitize_single_line(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).collect()
}

fn sanitize_multiline(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            out.push('\n');
        } else if c == '\n' || c == '\t' || !c.is_control() {
            out.push(c);
        }
    }
    out
}

/// Resolves exact UTF-8 byte index in `text` from a pointer click `(local_x, local_y)`
/// using Parley's BiDi/OpenType `Cursor::from_point` geometry!
pub fn byte_index_from_parley_point(
    layout: &parley::Layout<[u8; 4]>,
    text: &str,
    local_x: f32,
    local_y: f32,
) -> usize {
    if text.is_empty() || !local_x.is_finite() || !local_y.is_finite() {
        return 0;
    }
    let cursor = parley::Cursor::from_point(layout, local_x, local_y);
    clamp_char_boundary(text, cursor.index())
}

/// Builds a pure analytical wavy cubic/quadratic Bezier underline path for IME preedit
/// composition spanning `x0..x1` at baseline `y` (100% vector, zero bitmap stipple!).
pub fn build_ime_wavy_underline(x0: f64, x1: f64, y: f64) -> BezPath {
    let mut path = BezPath::new();
    if !x0.is_finite() || !x1.is_finite() || !y.is_finite() || x1 <= x0 + 0.5 {
        return path;
    }
    let step = 4.0;
    let amp = 1.6;
    path.move_to((x0, y));
    let mut x = x0;
    let mut sign = 1.0;
    while x < x1 {
        let nx = (x + step).min(x1);
        let mx = (x + nx) * 0.5;
        path.quad_to((mx, y + amp * sign), (nx, y));
        x = nx;
        sign = -sign;
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf8_multiscript_selection_clipboard_undo_and_ime_preedit() {
        let mut buf = TextBuffer::single_line("Hello مرحبا 日本語 🚀");
        // Move to start, jump word right, select word, copy/cut/paste
        buf.move_home(false);
        assert_eq!(buf.focus, 0);
        buf.move_word_right(true);
        assert_eq!(buf.selected_text(), Some("Hello "));
        let cut = buf.cut_selection().expect("cut");
        assert_eq!(cut, "Hello ");
        assert_eq!(buf.value, "مرحبا 日本語 🚀");
        assert!(buf.undo());
        assert_eq!(buf.value, "Hello مرحبا 日本語 🚀");
        assert!(buf.redo());
        assert_eq!(buf.value, "مرحبا 日本語 🚀");

        // IME preedit renders inline without mutating underlying value until commit
        buf.set_preedit(String::from("にほん"), Some((0, 9)));
        let (vis, span) = buf.visual_text_and_preedit_span();
        assert!(vis.starts_with("にほん"));
        assert_eq!(span, Some((0, "にほん".len())));
        assert_eq!(buf.value, "مرحبا 日本語 🚀");

        assert!(buf.commit_preedit("日本"));
        assert_eq!(buf.value, "日本مرحبا 日本語 🚀");
        assert!(buf.preedit.is_none());

        // Wavy Bezier IME underline is pure vector geometry
        let wave = build_ime_wavy_underline(12.0, 68.0, 24.0);
        assert!(wave.elements().len() > 8);
    }

    #[test]
    fn adversarial_random_utf8_edit_fuzz_never_panics() {
        let mut buf = TextBuffer::multiline("a🇺🇸مرحبا\n日本語 line2\n🚀✨end");
        let mut seed: u64 = 0x9e37_79b9_7f4a_7c15;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for _ in 0..500 {
            let r = next();
            match r % 15 {
                0 => { let _ = buf.insert_text("λ"); }
                1 => { let _ = buf.insert_text("🚀"); }
                2 => { let _ = buf.insert_newline(); }
                3 => { let _ = buf.delete_backward(); }
                4 => { let _ = buf.delete_forward(); }
                5 => { let _ = buf.delete_word_backward(); }
                6 => { let _ = buf.delete_word_forward(); }
                7 => buf.move_left(r & 16 != 0),
                8 => buf.move_right(r & 16 != 0),
                9 => buf.move_up(r & 16 != 0),
                10 => buf.move_down(r & 16 != 0),
                11 => buf.select_word_at((r as usize) % (buf.value.len() + 3)),
                12 => { let _ = buf.undo(); }
                13 => { let _ = buf.redo(); }
                _ => {
                    buf.set_preedit(String::from("かな"), Some((0, 6)));
                    let _ = buf.visual_text_and_preedit_span();
                    let _ = buf.commit_preedit("仮名");
                }
            }
            assert!(buf.value.is_char_boundary(buf.anchor));
            assert!(buf.value.is_char_boundary(buf.focus));
        }
    }
}
