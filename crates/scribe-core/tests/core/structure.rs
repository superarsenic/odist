use crate::sample::{build, container, custom, everything, image, paragraph};
use scribe_core::{
    Annotation, Content, Document, DocumentParts, Id, InlineObject, MAX_CONTAINER_DEPTH,
    MAX_TABLE_DEPTH, Marks, Node, NodeKind, StructureError, StyleRef, Text,
};
use serde_json::{Value, json};
use std::sync::Arc;

fn nested_boxes(depth: usize) -> Vec<Node> {
    let mut nodes = Vec::new();
    let mut parent = None;
    for _ in 0..depth {
        let next = custom("acme.ttrpg/box").inside(parent);
        parent = Some(next.id);
        nodes.push(next);
    }
    nodes.push(paragraph("deep").inside(parent));
    nodes
}

fn nested_tables(depth: usize) -> Vec<Node> {
    let mut nodes = vec![paragraph("")];
    let mut parent = None;
    for _ in 0..depth {
        let table = container(NodeKind::Table).inside(parent);
        let row = container(NodeKind::Row).inside(table.id);
        let cell = container(NodeKind::Cell).inside(row.id);
        parent = Some(cell.id);
        nodes.extend([paragraph("x").inside(cell.id), table, row, cell]);
    }
    nodes
}

#[test]
fn a_document_with_every_kind_of_node_is_accepted() {
    let document = everything();
    assert_eq!(document.validate(), Ok(()));
    let nodes: Vec<Node> = document
        .roots()
        .iter()
        .flat_map(|root| with_descendants(&document, *root))
        .collect();
    let copy = Document::from_nodes(document.id(), document.roots().to_vec(), nodes);
    assert_eq!(copy, Ok(document));
}

fn with_descendants(document: &Document, id: Id) -> Vec<Node> {
    let node = document.node(id).unwrap();
    let below = node
        .children()
        .iter()
        .flat_map(|child| with_descendants(document, *child));
    std::iter::once(Node::clone(node)).chain(below).collect()
}

#[test]
fn a_document_needs_text_before_its_notes() {
    assert_eq!(build(vec![]), Err(StructureError::MissingBody));
    let notes = container(NodeKind::Notes);
    let note = container(NodeKind::Footnote).inside(notes.id);
    let text = paragraph("note").inside(note.id);
    let only_notes = vec![notes.clone(), note.clone(), text.clone()];
    assert_eq!(build(only_notes), Err(StructureError::MissingBody));
    let id = notes.id;
    let text_after = vec![paragraph("a"), notes, note, text, paragraph("b")];
    assert_eq!(build(text_after), Err(StructureError::MisplacedNode(id)));
}

#[test]
fn nodes_stand_only_where_they_belong() {
    let table = container(NodeKind::Table);
    let direct = paragraph("no row").inside(table.id);
    let id = direct.id;
    assert_eq!(
        build(vec![table, direct]),
        Err(StructureError::MisplacedNode(id))
    );
    for kind in [NodeKind::Row, NodeKind::Cell, NodeKind::Footnote] {
        let lost = container(kind);
        let id = lost.id;
        let text = paragraph("x").inside(id);
        assert_eq!(
            build(vec![paragraph(""), lost, text]),
            Err(StructureError::MisplacedNode(id))
        );
    }
}

#[test]
fn containers_and_cells_are_never_empty() {
    let empty = container(NodeKind::Callout);
    let id = empty.id;
    assert_eq!(
        build(vec![paragraph(""), empty]),
        Err(StructureError::MissingContent(id))
    );
    let table = container(NodeKind::Table);
    let row = container(NodeKind::Row).inside(table.id);
    let cell = container(NodeKind::Cell).inside(row.id);
    let inner = container(NodeKind::Table).inside(cell.id);
    let inner_row = container(NodeKind::Row).inside(inner.id);
    let inner_cell = container(NodeKind::Cell).inside(inner_row.id);
    let text = paragraph("x").inside(inner_cell.id);
    let id = cell.id;
    let nodes = vec![table, row, cell, inner, inner_row, inner_cell, text];
    assert_eq!(build(nodes), Err(StructureError::MissingContent(id)));
}

#[test]
fn nesting_has_the_limits_of_the_earlier_version() {
    assert!(build(nested_boxes(MAX_CONTAINER_DEPTH)).is_ok());
    assert!(matches!(
        build(nested_boxes(MAX_CONTAINER_DEPTH + 1)),
        Err(StructureError::TooDeep(_))
    ));
    assert!(build(nested_tables(MAX_TABLE_DEPTH)).is_ok());
    assert!(matches!(
        build(nested_tables(MAX_TABLE_DEPTH + 1)),
        Err(StructureError::TooDeep(_))
    ));
}

#[test]
fn type_style_and_content_go_together() {
    let object = Marks {
        object: Some(Arc::new(InlineObject {
            kind: "footnote-mark".into(),
            data: Value::Null,
        })),
        ..Marks::default()
    };
    for wrong in [
        Node::new(NodeKind::Paragraph, Content::Leaf),
        Node::new(NodeKind::Image, Content::Text(Text::default())),
        Node::new(NodeKind::Callout, Content::Leaf),
        Node::new(NodeKind::Unknown("table".into()), Content::Leaf),
        Node::new(NodeKind::Unknown("".into()), Content::Leaf),
        paragraph("").styled(StyleRef::Heading(7)),
        Node::paragraph(Text::marked("a", object)),
    ] {
        let id = wrong.id;
        assert_eq!(build(vec![wrong]), Err(StructureError::InvalidNode(id)));
    }
}

#[test]
fn damaged_trees_are_refused() {
    let id = Id::generate();
    let text = paragraph("x");
    let missing = Document::from_nodes(id, vec![text.id, id], vec![text.clone()]);
    assert_eq!(missing, Err(StructureError::MissingNode(id)));
    let twice = Document::from_nodes(id, vec![text.id], vec![text.clone(), text.clone()]);
    assert_eq!(twice, Err(StructureError::DuplicateNode(text.id)));
    let shown_twice = Document::from_nodes(id, vec![text.id, text.id], vec![text.clone()]);
    assert_eq!(shown_twice, Err(StructureError::DuplicateNode(text.id)));
    let lost = image();
    let unreachable = Document::from_nodes(id, vec![text.id], vec![text.clone(), lost.clone()]);
    assert_eq!(unreachable, Err(StructureError::UnreachableNode(lost.id)));
    let astray = text.inside(id);
    let wrong_parent = Document::from_nodes(id, vec![astray.id], vec![astray.clone()]);
    assert_eq!(wrong_parent, Err(StructureError::WrongParent(astray.id)));
}

#[test]
fn containers_that_hold_each_other_are_refused() {
    let first = container(NodeKind::Callout);
    let second = container(NodeKind::Callout).inside(first.id);
    let first = first.inside(second.id);
    let result = build(vec![paragraph(""), first, second]);
    assert!(matches!(result, Err(StructureError::UnreachableNode(_))));
}

#[test]
fn annotations_are_checked() {
    let annotation = Annotation {
        id: Id::generate(),
        kind: "comment".into(),
        author: Id::generate(),
        created_ms: 1,
        parent: None,
        text: "why?".into(),
        former_look: None,
        data: json!({"resolved": true}),
    };
    let with = |annotation: Annotation| {
        let mut parts = DocumentParts::in_order(Id::generate(), vec![paragraph("")]);
        parts.annotations.push(annotation);
        Document::from_parts(parts)
    };
    let document = with(annotation.clone()).unwrap();
    assert_eq!(**document.annotation(annotation.id).unwrap(), annotation);
    let id = annotation.id;
    for damaged in [
        Annotation {
            data: json!([]),
            ..annotation.clone()
        },
        Annotation {
            parent: Some(id),
            ..annotation.clone()
        },
        Annotation {
            kind: "".into(),
            ..annotation
        },
    ] {
        assert_eq!(with(damaged), Err(StructureError::InvalidAnnotation(id)));
    }
}
