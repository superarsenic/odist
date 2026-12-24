use scribe_core::{Document, Id, Node, Position, StyleRef, Text};
use std::cmp::Ordering;
use std::sync::Arc;

#[derive(Clone, Debug)]
pub struct Page {
    document: Document,
    last: usize,
}

impl Page {
    pub fn of(document: Document) -> Option<Self> {
        let last = document.block_count().checked_sub(1)?;
        Some(Self { document, last })
    }

    pub fn document(&self) -> &Document {
        &self.document
    }

    pub fn last(&self) -> usize {
        self.last
    }

    pub fn holds(&self, block: Id) -> bool {
        self.document.block_index(block).is_some()
    }

    pub fn index_of(&self, block: Id) -> usize {
        self.document.block_index(block).unwrap_or(0)
    }

    pub fn at(&self, block: usize, offset: u32) -> Position {
        let id = self.block(block).map_or(self.document.id(), |node| node.id);
        Position::new(id, offset)
    }

    pub fn style(&self, block: usize) -> StyleRef {
        self.block(block)
            .map_or_else(StyleRef::default, |node| node.style)
    }

    pub fn text(&self, block: usize) -> &str {
        self.block(block)
            .and_then(|node| node.text())
            .map_or("", Text::as_str)
    }

    pub fn characters(&self, block: usize) -> Vec<char> {
        self.text(block).chars().collect()
    }

    pub fn length(&self, block: usize) -> u32 {
        self.block(block).map_or(0, |node| node.text_length())
    }

    pub fn is_empty(&self, block: usize) -> bool {
        self.length(block) == 0
    }

    pub fn is_before(&self, first: Position, second: Position) -> bool {
        self.document.compare_positions(first, second) == Some(Ordering::Less)
    }

    pub fn in_order(&self, one: Position, other: Position) -> (Position, Position) {
        if self.is_before(other, one) {
            (other, one)
        } else {
            (one, other)
        }
    }

    fn block(&self, block: usize) -> Option<&Arc<Node>> {
        self.document.block_at(block.min(self.last))
    }
}
