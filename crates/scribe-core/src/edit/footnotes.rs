use super::builder::Builder;
use super::removal::removing_with_children;
use crate::text::merged;
use crate::{
    AnnotationSet, CharOffset, Content, Document, Id, InlineObject, MarkRun, Marks, Node, NodeKind,
    OBJECT_CHARACTER, Operation, Place, Position, Selection, StyleRef, Text, Transaction,
    UndoGrouping,
};
use std::collections::HashSet;
use std::sync::Arc;

struct WantedNote {
    id: Id,
    copied_from: Option<Id>,
}

pub fn insert_footnote(document: &Document, selection: Selection, marks: &Marks) -> Transaction {
    let mut builder = Builder::new(document, selection);
    let (_, end) = document.ordered(selection);
    if !document.holds_selection(selection) || document.footnote_holding(end.node).is_some() {
        return builder.finish_keeping_selection();
    }
    let place = builder.beside_a_leaf(end);
    let note = Id::generate();
    let marks = Marks {
        object: Some(Arc::new(InlineObject::footnote_mark(note))),
        ..marks.clone()
    };
    let mark = Text::marked(&OBJECT_CHARACTER.to_string(), marks);
    builder.insert_text(place, mark);
    settle_footnotes(&mut builder);
    let first = builder.document().first_block_within(note);
    match first.map(|node| Position::new(node.id, 0)) {
        Some(caret) => builder.finish(UndoGrouping::Separate, caret),
        None => builder.finish_keeping_selection(),
    }
}

pub(super) fn changes_footnotes(document: &Document, operation: &Operation) -> bool {
    match operation {
        Operation::InsertText { text, .. } | Operation::DeleteText { text, .. } => {
            has_mark(text.runs())
        }
        Operation::FormatText { from, to, .. } => {
            (has_mark(from) || has_mark(to)) && marked_places(from) != marked_places(to)
        }
        Operation::InsertNode { node, .. } | Operation::RemoveNode { node, .. } => {
            is_note_or_marked(node)
        }
        Operation::MoveNode { node, .. } => {
            let moved = document.node(*node).into_iter();
            moved
                .chain(document.blocks_within(*node))
                .any(|node| is_note_or_marked(node))
        }
        _ => false,
    }
}

fn has_mark(runs: &[MarkRun]) -> bool {
    runs.iter().any(|run| run.footnote().is_some())
}

fn is_note_or_marked(node: &Node) -> bool {
    matches!(node.kind, NodeKind::Notes | NodeKind::Footnote)
        || node.text().is_some_and(|text| has_mark(text.runs()))
}

fn marked_places(runs: &[MarkRun]) -> Vec<Option<Id>> {
    runs.iter()
        .flat_map(|run| std::iter::repeat_n(run.footnote(), run.length as usize))
        .collect()
}

pub(super) fn settle_footnotes(builder: &mut Builder) {
    remove_marks_in_notes(builder);
    let wanted = separate_marks(builder);
    remove_unmarked_notes(builder, &wanted);
    if !wanted.is_empty() {
        place_notes(builder, &wanted);
    }
}

fn remove_marks_in_notes(builder: &mut Builder) {
    let Some(notes) = builder.document().notes().map(|node| node.id) else {
        return;
    };
    let mut marks: Vec<Position> = builder
        .document()
        .blocks_within(notes)
        .flat_map(|node| Arc::as_ref(node).footnote_marks())
        .map(|(_, place)| place)
        .collect();
    while let Some(place) = marks.pop() {
        builder.cut(place.node, place.offset, CharOffset(place.offset.0 + 1));
    }
}

fn separate_marks(builder: &mut Builder) -> Vec<WantedNote> {
    let mut seen = HashSet::new();
    let mut wanted = Vec::new();
    for (note, place) in builder.document().footnote_marks() {
        let is_taken = note == Id::NIL
            || builder
                .document()
                .node(note)
                .is_some_and(|node| node.kind != NodeKind::Footnote);
        if !is_taken && seen.insert(note) {
            wanted.push(WantedNote {
                id: note,
                copied_from: None,
            });
            continue;
        }
        let copy = Id::generate();
        let end = CharOffset(place.offset.0 + 1);
        builder.change_marks(place.node, place.offset, end, |marks| Marks {
            object: marks
                .object
                .as_ref()
                .map(|object| Arc::new(object.marking(copy))),
            ..marks.clone()
        });
        wanted.push(WantedNote {
            id: copy,
            copied_from: Some(note),
        });
    }
    wanted
}

fn remove_unmarked_notes(builder: &mut Builder, wanted: &[WantedNote]) {
    let Some(notes) = builder.document().notes().cloned() else {
        return;
    };
    if wanted.is_empty() {
        let place = builder.document().place_of(notes.id);
        let after = place.and_then(|place| place.after);
        let removal = removing_with_children(builder.document(), &notes, after);
        builder.push_all(removal);
        return;
    }
    let kept: HashSet<Id> = wanted.iter().map(|note| note.id).collect();
    let children = notes.children();
    for (index, id) in children.iter().enumerate().rev() {
        let Some(note) = builder.node(*id).filter(|_| !kept.contains(id)) else {
            continue;
        };
        let after = index.checked_sub(1).and_then(|index| children.get(index));
        let removal = removing_with_children(builder.document(), &note, after.copied());
        builder.push_all(removal);
    }
}

fn place_notes(builder: &mut Builder, wanted: &[WantedNote]) {
    let notes = notes_or_new(builder);
    let mut present = builder.document().siblings(Some(notes)).to_vec();
    let mut known: HashSet<Id> = present.iter().copied().collect();
    let mut after = None;
    for (index, note) in wanted.iter().enumerate() {
        let place = Place {
            parent: Some(notes),
            after,
        };
        if present.get(index) != Some(&note.id) {
            if known.insert(note.id) {
                insert_note(builder, note, place);
            } else {
                present.retain(|id| *id != note.id);
                builder.move_node(note.id, place);
            }
            present.insert(index, note.id);
        }
        after = Some(note.id);
    }
}

fn notes_or_new(builder: &mut Builder) -> Id {
    if let Some(notes) = builder.document().notes() {
        return notes.id;
    }
    let notes = Node::container(NodeKind::Notes);
    let id = notes.id;
    let last = builder.document().roots().last().copied();
    builder.insert_nodes(last, vec![notes]);
    id
}

fn insert_note(builder: &mut Builder, note: &WantedNote, place: Place) {
    let original = note
        .copied_from
        .and_then(|id| builder.node(id))
        .filter(|node| node.kind == NodeKind::Footnote);
    let mut operations = Vec::new();
    match original {
        Some(original) => copy_into(
            builder.document(),
            &original,
            note.id,
            place,
            &mut operations,
        ),
        None => {
            let container = Node {
                id: note.id,
                ..Node::container(NodeKind::Footnote).inside(place.parent)
            };
            let paragraph = Node::paragraph(Text::default())
                .styled(StyleRef::Footnote)
                .inside(note.id);
            operations.push(inserting(place.after, container));
            operations.push(inserting(None, paragraph));
        }
    }
    builder.push_all(operations);
}

fn inserting(after: Option<Id>, node: Node) -> Operation {
    Operation::InsertNode {
        after,
        node: Arc::new(node),
    }
}

fn copy_into(
    document: &Document,
    original: &Node,
    id: Id,
    place: Place,
    operations: &mut Vec<Operation>,
) {
    let content = match &original.content {
        Content::Text(text) => Content::Text(without_annotations(text)),
        Content::Children(_) => Content::Children(Arc::default()),
        Content::Leaf => Content::Leaf,
    };
    let copy = Node {
        id,
        parent: place.parent,
        content,
        annotations: AnnotationSet::default(),
        ..original.clone()
    };
    operations.push(inserting(place.after, copy));
    let mut after = None;
    for child in original.children() {
        if let Some(child) = document.node(*child) {
            let place = Place {
                parent: Some(id),
                after,
            };
            let copy = Id::generate();
            copy_into(document, child, copy, place, operations);
            after = Some(copy);
        }
    }
}

fn without_annotations(text: &Text) -> Text {
    let runs = merged(text.runs().iter().map(|run| MarkRun {
        length: run.length,
        marks: Marks {
            annotations: AnnotationSet::default(),
            ..run.marks.clone()
        },
    }));
    Text::from_runs(text.as_str(), runs).unwrap_or_else(|| Text::plain(text.as_str()))
}
