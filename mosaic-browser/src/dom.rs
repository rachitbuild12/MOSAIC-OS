//! Arena-backed DOM-like tree for MOSAIC Browser Engine.

pub type NodeId = usize;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NodeKind {
    Document,
    Element {
        tag: String,
        attrs: Vec<(String, String)>,
    },
    Text(String),
    Comment(String),
}

#[derive(Debug, Clone)]
pub struct Node {
    pub id: NodeId,
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
    pub kind: NodeKind,
}

#[derive(Debug, Clone)]
pub struct Document {
    pub nodes: Vec<Node>,
    pub root: NodeId,
    pub truncated: bool,
}

impl Document {
    pub fn new() -> Self {
        let root_node = Node {
            id: 0,
            parent: None,
            children: Vec::new(),
            kind: NodeKind::Document,
        };
        Self {
            nodes: vec![root_node],
            root: 0,
            truncated: false,
        }
    }

    pub fn add_node(&mut self, parent: NodeId, kind: NodeKind) -> NodeId {
        let id = self.nodes.len();
        self.nodes.push(Node {
            id,
            parent: Some(parent),
            children: Vec::new(),
            kind,
        });
        if let Some(p) = self.nodes.get_mut(parent) {
            p.children.push(id);
        }
        id
    }

    pub fn get(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(id)
    }

    pub fn tag_name(&self, id: NodeId) -> Option<&str> {
        match &self.nodes.get(id)?.kind {
            NodeKind::Element { tag, .. } => Some(tag.as_str()),
            _ => None,
        }
    }

    pub fn attr(&self, id: NodeId, name: &str) -> Option<&str> {
        match &self.nodes.get(id)?.kind {
            NodeKind::Element { attrs, .. } => attrs
                .iter()
                .rev()
                .find(|(k, _)| k.eq_ignore_ascii_case(name))
                .map(|(_, v)| v.as_str()),
            _ => None,
        }
    }

    pub fn has_class(&self, id: NodeId, class_name: &str) -> bool {
        if let Some(cls) = self.attr(id, "class") {
            cls.split_whitespace().any(|c| c == class_name)
        } else {
            false
        }
    }

    pub fn find_first_tag(&self, start: NodeId, tag: &str) -> Option<NodeId> {
        let node = self.nodes.get(start)?;
        if let NodeKind::Element { tag: t, .. } = &node.kind {
            if t.eq_ignore_ascii_case(tag) {
                return Some(start);
            }
        }
        for &child in &node.children {
            if let Some(found) = self.find_first_tag(child, tag) {
                return Some(found);
            }
        }
        None
    }

    pub fn collect_text(&self, id: NodeId, out: &mut String) {
        if let Some(node) = self.nodes.get(id) {
            match &node.kind {
                NodeKind::Text(t) => out.push_str(t),
                NodeKind::Element { .. } | NodeKind::Document => {
                    for &c in &node.children {
                        self.collect_text(c, out);
                    }
                }
                NodeKind::Comment(_) => {}
            }
        }
    }

    pub fn extract_title(&self) -> Option<String> {
        let title_id = self.find_first_tag(self.root, "title")?;
        let mut s = String::new();
        self.collect_text(title_id, &mut s);
        let trimmed = s.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    }
}
