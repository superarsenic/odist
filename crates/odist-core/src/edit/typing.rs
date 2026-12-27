use super::builder::Builder;
use super::paragraphs::is_followed_by_body;
use super::revisions::revision_typed_into;
use crate::{
    AnnotationSet, CharOffset, Content, Document, Id, LINE_BREAK, Marks, Node, OBJECT_CHARACTER,
    Position, Selection, Text, Transaction, UndoGrouping,
};

pub fn insert_text(document: &Document, selection: Selection, text: &str) -> Transaction {
    let marks = typing_marks(document, selection);
    insert_marked_text(document, selection, text, &marks)
}

pub fn insert_line_break(document: &Document, selection: Selection, marks: &Marks) -> Transaction {
    insert_marked_text(document, selection, &LINE_BREAK.to_string(), marks)
}

pub fn insert_marked_text(
    document: &Document,
    selection: Selection,
    text: &str,
    marks: &Marks,
) -> Transaction {
    let mut builder = Builder::tracking(document, selection);
    if !document.holds_selection(selection) {
        return builder.finish_keeping_selection();
    }
    let written = without_objects(text);
    let marks = marks.without_object();
    let mut caret = builder.replace_selected();
    if !written.is_empty() {
        caret = builder.beside_a_leaf(caret);
    }
    let mut lines = written
        .split('\n')
        .map(|line| Text::marked(line, marks.clone()));
    let first = lines.next().unwrap_or_default();
    let following: Vec<Text> = lines.collect();
    let is_one_line = following.is_empty();
    caret = write_line(&mut builder, caret, first);
    if let Some((last, between)) = following.split_last() {
        let previous = caret.node;
        caret = builder.split(caret, &is_followed_by_body);
        insert_between(&mut builder, previous, caret.node, between);
        caret = write_line(&mut builder, caret, last.clone());
    }
    let grouping = if selection.is_empty() && is_one_line {
        UndoGrouping::Typing
    } else {
        UndoGrouping::Separate
    };
    builder.finish(grouping, caret)
}

fn write_line(builder: &mut Builder, caret: Position, line: Text) -> Position {
    let end = Position::new(caret.node, caret.offset.0 + line.len().0);
    builder.write_text(caret, line);
    end
}

fn insert_between(builder: &mut Builder, previous: Id, next: Id, lines: &[Text]) {
    let Some(model) = builder.node(next) else {
        return;
    };
    let nodes = lines
        .iter()
        .map(|line| Node {
            id: Id::generate(),
            content: Content::Text(line.clone()),
            ..Node::clone(&model)
        })
        .collect();
    let beside = Position::new(next, 0);
    builder.write_nodes(Some(previous), beside, nodes);
}

pub(super) fn without_objects(text: &str) -> String {
    text.replace(OBJECT_CHARACTER, "")
}

pub fn typing_marks(document: &Document, selection: Selection) -> Marks {
    let (start, end) = document.ordered(selection);
    let Some(text) = document.node(start.node).and_then(|node| node.text()) else {
        return Marks::default();
    };
    let source = if selection.is_empty() && start.offset.0 > 0 {
        start.offset.0 - 1
    } else {
        start.offset.0.min(text.len().0.saturating_sub(1))
    };
    let Some(marks) = text.marks_at(CharOffset(source)) else {
        return Marks::default();
    };
    let mut marks = if start.node == end.node {
        with_content_around(&marks.without_object(), text, start.offset, end.offset)
    } else {
        marks.look_only()
    };
    if let Some(mark) = revision_typed_into(document, start, end) {
        marks.annotations = marks.annotations.with(mark);
    }
    marks
}

pub(super) fn with_content_around(
    marks: &Marks,
    text: &Text,
    from: CharOffset,
    to: CharOffset,
) -> Marks {
    let before = from
        .0
        .checked_sub(1)
        .and_then(|offset| text.marks_at(CharOffset(offset)));
    let (link, annotations) = match (before, text.marks_at(to)) {
        (Some(before), Some(after)) => (
            before.link.clone().filter(|_| before.link == after.link),
            before.annotations.ranges_shared_with(&after.annotations),
        ),
        _ => (None, AnnotationSet::default()),
    };
    Marks {
        link,
        annotations,
        ..marks.clone()
    }
}
