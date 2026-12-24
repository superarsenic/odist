use scribe_core::{Id, Operation, Transaction};
use std::collections::HashSet;

#[derive(Debug, Default)]
pub struct Touched {
    pub nodes: HashSet<Id>,
    pub moves_blocks: bool,
}

impl Touched {
    pub fn by(transaction: &Transaction) -> Self {
        let mut touched = Self::default();
        for operation in &transaction.operations {
            match operation {
                Operation::InsertText { node, .. } | Operation::DeleteText { node, .. } => {
                    touched.nodes.insert(*node);
                }
                Operation::InsertNode { node, .. } | Operation::RemoveNode { node, .. } => {
                    touched.nodes.insert(node.id);
                }
                Operation::MoveNode { .. } => touched.moves_blocks = true,
                _ => {}
            }
        }
        touched
    }
}
