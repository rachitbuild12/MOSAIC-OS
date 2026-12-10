use mosaic_abi::{Canvas, Color, Rect};
use mosaic_drivers::font;

#[inline]
pub fn point_in_rect(px: i32, py: i32, r: Rect) -> bool {
    px >= r.x
        && py >= r.y
        && px < r.x.saturating_add(r.width as i32)
        && py < r.y.saturating_add(r.height as i32)
}

pub fn draw_border(canvas: &mut dyn Canvas, rect: Rect, color: Color) {
    if rect.width == 0 || rect.height == 0 {
        return;
    }
    // Top
    canvas.fill_rect(
        Rect {
            x: rect.x,
            y: rect.y,
            width: rect.width,
            height: 1,
        },
        color,
    );
    // Bottom
    canvas.fill_rect(
        Rect {
            x: rect.x,
            y: rect.y.saturating_add(rect.height as i32 - 1),
            width: rect.width,
            height: 1,
        },
        color,
    );
    // Left
    canvas.fill_rect(
        Rect {
            x: rect.x,
            y: rect.y,
            width: 1,
            height: rect.height,
        },
        color,
    );
    // Right
    canvas.fill_rect(
        Rect {
            x: rect.x.saturating_add(rect.width as i32 - 1),
            y: rect.y,
            width: 1,
            height: rect.height,
        },
        color,
    );
}

pub fn draw_char(canvas: &mut dyn Canvas, x: i32, y: i32, ch: char, fg: Color) {
    let (w, h) = canvas.dimensions();
    let glyph = font::glyph(ch);
    for (row, bits) in glyph.iter().enumerate() {
        let py = y + row as i32;
        if py < 0 || py >= h as i32 {
            continue;
        }
        for col in 0..8 {
            if (bits & (0x80 >> col)) != 0 {
                let px = x + col;
                if px >= 0 && px < w as i32 {
                    canvas.put_pixel(px as u32, py as u32, fg);
                }
            }
        }
    }
}

pub fn draw_text(canvas: &mut dyn Canvas, mut x: i32, mut y: i32, text: &str, fg: Color) {
    let start_x = x;
    for ch in text.chars() {
        if ch == '\n' {
            x = start_x;
            y += 12;
            continue;
        }
        draw_char(canvas, x, y, ch, fg);
        x += 8;
    }
}

/// Wraps any `&mut dyn Canvas` with a strict clipping rectangle so windows and
/// widgets cannot draw outside their assigned bounds.
pub struct ClippedCanvas<'a> {
    inner: &'a mut dyn Canvas,
    clip: Rect,
}

impl<'a> ClippedCanvas<'a> {
    pub fn new(inner: &'a mut dyn Canvas, clip: Rect) -> Self {
        let (w, h) = inner.dimensions();
        let x0 = clip.x.max(0).min(w as i32);
        let y0 = clip.y.max(0).min(h as i32);
        let x1 = clip.x.saturating_add(clip.width as i32).max(x0).min(w as i32);
        let y1 = clip.y.saturating_add(clip.height as i32).max(y0).min(h as i32);
        Self {
            inner,
            clip: Rect {
                x: x0,
                y: y0,
                width: (x1 - x0) as u32,
                height: (y1 - y0) as u32,
            },
        }
    }
}

impl Canvas for ClippedCanvas<'_> {
    fn dimensions(&self) -> (u32, u32) {
        self.inner.dimensions()
    }

    fn put_pixel(&mut self, x: u32, y: u32, color: Color) {
        if point_in_rect(x as i32, y as i32, self.clip) {
            self.inner.put_pixel(x, y, color);
        }
    }

    fn fill_rect(&mut self, rect: Rect, color: Color) {
        let x0 = rect.x.max(self.clip.x);
        let y0 = rect.y.max(self.clip.y);
        let x1 = rect
            .x
            .saturating_add(rect.width as i32)
            .min(self.clip.x.saturating_add(self.clip.width as i32));
        let y1 = rect
            .y
            .saturating_add(rect.height as i32)
            .min(self.clip.y.saturating_add(self.clip.height as i32));
        if x1 > x0 && y1 > y0 {
            self.inner.fill_rect(
                Rect {
                    x: x0,
                    y: y0,
                    width: (x1 - x0) as u32,
                    height: (y1 - y0) as u32,
                },
                color,
            );
        }
    }

    fn clear(&mut self, color: Color) {
        self.inner.fill_rect(self.clip, color);
    }
}
