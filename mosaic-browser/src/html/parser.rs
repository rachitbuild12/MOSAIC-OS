//! Bounded HTML tree builder with malformed HTML recovery.

use crate::dom::{Document, NodeId, NodeKind};
use crate::html::tokenizer::{Token, Tokenizer};

pub const MAX_DOM_DEPTH: usize = 64;
pub const MAX_DOM_NODES: usize = 16_384;

fn is_void_tag(tag: &str) -> bool {
    matches!(tag, "br" | "img" | "hr" | "meta" | "link" | "input")
}

fn closes_open_p(tag: &str) -> bool {
    matches!(
        tag,
        "h1" | "h2" | "h3" | "p" | "div" | "ul" | "ol" | "li" | "blockquote" | "hr"
    )
}

pub fn parse_html(input: &str) -> Document {
    let (tokens, truncated) = Tokenizer::new(input).tokenize_all();
    let mut doc = Document::new();
    doc.truncated = truncated;

    let mut stack: Vec<(NodeId, String)> = Vec::new();
    let mut ignore_script = false;

    for token in tokens {
        if doc.nodes.len() >= MAX_DOM_NODES {
            doc.truncated = true;
            break;
        }

        match token {
            Token::Doctype(_) => {}
            Token::Comment(text) => {
                if !ignore_script {
                    let parent = stack.last().map(|(id, _)| *id).unwrap_or(doc.root);
                    doc.add_node(parent, NodeKind::Comment(text));
                }
            }
            Token::Text(text) => {
                if ignore_script || text.is_empty() {
                    continue;
                }
                let parent = stack.last().map(|(id, _)| *id).unwrap_or(doc.root);
                doc.add_node(parent, NodeKind::Text(text));
            }
            Token::StartTag {
                name,
                attrs,
                self_closing,
            } => {
                if name == "script" {
                    // Security: never parse or execute script contents.
                    ignore_script = true;
                    continue;
                }
                if ignore_script {
                    continue;
                }

                // Auto-close <p> if a block element begins inside it.
                if closes_open_p(&name) {
                    if let Some((_, top_tag)) = stack.last() {
                        if top_tag == "p" {
                            stack.pop();
                        }
                    }
                }
                // Auto-close <li> if another <li> begins.
                if name == "li" {
                    if let Some((_, top_tag)) = stack.last() {
                        if top_tag == "li" {
                            stack.pop();
                        }
                    }
                }

                // Enforce bounded nesting depth.
                if stack.len() >= MAX_DOM_DEPTH {
                    doc.truncated = true;
                    continue;
                }

                let parent = stack.last().map(|(id, _)| *id).unwrap_or(doc.root);
                let id = doc.add_node(
                    parent,
                    NodeKind::Element {
                        tag: name.clone(),
                        attrs,
                    },
                );

                if !self_closing && !is_void_tag(&name) {
                    stack.push((id, name));
                }
            }
            Token::EndTag { name } => {
                if name == "script" {
                    ignore_script = false;
                    continue;
                }
                if ignore_script {
                    continue;
                }

                // Search up the stack for a matching open tag; ignore unmatched end tags.
                if let Some(pos) = stack.iter().rposition(|(_, t)| t == &name) {
                    stack.truncate(pos);
                }
            }
            Token::Eof => break,
        }
    }

    doc
}
