use super::builder::Builder;
use super::removal::is_block_group;
use super::typing::{with_content_around, without_objects};
use crate::{
    Bias, CharOffset, Document, Id, Marks, Node, NodeKind, Place, Position, Selection, Text,
    Transaction, UndoGrouping, attribute,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextReplacement {
    pub node: Id,
    pub from: CharOffset,
    pub to: CharOffset,
    pub text: String,
}

pub fn remove_blocks(
    document: &Document,
    selection: Selection,
    first: Id,
    last: Id,
) -> Transaction {
    let mut builder = Builder::tracking(document, selection);
    let blocks: Vec<Id> = document
        .blocks_between(first, last)
        .map(|node| node.id)
        .collect();
    let (Some(node), true) = (document.node(first), blocks.last() == Some(&last)) else {
        return builder.finish_keeping_selection();
    };
    if builder.writer.is_some() {
        return erase_whole_blocks(document, builder, &blocks);
    }
    let previous = document.previous_block(first).map(|node| node.id);
    let removes_everything = previous.is_none() && document.next_block(last).is_none();
    if removes_everything && node.parent.is_none() {
        builder.remove_whole(blocks.get(1..).unwrap_or_default());
        builder.clear(first);
    } else if first == last && is_the_only_text_of_a_group(document, node) {
        builder.clear(first);
    } else {
        builder.remove_whole(&blocks);
        builder.ensure_trailing_paragraph();
    }
    let stays_in_the_body = document.footnote_holding(first).is_none();
    match block_after_removal(builder.document(), previous, stays_in_the_body) {
        Some(id) => builder.finish(UndoGrouping::Separate, Position::new(id, 0)),
        None => builder.finish_keeping_selection(),
    }
}

fn erase_whole_blocks(document: &Document, mut builder: Builder, blocks: &[Id]) -> Transaction {
    let next = blocks.last().and_then(|last| document.next_block(*last));
    let next = next.map(|node| node.id);
    builder.erase_blocks(blocks);
    let known = |id: &Id| builder.node(*id).is_some();
    let landing = next.filter(known);
    let landing = landing.or_else(|| blocks.iter().rev().copied().find(known));
    match landing {
        Some(id) => builder.finish(UndoGrouping::Separate, Position::new(id, 0)),
        None => builder.finish_keeping_selection(),
    }
}

fn block_after_removal(
    document: &Document,
    previous: Option<Id>,
    stays_in_the_body: bool,
) -> Option<Id> {
    let next = match previous {
        Some(previous) => document.next_block(previous),
        None => document.first_block(),
    };
    next.map(|node| node.id)
        .filter(|id| !stays_in_the_body || document.footnote_holding(*id).is_none())
        .or(previous)
}

fn is_the_only_text_of_a_group(document: &Document, node: &Node) -> bool {
    let holder = node.parent.and_then(|parent| document.node(parent));
    node.text_length() > 0
        && holder.is_some_and(|holder| is_block_group(holder) && holder.children() == [node.id])
}

pub fn insert_blocks(
    document: &Document,
    selection: Selection,
    after: Option<Id>,
    mut blocks: Vec<Node>,
) -> Transaction {
    let mut builder = Builder::tracking(document, selection);
    let Some(place) = place_for_blocks(document, selection, after) else {
        return builder.finish_keeping_selection();
    };
    let caret = blocks
        .first()
        .map_or(selection.caret, |node| Position::new(node.id, 0));
    for block in &mut blocks {
        block.parent = place.parent;
        if place.parent.is_some() {
            block.attributes = block.attributes.with(attribute::BREAK, None);
        }
    }
    builder.write_nodes(place.after, selection.caret, blocks);
    builder.finish(UndoGrouping::Separate, caret)
}

fn place_for_blocks(document: &Document, selection: Selection, after: Option<Id>) -> Option<Place> {
    let parent_of = |id: Id| document.node(id).map(|node| node.parent);
    let next = match after {
        Some(after) => document.next_block(after),
        None => document.first_block(),
    };
    let next = next.map(|node| node.id);
    [
        parent_of(selection.caret.node),
        Some(None),
        after.and_then(parent_of),
    ]
    .into_iter()
    .flatten()
    .find_map(|parent| place_between(document, after, next, parent))
}

fn place_between(
    document: &Document,
    previous: Option<Id>,
    next: Option<Id>,
    parent: Option<Id>,
) -> Option<Place> {
    let before = previous.and_then(|id| child_holding(document, id, parent));
    let behind = next.and_then(|id| child_holding(document, id, parent));
    let follows_notes = before
        .and_then(|id| document.node(id))
        .is_some_and(|node| node.kind == NodeKind::Notes);
    (before != behind && !follows_notes).then_some(Place {
        parent,
        after: before,
    })
}

fn child_holding(document: &Document, id: Id, parent: Option<Id>) -> Option<Id> {
    let path = document.path(id);
    let index = match parent {
        Some(parent) => path.iter().position(|step| *step == parent)? + 1,
        None => 0,
    };
    path.get(index).copied()
}

pub fn replace_text(
    document: &Document,
    selection: Selection,
    replacements_in_order: &[TextReplacement],
) -> Transaction {
    let mut builder = Builder::tracking(document, selection);
    for replacement in replacements_in_order.iter().rev() {
        builder.begin_other_changes();
        replace_one(&mut builder, document, replacement);
    }
    let changes = builder.finish_keeping_selection();
    let caret = changes
        .map_position(selection.caret, Bias::After)
        .unwrap_or(selection.caret);
    Transaction {
        selection_after: Some(Selection::at(caret)),
        ..changes
    }
}

fn replace_one(builder: &mut Builder, document: &Document, replacement: &TextReplacement) {
    let TextReplacement { node, from, to, .. } = *replacement;
    let Some(text) = document.node(node).and_then(|node| node.text()) else {
        return;
    };
    let is_unchanged = text
        .slice(from, to)
        .is_none_or(|covered| covered.as_str() == replacement.text);
    if is_unchanged {
        return;
    }
    let only_inserts = from == to;
    let source = CharOffset(from.0.saturating_sub(only_inserts.into()));
    let mut marks = text
        .marks_at(source)
        .map(Marks::without_object)
        .unwrap_or_default();
    if only_inserts {
        marks = with_content_around(&marks, text, from, to);
    }
    let kept = builder.erase(node, from, to);
    let offset = CharOffset(from.0 + kept);
    let inserted = Text::marked(&without_objects(&replacement.text), marks);
    builder.write_text(Position { node, offset }, inserted);
}
