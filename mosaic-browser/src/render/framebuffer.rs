//! Native 32-bit ARGB software framebuffer for MOSAIC OS.

use crate::image::bmp::DecodedImage;
use crate::layout::Rect;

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
        let full = Rect {
            x: 0,
            y: 0,
            width: self.width as i32,
            height: self.height as i32,
        };
        self.fill_rect_clipped(rect, color, full);
    }

    pub fn stroke_rect_clipped(&mut self, rect: Rect, color: u32, thickness: i32, clip: Rect) {
        let t = thickness.max(1);
        self.fill_rect_clipped(
            Rect {
                x: rect.x,
                y: rect.y,
                width: rect.width,
                height: t,
            },
            color,
            clip,
        );
        self.fill_rect_clipped(
            Rect {
                x: rect.x,
                y: rect.y + rect.height - t,
                width: rect.width,
                height: t,
            },
            color,
            clip,
        );
        self.fill_rect_clipped(
            Rect {
                x: rect.x,
                y: rect.y,
                width: t,
                height: rect.height,
            },
            color,
            clip,
        );
        self.fill_rect_clipped(
            Rect {
                x: rect.x + rect.width - t,
                y: rect.y,
                width: t,
                height: rect.height,
            },
            color,
            clip,
        );
    }

    pub fn blit_image_clipped(&mut self, rect: Rect, img: &DecodedImage, clip: Rect) {
        for sy in 0..img.height {
            let dy = rect.y + sy as i32;
            if dy < clip.y || dy >= clip.y + clip.height || dy < 0 || dy >= self.height as i32 {
                continue;
            }
            for sx in 0..img.width {
                let dx = rect.x + sx as i32;
                if dx < clip.x || dx >= clip.x + clip.width || dx < 0 || dx >= self.width as i32 {
                    continue;
                }
                let px = img.pixels[sy * img.width + sx];
                if (px >> 24) > 0 {
                    self.pixels[(dy as usize) * self.width + (dx as usize)] = px;
                }
            }
        }
    }
}
