//! CSS style resolution, box properties, and color parsing.

use crate::css::parser::{parse_declarations, parse_stylesheet, Declaration, SimpleSelector, Stylesheet};
use crate::dom::{Document, NodeId, NodeKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Display {
    Block,
    Inline,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EdgeSizes {
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub left: i32,
}

#[derive(Debug, Clone, Copy)]
pub struct ComputedStyle {
    pub display: Display,
    pub color: u32,
    pub background: Option<u32>,
    pub font_size: i32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub text_align: TextAlign,
    pub margin: EdgeSizes,
    pub padding: EdgeSizes,
    pub border_width: i32,
    pub border_color: u32,
}

impl Default for ComputedStyle {
    fn default() -> Self {
        Self {
            display: Display::Inline,
            color: 0xFF1E293B,
            background: None,
            font_size: 16,
            bold: false,
            italic: false,
            underline: false,
            text_align: TextAlign::Left,
            margin: EdgeSizes::default(),
            padding: EdgeSizes::default(),
            border_width: 0,
            border_color: 0xFFCBD5E1,
        }
    }
}

pub fn collect_document_stylesheet(doc: &Document) -> Stylesheet {
    let mut combined_css = String::new();
    for node in &doc.nodes {
        if let NodeKind::Element { tag, .. } = &node.kind {
            if tag == "style" {
                doc.collect_text(node.id, &mut combined_css);
                combined_css.push('\n');
            }
        }
    }
    parse_stylesheet(&combined_css)
}

pub fn compute_style(
    doc: &Document,
    node_id: NodeId,
    stylesheet: &Stylesheet,
    parent_style: &ComputedStyle,
) -> ComputedStyle {
    let mut style = ComputedStyle {
        // Inherited properties
        color: parent_style.color,
        font_size: parent_style.font_size,
        bold: parent_style.bold,
        italic: parent_style.italic,
        underline: parent_style.underline,
        text_align: parent_style.text_align,
        // Non-inherited properties reset to defaults
        display: Display::Inline,
        background: None,
        margin: EdgeSizes::default(),
        padding: EdgeSizes::default(),
        border_width: 0,
        border_color: 0xFFCBD5E1,
    };

    let tag = match doc.tag_name(node_id) {
        Some(t) => t,
        None => return style,
    };

    // User-agent default styles for supported HTML tags
    apply_ua_defaults(tag, &mut style);

    // Collect matching stylesheet rules sorted by specificity
    let mut matched: Vec<(u32, usize, &[Declaration])> = Vec::new();
    for (idx, rule) in stylesheet.rules.iter().enumerate() {
        let mut best_spec = None;
        for sel in &rule.selectors {
            if matches_selector(doc, node_id, sel) {
                let spec = sel.specificity();
                best_spec = Some(best_spec.map_or(spec, |b: u32| b.max(spec)));
            }
        }
        if let Some(spec) = best_spec {
            matched.push((spec, idx, &rule.declarations));
        }
    }
    matched.sort_by_key(|&(spec, idx, _)| (spec, idx));

    for (_, _, decls) in matched {
        for decl in decls {
            apply_declaration(&decl.name, &decl.value, &mut style);
        }
    }

    // Inline style="..." attribute overrides
    if let Some(inline) = doc.attr(node_id, "style") {
        for decl in parse_declarations(inline) {
            apply_declaration(&decl.name, &decl.value, &mut style);
        }
    }

    style
}

fn apply_ua_defaults(tag: &str, style: &mut ComputedStyle) {
    match tag {
        "head" | "title" | "style" | "meta" | "link" | "script" => {
            style.display = Display::None;
        }
        "html" | "body" | "div" => {
            style.display = Display::Block;
        }
        "h1" => {
            style.display = Display::Block;
            style.font_size = 28;
            style.bold = true;
            style.margin = EdgeSizes {
                top: 10,
                right: 0,
                bottom: 10,
                left: 0,
            };
        }
        "h2" => {
            style.display = Display::Block;
            style.font_size = 22;
            style.bold = true;
            style.margin = EdgeSizes {
                top: 10,
                right: 0,
                bottom: 8,
                left: 0,
            };
        }
        "h3" => {
            style.display = Display::Block;
            style.font_size = 18;
            style.bold = true;
            style.margin = EdgeSizes {
                top: 8,
                right: 0,
                bottom: 6,
                left: 0,
            };
        }
        "p" => {
            style.display = Display::Block;
            style.margin = EdgeSizes {
                top: 6,
                right: 0,
                bottom: 10,
                left: 0,
            };
        }
        "ul" | "ol" => {
            style.display = Display::Block;
            style.margin = EdgeSizes {
                top: 6,
                right: 0,
                bottom: 10,
                left: 0,
            };
            style.padding = EdgeSizes {
                top: 0,
                right: 0,
                bottom: 0,
                left: 24,
            };
        }
        "li" => {
            style.display = Display::Block;
            style.margin = EdgeSizes {
                top: 2,
                right: 0,
                bottom: 4,
                left: 0,
            };
        }
        "strong" | "b" => {
            style.bold = true;
        }
        "em" | "i" => {
            style.italic = true;
        }
        "a" => {
            style.color = 0xFF1D4ED8;
            style.underline = true;
        }
        "code" => {
            style.background = Some(0xFFE2E8F0);
        }
        _ => {}
    }
}

fn matches_selector(doc: &Document, node_id: NodeId, sel: &SimpleSelector) -> bool {
    match sel {
        SimpleSelector::Universal => true,
        SimpleSelector::Tag(t) => doc.tag_name(node_id) == Some(t.as_str()),
        SimpleSelector::Class(c) => doc.has_class(node_id, c),
        SimpleSelector::Id(id) => doc
            .attr(node_id, "id")
            .is_some_and(|v| v.eq_ignore_ascii_case(id)),
    }
}

fn apply_declaration(name: &str, value: &str, style: &mut ComputedStyle) {
    match name {
        "color" => {
            if let Some(c) = parse_color(value) {
                style.color = c;
            }
        }
        "background" | "background-color" => {
            if value.eq_ignore_ascii_case("transparent") || value.eq_ignore_ascii_case("none") {
                style.background = None;
            } else if let Some(c) = parse_color(value) {
                style.background = Some(c);
            }
        }
        "font-size" => {
            if let Some(px) = parse_font_size(value) {
                style.font_size = px.clamp(10, 48);
            }
        }
        "font-weight" => {
            let v = value.trim().to_ascii_lowercase();
            if v == "bold" || v == "bolder" {
                style.bold = true;
            } else if v == "normal" || v == "lighter" {
                style.bold = false;
            } else if let Ok(num) = v.parse::<i32>() {
                style.bold = num >= 600;
            }
        }
        "text-align" => match value.trim().to_ascii_lowercase().as_str() {
            "left" => style.text_align = TextAlign::Left,
            "center" => style.text_align = TextAlign::Center,
            "right" => style.text_align = TextAlign::Right,
            _ => {}
        },
        "display" => match value.trim().to_ascii_lowercase().as_str() {
            "block" => style.display = Display::Block,
            "inline" => style.display = Display::Inline,
            "none" => style.display = Display::None,
            _ => {}
        },
        "margin" => {
            if let Some(edges) = parse_edge_shorthand(value) {
                style.margin = edges;
            }
        }
        "margin-top" => {
            if let Some(px) = parse_px(value) {
                style.margin.top = px;
            }
        }
        "margin-right" => {
            if let Some(px) = parse_px(value) {
                style.margin.right = px;
            }
        }
        "margin-bottom" => {
            if let Some(px) = parse_px(value) {
                style.margin.bottom = px;
            }
        }
        "margin-left" => {
            if let Some(px) = parse_px(value) {
                style.margin.left = px;
            }
        }
        "padding" => {
            if let Some(edges) = parse_edge_shorthand(value) {
                style.padding = edges;
            }
        }
        "padding-top" => {
            if let Some(px) = parse_px(value) {
                style.padding.top = px;
            }
        }
        "padding-right" => {
            if let Some(px) = parse_px(value) {
                style.padding.right = px;
            }
        }
        "padding-bottom" => {
            if let Some(px) = parse_px(value) {
                style.padding.bottom = px;
            }
        }
        "padding-left" => {
            if let Some(px) = parse_px(value) {
                style.padding.left = px;
            }
        }
        "border" => {
            for token in value.split_whitespace() {
                if let Some(px) = parse_px(token) {
                    style.border_width = px.clamp(0, 12);
                } else if let Some(c) = parse_color(token) {
                    style.border_color = c;
                }
            }
        }
        "border-width" => {
            if let Some(px) = parse_px(value) {
                style.border_width = px.clamp(0, 12);
            }
        }
        "border-color" => {
            if let Some(c) = parse_color(value) {
                style.border_color = c;
            }
        }
        _ => {}
    }
}

fn parse_edge_shorthand(value: &str) -> Option<EdgeSizes> {
    let vals: Vec<i32> = value.split_whitespace().filter_map(parse_px).collect();
    match vals.len() {
        1 => Some(EdgeSizes {
            top: vals[0],
            right: vals[0],
            bottom: vals[0],
            left: vals[0],
        }),
        2 => Some(EdgeSizes {
            top: vals[0],
            right: vals[1],
            bottom: vals[0],
            left: vals[1],
        }),
        3 => Some(EdgeSizes {
            top: vals[0],
            right: vals[1],
            bottom: vals[2],
            left: vals[1],
        }),
        4 => Some(EdgeSizes {
            top: vals[0],
            right: vals[1],
            bottom: vals[2],
            left: vals[3],
        }),
        _ => None,
    }
}

fn parse_px(s: &str) -> Option<i32> {
    let t = s.trim().to_ascii_lowercase();
    if t == "0" {
        return Some(0);
    }
    let num_str = t.strip_suffix("px").unwrap_or(&t);
    num_str.parse::<f32>().ok().map(|v| v.round() as i32)
}

fn parse_font_size(s: &str) -> Option<i32> {
    let t = s.trim().to_ascii_lowercase();
    match t.as_str() {
        "small" => Some(13),
        "medium" => Some(16),
        "large" => Some(20),
        "x-large" => Some(24),
        _ if t.ends_with("em") => t
            .strip_suffix("em")?
            .parse::<f32>()
            .ok()
            .map(|v| (v * 16.0).round() as i32),
        _ => parse_px(&t),
    }
}

pub fn parse_color(s: &str) -> Option<u32> {
    let t = s.trim().to_ascii_lowercase();
    if let Some(hex) = t.strip_prefix('#') {
        if hex.len() == 6 {
            let rgb = u32::from_str_radix(hex, 16).ok()?;
            return Some(0xFF000000 | rgb);
        }
        if hex.len() == 3 {
            let bytes = hex.as_bytes();
            let r = u32::from_str_radix(&String::from_utf8_lossy(&[bytes[0], bytes[0]]), 16).ok()?;
            let g = u32::from_str_radix(&String::from_utf8_lossy(&[bytes[1], bytes[1]]), 16).ok()?;
            let b = u32::from_str_radix(&String::from_utf8_lossy(&[bytes[2], bytes[2]]), 16).ok()?;
            return Some(0xFF000000 | (r << 16) | (g << 8) | b);
        }
    }
    match t.as_str() {
        "black" => Some(0xFF000000),
        "white" => Some(0xFFFFFFFF),
        "red" => Some(0xFFDC2626),
        "green" => Some(0xFF16A34A),
        "blue" => Some(0xFF2563EB),
        "navy" => Some(0xFF1E3A8A),
        "gray" | "grey" => Some(0xFF64748B),
        "silver" => Some(0xFFCBD5E1),
        "yellow" => Some(0xFFEAB308),
        "orange" => Some(0xFFEA580C),
        "purple" => Some(0xFF7C3AED),
        _ => None,
    }
}
