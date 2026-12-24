use scribe_core::{
    Annotation, Content, Document, DocumentParts, Id, Marks, Node, NodeKind, Position, Selection,
    StructureError, StyleRef, Text,
};
use serde_json::Value;

pub fn paragraph(text: &str) -> Node {
    Node::paragraph(Text::plain(text))
}

pub fn marked(text: &str, marks: Marks) -> Node {
    Node::paragraph(Text::marked(text, marks))
}

pub fn comment() -> Annotation {
    Annotation {
        id: Id::generate(),
        kind: "comment".into(),
        author: Id::generate(),
        created_ms: 1_766_448_000_000,
        parent: None,
        text: "why?".into(),
        former_look: None,
        data: Value::Null,
    }
}

pub fn container(kind: NodeKind) -> Node {
    Node::container(kind)
}

pub fn custom(kind: &str) -> Node {
    container(NodeKind::from_name(kind))
}

pub fn image() -> Node {
    Node::new(NodeKind::Image, Content::Leaf)
}

pub fn build(nodes: Vec<Node>) -> Result<Document, StructureError> {
    Document::from_parts(DocumentParts::in_order(Id::generate(), nodes))
}

pub fn document_of(texts: &[&str]) -> Document {
    build(texts.iter().map(|text| paragraph(text)).collect()).unwrap()
}

pub fn everything() -> Document {
    let callout = container(NodeKind::Callout);
    let table = container(NodeKind::Table);
    let row = container(NodeKind::Row).inside(table.id);
    let left = container(NodeKind::Cell).inside(row.id);
    let right = container(NodeKind::Cell).inside(row.id);
    let statblock = custom("acme.ttrpg/statblock");
    let field = custom("field").inside(statblock.id);
    let portrait = Node::new(NodeKind::from_name("acme.ttrpg/portrait"), Content::Leaf);
    let notes = container(NodeKind::Notes);
    let note = container(NodeKind::Footnote).inside(notes.id);
    build(vec![
        paragraph("title").styled(StyleRef::Heading(1)),
        paragraph("boxed").inside(callout.id),
        paragraph("still boxed").inside(callout.id),
        callout,
        image(),
        paragraph("left").inside(left.id),
        paragraph("right").inside(right.id),
        table,
        row,
        left,
        right,
        paragraph("scaly 🐉").inside(field.id),
        field,
        portrait.inside(statblock.id),
        statblock,
        paragraph("end"),
        paragraph("a note")
            .styled(StyleRef::Footnote)
            .inside(note.id),
        notes,
        note,
    ])
    .unwrap()
}

pub fn block(document: &Document, index: usize) -> &Node {
    document.block_at(index).unwrap()
}

pub fn at(document: &Document, index: usize, offset: u32) -> Position {
    Position::new(block(document, index).id, offset)
}

pub fn between(document: &Document, from: (usize, u32), to: (usize, u32)) -> Selection {
    Selection {
        anchor: at(document, from.0, from.1),
        caret: at(document, to.0, to.1),
    }
}

pub fn texts(document: &Document) -> Vec<&str> {
    document
        .blocks()
        .map(|node| node.text().map_or("", Text::as_str))
        .collect()
}
