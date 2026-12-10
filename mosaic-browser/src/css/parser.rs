//! Bounded CSS parser for MOSAIC Browser Engine.

pub const MAX_CSS_BYTES: usize = 64 * 1024;
pub const MAX_CSS_RULES: usize = 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SimpleSelector {
    Universal,
    Tag(String),
    Class(String),
    Id(String),
}

impl SimpleSelector {
    pub fn specificity(&self) -> u32 {
        match self {
            SimpleSelector::Id(_) => 100,
            SimpleSelector::Class(_) => 10,
            SimpleSelector::Tag(_) => 1,
            SimpleSelector::Universal => 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Declaration {
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone)]
pub struct Rule {
    pub selectors: Vec<SimpleSelector>,
    pub declarations: Vec<Declaration>,
}

#[derive(Debug, Clone, Default)]
pub struct Stylesheet {
    pub rules: Vec<Rule>,
}

pub fn parse_stylesheet(input: &str) -> Stylesheet {
    let end = input.len().min(MAX_CSS_BYTES);
    let mut safe_end = end;
    while safe_end > 0 && !input.is_char_boundary(safe_end) {
        safe_end -= 1;
    }
    let clean = strip_css_comments(&input[..safe_end]);

    let mut rules = Vec::new();
    let mut rest = clean.as_str();

    while let Some(open_brace) = rest.find('{') {
        if rules.len() >= MAX_CSS_RULES {
            break;
        }
        let sel_str = rest[..open_brace].trim();
        let after_open = &rest[open_brace + 1..];
        let Some(close_brace) = after_open.find('}') else {
            break;
        };
        let decl_str = &after_open[..close_brace];
        rest = &after_open[close_brace + 1..];

        let selectors: Vec<SimpleSelector> = sel_str
            .split(',')
            .filter_map(|s| parse_selector(s.trim()))
            .collect();
        if selectors.is_empty() {
            continue;
        }
        let declarations = parse_declarations(decl_str);
        rules.push(Rule {
            selectors,
            declarations,
        });
    }

    Stylesheet { rules }
}

pub fn parse_declarations(input: &str) -> Vec<Declaration> {
    let mut out = Vec::new();
    for part in input.split(';') {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(colon) = trimmed.find(':') {
            let name = trimmed[..colon].trim().to_ascii_lowercase();
            let value = trimmed[colon + 1..].trim().to_string();
            if !name.is_empty() && !value.is_empty() {
                out.push(Declaration { name, value });
            }
        }
    }
    out
}

fn parse_selector(s: &str) -> Option<SimpleSelector> {
    if s.is_empty() {
        return None;
    }
    if s == "*" {
        return Some(SimpleSelector::Universal);
    }
    if let Some(id) = s.strip_prefix('#') {
        if !id.is_empty() {
            return Some(SimpleSelector::Id(id.to_ascii_lowercase()));
        }
    }
    if let Some(cls) = s.strip_prefix('.') {
        if !cls.is_empty() {
            return Some(SimpleSelector::Class(cls.to_string()));
        }
    }
    // Simple tag selector (take first token if compound like "div.card" -> fallback)
    let tag: String = s
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    if tag.is_empty() {
        None
    } else {
        Some(SimpleSelector::Tag(tag.to_ascii_lowercase()))
    }
}

fn strip_css_comments(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        if let Some(end) = after.find("*/") {
            rest = &after[end + 2..];
        } else {
            return out;
        }
    }
    out.push_str(rest);
    out
}
