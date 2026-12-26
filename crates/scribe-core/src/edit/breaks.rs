use super::builder::Builder;
use crate::{
    Document, Id, Node, NodeKind, ParagraphBreak, Selection, StyleRef, Transaction, UndoGrouping,
    attribute,
};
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

pub fn can_insert_break(document: &Document, selection: Selection) -> bool {
    let block = selection.caret.node;
    let Some(node) = document
        .node(block)
        .filter(|_| document.holds_selection(selection))
    else {
        return false;
    };
    let is_first = |id: Id| document.first_block().is_some_and(|first| first.id == id);
    match frame_around(document, block) {
        Some(frame) => !document
            .first_block()
            .is_some_and(|first| document.is_within(first.id, frame.id)),
        None => node.parent.is_none() && (node.kind == NodeKind::Paragraph || !is_first(node.id)),
    }
}

pub fn insert_break(
    document: &Document,
    selection: Selection,
    kind: ParagraphBreak,
    is_followed_by_body: &dyn Fn(StyleRef) -> bool,
) -> Transaction {
    let mut builder = Builder::new(document, selection);
    if !can_insert_break(document, selection) {
        return builder.finish_keeping_selection();
    }
    let caret = selection.caret;
    let is_paragraph = |id: Id| {
        document
            .node(id)
            .is_some_and(|node| node.kind == NodeKind::Paragraph && node.parent.is_none())
    };
    let starts_a_later_paragraph = selection.is_empty()
        && caret.offset.0 == 0
        && document.previous_block(caret.node).is_some();
    if !is_paragraph(caret.node) || starts_a_later_paragraph {
        let wanted = Some(kind).filter(|kind| break_before(document, caret.node) != Some(*kind));
        set_break(&mut builder, caret.node, wanted);
        return builder.finish_keeping_selection();
    }
    let (first, _) = document.ordered(selection);
    if !is_paragraph(first.node) {
        return builder.finish_keeping_selection();
    }
    let start = builder.delete_selected();
    let after = builder.split(start, is_followed_by_body);
    set_break(&mut builder, after.node, Some(kind));
    builder.finish(UndoGrouping::Separate, after)
}

pub fn remove_breaks(document: &Document, selection: Selection) -> Transaction {
    let mut builder = Builder::new(document, selection);
    if document.holds_selection(selection) {
        let (start, end) = document.ordered(selection);
        let mut blocks = vec![start.node];
        if start.node != end.node {
            let later = document.blocks_after(start.node).map(|node| node.id);
            blocks.extend(later.take_while(|id| *id != end.node));
            blocks.push(end.node);
        }
        for block in blocks {
            set_break(&mut builder, block, None);
        }
    }
    builder.finish_keeping_selection()
}
