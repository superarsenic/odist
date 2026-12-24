use super::builder::Builder;
use super::callout::{callout_ended_by, leave_callout};
use crate::{
    Document, ListItem, NodeKind, Selection, StyleRef, Transaction, UndoGrouping, attribute,
};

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
    let mut builder = Builder::new(document, selection);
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
    let empty_paragraph = document
        .node(selection.caret.node)
        .filter(|_| selection.is_empty() && document.holds_selection(selection))
        .filter(|node| node.kind == NodeKind::Paragraph && node.text_length() == 0);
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
