use super::builder::Builder;
use crate::{
    Content, Document, Id, Node, Operation, Origin, Position, Selection, Transaction, UndoGrouping,
};
use std::sync::Arc;

pub fn replace_document(document: &Document, wanted: &Document) -> Transaction {
    let mut builder = Builder::new(document, Selection::at(start_of(document)));
    builder.remove_children(None);
    let removed = document.annotations().cloned();
    let added = wanted.annotations().cloned();
    let mut operations: Vec<Operation> = removed
        .map(Operation::RemoveAnnotation)
        .chain(added.map(Operation::InsertAnnotation))
        .collect();
    insert_all(wanted, wanted.roots(), &mut operations);
    operations.extend(changed_details(document, wanted));
    builder.push_all(operations);
    Transaction {
        origin: Origin::Import,
        ..builder.finish(UndoGrouping::Separate, start_of(wanted))
    }
}

fn start_of(document: &Document) -> Position {
    let first = document.first_block();
    Position::new(first.map_or(Id::NIL, |first| first.id), 0)
}

fn insert_all(wanted: &Document, siblings: &[Id], operations: &mut Vec<Operation>) {
    let mut after = None;
    for node in siblings.iter().filter_map(|id| wanted.node(*id)) {
        let inserted = if node.is_container() {
            Arc::new(Node {
                content: Content::Children(Arc::default()),
                ..Node::clone(node)
            })
        } else {
            Arc::clone(node)
        };
        operations.push(Operation::InsertNode {
            after: after.replace(node.id),
            node: inserted,
        });
        insert_all(wanted, node.children(), operations);
    }
}

fn changed_details(document: &Document, wanted: &Document) -> Vec<Operation> {
    let (before, after) = (document.details(), wanted.details());
    let lost = before.iter().filter(|(name, _)| after.get(name).is_none());
    lost.chain(after.iter())
        .map(|(name, _)| (name, before.get(name), after.get(name)))
        .filter(|(_, from, to)| from != to)
        .map(|(name, from, to)| Operation::SetDetail {
            name: name.into(),
            from: from.cloned(),
            to: to.cloned(),
        })
        .collect()
}
