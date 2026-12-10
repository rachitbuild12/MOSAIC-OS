use alloc::vec::Vec;
use mosaic_abi::Rect;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Edges {
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub left: i32,
}

impl Edges {
    pub const ZERO: Self = Self {
        top: 0,
        right: 0,
        bottom: 0,
        left: 0,
    };

    pub const fn all(v: i32) -> Self {
        Self {
            top: v,
            right: v,
            bottom: v,
            left: v,
        }
    }

    pub const fn symmetric(vertical: i32, horizontal: i32) -> Self {
        Self {
            top: vertical,
            right: horizontal,
            bottom: vertical,
            left: horizontal,
        }
    }

    pub fn inset(&self, rect: Rect) -> Rect {
        let w = (rect.width as i32 - self.left - self.right).max(0) as u32;
        let h = (rect.height as i32 - self.top - self.bottom).max(0) as u32;
        Rect {
            x: rect.x + self.left,
            y: rect.y + self.top,
            width: w,
            height: h,
        }
    }
}

pub fn split_top(bounds: Rect, top_h: u32) -> (Rect, Rect) {
    let clamped = top_h.min(bounds.height);
    let top = Rect {
        x: bounds.x,
        y: bounds.y,
        width: bounds.width,
        height: clamped,
    };
    let rest = Rect {
        x: bounds.x,
        y: bounds.y + clamped as i32,
        width: bounds.width,
        height: bounds.height - clamped,
    };
    (top, rest)
}

pub fn split_bottom(bounds: Rect, bottom_h: u32) -> (Rect, Rect) {
    let clamped = bottom_h.min(bounds.height);
    let top_h = bounds.height - clamped;
    let main = Rect {
        x: bounds.x,
        y: bounds.y,
        width: bounds.width,
        height: top_h,
    };
    let bottom = Rect {
        x: bounds.x,
        y: bounds.y + top_h as i32,
        width: bounds.width,
        height: clamped,
    };
    (main, bottom)
}

pub fn vstack(bounds: Rect, heights: &[u32], spacing: i32) -> Vec<Rect> {
    let mut out = Vec::with_capacity(heights.len());
    let mut y = bounds.y;
    let max_y = bounds.y + bounds.height as i32;
    for &h in heights {
        let avail = (max_y - y).max(0) as u32;
        let ch = h.min(avail);
        out.push(Rect {
            x: bounds.x,
            y,
            width: bounds.width,
            height: ch,
        });
        y += ch as i32 + spacing;
    }
    out
}

pub fn hstack(bounds: Rect, widths: &[u32], spacing: i32) -> Vec<Rect> {
    let mut out = Vec::with_capacity(widths.len());
    let mut x = bounds.x;
    let max_x = bounds.x + bounds.width as i32;
    for &w in widths {
        let avail = (max_x - x).max(0) as u32;
        let cw = w.min(avail);
        out.push(Rect {
            x,
            y: bounds.y,
            width: cw,
            height: bounds.height,
        });
        x += cw as i32 + spacing;
    }
    out
}
