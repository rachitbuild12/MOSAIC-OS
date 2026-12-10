use alloc::boxed::Box;
use alloc::vec::Vec;
use mosaic_abi::{Canvas, InputEvent, KeyState, MouseEvent, Rect, Widget};

use crate::draw::{self, ClippedCanvas};
use crate::layout::Edges;

pub struct WidgetNode {
    pub bounds: Rect,
    pub padding: Edges,
    pub focusable: bool,
    pub widget: Box<dyn Widget>,
}

/// Common widget tree supporting layout bounds, padding, clipping,
/// mouse hit testing, and Tab keyboard focus navigation.
pub struct WidgetTree {
    nodes: Vec<WidgetNode>,
    focused: Option<usize>,
}

impl WidgetTree {
    pub fn new() -> Self {
        Self {
            nodes: Vec::new(),
            focused: None,
        }
    }

    pub fn add(&mut self, bounds: Rect, padding: Edges, focusable: bool, widget: Box<dyn Widget>) -> usize {
        let idx = self.nodes.len();
        self.nodes.push(WidgetNode {
            bounds,
            padding,
            focusable,
            widget,
        });
        if focusable && self.focused.is_none() {
            self.focused = Some(idx);
        }
        idx
    }

    pub fn focused_index(&self) -> Option<usize> {
        self.focused
    }

    pub fn cycle_focus(&mut self) {
        if self.nodes.is_empty() {
            return;
        }
        let start = self.focused.map(|i| i + 1).unwrap_or(0);
        for offset in 0..self.nodes.len() {
            let idx = (start + offset) % self.nodes.len();
            if self.nodes[idx].focusable {
                self.focused = Some(idx);
                return;
            }
        }
    }

    pub fn render(&self, canvas: &mut dyn Canvas) {
        for node in &self.nodes {
            let inner = node.padding.inset(node.bounds);
            let mut clipped = ClippedCanvas::new(canvas, inner);
            node.widget.render(&mut clipped, inner);
        }
    }

    pub fn handle_event(&mut self, event: InputEvent) -> bool {
        match event {
            InputEvent::Key(k) if k.state == KeyState::Pressed && k.character == Some('\t') => {
                self.cycle_focus();
                true
            }
            InputEvent::Key(_) => {
                if let Some(idx) = self.focused {
                    return self.nodes[idx].widget.handle_event(event);
                }
                false
            }
            InputEvent::Mouse(m) => {
                let mx = m.dx as i32;
                let my = m.dy as i32;
                for (idx, node) in self.nodes.iter_mut().enumerate().rev() {
                    let inner = node.padding.inset(node.bounds);
                    if draw::point_in_rect(mx, my, inner) {
                        if m.left && node.focusable {
                            self.focused = Some(idx);
                        }
                        let local_ev = InputEvent::Mouse(MouseEvent {
                            dx: (mx - inner.x) as i16,
                            dy: (my - inner.y) as i16,
                            left: m.left,
                            right: m.right,
                            middle: m.middle,
                        });
                        return node.widget.handle_event(local_ev);
                    }
                }
                false
            }
        }
    }
}
