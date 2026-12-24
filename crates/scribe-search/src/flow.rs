use scribe_core::{Content, Document, Id, Node, Position, Text};
use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Clone, Debug, Default)]
pub struct Flow {
    blocks: Vec<Arc<Node>>,
    places: HashMap<Id, usize>,
}

impl Flow {
    pub fn of(document: &Document) -> Self {
        let mut blocks = Vec::new();
        let mut waiting: Vec<Id> = document.roots().iter().rev().copied().collect();
        while let Some(node) = waiting.pop().and_then(|id| document.node(id)) {
            match &node.content {
                Content::Children(children) => waiting.extend(children.iter().rev()),
                Content::Text(_) | Content::Leaf => blocks.push(Arc::clone(node)),
            }
        }
        Self::from_blocks(blocks)
    }

    pub fn from_blocks(blocks: Vec<Arc<Node>>) -> Self {
        let places = blocks
            .iter()
            .enumerate()
            .map(|(index, block)| (block.id, index))
            .collect();
        Self { blocks, places }
    }

    pub fn blocks(&self) -> &[Arc<Node>] {
        &self.blocks
    }

    pub fn len(&self) -> usize {
        self.blocks.len()
    }

    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }

    pub fn index_of(&self, block: Id) -> Option<usize> {
        self.places.get(&block).copied()
    }

    pub fn block(&self, index: usize) -> Option<&Arc<Node>> {
        self.blocks.get(index)
    }

    pub fn text(&self, index: usize) -> &str {
        self.block(index)
            .and_then(|block| block.text())
            .map_or("", Text::as_str)
    }

    pub fn compare(&self, first: &Position, second: &Position) -> Ordering {
        let place = |position: &Position| (self.index_of(position.node), position.offset);
        place(first).cmp(&place(second))
    }
}
