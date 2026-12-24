use scribe_core::{
    CharOffset, Content, Document, DocumentParts, Id, Node, Operation, Origin, Position, Text,
    Transaction, UndoGrouping,
};
use std::sync::Arc;

pub fn paragraph(text: &str) -> Node {
    Node::paragraph(Text::plain(text))
}

pub fn with_text(node: &Node, text: &str) -> Node {
    Node {
        content: Content::Text(Text::plain(text)),
        ..node.clone()
    }
}

pub fn document_from(nodes: Vec<Node>) -> Document {
    Document::from_parts(DocumentParts::in_order(Id::generate(), nodes)).unwrap()
}

pub fn document_of(texts: &[&str]) -> Document {
    document_from(texts.iter().map(|text| paragraph(text)).collect())
}

pub fn at(document: &Document, block: usize, offset: u32) -> Position {
    Position::new(document.block_at(block).unwrap().id, offset)
}

pub fn change_of(node: &Node) -> Transaction {
    transaction(Operation::InsertText {
        node: node.id,
        offset: CharOffset(0),
        text: node.text().cloned().unwrap_or_default(),
    })
}

pub fn insertion_of(node: &Node) -> Transaction {
    transaction(Operation::InsertNode {
        after: None,
        node: Arc::new(node.clone()),
    })
}

fn transaction(operation: Operation) -> Transaction {
    Transaction {
        id: Id::generate(),
        author: Id::generate(),
        timestamp_ms: 0,
        origin: Origin::User,
        grouping: UndoGrouping::Separate,
        operations: vec![operation],
        selection_before: None,
        selection_after: None,
    }
}
