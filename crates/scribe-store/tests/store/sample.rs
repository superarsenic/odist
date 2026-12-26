use scribe_core::edit::{self, TextReplacement};
use scribe_core::{
    Annotation, AnnotationMark, AnnotationRole, Attributes, Content, Document, DocumentParts,
    History, Id, InlineObject, Look, Marks, Node, NodeKind, Position, Selection, StyleRef, Text,
    Transaction,
};
use scribe_interchange::Asset;
use scribe_store::{DocumentStore, StoreError};
use serde_json::json;
use std::sync::Arc;

pub fn history_of(document: &Document) -> History {
    History::new(document.clone(), Id::generate(), Id::generate())
}

pub fn commit(history: &mut History, transaction: Transaction) {
    history.commit(transaction).unwrap();
    history.break_undo_group();
}

pub fn save(
    store: &mut DocumentStore,
    history: &mut History,
    assets: &[Asset],
) -> Result<(), StoreError> {
    let entries = history.take_log();
    store.save(history.document(), &entries, assets)
}

pub fn caret(document: &Document, block: usize, offset: u32) -> Selection {
    Selection::at(Position::new(document.block_at(block).unwrap().id, offset))
}

pub fn plain(texts: &[&str]) -> Document {
    let nodes = texts.iter().map(|text| Node::paragraph(Text::plain(text)));
    Document::from_parts(DocumentParts::in_order(Id::generate(), nodes.collect())).unwrap()
}

pub fn picture() -> Asset {
    Asset {
        media_type: "image/png".to_owned(),
        bytes: Arc::from(&b"\x89PNG\r\n\x1a\nnot really"[..]),
    }
}

pub fn rich() -> Document {
    let comment = Annotation {
        id: Id::generate(),
        kind: "comment".into(),
        author: Id::generate(),
        created_ms: 1_766_448_000_000,
        parent: None,
        text: "why?".into(),
        former_look: None,
        data: json!({"acme/state": [1, 2.0]}),
    };
    let change = Annotation {
        id: Id::generate(),
        kind: "acme/change".into(),
        parent: Some(comment.id),
        former_look: Some(Arc::new(Marks::of(Look::ITALIC))),
        ..comment.clone()
    };
    let noted = |role, annotation: &Annotation| AnnotationMark {
        annotation: annotation.id,
        role,
    };
    let dice = Marks {
        object: Some(Arc::new(InlineObject {
            kind: "acme.ttrpg/dice".into(),
            data: json!({"roll": "2d6"}),
        })),
        ..Marks::default()
    };
    let bold = Marks {
        size_tenths: Some(115),
        link: Some("https://example.org/ä".into()),
        annotations: [noted(AnnotationRole::Range, &comment)]
            .into_iter()
            .collect(),
        ..Marks::of(Look::BOLD)
    };
    let callout = Node::container(NodeKind::Callout);
    let statblock = Node {
        attributes: Attributes::default().with("hit/points", Some(json!({"max": 1.0}))),
        ..Node::container(NodeKind::from_name("acme.ttrpg/statblock"))
    };
    let portrait = Node::new(NodeKind::from_name("acme.ttrpg/portrait"), Content::Leaf);
    let image = Node {
        attributes: Attributes::default().with("asset", Some(json!(picture().id()))),
        ..Node::new(NodeKind::Image, Content::Leaf)
    };
    let nodes = vec![
        Node {
            meta: Attributes::default().with("acme/label", Some(json!("x\u{0}y"))),
            annotations: [noted(AnnotationRole::Insertion, &change)]
                .into_iter()
                .collect(),
            ..Node::paragraph(Text::plain("Title 🐉")).styled(StyleRef::Heading(1))
        },
        Node::paragraph(Text::marked("bold", bold)).inside(callout.id),
        Node::paragraph(Text::marked("\u{fffc}", dice)).inside(callout.id),
        callout,
        Node::paragraph(Text::plain("Armour 15")).inside(statblock.id),
        portrait.inside(statblock.id),
        statblock,
        image,
        Node::horizontal_line(),
        Node::paragraph(Text::default()),
    ];
    let parts = DocumentParts {
        annotations: vec![comment, change],
        details: Attributes::default()
            .with("title", Some(json!("A \"title\"")))
            .with("custom/none", Some(json!(null))),
        ..DocumentParts::in_order(Id::generate(), nodes)
    };
    let mut history = history_of(&Document::from_parts(parts).unwrap());
    let end = history.document().block_count() - 1;
    let table = edit::insert_table(history.document(), caret(history.document(), end, 0), 3, 2);
    commit(&mut history, table);
    let title = caret(history.document(), 0, 5);
    let note = edit::insert_footnote(history.document(), title, &Marks::default());
    commit(&mut history, note);
    history.document().clone()
}

pub fn edit_at_random(history: &mut History, choice: [u32; 5]) {
    let [kind, block, offset, other, other_offset] = choice;
    let document = history.document();
    let place = |block: u32, offset: u32| {
        let block = document.block_at(block as usize % document.block_count());
        let block = block.unwrap();
        Position::new(block.id, offset % (block.text_length() + 1))
    };
    let caret = Selection::at(place(block, offset));
    let range = Selection {
        anchor: place(other, other_offset),
        caret: caret.caret,
    };
    let transaction = match kind % 9 {
        0 => edit::insert_text(document, caret, "x🐉"),
        1 => edit::insert_text(document, range, "one\ntwo\nthree"),
        2 => edit::delete_selection(document, range),
        3 => edit::insert_footnote(document, caret, &Marks::default()),
        4 => edit::insert_table(document, caret, 2, 2),
        5 => edit::toggle_look(document, range, Look::BOLD),
        6 => {
            history.undo(0).unwrap();
            return;
        }
        7 => {
            history.redo(0).unwrap();
            return;
        }
        _ => {
            let whole = document.block_at(block as usize % document.block_count());
            let node = whole.unwrap().id;
            let text = TextReplacement {
                node,
                from: scribe_core::CharOffset(0),
                to: scribe_core::CharOffset(0),
                text: "new ".into(),
            };
            edit::replace_text(document, caret, &[text])
        }
    };
    commit(history, transaction);
}
