//! Layout engine for MOSAIC Browser Engine.
//! Computes block boxes, inline word-wrapped runs, lists, links, and images.

use crate::css::style::{collect_document_stylesheet, compute_style, ComputedStyle, Display, TextAlign};
use crate::dom::{Document, NodeId, NodeKind};
use crate::image::bmp::{decode_bmp, DecodedImage};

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
pub struct LinkRegion {
    pub rect: Rect,
    pub href: String,
}

#[derive(Debug, Clone)]
pub enum DrawItem {
    FillRect {
        rect: Rect,
        color: u32,
    },
    StrokeRect {
        rect: Rect,
        color: u32,
        thickness: i32,
    },
    TextRun {
        x: i32,
        y: i32,
        text: String,
        color: u32,
        font_size: i32,
        bold: bool,
        italic: bool,
        underline: bool,
        background: Option<u32>,
    },
    Image {
        rect: Rect,
        image: DecodedImage,
    },
}

#[derive(Debug, Clone)]
pub struct LayoutResult {
    pub items: Vec<DrawItem>,
    pub links: Vec<LinkRegion>,
    pub content_height: i32,
    pub page_background: u32,
}

#[derive(Debug, Clone)]
struct InlinePiece {
    text: String,
    style: ComputedStyle,
    href: Option<String>,
    is_break: bool,
}

pub fn char_advance(font_size: i32) -> i32 {
    ((font_size as f32 * 0.55).round() as i32).max(6)
}

pub fn line_height(font_size: i32) -> i32 {
    ((font_size as f32 * 1.38).round() as i32).max(16)
}

pub fn layout_document<F>(doc: &Document, viewport_width: i32, mut load_asset: F) -> LayoutResult
where
    F: FnMut(&str) -> Option<Vec<u8>>,
{
    let stylesheet = collect_document_stylesheet(doc);
    let root_style = ComputedStyle::default();

    let mut ctx = LayoutContext {
        doc,
        stylesheet: &stylesheet,
        items: Vec::new(),
        links: Vec::new(),
        page_background: 0xFFFFFFFF,
        load_asset: &mut load_asset,
    };

    let start_node = doc.find_first_tag(doc.root, "body").unwrap_or(doc.root);
    let end_y = ctx.layout_block_node(start_node, 0, 0, viewport_width.max(120), &root_style, None);

    LayoutResult {
        items: ctx.items,
        links: ctx.links,
        content_height: end_y.max(0),
        page_background: ctx.page_background,
    }
}

struct LayoutContext<'a, F>
where
    F: FnMut(&str) -> Option<Vec<u8>>,
{
    doc: &'a Document,
    stylesheet: &'a crate::css::parser::Stylesheet,
    items: Vec<DrawItem>,
    links: Vec<LinkRegion>,
    page_background: u32,
    load_asset: &'a mut F,
}

impl<'a, F> LayoutContext<'a, F>
where
    F: FnMut(&str) -> Option<Vec<u8>>,
{
    fn layout_block_node(
        &mut self,
        node_id: NodeId,
        x: i32,
        y: i32,
        avail_width: i32,
        parent_style: &ComputedStyle,
        list_marker: Option<&str>,
    ) -> i32 {
        let style = match self.doc.get(node_id).map(|n| &n.kind) {
            Some(NodeKind::Element { .. }) => {
                compute_style(self.doc, node_id, self.stylesheet, parent_style)
            }
            Some(NodeKind::Document) => *parent_style,
            _ => return y,
        };

        if style.display == Display::None {
            return y;
        }

        if self.doc.tag_name(node_id) == Some("body") {
            if let Some(bg) = style.background {
                self.page_background = bg;
            }
        }

        let box_x = x + style.margin.left;
        let box_y = y + style.margin.top;
        let box_w = (avail_width - style.margin.left - style.margin.right).max(40);

        let inner_x = box_x + style.border_width + style.padding.left;
        let inner_w = (box_w
            - 2 * style.border_width
            - style.padding.left
            - style.padding.right)
            .max(24);
        let mut cursor_y = box_y + style.border_width + style.padding.top;

        let bg_insert_idx = self.items.len();

        if let Some(marker) = list_marker {
            self.items.push(DrawItem::TextRun {
                x: (inner_x - 16).max(box_x + 2),
                y: cursor_y,
                text: marker.to_string(),
                color: style.color,
                font_size: style.font_size,
                bold: true,
                italic: false,
                underline: false,
                background: None,
            });
        }

        let tag = self.doc.tag_name(node_id).unwrap_or("");
        let is_ol = tag == "ol";
        let mut ol_index = 1usize;

        let children = self
            .doc
            .get(node_id)
            .map(|n| n.children.clone())
            .unwrap_or_default();

        let mut inline_buf: Vec<InlinePiece> = Vec::new();

        for child_id in children {
            let child_kind = match self.doc.get(child_id) {
                Some(n) => n.kind.clone(),
                None => continue,
            };

            match child_kind {
                NodeKind::Comment(_) => {}
                NodeKind::Text(t) => {
                    inline_buf.push(InlinePiece {
                        text: t,
                        style,
                        href: None,
                        is_break: false,
                    });
                }
                NodeKind::Element { tag: ref ctag, .. } => {
                    let cstyle = compute_style(self.doc, child_id, self.stylesheet, &style);
                    if cstyle.display == Display::None {
                        continue;
                    }

                    if ctag == "img" {
                        cursor_y = self.flush_inline(
                            &mut inline_buf,
                            inner_x,
                            cursor_y,
                            inner_w,
                            style.text_align,
                        );
                        cursor_y = self.layout_image(child_id, inner_x, cursor_y, inner_w, &cstyle);
                    } else if cstyle.display == Display::Block {
                        cursor_y = self.flush_inline(
                            &mut inline_buf,
                            inner_x,
                            cursor_y,
                            inner_w,
                            style.text_align,
                        );
                        let marker_owned;
                        let marker = if ctag == "li" {
                            if is_ol {
                                marker_owned = format!("{}.", ol_index);
                                ol_index += 1;
                                Some(marker_owned.as_str())
                            } else {
                                Some("*")
                            }
                        } else {
                            None
                        };
                        cursor_y = self.layout_block_node(
                            child_id,
                            inner_x,
                            cursor_y,
                            inner_w,
                            &style,
                            marker,
                        );
                    } else {
                        self.collect_inline_pieces(child_id, &style, None, &mut inline_buf);
                    }
                }
                NodeKind::Document => {}
            }
        }

        cursor_y = self.flush_inline(
            &mut inline_buf,
            inner_x,
            cursor_y,
            inner_w,
            style.text_align,
        );

        let box_h = (cursor_y + style.padding.bottom + style.border_width - box_y).max(0);
        let box_rect = Rect {
            x: box_x,
            y: box_y,
            width: box_w,
            height: box_h,
        };

        // Insert background/border behind children of this block.
        let mut prefix = Vec::new();
        if let Some(bg) = style.background {
            if self.doc.tag_name(node_id) != Some("body") {
                prefix.push(DrawItem::FillRect {
                    rect: box_rect,
                    color: bg,
                });
            }
        }
        if style.border_width > 0 && box_h > 0 {
            prefix.push(DrawItem::StrokeRect {
                rect: box_rect,
                color: style.border_color,
                thickness: style.border_width,
            });
        }
        if !prefix.is_empty() {
            self.items.splice(bg_insert_idx..bg_insert_idx, prefix);
        }

        box_y + box_h + style.margin.bottom
    }

    fn collect_inline_pieces(
        &self,
        node_id: NodeId,
        parent_style: &ComputedStyle,
        parent_href: Option<&str>,
        out: &mut Vec<InlinePiece>,
    ) {
        let node = match self.doc.get(node_id) {
            Some(n) => n,
            None => return,
        };

        match &node.kind {
            NodeKind::Text(t) => {
                out.push(InlinePiece {
                    text: t.clone(),
                    style: *parent_style,
                    href: parent_href.map(str::to_string),
                    is_break: false,
                });
            }
            NodeKind::Element { tag, .. } => {
                let style = compute_style(self.doc, node_id, self.stylesheet, parent_style);
                if style.display == Display::None {
                    return;
                }
                if tag == "br" {
                    out.push(InlinePiece {
                        text: String::new(),
                        style,
                        href: None,
                        is_break: true,
                    });
                    return;
                }
                let href = if tag == "a" {
                    self.doc.attr(node_id, "href").or(parent_href)
                } else {
                    parent_href
                };
                for &child in &node.children {
                    self.collect_inline_pieces(child, &style, href, out);
                }
            }
            _ => {}
        }
    }

    fn flush_inline(
        &mut self,
        buf: &mut Vec<InlinePiece>,
        x: i32,
        y: i32,
        max_width: i32,
        align: TextAlign,
    ) -> i32 {
        if buf.is_empty() {
            return y;
        }
        let pieces = std::mem::take(buf);

        // Tokenize into words/whitespace/breaks while preserving style & href.
        #[derive(Clone)]
        struct Seg {
            text: String,
            style: ComputedStyle,
            href: Option<String>,
            width: i32,
            is_space: bool,
            is_break: bool,
        }

        let mut segs: Vec<Seg> = Vec::new();
        for p in pieces {
            if p.is_break {
                segs.push(Seg {
                    text: String::new(),
                    style: p.style,
                    href: None,
                    width: 0,
                    is_space: false,
                    is_break: true,
                });
                continue;
            }
            let adv = char_advance(p.style.font_size);
            let mut cur = String::new();
            let mut cur_ws: Option<bool> = None;

            for ch in p.text.chars() {
                let is_ws = ch.is_whitespace();
                if cur_ws == Some(is_ws) {
                    if !is_ws {
                        cur.push(ch);
                    }
                } else {
                    if let Some(was_ws) = cur_ws {
                        let txt = if was_ws { " ".to_string() } else { cur.clone() };
                        let w = (txt.chars().count() as i32) * adv;
                        segs.push(Seg {
                            text: txt,
                            style: p.style,
                            href: p.href.clone(),
                            width: w,
                            is_space: was_ws,
                            is_break: false,
                        });
                        cur.clear();
                    }
                    cur_ws = Some(is_ws);
                    cur.push(if is_ws { ' ' } else { ch });
                }
            }
            if let Some(was_ws) = cur_ws {
                let txt = if was_ws { " ".to_string() } else { cur };
                let w = (txt.chars().count() as i32) * adv;
                segs.push(Seg {
                    text: txt,
                    style: p.style,
                    href: p.href,
                    width: w,
                    is_space: was_ws,
                    is_break: false,
                });
            }
        }

        // Check if there is any non-whitespace content or explicit break.
        if !segs.iter().any(|s| !s.is_space || s.is_break) {
            return y;
        }

        // Wrap into lines.
        let mut lines: Vec<Vec<Seg>> = vec![Vec::new()];
        let mut line_w = 0;

        for seg in segs {
            if seg.is_break {
                lines.push(Vec::new());
                line_w = 0;
                continue;
            }
            if seg.is_space && lines.last().is_some_and(|l| l.is_empty()) {
                continue;
            }
            if !seg.is_space && line_w + seg.width > max_width && !lines.last().is_some_and(|l| l.is_empty()) {
                // Trim trailing space on previous line.
                if let Some(last_line) = lines.last_mut() {
                    while last_line.last().is_some_and(|s| s.is_space) {
                        last_line.pop();
                    }
                }
                lines.push(Vec::new());
                line_w = 0;
            }
            line_w += seg.width;
            if let Some(last_line) = lines.last_mut() {
                last_line.push(seg);
            }
        }

        let mut cur_y = y;
        for mut line in lines {
            while line.last().is_some_and(|s| s.is_space) {
                line.pop();
            }
            let total_w: i32 = line.iter().map(|s| s.width).sum();
            let max_lh = line
                .iter()
                .map(|s| line_height(s.style.font_size))
                .max()
                .unwrap_or(20);

            let mut cur_x = match align {
                TextAlign::Left => x,
                TextAlign::Center => x + ((max_width - total_w) / 2).max(0),
                TextAlign::Right => x + (max_width - total_w).max(0),
            };

            for seg in line {
                if !seg.text.is_empty() {
                    self.items.push(DrawItem::TextRun {
                        x: cur_x,
                        y: cur_y,
                        text: seg.text.clone(),
                        color: seg.style.color,
                        font_size: seg.style.font_size,
                        bold: seg.style.bold,
                        italic: seg.style.italic,
                        underline: seg.style.underline,
                        background: seg.style.background,
                    });
                    if let Some(href) = seg.href {
                        self.links.push(LinkRegion {
                            rect: Rect {
                                x: cur_x,
                                y: cur_y,
                                width: seg.width,
                                height: max_lh,
                            },
                            href,
                        });
                    }
                }
                cur_x += seg.width;
            }
            cur_y += max_lh;
        }

        cur_y
    }

    fn layout_image(
        &mut self,
        node_id: NodeId,
        x: i32,
        y: i32,
        max_width: i32,
        style: &ComputedStyle,
    ) -> i32 {
        let src = self.doc.attr(node_id, "src").unwrap_or("");
        let alt = self.doc.attr(node_id, "alt").unwrap_or("image");

        if let Some(bytes) = (self.load_asset)(src) {
            if let Ok(decoded) = decode_bmp(&bytes) {
                let w = (decoded.width as i32).min(max_width);
                let h = decoded.height as i32;
                let rect = Rect {
                    x,
                    y: y + style.margin.top,
                    width: w,
                    height: h,
                };
                self.items.push(DrawItem::Image {
                    rect,
                    image: decoded,
                });
                return rect.y + rect.height + style.margin.bottom + 6;
            }
        }

        // Fallback alt-text box when image is missing or not a valid BMP
        let label = format!("[IMG: {}]", alt);
        let w = ((label.chars().count() as i32) * char_advance(14) + 16).min(max_width);
        let h = 30;
        let rect = Rect {
            x,
            y: y + style.margin.top,
            width: w,
            height: h,
        };
        self.items.push(DrawItem::FillRect {
            rect,
            color: 0xFFF1F5F9,
        });
        self.items.push(DrawItem::StrokeRect {
            rect,
            color: 0xFF94A3B8,
            thickness: 1,
        });
        self.items.push(DrawItem::TextRun {
            x: rect.x + 8,
            y: rect.y + 7,
            text: label,
            color: 0xFF475569,
            font_size: 14,
            bold: false,
            italic: true,
            underline: false,
            background: None,
        });
        rect.y + rect.height + style.margin.bottom + 6
    }
}
