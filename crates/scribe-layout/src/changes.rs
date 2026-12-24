use scribe_core::{Id, Operation, Transaction};
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Changes(pub(crate) Extent);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Extent {
    Known {
        nodes: BTreeSet<Id>,
        parents: BTreeSet<Option<Id>>,
        operations: Vec<Operation>,
    },
    Unknown,
}

impl Changes {
    pub fn none() -> Self {
        Self(Extent::Known {
            nodes: BTreeSet::new(),
            parents: BTreeSet::new(),
            operations: Vec::new(),
        })
    }

    pub fn unknown() -> Self {
        Self(Extent::Unknown)
    }

    pub fn of(transaction: &Transaction) -> Self {
        let mut nodes = BTreeSet::new();
        let mut parents = BTreeSet::new();
        for operation in &transaction.operations {
            match operation {
                Operation::InsertText { node, .. }
                | Operation::DeleteText { node, .. }
                | Operation::FormatText { node, .. }
                | Operation::SetStyle { node, .. }
                | Operation::SetAttribute { node, .. }
                | Operation::SetNodeAnnotations { node, .. } => {
                    nodes.insert(*node);
                }
                Operation::InsertNode { node, .. } | Operation::RemoveNode { node, .. } => {
                    nodes.insert(node.id);
                    parents.insert(node.parent);
                }
                Operation::MoveNode {
                    node,
                    from_parent,
                    to_parent,
                    ..
                } => {
                    nodes.insert(*node);
                    parents.extend([*from_parent, *to_parent]);
                }
                Operation::SetDetail { .. }
                | Operation::InsertAnnotation(_)
                | Operation::RemoveAnnotation(_)
                | Operation::ChangeAnnotation { .. } => {}
            }
        }
        Self(Extent::Known {
            nodes,
            parents,
            operations: transaction.operations.clone(),
        })
    }

    #[must_use]
    pub fn joined(self, other: Self) -> Self {
        match (self.0, other.0) {
            (
                Extent::Known {
                    mut nodes,
                    mut parents,
                    mut operations,
                },
                Extent::Known {
                    nodes: more_nodes,
                    parents: more_parents,
                    operations: more_operations,
                },
            ) => {
                nodes.extend(more_nodes);
                parents.extend(more_parents);
                operations.extend(more_operations);
                Self(Extent::Known {
                    nodes,
                    parents,
                    operations,
                })
            }
            _ => Self::unknown(),
        }
    }
}

impl FromIterator<Changes> for Changes {
    fn from_iter<T: IntoIterator<Item = Changes>>(changes: T) -> Self {
        changes.into_iter().fold(Self::none(), Self::joined)
    }
}
