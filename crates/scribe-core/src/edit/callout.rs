use super::builder::Builder;
use crate::{Document, Id, Node, NodeKind, Place, attribute};
use std::sync::Arc;

fn callout_holding<'a>(document: &'a Document, node: &Node) -> Option<&'a Arc<Node>> {
    document
        .node(node.parent?)
        .filter(|holder| holder.kind == NodeKind::Callout)
}

pub(super) fn callout_started_by(document: &Document, node: &Node) -> Option<Id> {
    callout_holding(document, node)
        .filter(|callout| callout.children().first() == Some(&node.id))
        .map(|callout| callout.id)
}

pub(super) fn callout_ended_by(document: &Document, node: &Node) -> Option<Id> {
    callout_holding(document, node)
        .filter(|callout| callout.children().last() == Some(&node.id))
        .map(|callout| callout.id)
}

pub(super) fn continues_from_callout(document: &Document, previous: &Node, next: &Node) -> bool {
    let are_paragraphs = [previous, next]
        .into_iter()
        .all(|node| node.kind == NodeKind::Paragraph);
    let mut parent = previous.parent;
    while let Some(holder) = parent
        .filter(|_| parent != next.parent)
        .and_then(|id| document.node(id))
        .filter(|holder| holder.kind == NodeKind::Callout)
    {
        parent = holder.parent;
    }
    are_paragraphs && parent == next.parent
}

pub(super) fn unwrap_callout(builder: &mut Builder, id: Id) {
    let Some(callout) = builder.node(id) else {
        return;
    };
    let is_in_the_flow = callout.parent.is_none();
    let carried = |name| callout.attributes.get(name).filter(|_| is_in_the_flow);
    let mut after = id;
    for (index, child) in callout.children().iter().copied().enumerate() {
        let place = Place {
            parent: callout.parent,
            after: Some(after),
        };
        builder.move_node(child, place);
        if carries_layout(builder.document(), child) {
            let columns = carried(attribute::COLUMNS).cloned();
            let own_break = carried(attribute::BREAK).filter(|_| index == 0).cloned();
            builder.set_attribute(child, attribute::COLUMNS, columns);
            builder.set_attribute(child, attribute::BREAK, own_break);
        }
        let blocks: Vec<Id> = builder
            .document()
            .blocks_within(child)
            .map(|node| node.id)
            .collect();
        for block in blocks {
            builder.add_annotations(block, &callout.annotations);
        }
        after = child;
    }
    builder.remove_node(id);
}

pub(super) fn leave_callout(builder: &mut Builder, callout: Id, block: Id) {
    let Some(callout) = builder.node(callout) else {
        return;
    };
    if callout.children() == [block] {
        unwrap_callout(builder, callout.id);
        return;
    }
    let place = Place {
        parent: callout.parent,
        after: Some(callout.id),
    };
    builder.move_node(block, place);
    let columns = callout
        .attributes
        .get(attribute::COLUMNS)
        .filter(|_| callout.parent.is_none())
        .cloned();
    builder.set_attribute(block, attribute::COLUMNS, columns);
}

fn carries_layout(document: &Document, id: Id) -> bool {
    document
        .node(id)
        .is_some_and(|node| !(node.is_unknown() && node.is_container()))
}
