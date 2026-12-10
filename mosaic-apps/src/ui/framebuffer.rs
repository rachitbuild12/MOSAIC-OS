//! Shared 32-bit ARGB framebuffer and widget primitives for MOSAIC OS.

use crate::ui::font::draw_text_clipped;
use crate::ui::theme::Palette;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Rect {
    pub fn contains(&self, px: i32, py: i32) -> bool {
        px >= self.x && px < self.x + self.width && py >= self.y && py < self.y + self.height
    }
}

#[derive(Debug, Clone)]
pub struct Framebuffer {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u32>,
}

impl Framebuffer {
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            pixels: vec![0xFFFFFFFF; width * height],
        }
    }

    pub fn resize(&mut self, width: usize, height: usize) {
        if self.width != width || self.height != height {
            self.width = width;
            self.height = height;
            self.pixels.resize(width * height, 0xFFFFFFFF);
        }
    }

    pub fn full_rect(&self) -> Rect {
        Rect {
            x: 0,
            y: 0,
            width: self.width as i32,
            height: self.height as i32,
        }
    }

    pub fn clear(&mut self, color: u32) {
        self.pixels.fill(color);
    }

    #[inline]
    pub fn set_pixel_clipped(&mut self, x: i32, y: i32, color: u32, clip: Rect) {
        if x < clip.x
            || y < clip.y
            || x >= clip.x + clip.width
            || y >= clip.y + clip.height
            || x < 0
            || y < 0
        {
            return;
        }
        let ux = x as usize;
        let uy = y as usize;
        if ux < self.width && uy < self.height {
            self.pixels[uy * self.width + ux] = color;
        }
    }

    pub fn fill_rect_clipped(&mut self, rect: Rect, color: u32, clip: Rect) {
        let x0 = rect.x.max(clip.x).max(0);
        let y0 = rect.y.max(clip.y).max(0);
        let x1 = (rect.x + rect.width)
            .min(clip.x + clip.width)
            .min(self.width as i32);
        let y1 = (rect.y + rect.height)
            .min(clip.y + clip.height)
            .min(self.height as i32);

        if x0 >= x1 || y0 >= y1 {
            return;
        }
        for py in y0..y1 {
            let row = (py as usize) * self.width;
            for px in x0..x1 {
                self.pixels[row + (px as usize)] = color;
            }
        }
    }

    pub fn fill_rect(&mut self, rect: Rect, color: u32) {
        let full = self.full_rect();
        self.fill_rect_clipped(rect, color, full);
    }

    pub fn stroke_rect(&mut self, rect: Rect, color: u32, thickness: i32) {
        let clip = self.full_rect();
        let t = thickness.max(1);
        self.fill_rect_clipped(Rect { width: rect.width, height: t, ..rect }, color, clip);
        self.fill_rect_clipped(
            Rect {
                y: rect.y + rect.height - t,
                width: rect.width,
                height: t,
                ..rect
            },
            color,
            clip,
        );
        self.fill_rect_clipped(Rect { width: t, height: rect.height, ..rect }, color, clip);
        self.fill_rect_clipped(
            Rect {
                x: rect.x + rect.width - t,
                width: t,
                height: rect.height,
                ..rect
            },
            color,
            clip,
        );
    }

    pub fn draw_text(&mut self, x: i32, y: i32, text: &str, color: u32, size: i32, bold: bool) {
        let clip = self.full_rect();
        draw_text_clipped(self, x, y, text, color, size, bold, clip);
    }

    pub fn draw_text_in(&mut self, x: i32, y: i32, text: &str, color: u32, size: i32, bold: bool, clip: Rect) {
        draw_text_clipped(self, x, y, text, color, size, bold, clip);
    }

    pub fn draw_button(&mut self, rect: Rect, label: &str, pal: &Palette, active: bool) {
        let bg = if active { pal.accent } else { pal.button_bg };
        let fg = if active { pal.accent_text } else { pal.text };
        self.fill_rect(rect, bg);
        self.stroke_rect(rect, pal.border, 1);
        let adv = char_advance(13);
        let tw = (label.chars().count() as i32) * adv;
        let tx = rect.x + ((rect.width - tw) / 2).max(4);
        let ty = rect.y + ((rect.height - 13) / 2).max(2);
        self.draw_text_in(tx, ty, label, fg, 13, active, rect);
    }

    pub fn draw_input(&mut self, rect: Rect, text: &str, placeholder: &str, focused: bool, pal: &Palette) {
        self.fill_rect(rect, pal.input_bg);
        self.stroke_rect(rect, if focused { pal.accent } else { pal.border }, if focused { 2 } else { 1 });
        let display = if text.is_empty() && !focused {
            placeholder.to_string()
        } else if focused {
            format!("{}|", text)
        } else {
            text.to_string()
        };
        let color = if text.is_empty() && !focused {
            pal.muted_text
        } else {
            pal.text
        };
        self.draw_text_in(rect.x + 8, rect.y + ((rect.height - 13) / 2).max(2), &display, color, 13, false, rect);
    }
}

pub fn char_advance(font_size: i32) -> i32 {
    ((font_size as f32 * 0.56).round() as i32).max(6)
}
