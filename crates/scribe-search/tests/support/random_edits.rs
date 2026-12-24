use proptest::prelude::*;
use scribe_core::edit::{self, TextReplacement, is_followed_by_body};
use scribe_core::{
    Document, DocumentParts, Id, Look, Marks, Node, NodeKind, Position, Selection, StyleRef, Text,
    Transaction,
};

pub type Choice = ([u32; 5], String);

pub fn choices() -> impl Strategy<Value = Vec<Choice>> {
    let text = "[ab .\u{e9}\u{2028}]{0,6}";
    prop::collection::vec((any::<[u32; 5]>(), text), 1..25)
}

pub fn mixed_document() -> Document {
    let callout = Node::container(NodeKind::Callout);
    let table = Node::container(NodeKind::Table);
    let row = Node::container(NodeKind::Row).inside(table.id);
    let left = Node::container(NodeKind::Cell).inside(row.id);
    let right = Node::container(NodeKind::Cell).inside(row.id);
    let nodes = vec![
        paragraph("abab a.").styled(StyleRef::Heading(1)),
        paragraph("b aab").inside(callout.id),
        callout,
        paragraph("aab").inside(left.id),
        paragraph("").inside(right.id),
        table,
        row,
        left,
        right,
        paragraph("ab \u{e9}aab ab"),
        paragraph("the end"),
    ];
    Document::from_parts(DocumentParts::in_order(Id::generate(), nodes)).unwrap()
}

pub fn position(document: &Document, block: u32, offset: u32) -> Position {
    let node = document
        .block_at(block as usize % document.block_count())
        .unwrap();
    Position::new(node.id, offset % (node.text_length() + 1))
}

pub fn random_edit(document: &Document, choice: &Choice) -> Transaction {
    let ([kind, block, offset, other_block, other_offset], text) = choice;
    let caret = Selection::at(position(document, *block, *offset));
    let range = Selection {
        anchor: position(document, *other_block, *other_offset),
        caret: caret.caret,
    };
    let (start, end) = document.ordered(range);
    match kind % 12 {
        0..=2 => edit::insert_text(document, caret, text),
        3 => edit::insert_text(document, range, &format!("{text}\n{text}")),
        4 => edit::delete_selection(document, range),
        5 => edit::delete_backward(document, caret, 1),
        6 => edit::split_paragraph(document, caret, &is_followed_by_body),
        7 => edit::remove_blocks(document, caret, start.node, end.node),
        8 => {
            let blocks = vec![paragraph(text), paragraph("aab")];
            edit::insert_blocks(document, caret, Some(start.node), blocks)
        }
        9 => edit::toggle_look(document, range, Look::BOLD),
        10 => {
            let other = position(document, *block, *other_offset).offset;
            let replacement = TextReplacement {
                node: caret.caret.node,
                from: caret.caret.offset.min(other),
                to: caret.caret.offset.max(other),
                text: text.clone(),
            };
            edit::replace_text(document, caret, &[replacement])
        }
        _ => edit::insert_line_break(document, caret, &Marks::default()),
    }
}

fn paragraph(text: &str) -> Node {
    Node::paragraph(Text::plain(text))
}
