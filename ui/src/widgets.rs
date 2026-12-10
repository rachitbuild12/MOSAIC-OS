use alloc::string::String;
use alloc::vec::Vec;
use mosaic_abi::{Canvas, Color, InputEvent, KeyState, Rect, Widget};
use mosaic_drivers::input::{decode_extended_arrow, ExtendedKey};

use crate::draw::{self, ClippedCanvas};
use crate::theme::{self, Theme};

// ---------------------------------------------------------------------------
// Label
// ---------------------------------------------------------------------------

pub struct Label {
    pub text: String,
    pub color: Color,
    pub enabled: bool,
}

impl Label {
    pub fn new(text: &str) -> Self {
        Self {
            text: String::from(text),
            color: theme::TEXT_PRIMARY,
            enabled: true,
        }
    }
}

impl Widget for Label {
    fn render(&self, canvas: &mut dyn Canvas, bounds: Rect) {
        let mut clipped = ClippedCanvas::new(canvas, bounds);
        let fg = if self.enabled {
            self.color
        } else {
            theme::TEXT_DISABLED
        };
        draw::draw_text(&mut clipped, bounds.x, bounds.y, &self.text, fg);
    }

    fn handle_event(&mut self, _event: InputEvent) -> bool {
        false
    }
}

// ---------------------------------------------------------------------------
// Button
// ---------------------------------------------------------------------------

pub struct Button {
    pub label: &'static str,
    pub enabled: bool,
    pub focused: bool,
    pub active: bool,
    clicked: bool,
    pub theme: Theme,
}

impl Button {
    pub const fn new(label: &'static str) -> Self {
        Self {
            label,
            enabled: true,
            focused: false,
            active: false,
            clicked: false,
            theme: theme::MOSAIC_THEME,
        }
    }

    pub fn take_click(&mut self) -> bool {
        let c = self.clicked;
        self.clicked = false;
        c
    }

    pub fn trigger(&mut self) {
        if self.enabled {
            self.clicked = true;
        }
    }
}

impl Widget for Button {
    fn render(&self, canvas: &mut dyn Canvas, bounds: Rect) {
        let bg = if !self.enabled {
            self.theme.bg
        } else if self.active {
            self.theme.accent_soft
        } else {
            self.theme.surface_elevated
        };
        let border = if !self.enabled {
            self.theme.border
        } else if self.focused || self.active {
            self.theme.border_focused
        } else {
            self.theme.border
        };
        let fg = if self.enabled {
            self.theme.text
        } else {
            self.theme.text_disabled
        };
        canvas.fill_rect(bounds, bg);
        draw::draw_border(canvas, bounds, border);
        let mut clipped = ClippedCanvas::new(canvas, bounds);
        let text_x = bounds.x + 8;
        let text_y = bounds.y + ((bounds.height as i32 - 8) / 2).max(2);
        draw::draw_text(&mut clipped, text_x, text_y, self.label, fg);
    }

    fn handle_event(&mut self, event: InputEvent) -> bool {
        if !self.enabled {
            return false;
        }
        match event {
            InputEvent::Mouse(m) if m.left => {
                self.active = true;
                self.clicked = true;
                true
            }
            InputEvent::Mouse(m) if !m.left => {
                self.active = false;
                false
            }
            InputEvent::Key(k)
                if k.state == KeyState::Pressed
                    && (k.character == Some('\n') || k.character == Some(' ')) =>
            {
                self.clicked = true;
                true
            }
            _ => false,
        }
    }
}

// ---------------------------------------------------------------------------
// Checkbox
// ---------------------------------------------------------------------------

pub struct Checkbox {
    pub label: &'static str,
    pub checked: bool,
    pub enabled: bool,
    pub focused: bool,
    pub theme: Theme,
}

impl Checkbox {
    pub const fn new(label: &'static str, checked: bool) -> Self {
        Self {
            label,
            checked,
            enabled: true,
            focused: false,
            theme: theme::MOSAIC_THEME,
        }
    }

    pub fn toggle(&mut self) {
        if self.enabled {
            self.checked = !self.checked;
        }
    }
}

impl Widget for Checkbox {
    fn render(&self, canvas: &mut dyn Canvas, bounds: Rect) {
        let box_rect = Rect {
            x: bounds.x + 2,
            y: bounds.y + ((bounds.height as i32 - 14) / 2).max(0),
            width: 14,
            height: 14,
        };
        canvas.fill_rect(
            box_rect,
            if self.checked && self.enabled {
                self.theme.accent_soft
            } else {
                self.theme.surface
            },
        );
        draw::draw_border(
            canvas,
            box_rect,
            if self.focused {
                self.theme.border_focused
            } else {
                self.theme.border
            },
        );
        if self.checked {
            draw::draw_text(canvas, box_rect.x + 3, box_rect.y + 3, "x", self.theme.text);
        }
        let fg = if self.enabled {
            self.theme.text
        } else {
            self.theme.text_disabled
        };
        draw::draw_text(canvas, box_rect.x + 20, box_rect.y + 3, self.label, fg);
    }

    fn handle_event(&mut self, event: InputEvent) -> bool {
        if !self.enabled {
            return false;
        }
        match event {
            InputEvent::Mouse(m) if m.left => {
                self.toggle();
                true
            }
            InputEvent::Key(k)
                if k.state == KeyState::Pressed
                    && (k.character == Some(' ') || k.character == Some('\n')) =>
            {
                self.toggle();
                true
            }
            _ => false,
        }
    }
}

// ---------------------------------------------------------------------------
// ListView
// ---------------------------------------------------------------------------

pub struct ListView {
    pub items: Vec<String>,
    pub selected: usize,
    pub scroll_offset: usize,
    pub row_height: u32,
    pub focused: bool,
    pub theme: Theme,
}

impl ListView {
    pub fn new(items: Vec<String>) -> Self {
        Self {
            items,
            selected: 0,
            scroll_offset: 0,
            row_height: 20,
            focused: false,
            theme: theme::MOSAIC_THEME,
        }
    }

    pub fn select_index(&mut self, idx: usize, visible_rows: usize) {
        if self.items.is_empty() {
            self.selected = 0;
            return;
        }
        self.selected = idx.min(self.items.len() - 1);
        if self.selected < self.scroll_offset {
            self.scroll_offset = self.selected;
        } else if visible_rows > 0 && self.selected >= self.scroll_offset + visible_rows {
            self.scroll_offset = self.selected + 1 - visible_rows;
        }
    }

    pub fn handle_click_at(&mut self, local_y: i32) -> bool {
        if local_y < 0 {
            return false;
        }
        let row = (local_y as u32 / self.row_height) as usize;
        let idx = self.scroll_offset + row;
        if idx < self.items.len() {
            self.selected = idx;
            return true;
        }
        false
    }
}

impl Widget for ListView {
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
            x: bounds.x + 2,
            y: bounds.y + 2,
            width: bounds.width.saturating_sub(4),
            height: bounds.height.saturating_sub(4),
        };
        let mut clipped = ClippedCanvas::new(canvas, inner);
        let vis = (inner.height / self.row_height).max(1) as usize;

        for (slot, item) in self
            .items
            .iter()
            .skip(self.scroll_offset)
            .take(vis)
            .enumerate()
        {
            let idx = self.scroll_offset + slot;
            let row_rect = Rect {
                x: inner.x + 2,
                y: inner.y + (slot as i32) * (self.row_height as i32),
                width: inner.width.saturating_sub(4),
                height: self.row_height.saturating_sub(2),
            };
            if idx == self.selected {
                clipped.fill_rect(row_rect, self.theme.surface_elevated);
                draw::draw_border(&mut clipped, row_rect, self.theme.accent);
            }
            draw::draw_text(
                &mut clipped,
                row_rect.x + 6,
                row_rect.y + 5,
                item,
                self.theme.text,
            );
        }
    }

    fn handle_event(&mut self, event: InputEvent) -> bool {
        match event {
            InputEvent::Key(k) if k.state == KeyState::Pressed => {
                match decode_extended_arrow(k.scancode) {
                    Some(ExtendedKey::Up) => {
                        self.select_index(self.selected.saturating_sub(1), 8);
                        true
                    }
                    Some(ExtendedKey::Down) => {
                        self.select_index(self.selected + 1, 8);
                        true
                    }
                    _ => false,
                }
            }
            InputEvent::Mouse(m) if m.left => self.handle_click_at(m.dy as i32),
            _ => false,
        }
    }
}

// ---------------------------------------------------------------------------
// Menu
// ---------------------------------------------------------------------------

pub struct MenuItem {
    pub label: &'static str,
    pub enabled: bool,
}

pub struct Menu {
    pub items: Vec<MenuItem>,
    pub open: bool,
    pub selected: usize,
    pub activated: Option<usize>,
    pub theme: Theme,
}

impl Menu {
    pub fn new(items: Vec<MenuItem>) -> Self {
        Self {
            items,
            open: false,
            selected: 0,
            activated: None,
            theme: theme::MOSAIC_THEME,
        }
    }

    pub fn take_activated(&mut self) -> Option<usize> {
        self.activated.take()
    }
}

impl Widget for Menu {
    fn render(&self, canvas: &mut dyn Canvas, bounds: Rect) {
        if !self.open {
            return;
        }
        canvas.fill_rect(bounds, self.theme.surface);
        draw::draw_border(canvas, bounds, self.theme.accent);
        let mut clipped = ClippedCanvas::new(canvas, bounds);
        for (i, item) in self.items.iter().enumerate() {
            let row = Rect {
                x: bounds.x + 4,
                y: bounds.y + 4 + (i as i32) * 22,
                width: bounds.width.saturating_sub(8),
                height: 20,
            };
            if i == self.selected && item.enabled {
                clipped.fill_rect(row, self.theme.surface_elevated);
            }
            let fg = if item.enabled {
                self.theme.text
            } else {
                self.theme.text_disabled
            };
            draw::draw_text(&mut clipped, row.x + 6, row.y + 6, item.label, fg);
        }
    }

    fn handle_event(&mut self, event: InputEvent) -> bool {
        if !self.open {
            return false;
        }
        match event {
            InputEvent::Key(k) if k.state == KeyState::Pressed => {
                if k.character == Some('\x1B') {
                    self.open = false;
                    return true;
                }
                if k.character == Some('\n') {
                    if self.items.get(self.selected).map(|i| i.enabled).unwrap_or(false) {
                        self.activated = Some(self.selected);
                        self.open = false;
                    }
                    return true;
                }
                match decode_extended_arrow(k.scancode) {
                    Some(ExtendedKey::Up) => {
                        self.selected = self.selected.saturating_sub(1);
                        true
                    }
                    Some(ExtendedKey::Down) => {
                        if self.selected + 1 < self.items.len() {
                            self.selected += 1;
                        }
                        true
                    }
                    _ => false,
                }
            }
            InputEvent::Mouse(m) if m.left => {
                let idx = ((m.dy as i32 - 4) / 22).max(0) as usize;
                if let Some(item) = self.items.get(idx) {
                    if item.enabled {
                        self.selected = idx;
                        self.activated = Some(idx);
                        self.open = false;
                        return true;
                    }
                }
                false
            }
            _ => false,
        }
    }
}

// ---------------------------------------------------------------------------
// ScrollPanel
// ---------------------------------------------------------------------------

pub struct ScrollPanel {
    pub scroll_y: i32,
    pub content_height: u32,
    pub theme: Theme,
}

impl ScrollPanel {
    pub const fn new(content_height: u32) -> Self {
        Self {
            scroll_y: 0,
            content_height,
            theme: theme::MOSAIC_THEME,
        }
    }

    pub fn scroll_by(&mut self, dy: i32, viewport_h: u32) {
        let max_scroll = self.content_height.saturating_sub(viewport_h) as i32;
        self.scroll_y = (self.scroll_y + dy).clamp(0, max_scroll.max(0));
    }

    pub fn render_with<F: FnOnce(&mut dyn Canvas, Rect)>(
        &self,
        canvas: &mut dyn Canvas,
        bounds: Rect,
        draw_content: F,
    ) {
        canvas.fill_rect(bounds, self.theme.bg);
        draw::draw_border(canvas, bounds, self.theme.border);

        let sb_w = 10u32;
        let viewport = Rect {
            x: bounds.x + 1,
            y: bounds.y + 1,
            width: bounds.width.saturating_sub(sb_w + 2),
            height: bounds.height.saturating_sub(2),
        };
        let virtual_rect = Rect {
            x: viewport.x,
            y: viewport.y - self.scroll_y,
            width: viewport.width,
            height: self.content_height.max(viewport.height),
        };
        {
            let mut clipped = ClippedCanvas::new(canvas, viewport);
            draw_content(&mut clipped, virtual_rect);
        }

        // Scrollbar track + thumb
        let track = Rect {
            x: bounds.x + bounds.width as i32 - sb_w as i32 - 1,
            y: bounds.y + 1,
            width: sb_w,
            height: bounds.height.saturating_sub(2),
        };
        canvas.fill_rect(track, self.theme.surface);
        if self.content_height > viewport.height && track.height > 8 {
            let thumb_h = ((viewport.height * track.height) / self.content_height).max(12);
            let max_scroll = (self.content_height - viewport.height).max(1);
            let thumb_y =
                track.y + ((self.scroll_y as u32 * (track.height - thumb_h)) / max_scroll) as i32;
            canvas.fill_rect(
                Rect {
                    x: track.x + 2,
                    y: thumb_y,
                    width: sb_w.saturating_sub(4),
                    height: thumb_h,
                },
                self.theme.accent,
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Toolbar & StatusBar
// ---------------------------------------------------------------------------

pub struct Toolbar {
    pub buttons: Vec<Button>,
    pub theme: Theme,
}

impl Toolbar {
    pub fn new(labels: &[&'static str]) -> Self {
        Self {
            buttons: labels.iter().map(|&l| Button::new(l)).collect(),
            theme: theme::MOSAIC_THEME,
        }
    }

    pub fn handle_click(&mut self, local_x: i32) -> Option<usize> {
        let mut x = 6i32;
        for (i, btn) in self.buttons.iter_mut().enumerate() {
            let w = (btn.label.len() as i32 * 8 + 16).max(52);
            if local_x >= x && local_x < x + w {
                if btn.enabled {
                    btn.trigger();
                    return Some(i);
                }
                return None;
            }
            x += w + 6;
        }
        None
    }
}

impl Widget for Toolbar {
    fn render(&self, canvas: &mut dyn Canvas, bounds: Rect) {
        canvas.fill_rect(bounds, self.theme.surface);
        draw::draw_border(canvas, bounds, self.theme.border);
        let mut x = bounds.x + 6;
        for btn in &self.buttons {
            let w = (btn.label.len() as u32 * 8 + 16).max(52);
            let r = Rect {
                x,
                y: bounds.y + 3,
                width: w,
                height: bounds.height.saturating_sub(6),
            };
            btn.render(canvas, r);
            x += w as i32 + 6;
        }
    }

    fn handle_event(&mut self, event: InputEvent) -> bool {
        if let InputEvent::Mouse(m) = event {
            if m.left {
                return self.handle_click(m.dx as i32).is_some();
            }
        }
        false
    }
}

pub struct StatusBar {
    pub left: String,
    pub right: String,
    pub theme: Theme,
}

impl StatusBar {
    pub fn new(left: &str, right: &str) -> Self {
        Self {
            left: String::from(left),
            right: String::from(right),
            theme: theme::MOSAIC_THEME,
        }
    }
}

impl Widget for StatusBar {
    fn render(&self, canvas: &mut dyn Canvas, bounds: Rect) {
        canvas.fill_rect(bounds, self.theme.surface);
        draw::draw_border(canvas, bounds, self.theme.border);
        let mut clipped = ClippedCanvas::new(canvas, bounds);
        let y = bounds.y + ((bounds.height as i32 - 8) / 2).max(2);
        draw::draw_text(&mut clipped, bounds.x + 8, y, &self.left, self.theme.text_muted);
        let rw = (self.right.chars().count() as i32) * 8;
        let rx = (bounds.x + bounds.width as i32 - rw - 8).max(bounds.x + 8);
        draw::draw_text(&mut clipped, rx, y, &self.right, self.theme.accent);
    }

    fn handle_event(&mut self, _event: InputEvent) -> bool {
        false
    }
}

// ---------------------------------------------------------------------------
// TabBar
// ---------------------------------------------------------------------------

pub struct TabBar {
    pub tabs: Vec<&'static str>,
    pub active: usize,
    pub theme: Theme,
}

impl TabBar {
    pub fn new(tabs: Vec<&'static str>) -> Self {
        Self {
            tabs,
            active: 0,
            theme: theme::MOSAIC_THEME,
        }
    }

    pub fn handle_click(&mut self, local_x: i32) -> Option<usize> {
        let mut x = 4i32;
        for (i, label) in self.tabs.iter().enumerate() {
            let w = (label.len() as i32 * 8 + 20).max(64);
            if local_x >= x && local_x < x + w {
                self.active = i;
                return Some(i);
            }
            x += w + 4;
        }
        None
    }
}

impl Widget for TabBar {
    fn render(&self, canvas: &mut dyn Canvas, bounds: Rect) {
        canvas.fill_rect(bounds, self.theme.bg);
        let mut x = bounds.x + 4;
        for (i, label) in self.tabs.iter().enumerate() {
            let w = (label.len() as u32 * 8 + 20).max(64);
            let r = Rect {
                x,
                y: bounds.y + 2,
                width: w,
                height: bounds.height.saturating_sub(2),
            };
            let is_active = i == self.active;
            canvas.fill_rect(
                r,
                if is_active {
                    self.theme.surface_elevated
                } else {
                    self.theme.surface
                },
            );
            draw::draw_border(
                canvas,
                r,
                if is_active {
                    self.theme.accent
                } else {
                    self.theme.border
                },
            );
            draw::draw_text(
                canvas,
                r.x + 10,
                r.y + ((r.height as i32 - 8) / 2).max(2),
                label,
                if is_active {
                    self.theme.text
                } else {
                    self.theme.text_muted
                },
            );
            x += w as i32 + 4;
        }
    }

    fn handle_event(&mut self, event: InputEvent) -> bool {
        if let InputEvent::Mouse(m) = event {
            if m.left {
                return self.handle_click(m.dx as i32).is_some();
            }
        }
        false
    }
}

// ---------------------------------------------------------------------------
// Dialog
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogResult {
    Accepted,
    Cancelled,
}

pub struct Dialog {
    pub title: &'static str,
    pub message: &'static str,
    pub open: bool,
    pub ok_btn: Button,
    pub cancel_btn: Button,
    pub result: Option<DialogResult>,
    pub theme: Theme,
}

impl Dialog {
    pub const fn new(title: &'static str, message: &'static str) -> Self {
        Self {
            title,
            message,
            open: false,
            ok_btn: Button::new("OK"),
            cancel_btn: Button::new("Cancel"),
            result: None,
            theme: theme::MOSAIC_THEME,
        }
    }
}

impl Widget for Dialog {
    fn render(&self, canvas: &mut dyn Canvas, bounds: Rect) {
        if !self.open {
            return;
        }
        canvas.fill_rect(bounds, self.theme.surface);
        draw::draw_border(canvas, bounds, self.theme.accent);
        draw::draw_text(canvas, bounds.x + 12, bounds.y + 10, self.title, self.theme.accent);
        draw::draw_text(
            canvas,
            bounds.x + 12,
            bounds.y + 32,
            self.message,
            self.theme.text,
        );
        let ok_r = Rect {
            x: bounds.x + bounds.width as i32 - 150,
            y: bounds.y + bounds.height as i32 - 34,
            width: 64,
            height: 24,
        };
        let cancel_r = Rect {
            x: bounds.x + bounds.width as i32 - 78,
            y: bounds.y + bounds.height as i32 - 34,
            width: 66,
            height: 24,
        };
        self.ok_btn.render(canvas, ok_r);
        self.cancel_btn.render(canvas, cancel_r);
    }

    fn handle_event(&mut self, event: InputEvent) -> bool {
        if !self.open {
            return false;
        }
        match event {
            InputEvent::Key(k) if k.state == KeyState::Pressed => {
                if k.character == Some('\n') {
                    self.result = Some(DialogResult::Accepted);
                    self.open = false;
                    return true;
                }
                if k.character == Some('\x1B') {
                    self.result = Some(DialogResult::Cancelled);
                    self.open = false;
                    return true;
                }
                false
            }
            _ => false,
        }
    }
}
