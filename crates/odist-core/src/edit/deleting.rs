use super::breaks::{break_before, set_break, starts_with_a_break};
use super::builder::{Builder, may_join, plain_style};
use super::callout::{callout_started_by, continues_from_callout, unwrap_callout};
use crate::{
    CharOffset, Document, Id, Node, NodeKind, Position, Selection, Transaction, UndoGrouping,
    attribute,
};

pub fn delete_selection(document: &Document, selection: Selection) -> Transaction {
    let mut builder = Builder::tracking(document, selection);
    if !document.holds_selection(selection) {
        return builder.finish_keeping_selection();
    }
    let caret = builder.delete_selected();
    builder.finish(UndoGrouping::Separate, caret)
}

pub fn delete_backward(
    document: &Document,
    selection: Selection,
    grapheme_length: u32,
) -> Transaction {
    let caret = selection.caret;
    let node = match document.node(caret.node) {
        Some(node) if selection.is_empty() && document.holds_position(caret) => node,
        _ => return delete_selection(document, selection),
    };
    let mut builder = Builder::tracking(document, selection);
    if caret.offset.0 > 0 {
        let start = Position::new(node.id, caret.offset.0.saturating_sub(grapheme_length));
        builder.delete_range(start, caret);
        return builder.finish(UndoGrouping::Backspace, start);
    }
    let previous = document.previous_block(node.id);
    if previous.is_some() && starts_with_a_break(document, node.id) {
        set_break(&mut builder, node.id, None);
    } else if matches!(node.kind, NodeKind::HorizontalLine | NodeKind::Contents) {
        return remove_block(builder, node.id);
    } else if node.list().is_some() {
        builder.set_attribute(node.id, attribute::LIST, None);
    } else if node.style != plain_style(document, node) {
        builder.set_style(node.id, plain_style(document, node));
    } else if let Some(callout) = callout_started_by(document, node) {
        unwrap_callout(&mut builder, callout);
    } else if node.kind == NodeKind::Image {
        return remove_block(builder, node.id);
    } else if let Some(previous) = previous {
        return join_with_previous(document, builder, previous, node);
    }
    builder.finish_keeping_selection()
}

pub fn delete_forward(
    document: &Document,
    selection: Selection,
    grapheme_length: u32,
) -> Transaction {
    let caret = selection.caret;
    let node = match document.node(caret.node) {
        Some(node) if selection.is_empty() && document.holds_position(caret) => node,
        _ => return delete_selection(document, selection),
    };
    let mut builder = Builder::tracking(document, selection);
    let length = node.text_length();
    if caret.offset.0 < length {
        let end = caret.offset.0.saturating_add(grapheme_length).min(length);
        let kept = builder.erase(node.id, caret.offset, CharOffset(end));
        let caret = Position::new(node.id, caret.offset.0 + kept);
        return builder.finish(UndoGrouping::ForwardDelete, caret);
    }
    if node.kind.has_no_content() {
        return remove_block(builder, node.id);
    }
    if let Some(next) = document.next_block(node.id) {
        if starts_with_a_break(document, next.id) {
            set_break(&mut builder, next.id, None);
        } else if next.kind.has_no_content() && next.parent == node.parent {
            builder.erase_block(next.id);
        } else if may_join(node, next) {
            let joined = builder.erase_break_before(next.id);
            let is_kept = builder.node(next.id).is_some();
            if joined.is_some() && is_kept {
                return builder.finish(UndoGrouping::Separate, Position::new(next.id, 0));
            }
        } else if continues_from_callout(document, node, next) {
            builder.merge(node.id, next);
        }
    }
    builder.finish(UndoGrouping::Separate, caret)
}

fn join_with_previous(
    document: &Document,
    mut builder: Builder,
    previous: &Node,
    node: &Node,
) -> Transaction {
    if previous.kind.has_no_content() && previous.parent == node.parent {
        builder.erase_block(previous.id);
        return builder.finish_keeping_selection();
    }
    if may_join(previous, node)
        && let Some(caret) = builder.erase_break_before(node.id)
    {
        return builder.finish(UndoGrouping::Separate, caret);
    }
    if may_join(previous, node) || continues_from_callout(document, previous, node) {
        let caret = builder.merge(previous.id, node);
        return builder.finish(UndoGrouping::Separate, caret);
    }
    if !is_removable_after(document, previous, node) {
        return builder.finish_keeping_selection();
    }
    builder.remove_node(node.id);
    let caret = Position::new(previous.id, previous.text_length());
    builder.finish(UndoGrouping::Separate, caret)
}

fn is_removable_after(document: &Document, previous: &Node, node: &Node) -> bool {
    let shares_the_holder = node
        .parent
        .is_none_or(|parent| document.is_within(previous.id, parent));
    let has_a_sibling_beside = previous.parent == node.parent
        || document
            .next_block(node.id)
            .is_some_and(|next| next.parent == node.parent);
    node.text_length() == 0 && shares_the_holder && has_a_sibling_beside
}

fn remove_block(mut builder: Builder, block: Id) -> Transaction {
    if builder.erases_by_marking(block) {
        builder.erase_block(block);
        let next = builder.document().next_block(block);
        let landing = next.map_or(block, |next| next.id);
        return builder.finish(UndoGrouping::Separate, Position::new(landing, 0));
    }
    let is_tracked = builder.writer.is_some();
    let kept = break_before(builder.document(), block);
    let previous = builder.document().previous_block(block).map(|node| node.id);
    builder.clear(block);
    let document = builder.document();
    let replacement = match previous {
        Some(previous) => document.next_block(previous),
        None => document.first_block(),
    };
    let Some(replacement) = replacement.map(|node| node.id) else {
        return builder.finish_keeping_selection();
    };
    if is_tracked {
        builder.mark_break_as_new(replacement, Position::new(replacement, 0));
    }
    if kept.is_some() {
        set_break(&mut builder, replacement, kept);
    }
    builder.finish(UndoGrouping::Separate, Position::new(replacement, 0))
}
