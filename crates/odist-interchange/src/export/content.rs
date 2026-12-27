use odist_core::{Document, Id, Node, NodeKind, Numbers, ParagraphBreak, StyleRef, StyleSheet};
use std::sync::Arc;

pub struct ContentOf<'a> {
    pub document: &'a Document,
    pub sheet: &'a StyleSheet,
    pub numbers: Numbers,
}

impl<'a> ContentOf<'a> {
    pub fn new(document: &'a Document, sheet: &'a StyleSheet) -> Self {
        Self {
            document,
            sheet,
            numbers: Numbers::of(document),
        }
    }

    pub fn body(&self) -> Vec<&'a Arc<Node>> {
        let notes = self.document.notes();
        let body = self.document.roots().iter().copied();
        self.items(body.filter(|id| notes.is_none_or(|notes| notes.id != *id)))
    }

    pub fn items(&self, nodes: impl Iterator<Item = Id>) -> Vec<&'a Arc<Node>> {
        let mut items = Vec::new();
        for node in nodes.filter_map(|id| self.document.node(id)) {
            let is_frame = node.is_framed() || node.kind == NodeKind::Table;
            if node.is_container() && !is_frame {
                items.extend(self.items(node.children().iter().copied()));
            } else {
                items.push(node);
            }
        }
        items
    }

    pub fn break_before(&self, node: &Node) -> Option<ParagraphBreak> {
        let is_frame = node.is_framed() || node.kind == NodeKind::Table;
        let mut around = self.document.ancestors(node.id);
        let is_in_the_flow = around.all(|holder| holder.is_unknown() && !holder.is_framed());
        let may_break = is_in_the_flow && (is_frame || node.parent.is_none());
        node.own_break().filter(|_| may_break)
    }

    fn base_of(&self, style: StyleRef) -> StyleRef {
        self.sheet.resolved().built_in_base(style)
    }

    pub fn is_quote(&self, node: &Node) -> bool {
        !node.is_container() && self.base_of(node.style) == StyleRef::Quote
    }

    pub fn heading_level(&self, style: StyleRef) -> u8 {
        match self.base_of(style) {
            StyleRef::Title => 1,
            base => base.heading_level(),
        }
    }
}
