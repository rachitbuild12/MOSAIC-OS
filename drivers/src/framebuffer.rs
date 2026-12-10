use core::ptr::write_volatile;
use mosaic_abi::{Canvas, Color, FramebufferInfo, OsError, Rect};

use crate::font;

/// Safe linear framebuffer driver with clipping and strict bounds checking.
pub struct Framebuffer {
    info: FramebufferInfo,
    bytes_per_pixel: u32,
    total_bytes: usize,
    clip: Rect,
}

impl Framebuffer {
    /// Validates `FramebufferInfo` from Limine and constructs a `Framebuffer`.
    pub fn new(info: FramebufferInfo) -> Result<Self, OsError> {
        if info.addr == 0 || info.width == 0 || info.height == 0 {
            return Err(OsError::InvalidArgument);
        }
        if info.bpp != 32 && info.bpp != 24 {
            return Err(OsError::Unsupported);
        }
        let bytes_per_pixel = (info.bpp as u32) / 8;
        let min_pitch = info
            .width
            .checked_mul(bytes_per_pixel)
            .ok_or(OsError::InvalidArgument)?;
        if info.pitch < min_pitch {
            return Err(OsError::InvalidArgument);
        }
        let total_bytes = (info.height as usize)
            .checked_mul(info.pitch as usize)
            .ok_or(OsError::InvalidArgument)?;

        Ok(Self {
            info,
            bytes_per_pixel,
            total_bytes,
            clip: Rect {
                x: 0,
                y: 0,
                width: info.width,
                height: info.height,
            },
        })
    }

    pub fn info(&self) -> FramebufferInfo {
        self.info
    }

    /// Sets the active clipping rectangle, clamped to screen bounds.
    pub fn set_clip(&mut self, rect: Rect) {
        let x0 = rect.x.max(0).min(self.info.width as i32);
        let y0 = rect.y.max(0).min(self.info.height as i32);
        let x1 = (rect.x.saturating_add(rect.width as i32))
            .max(x0)
            .min(self.info.width as i32);
        let y1 = (rect.y.saturating_add(rect.height as i32))
            .max(y0)
            .min(self.info.height as i32);
        self.clip = Rect {
            x: x0,
            y: y0,
            width: (x1 - x0) as u32,
            height: (y1 - y0) as u32,
        };
    }

    pub fn reset_clip(&mut self) {
        self.clip = Rect {
            x: 0,
            y: 0,
            width: self.info.width,
            height: self.info.height,
        };
    }

    #[inline]
    fn encode_color(&self, color: Color) -> u32 {
        ((color.r as u32) << self.info.red_mask_shift)
            | ((color.g as u32) << self.info.green_mask_shift)
            | ((color.b as u32) << self.info.blue_mask_shift)
    }

    #[inline]
    fn in_clip(&self, x: i32, y: i32) -> bool {
        let cx0 = self.clip.x;
        let cy0 = self.clip.y;
        let cx1 = cx0.saturating_add(self.clip.width as i32);
        let cy1 = cy0.saturating_add(self.clip.height as i32);
        x >= cx0 && x < cx1 && y >= cy0 && y < cy1
    }

    /// Writes a single pixel after checking both clip bounds and framebuffer byte bounds.
    pub fn put_pixel_i32(&mut self, x: i32, y: i32, color: Color) {
        if !self.in_clip(x, y) {
            return;
        }
        let ux = x as u32;
        let uy = y as u32;
        if ux >= self.info.width || uy >= self.info.height {
            return;
        }
        let offset = (uy as usize) * (self.info.pitch as usize)
            + (ux as usize) * (self.bytes_per_pixel as usize);
        if offset + (self.bytes_per_pixel as usize) > self.total_bytes {
            return;
        }

        let pixel = self.encode_color(color);
        let ptr = (self.info.addr as usize + offset) as *mut u8;
        // SAFETY: `offset + bytes_per_pixel <= total_bytes` is verified above,
        // and `info.addr` is the validated Limine linear framebuffer base.
        unsafe {
            if self.bytes_per_pixel == 4 {
                write_volatile(ptr as *mut u32, pixel);
            } else {
                write_volatile(ptr, (pixel & 0xFF) as u8);
                write_volatile(ptr.add(1), ((pixel >> 8) & 0xFF) as u8);
                write_volatile(ptr.add(2), ((pixel >> 16) & 0xFF) as u8);
            }
        }
    }

    /// Reads back a pixel's RGB value (for verification / diagnostics) if in screen bounds.
    pub fn get_pixel_rgb(&self, x: u32, y: u32) -> Option<Color> {
        if x >= self.info.width || y >= self.info.height {
            return None;
        }
        let offset = (y as usize) * (self.info.pitch as usize)
            + (x as usize) * (self.bytes_per_pixel as usize);
        if offset + (self.bytes_per_pixel as usize) > self.total_bytes {
            return None;
        }
        let ptr = (self.info.addr as usize + offset) as *const u8;
        // SAFETY: `offset + bytes_per_pixel <= total_bytes` verified above.
        let raw = unsafe {
            if self.bytes_per_pixel == 4 {
                core::ptr::read_volatile(ptr as *const u32)
            } else {
                (core::ptr::read_volatile(ptr) as u32)
                    | ((core::ptr::read_volatile(ptr.add(1)) as u32) << 8)
                    | ((core::ptr::read_volatile(ptr.add(2)) as u32) << 16)
            }
        };
        Some(Color {
            r: ((raw >> self.info.red_mask_shift) & 0xFF) as u8,
            g: ((raw >> self.info.green_mask_shift) & 0xFF) as u8,
            b: ((raw >> self.info.blue_mask_shift) & 0xFF) as u8,
        })
    }

    pub fn draw_rect(&mut self, rect: Rect, color: Color) {
        if rect.width == 0 || rect.height == 0 {
            return;
        }
        let x0 = rect.x;
        let y0 = rect.y;
        let x1 = rect.x.saturating_add(rect.width as i32 - 1);
        let y1 = rect.y.saturating_add(rect.height as i32 - 1);

        for x in x0..=x1 {
            self.put_pixel_i32(x, y0, color);
            self.put_pixel_i32(x, y1, color);
        }
        for y in y0..=y1 {
            self.put_pixel_i32(x0, y, color);
            self.put_pixel_i32(x1, y, color);
        }
    }

    pub fn draw_line(&mut self, mut x0: i32, mut y0: i32, x1: i32, y1: i32, color: Color) {
        let dx = (x1 - x0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let dy = -(y1 - y0).abs();
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut err = dx + dy;

        loop {
            self.put_pixel_i32(x0, y0, color);
            if x0 == x1 && y0 == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x0 += sx;
            }
            if e2 <= dx {
                err += dx;
                y0 += sy;
            }
        }
    }

    pub fn draw_char(&mut self, x: i32, y: i32, ch: char, fg: Color, bg: Option<Color>) {
        let bitmap = font::glyph(ch);
        for (row, bits) in bitmap.iter().enumerate() {
            for col in 0..8 {
                let is_fg = (bits & (0x80 >> col)) != 0;
                if is_fg {
                    self.put_pixel_i32(x + col, y + row as i32, fg);
                } else if let Some(bg_color) = bg {
                    self.put_pixel_i32(x + col, y + row as i32, bg_color);
                }
            }
        }
    }

    pub fn draw_text(&mut self, mut x: i32, mut y: i32, text: &str, fg: Color, bg: Option<Color>) {
        let start_x = x;
        for ch in text.chars() {
            if ch == '\n' {
                x = start_x;
                y += 10;
                continue;
            }
            self.draw_char(x, y, ch, fg, bg);
            x += 8;
        }
    }
}

impl Canvas for Framebuffer {
    fn dimensions(&self) -> (u32, u32) {
        (self.info.width, self.info.height)
    }

    fn put_pixel(&mut self, x: u32, y: u32, color: Color) {
        self.put_pixel_i32(x as i32, y as i32, color);
    }

    fn fill_rect(&mut self, rect: Rect, color: Color) {
        if rect.width == 0 || rect.height == 0 {
            return;
        }
        let x_start = rect.x.max(self.clip.x);
        let y_start = rect.y.max(self.clip.y);
        let x_end = rect
            .x
            .saturating_add(rect.width as i32)
            .min(self.clip.x.saturating_add(self.clip.width as i32));
        let y_end = rect
            .y
            .saturating_add(rect.height as i32)
            .min(self.clip.y.saturating_add(self.clip.height as i32));

        if x_end <= x_start || y_end <= y_start {
            return;
        }

        for y in y_start..y_end {
            for x in x_start..x_end {
                self.put_pixel_i32(x, y, color);
            }
        }
    }

    fn clear(&mut self, color: Color) {
        self.fill_rect(
            Rect {
                x: 0,
                y: 0,
                width: self.info.width,
                height: self.info.height,
            },
            color,
        );
    }
}
