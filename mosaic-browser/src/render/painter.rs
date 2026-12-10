//! Paints a LayoutResult into the Framebuffer within a clipped viewport.

use crate::layout::{char_advance, line_height, DrawItem, LayoutResult, Rect};
use crate::render::font::draw_text_clipped;
use crate::render::framebuffer::Framebuffer;

pub fn paint_layout(
    fb: &mut Framebuffer,
    layout: &LayoutResult,
    viewport: Rect,
    scroll_y: i32,
) {
    fb.fill_rect_clipped(viewport, layout.page_background, viewport);

    for item in &layout.items {
        match item {
            DrawItem::FillRect { rect, color } => {
                let r = Rect {
                    x: viewport.x + rect.x,
                    y: viewport.y + rect.y - scroll_y,
                    width: rect.width,
                    height: rect.height,
                };
                fb.fill_rect_clipped(r, *color, viewport);
            }
            DrawItem::StrokeRect {
                rect,
                color,
                thickness,
            } => {
                let r = Rect {
                    x: viewport.x + rect.x,
                    y: viewport.y + rect.y - scroll_y,
                    width: rect.width,
                    height: rect.height,
                };
                fb.stroke_rect_clipped(r, *color, *thickness, viewport);
            }
            DrawItem::TextRun {
                x,
                y,
                text,
                color,
                font_size,
                bold,
                italic,
                underline,
                background,
            } => {
                let sx = viewport.x + *x;
                let sy = viewport.y + *y - scroll_y;
                let lh = line_height(*font_size);
                if sy + lh < viewport.y || sy > viewport.y + viewport.height {
                    continue;
                }
                if let Some(bg) = background {
                    let w = (text.chars().count() as i32) * char_advance(*font_size);
                    fb.fill_rect_clipped(
                        Rect {
                            x: sx,
                            y: sy,
                            width: w,
                            height: lh,
                        },
                        *bg,
                        viewport,
                    );
                }
                draw_text_clipped(
                    fb,
                    sx,
                    sy,
                    text,
                    *color,
                    *font_size,
                    *bold,
                    *italic,
                    *underline,
                    viewport,
                );
            }
            DrawItem::Image { rect, image } => {
                let r = Rect {
                    x: viewport.x + rect.x,
                    y: viewport.y + rect.y - scroll_y,
                    width: rect.width,
                    height: rect.height,
                };
                fb.blit_image_clipped(r, image, viewport);
            }
        }
    }
}
