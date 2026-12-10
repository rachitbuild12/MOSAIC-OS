use alloc::string::String;
use mosaic_abi::{Canvas, InputEvent, KeyState, Rect, Widget};
use mosaic_drivers::input::{decode_extended_arrow, ExtendedKey};

use crate::draw::{self, ClippedCanvas};
use crate::theme::{self, Theme};

pub const MAX_INPUT_BYTES: usize = 256;
pub const MAX_EDITOR_BYTES: usize = 16 * 1024;

#[inline]
fn prev_char_boundary(s: &str, idx: usize) -> usize {
    let mut i = idx.min(s.len());
    if i == 0 {
        return 0;
    }
    i -= 1;
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

#[inline]
fn next_char_boundary(s: &str, idx: usize) -> usize {
    let mut i = idx.min(s.len());
    if i >= s.len() {
        return s.len();
    }
    i += 1;
    while i < s.len() && !s.is_char_boundary(i) {
        i += 1;
    }
    i
}

/// Bounded single-line UTF-8 text input with cursor, selection, and horizontal scroll.
pub struct TextInput {
    text: String,
    cursor: usize,
    sel_anchor: Option<usize>,
    scroll_chars: usize,
    pub placeholder: &'static str,
    pub enabled: bool,
    pub focused: bool,
    pub theme: Theme,
}

impl TextInput {
    pub fn new(placeholder: &'static str) -> Self {
        Self {
            text: String::new(),
            cursor: 0,
            sel_anchor: None,
            scroll_chars: 0,
            placeholder,
            enabled: true,
            focused: false,
            theme: theme::MOSAIC_THEME,
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn set_text(&mut self, value: &str) {
        self.text.clear();
        for ch in value.chars() {
            if ch == '\n' || ch == '\r' {
                continue;
            }
            if self.text.len() + ch.len_utf8() > MAX_INPUT_BYTES {
                break;
            }
            self.text.push(ch);
        }
        self.cursor = self.text.len();
        self.sel_anchor = None;
    }

    pub fn cursor_byte(&self) -> usize {
        self.cursor
    }

    pub fn select_all(&mut self) {
        if !self.text.is_empty() {
            self.sel_anchor = Some(0);
            self.cursor = self.text.len();
        }
    }

    pub fn selected_range(&self) -> Option<(usize, usize)> {
        let anchor = self.sel_anchor?;
        if anchor == self.cursor {
            None
        } else {
            Some((anchor.min(self.cursor), anchor.max(self.cursor)))
        }
    }

    pub fn delete_selection(&mut self) -> bool {
        if let Some((start, end)) = self.selected_range() {
            self.text.replace_range(start..end, "");
            self.cursor = start;
            self.sel_anchor = None;
            true
        } else {
            false
        }
    }

    pub fn insert_char(&mut self, ch: char) {
        if !self.enabled || ch == '\n' || ch == '\r' || ch == '\x08' || ch == '\t' || ch == '\x1B' {
            return;
        }
        self.delete_selection();
        if self.text.len() + ch.len_utf8() <= MAX_INPUT_BYTES {
            self.text.insert(self.cursor, ch);
            self.cursor += ch.len_utf8();
        }
    }

    pub fn backspace(&mut self) {
        if !self.enabled {
            return;
        }
        if self.delete_selection() {
            return;
        }
        if self.cursor > 0 {
            let prev = prev_char_boundary(&self.text, self.cursor);
            self.text.replace_range(prev..self.cursor, "");
            self.cursor = prev;
        }
    }

    pub fn delete_forward(&mut self) {
        if !self.enabled {
            return;
        }
        if self.delete_selection() {
            return;
        }
        if self.cursor < self.text.len() {
            let next = next_char_boundary(&self.text, self.cursor);
            self.text.replace_range(self.cursor..next, "");
        }
    }

    pub fn move_left(&mut self, extend_selection: bool) {
        if extend_selection && self.sel_anchor.is_none() {
            self.sel_anchor = Some(self.cursor);
        } else if !extend_selection {
            self.sel_anchor = None;
        }
        self.cursor = prev_char_boundary(&self.text, self.cursor);
    }

    pub fn move_right(&mut self, extend_selection: bool) {
        if extend_selection && self.sel_anchor.is_none() {
            self.sel_anchor = Some(self.cursor);
        } else if !extend_selection {
            self.sel_anchor = None;
        }
        self.cursor = next_char_boundary(&self.text, self.cursor);
    }

    pub fn move_home(&mut self) {
        self.sel_anchor = None;
        self.cursor = 0;
    }

    pub fn move_end(&mut self) {
        self.sel_anchor = None;
        self.cursor = self.text.len();
    }
}

impl Widget for TextInput {
    fn render(&self, canvas: &mut dyn Canvas, bounds: Rect) {
        let bg = if self.enabled {
            self.theme.surface
        } else {
            self.theme.bg
        };
        let border = if self.focused {
            self.theme.border_focused
        } else {
            self.theme.border
        };
        canvas.fill_rect(bounds, bg);
        draw::draw_border(canvas, bounds, border);

        let inner = Rect {
            x: bounds.x + 6,
            y: bounds.y + 4,
            width: bounds.width.saturating_sub(12),
            height: bounds.height.saturating_sub(8),
        };
        let mut clipped = ClippedCanvas::new(canvas, inner);
        let text_y = bounds.y + ((bounds.height as i32 - 8) / 2).max(2);

        if self.text.is_empty() && !self.focused {
            draw::draw_text(&mut clipped, inner.x, text_y, self.placeholder, self.theme.text_muted);
            return;
        }

        let max_cols = (inner.width / 8).max(1) as usize;
        let cursor_chars = self.text[..self.cursor].chars().count();
        let scroll = if cursor_chars >= self.scroll_chars + max_cols {
            cursor_chars + 1 - max_cols
        } else if cursor_chars < self.scroll_chars {
            cursor_chars
        } else {
            self.scroll_chars
        };

        let sel = self.selected_range();
        let mut col = 0usize;
        for (byte_idx, ch) in self.text.char_indices() {
            if col >= scroll {
                let vis_col = col - scroll;
                if vis_col >= max_cols {
                    break;
                }
                let px = inner.x + (vis_col as i32) * 8;
                if let Some((s, e)) = sel {
                    if byte_idx >= s && byte_idx < e {
                        clipped.fill_rect(
                            Rect {
                                x: px,
                                y: text_y - 2,
                                width: 8,
                                height: 12,
                            },
                            self.theme.selection,
                        );
                    }
                }
                let fg = if self.enabled {
                    self.theme.text
                } else {
                    self.theme.text_disabled
                };
                draw::draw_char(&mut clipped, px, text_y, ch, fg);
            }
            col += 1;
        }

        if self.focused && self.enabled {
            let cx = inner.x + (cursor_chars.saturating_sub(scroll) as i32) * 8;
            clipped.fill_rect(
                Rect {
                    x: cx,
                    y: text_y - 2,
                    width: 2,
                    height: 12,
                },
                self.theme.accent,
            );
        }
    }

    fn handle_event(&mut self, event: InputEvent) -> bool {
        if !self.enabled {
            return false;
        }
        match event {
            InputEvent::Key(k) if k.state == KeyState::Pressed => {
                if let Some(ext) = decode_extended_arrow(k.scancode) {
                    match ext {
                        ExtendedKey::Left => self.move_left(false),
                        ExtendedKey::Right => self.move_right(false),
                        ExtendedKey::Home => self.move_home(),
                        ExtendedKey::End => self.move_end(),
                        ExtendedKey::Delete => self.delete_forward(),
                        _ => return false,
                    }
                    return true;
                }
                if let Some(ch) = k.character {
                    if ch == '\x08' {
                        self.backspace();
                        return true;
                    }
                    if ch.is_ascii_graphic() || ch == ' ' || !ch.is_ascii() {
                        self.insert_char(ch);
                        return true;
                    }
                }
                false
            }
            _ => false,
        }
    }
}

/// Bounded multiline UTF-8 text editor with cursor, selection, and vertical scrolling.
pub struct TextEditor {
    text: String,
    cursor: usize,
    sel_anchor: Option<usize>,
    scroll_line: usize,
    pub enabled: bool,
    pub focused: bool,
    pub theme: Theme,
}

impl TextEditor {
    pub fn new() -> Self {
        Self {
            text: String::new(),
            cursor: 0,
            sel_anchor: None,
            scroll_line: 0,
            enabled: true,
            focused: false,
            theme: theme::MOSAIC_THEME,
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn set_text(&mut self, value: &str) {
        self.text.clear();
        for ch in value.chars() {
            if self.text.len() + ch.len_utf8() > MAX_EDITOR_BYTES {
                break;
            }
            self.text.push(ch);
        }
        self.cursor = self.text.len();
        self.sel_anchor = None;
        self.scroll_line = 0;
    }

    pub fn cursor_byte(&self) -> usize {
        self.cursor
    }

    pub fn scroll_line(&self) -> usize {
        self.scroll_line
    }

    pub fn select_all(&mut self) {
        if !self.text.is_empty() {
            self.sel_anchor = Some(0);
            self.cursor = self.text.len();
        }
    }

    pub fn selected_range(&self) -> Option<(usize, usize)> {
        let anchor = self.sel_anchor?;
        if anchor == self.cursor {
            None
        } else {
            Some((anchor.min(self.cursor), anchor.max(self.cursor)))
        }
    }

    pub fn delete_selection(&mut self) -> bool {
        if let Some((start, end)) = self.selected_range() {
            self.text.replace_range(start..end, "");
            self.cursor = start;
            self.sel_anchor = None;
            true
        } else {
            false
        }
    }

    pub fn insert_char(&mut self, ch: char) {
        if !self.enabled {
            return;
        }
        self.delete_selection();
        if self.text.len() + ch.len_utf8() <= MAX_EDITOR_BYTES {
            self.text.insert(self.cursor, ch);
            self.cursor += ch.len_utf8();
        }
    }

    pub fn backspace(&mut self) {
        if !self.enabled {
            return;
        }
        if self.delete_selection() {
            return;
        }
        if self.cursor > 0 {
            let prev = prev_char_boundary(&self.text, self.cursor);
            self.text.replace_range(prev..self.cursor, "");
            self.cursor = prev;
        }
    }

    pub fn delete_forward(&mut self) {
        if !self.enabled {
            return;
        }
        if self.delete_selection() {
            return;
        }
        if self.cursor < self.text.len() {
            let next = next_char_boundary(&self.text, self.cursor);
            self.text.replace_range(self.cursor..next, "");
        }
    }

    pub fn move_left(&mut self) {
        self.sel_anchor = None;
        self.cursor = prev_char_boundary(&self.text, self.cursor);
    }

    pub fn move_right(&mut self) {
        self.sel_anchor = None;
        self.cursor = next_char_boundary(&self.text, self.cursor);
    }

    pub fn move_up(&mut self) {
        self.sel_anchor = None;
        let line_start = self.text[..self.cursor].rfind('\n').map(|i| i + 1).unwrap_or(0);
        if line_start == 0 {
            return;
        }
        let col_chars = self.text[line_start..self.cursor].chars().count();
        let prev_end = line_start - 1;
        let prev_start = self.text[..prev_end].rfind('\n').map(|i| i + 1).unwrap_or(0);
        self.cursor = byte_at_char_col(&self.text[prev_start..prev_end], col_chars) + prev_start;
    }

    pub fn move_down(&mut self) {
        self.sel_anchor = None;
        let line_start = self.text[..self.cursor].rfind('\n').map(|i| i + 1).unwrap_or(0);
        let col_chars = self.text[line_start..self.cursor].chars().count();
        let Some(nl_rel) = self.text[self.cursor..].find('\n') else {
            return;
        };
        let next_start = self.cursor + nl_rel + 1;
        let next_end = self.text[next_start..]
            .find('\n')
            .map(|r| next_start + r)
            .unwrap_or(self.text.len());
        self.cursor = byte_at_char_col(&self.text[next_start..next_end], col_chars) + next_start;
    }

    pub fn scroll_by(&mut self, delta_lines: isize) {
        let total_lines = self.text.bytes().filter(|&b| b == b'\n').count() + 1;
        let next = (self.scroll_line as isize + delta_lines).max(0) as usize;
        self.scroll_line = next.min(total_lines.saturating_sub(1));
    }

    pub fn cursor_line_col(&self) -> (usize, usize) {
        let before = &self.text[..self.cursor];
        let line = before.bytes().filter(|&b| b == b'\n').count();
        let line_start = before.rfind('\n').map(|i| i + 1).unwrap_or(0);
        let col = before[line_start..].chars().count();
        (line, col)
    }
}

fn byte_at_char_col(line: &str, target_col: usize) -> usize {
    for (col, (idx, _)) in line.char_indices().enumerate() {
        if col == target_col {
            return idx;
        }
    }
    line.len()
}

impl Widget for TextEditor {
    fn render(&self, canvas: &mut dyn Canvas, bounds: Rect) {
        canvas.fill_rect(bounds, self.theme.bg);
        draw::draw_border(
            canvas,
            bounds,
            if self.focused {
                self.theme.border_focused
            } else {
                self.theme.border
            },
        );

        let inner = Rect {
            x: bounds.x + 6,
            y: bounds.y + 6,
            width: bounds.width.saturating_sub(12),
            height: bounds.height.saturating_sub(12),
        };
        let mut clipped = ClippedCanvas::new(canvas, inner);
        let line_h = 12i32;
        let max_lines = (inner.height as i32 / line_h).max(1) as usize;
        let (cur_line, cur_col) = self.cursor_line_col();
        let sel = self.selected_range();

        let mut line_idx = 0usize;
        let mut line_byte_start = 0usize;
        for raw_line in self.text.split('\n') {
            if line_idx >= self.scroll_line && line_idx < self.scroll_line + max_lines {
                let py = inner.y + ((line_idx - self.scroll_line) as i32) * line_h;
                for (col, (rel_b, ch)) in raw_line.char_indices().enumerate() {
                    let px = inner.x + (col as i32) * 8;
                    let abs_b = line_byte_start + rel_b;
                    if let Some((s, e)) = sel {
                        if abs_b >= s && abs_b < e {
                            clipped.fill_rect(
                                Rect {
                                    x: px,
                                    y: py - 1,
                                    width: 8,
                                    height: 11,
                                },
                                self.theme.selection,
                            );
                        }
                    }
                    draw::draw_char(&mut clipped, px, py, ch, self.theme.text);
                }
            }
            line_byte_start += raw_line.len() + 1;
            line_idx += 1;
        }

        if self.focused && self.enabled && cur_line >= self.scroll_line && cur_line < self.scroll_line + max_lines {
            let cx = inner.x + (cur_col as i32) * 8;
            let cy = inner.y + ((cur_line - self.scroll_line) as i32) * line_h;
            clipped.fill_rect(
                Rect {
                    x: cx,
                    y: cy - 1,
                    width: 2,
                    height: 11,
                },
                self.theme.accent,
            );
        }
    }

    fn handle_event(&mut self, event: InputEvent) -> bool {
        if !self.enabled {
            return false;
        }
        match event {
            InputEvent::Key(k) if k.state == KeyState::Pressed => {
                if let Some(ext) = decode_extended_arrow(k.scancode) {
                    match ext {
                        ExtendedKey::Left => self.move_left(),
                        ExtendedKey::Right => self.move_right(),
                        ExtendedKey::Up => self.move_up(),
                        ExtendedKey::Down => self.move_down(),
                        ExtendedKey::Delete => self.delete_forward(),
                        _ => return false,
                    }
                    return true;
                }
                if let Some(ch) = k.character {
                    if ch == '\x08' {
                        self.backspace();
                        return true;
                    }
                    if ch == '\n' || ch.is_ascii_graphic() || ch == ' ' || !ch.is_ascii() {
                        self.insert_char(ch);
                        return true;
                    }
                }
                false
            }
            _ => false,
        }
    }
}
