use crate::{Document, Id, Node};
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Debug, Default)]
pub(crate) struct BlockOrder {
    blocks: Vec<Id>,
    indexes: HashMap<Id, usize>,
}

impl BlockOrder {
    fn of(document: &Document) -> Self {
        let blocks: Vec<Id> = document.blocks().map(|node| node.id).collect();
        let indexes = blocks
            .iter()
            .enumerate()
            .map(|(index, id)| (*id, index))
            .collect();
        Self { blocks, indexes }
    }

    pub(crate) fn index_of(&self, id: Id) -> Option<usize> {
        self.indexes.get(&id).copied()
    }
}

impl Document {
    pub fn block_count(&self) -> usize {
        self.block_order().blocks.len()
    }

    pub fn block_at(&self, index: usize) -> Option<&Arc<Node>> {
        self.node(*self.block_order().blocks.get(index)?)
    }

    pub fn block_index(&self, id: Id) -> Option<usize> {
        self.block_order().index_of(id)
    }

    fn block_order(&self) -> &BlockOrder {
        self.order.get_or_init(|| BlockOrder::of(self))
    }
}
