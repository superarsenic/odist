use super::{document_of, plain, text_of};
use scribe_core::{Document, Id, InlineObject, Marks, Node, NodeKind, StyleRef};
use std::sync::Arc;

pub const MARK: &str = "\u{FFFC}";

pub fn marking(note: Id) -> Marks {
    Marks {
        object: Some(Arc::new(InlineObject::footnote_mark(note))),
        ..Marks::default()
    }
}

pub fn with_marks(before: &str, notes: &[Id], after: &str) -> Node {
    let marks = notes.iter().map(|note| (MARK, marking(*note)));
    let parts: Vec<_> = std::iter::once((before, Marks::default()))
        .chain(marks)
        .chain([(after, Marks::default())])
        .collect();
    Node::paragraph(text_of(&parts))
}

pub fn with_notes(mut body: Vec<Node>, notes: Vec<(Id, Vec<Node>)>) -> Document {
    if notes.is_empty() {
        return document_of(body);
    }
    let holder = Node::container(NodeKind::Notes);
    let holder_id = holder.id;
    body.push(holder);
    for (id, blocks) in notes {
        body.push(Node {
            id,
            ..Node::container(NodeKind::Footnote).inside(holder_id)
        });
        body.extend(blocks.into_iter().map(|node| match node.parent {
            Some(_) => node,
            None => node.inside(id),
        }));
    }
    document_of(body)
}

pub fn note_text(words: &str) -> Node {
    plain(words).styled(StyleRef::Footnote)
}

pub fn ids(count: usize) -> Vec<Id> {
    (0..count).map(|_| Id::generate()).collect()
}

pub fn first_of(document: &Document, note: Id) -> Id {
    document.first_block_within(note).unwrap().id
}
