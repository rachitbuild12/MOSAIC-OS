use alloc::vec;
use alloc::vec::Vec;
use mosaic_abi::{Canvas, Color, Rect};
use mosaic_drivers::framebuffer::Framebuffer;

/// Off-screen 32-bpp ARGB pixel buffer for flicker-free desktop compositing.
pub struct BackbufferCanvas {
    width: u32,
    height: u32,
    pixels: Vec<u32>,
}

impl BackbufferCanvas {
    pub fn new(width: u32, height: u32) -> Self {
        let len = (width as usize).saturating_mul(height as usize);
        Self {
            width,
            height,
            pixels: vec![0; len],
        }
    }

    #[inline]
    fn pack(c: Color) -> u32 {
        ((c.r as u32) << 16) | ((c.g as u32) << 8) | (c.b as u32)
    }

    /// Blits the off-screen buffer to the hardware framebuffer in row order.
    pub fn present(&self, fb: &mut Framebuffer) {
        let info = fb.info();
        let copy_w = self.width.min(info.width) as usize;
        let copy_h = self.height.min(info.height) as usize;
        if info.bpp == 32
            && info.red_mask_shift == 16
            && info.green_mask_shift == 8
            && info.blue_mask_shift == 0
        {
            for y in 0..copy_h {
                let src_row = &self.pixels[y * (self.width as usize)..y * (self.width as usize) + copy_w];
                let dst_ptr = (info.addr as usize + y * (info.pitch as usize)) as *mut u32;
                // SAFETY: `copy_w <= info.width`, `copy_h <= info.height`, and `info.addr`
                // was validated by `Framebuffer::new`.
                unsafe {
                    core::ptr::copy_nonoverlapping(src_row.as_ptr(), dst_ptr, copy_w);
                }
            }
        } else {
            for y in 0..copy_h {
                for x in 0..copy_w {
                    let px = self.pixels[y * (self.width as usize) + x];
                    fb.put_pixel(
                        x as u32,
                        y as u32,
                        Color {
                            r: ((px >> 16) & 0xFF) as u8,
                            g: ((px >> 8) & 0xFF) as u8,
                            b: (px & 0xFF) as u8,
                        },
                    );
                }
            }
        }
    }
}

impl Canvas for BackbufferCanvas {
    fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    fn put_pixel(&mut self, x: u32, y: u32, color: Color) {
        if x < self.width && y < self.height {
            self.pixels[(y as usize) * (self.width as usize) + (x as usize)] = Self::pack(color);
        }
    }

    fn fill_rect(&mut self, rect: Rect, color: Color) {
        if rect.width == 0 || rect.height == 0 {
            return;
        }
        let x0 = rect.x.max(0).min(self.width as i32) as usize;
        let y0 = rect.y.max(0).min(self.height as i32) as usize;
        let x1 = rect
            .x
            .saturating_add(rect.width as i32)
            .max(0)
            .min(self.width as i32) as usize;
        let y1 = rect
            .y
            .saturating_add(rect.height as i32)
            .max(0)
            .min(self.height as i32) as usize;

        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let packed = Self::pack(color);
        let stride = self.width as usize;
        for y in y0..y1 {
            self.pixels[y * stride + x0..y * stride + x1].fill(packed);
        }
    }

    fn clear(&mut self, color: Color) {
        self.pixels.fill(Self::pack(color));
    }
}
