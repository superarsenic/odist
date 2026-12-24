use scribe_core::{Id, Operation, Transaction};

pub fn touched_blocks(transaction: &Transaction) -> Option<Vec<Id>> {
    let mut touched = Vec::new();
    for operation in &transaction.operations {
        match operation {
            Operation::InsertText { node, .. } | Operation::DeleteText { node, .. } => {
                if !touched.contains(node) {
                    touched.push(*node);
                }
            }
            Operation::InsertNode { .. }
            | Operation::RemoveNode { .. }
            | Operation::MoveNode { .. } => return None,
            _ => {}
        }
    }
    Some(touched)
}
