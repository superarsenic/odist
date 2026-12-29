use super::builder::Builder;
use super::callout::{callout_ended_by, leave_callout};
use super::lines::{draw_typed_line, is_typed_line};
use crate::{
    Document, ListItem, Node, NodeKind, Selection, StyleRef, Transaction, UndoGrouping, attribute,
};
use std::sync::Arc;

pub fn is_followed_by_body(style: StyleRef) -> bool {
    matches!(
        style,
        StyleRef::Heading(_) | StyleRef::Title | StyleRef::Subtitle | StyleRef::Caption
    )
}

pub fn split_paragraph(
    document: &Document,
    selection: Selection,
    is_followed_by_body: &dyn Fn(StyleRef) -> bool,
) -> Transaction {
    let mut builder = Builder::tracking(document, selection);
    if !document.holds_selection(selection) {
        return builder.finish_keeping_selection();
    }
    let start = builder.delete_selected();
    let caret = builder.split(start, is_followed_by_body);
    builder.finish(UndoGrouping::Separate, caret)
}

pub fn break_paragraph(
    document: &Document,
    selection: Selection,
    is_followed_by_body: &dyn Fn(StyleRef) -> bool,
) -> Transaction {
    let typed = paragraph_at_caret(document, selection)
        .filter(|node| is_typed_line(document, node, selection.caret));
    match typed {
        Some(typed) => draw_typed_line(document, selection, typed, is_followed_by_body),
        None => end_paragraph(document, selection, is_followed_by_body),
    }
}

fn paragraph_at_caret(document: &Document, selection: Selection) -> Option<&Arc<Node>> {
    let is_a_place = selection.is_empty() && document.holds_selection(selection);
    document
        .node(selection.caret.node)
        .filter(|node| is_a_place && node.kind == NodeKind::Paragraph)
}

pub fn end_paragraph(
    document: &Document,
    selection: Selection,
    is_followed_by_body: &dyn Fn(StyleRef) -> bool,
) -> Transaction {
    let empty_paragraph =
        paragraph_at_caret(document, selection).filter(|node| node.text_length() == 0);
    let Some(node) = empty_paragraph else {
        return split_paragraph(document, selection, is_followed_by_body);
    };
    let mut builder = Builder::new(document, selection);
    if let Some(item) = node.list() {
        let outer = item.one_level_out().map(ListItem::to_attribute);
        builder.set_attribute(node.id, attribute::LIST, outer);
    } else if node.style == StyleRef::Quote {
        builder.set_style(node.id, StyleRef::Body);
    } else if let Some(callout) = callout_ended_by(document, node) {
        leave_callout(&mut builder, callout, node.id);
    } else {
        return split_paragraph(document, selection, is_followed_by_body);
    }
    builder.finish_keeping_selection()
}
