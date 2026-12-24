use super::builder::Builder;
use crate::{Document, Id, Node, NodeKind, ParagraphBreak, attribute};
use std::sync::Arc;

pub(super) fn frame_around(document: &Document, block: Id) -> Option<&Arc<Node>> {
    document
        .ancestors(block)
        .filter(|node| matches!(node.kind, NodeKind::Table | NodeKind::Callout))
        .last()
}

fn holder_of_break(document: &Document, block: Id) -> Option<&Arc<Node>> {
    frame_around(document, block)
        .or_else(|| document.node(block).filter(|node| node.parent.is_none()))
}

pub(super) fn break_before(document: &Document, block: Id) -> Option<ParagraphBreak> {
    holder_of_break(document, block)?.own_break()
}

pub(super) fn starts_with_a_break(document: &Document, block: Id) -> bool {
    let starts_item = frame_around(document, block).is_none_or(|frame| {
        document
            .first_block_within(frame.id)
            .is_some_and(|first| first.id == block)
    });
    starts_item && break_before(document, block).is_some()
}

pub(super) fn set_break(builder: &mut Builder, block: Id, kind: Option<ParagraphBreak>) {
    let holder = holder_of_break(builder.document(), block).map(|node| node.id);
    if let Some(holder) = holder {
        let value = kind.map(|kind| kind.name().into());
        builder.set_attribute(holder, attribute::BREAK, value);
    }
}
