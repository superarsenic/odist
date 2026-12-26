use super::builder::{Builder, empty_paragraph};
use crate::{
    BlockPicture, CharOffset, Content, Document, Id, Marks, Node, NodeKind, OBJECT_CHARACTER,
    Position, Selection, StyleRef, Text, TextPicture, Transaction, UndoGrouping, attribute,
};
use serde_json::Value;
use std::sync::Arc;

pub fn picture_at(document: &Document, selection: Selection) -> Option<Id> {
    let node = document.node(selection.caret.node)?;
    (selection.is_empty() && node.kind == NodeKind::Image).then_some(node.id)
}

pub fn insert_pictures(
    document: &Document,
    selection: Selection,
    pictures: &[BlockPicture],
    is_followed_by_body: &dyn Fn(StyleRef) -> bool,
) -> Transaction {
    let mut builder = Builder::new(document, selection);
    let can_insert = !pictures.is_empty() && pictures.iter().all(BlockPicture::is_valid);
    if !can_insert || !document.holds_selection(selection) {
        return builder.finish_keeping_selection();
    }
    let caret = builder.delete_selected();
    let nodes = pictures.iter().map(BlockPicture::to_node).collect();
    let caret = place_on_own_lines(&mut builder, caret, nodes, is_followed_by_body);
    builder.finish(UndoGrouping::Separate, caret)
}

fn place_on_own_lines(
    builder: &mut Builder,
    caret: Position,
    mut pictures: Vec<Node>,
    is_followed_by_body: &dyn Fn(StyleRef) -> bool,
) -> Position {
    let Some(target) = builder.node(caret.node) else {
        return caret;
    };
    let is_leaf = matches!(target.content, Content::Leaf);
    let is_at_end = caret.offset.0 > 0 && caret.offset.0 == target.text_length();
    let columns = target.attributes.get(attribute::COLUMNS).cloned();
    for picture in &mut pictures {
        picture.parent = target.parent;
        picture.attributes = picture.attributes.with(attribute::COLUMNS, columns.clone());
    }
    if is_leaf || is_at_end {
        let last = pictures.last().map_or(target.id, |picture| picture.id);
        builder.insert_nodes(Some(target.id), pictures);
        return paragraph_after(builder, last, target.parent, columns);
    }
    let following = if caret.offset.0 > 0 {
        builder.split(caret, is_followed_by_body)
    } else {
        caret
    };
    let carried = builder
        .node(following.node)
        .and_then(|node| node.attributes.get(attribute::BREAK).cloned());
    if let (Some(first), Some(carried)) = (pictures.first_mut(), carried) {
        builder.set_attribute(following.node, attribute::BREAK, None);
        first.attributes = first.attributes.with(attribute::BREAK, Some(carried));
    }
    let place = builder.document().place_of(following.node);
    builder.insert_nodes(place.and_then(|place| place.after), pictures);
    following
}

fn paragraph_after(
    builder: &mut Builder,
    last: Id,
    parent: Option<Id>,
    columns: Option<Value>,
) -> Position {
    let next = sibling_after(builder.document(), last);
    if let Some(next) = next.filter(|node| node.kind == NodeKind::Paragraph) {
        return Position::new(next.id, 0);
    }
    let paragraph = empty_paragraph(parent);
    let paragraph = Node {
        attributes: paragraph.attributes.with(attribute::COLUMNS, columns),
        ..paragraph
    };
    let start = Position::new(paragraph.id, 0);
    builder.insert_nodes(Some(last), vec![paragraph]);
    start
}

fn sibling_after(document: &Document, id: Id) -> Option<&Arc<Node>> {
    let siblings = document.siblings(document.node(id)?.parent);
    let index = siblings.iter().position(|sibling| *sibling == id)?;
    document.node(*siblings.get(index + 1)?)
}

pub fn set_picture(
    document: &Document,
    selection: Selection,
    id: Id,
    picture: &BlockPicture,
) -> Transaction {
    let mut builder = Builder::new(document, selection);
    let is_picture = |node: &Arc<Node>| node.kind == NodeKind::Image;
    if picture.is_valid() && document.node(id).is_some_and(is_picture) {
        for (name, value) in picture.fields() {
            builder.set_attribute(id, name, value);
        }
    }
    builder.finish_keeping_selection()
}

pub fn add_picture_caption(document: &Document, selection: Selection) -> Transaction {
    let mut builder = Builder::new(document, selection);
    let picture = picture_at(document, selection).and_then(|id| document.node(id));
    let Some(picture) = picture else {
        return builder.finish_keeping_selection();
    };
    let below = sibling_after(document, picture.id);
    if let Some(caption) = below.filter(|node| node.style == StyleRef::Caption) {
        let end = Position::new(caption.id, caption.text_length());
        return builder.finish(UndoGrouping::Separate, end);
    }
    let caption = placed_like(picture, Text::default()).styled(StyleRef::Caption);
    let start = Position::new(caption.id, 0);
    builder.insert_nodes(Some(picture.id), vec![caption]);
    builder.finish(UndoGrouping::Separate, start)
}

fn placed_like(picture: &Node, text: Text) -> Node {
    let paragraph = Node::paragraph(text).inside(picture.parent);
    let kept = [attribute::ALIGNMENT, attribute::COLUMNS];
    let attributes = kept.into_iter().fold(paragraph.attributes, |own, name| {
        own.with(name, picture.attributes.get(name).cloned())
    });
    Node {
        attributes,
        ..paragraph
    }
}

pub fn picture_in_text_at(document: &Document, selection: Selection) -> Option<Position> {
    let (start, end) = document.ordered(selection);
    if start.node != end.node || end.offset.0.checked_sub(start.offset.0)? > 1 {
        return None;
    }
    let node = document.node(start.node)?;
    let shows_picture = |offset: &u32| node.picture_in_text(CharOffset(*offset)).is_some();
    let before = start.offset.0.checked_sub(1);
    let before = before.filter(|_| selection.is_empty());
    let mut offsets = [Some(start.offset.0), before].into_iter().flatten();
    offsets
        .find(shows_picture)
        .map(|offset| Position::new(node.id, offset))
}

pub fn insert_pictures_in_text(
    document: &Document,
    selection: Selection,
    pictures: &[TextPicture],
    marks: &Marks,
) -> Transaction {
    let mut builder = Builder::new(document, selection);
    let can_insert = !pictures.is_empty() && pictures.iter().all(TextPicture::is_valid);
    if !can_insert || !document.holds_selection(selection) {
        return builder.finish_keeping_selection();
    }
    let start = builder.delete_selected();
    let mut caret = builder.beside_a_leaf(start);
    for picture in pictures {
        builder.insert_text(caret, picture_text(picture, marks));
        caret.offset.0 += 1;
    }
    builder.finish(UndoGrouping::Separate, caret)
}

fn picture_text(picture: &TextPicture, marks: &Marks) -> Text {
    let marks = Marks {
        object: Some(Arc::new(picture.to_object())),
        ..marks.clone()
    };
    Text::marked(&OBJECT_CHARACTER.to_string(), marks)
}

pub fn set_picture_in_text(
    document: &Document,
    selection: Selection,
    place: Position,
    picture: &TextPicture,
) -> Transaction {
    let mut builder = Builder::new(document, selection);
    let node = document.node(place.node);
    let stands_there = node.is_some_and(|node| node.picture_in_text(place.offset).is_some());
    if stands_there && picture.is_valid() {
        let end = CharOffset(place.offset.0 + 1);
        builder.change_marks(place.node, place.offset, end, |marks| Marks {
            object: marks
                .object
                .as_ref()
                .map(|object| Arc::new(picture.changing(object))),
            ..marks.clone()
        });
    }
    builder.finish_keeping_selection()
}

pub fn move_picture_into_text(document: &Document, selection: Selection) -> Transaction {
    let mut builder = Builder::new(document, selection);
    let node = picture_at(document, selection).and_then(|id| document.node(id));
    let Some((node, picture)) = node.and_then(|node| Some((node, BlockPicture::of(node)?))) else {
        return builder.finish_keeping_selection();
    };
    let marks = Marks {
        annotations: node.annotations.clone(),
        ..Marks::default()
    };
    let text = picture_text(&TextPicture::new(picture.picture), &marks);
    let own_break = node.attributes.get(attribute::BREAK).cloned();
    let previous = document.place_of(node.id).and_then(|place| place.after);
    let previous = previous.and_then(|id| document.node(id));
    let previous = previous.filter(|node| own_break.is_none() && node.text_length() > 0);
    if let Some(previous) = previous {
        let end = Position::new(previous.id, previous.text_length());
        builder.insert_text(end, text);
        builder.remove_node(node.id);
        let behind = Position::new(end.node, end.offset.0 + 1);
        return builder.finish(UndoGrouping::Separate, behind);
    }
    let paragraph = placed_like(node, text);
    let behind = Position::new(paragraph.id, 1);
    builder.insert_nodes(Some(node.id), vec![paragraph]);
    builder.remove_node(node.id);
    builder.set_attribute(behind.node, attribute::BREAK, own_break);
    builder.finish(UndoGrouping::Separate, behind)
}

pub fn move_picture_onto_own_line(
    document: &Document,
    selection: Selection,
    is_followed_by_body: &dyn Fn(StyleRef) -> bool,
) -> Transaction {
    let mut builder = Builder::new(document, selection);
    let found = picture_in_text_at(document, selection).and_then(|place| {
        let node = document.node(place.node)?;
        let picture = node.picture_in_text(place.offset)?;
        Some((place, picture, node.text()?.marks_at(place.offset)?.clone()))
    });
    let Some((place, picture, marks)) = found else {
        return builder.finish_keeping_selection();
    };
    let end = CharOffset(place.offset.0 + 1);
    builder.cut(place.node, place.offset, end);
    let node = BlockPicture::new(picture.picture).to_node();
    let id = node.id;
    let caret = place_on_own_lines(&mut builder, place, vec![node], is_followed_by_body);
    builder.add_annotations(id, &marks.annotations);
    builder.finish(UndoGrouping::Separate, caret)
}
