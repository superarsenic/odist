use scribe_core::edit::{self, TextReplacement};
use scribe_core::{
    CharOffset, Content, Document, DocumentParts, Id, Node, Position, Selection, Text, Transaction,
};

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

pub fn rewritten(document: &Document, block: usize, text: &str) -> (Document, Transaction) {
    let node = document.block_at(block).unwrap();
    let replacement = TextReplacement {
        node: node.id,
        from: CharOffset(0),
        to: CharOffset(node.text_length()),
        text: text.to_owned(),
    };
    let caret = Selection::at(at(document, block, 0));
    applied(
        document,
        edit::replace_text(document, caret, &[replacement]),
    )
}

pub fn started_with(document: &Document, node: Node) -> (Document, Transaction) {
    let caret = Selection::at(at(document, 0, 0));
    applied(
        document,
        edit::insert_blocks(document, caret, None, vec![node]),
    )
}

fn applied(document: &Document, transaction: Transaction) -> (Document, Transaction) {
    (document.apply(&transaction).unwrap(), transaction)
}
