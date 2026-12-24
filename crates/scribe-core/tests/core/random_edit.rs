use crate::sample::{at, everything, paragraph};
use proptest::prelude::*;
use scribe_core::edit::{self, TextReplacement, is_followed_by_body};
use scribe_core::{
    Alignment, Bias, CharOffset, Document, History, Id, ListItem, ListKind, Look, Marks, Position,
    Selection, StyleRef, Transaction, attribute,
};

type Choice = [u32; 6];

fn position(document: &Document, block: u32, offset: u32) -> Position {
    let index = block as usize % document.block_count();
    let length = document.block_at(index).unwrap().text_length();
    at(document, index, offset % (length + 1))
}

fn arbitrary_edit(document: &Document, choice: Choice) -> Transaction {
    let [kind, block, offset, other_block, other_offset, detail] = choice;
    let caret = Selection::at(position(document, block, offset));
    let range = Selection {
        anchor: position(document, other_block, other_offset),
        caret: caret.caret,
    };
    let list = ListItem::new(ListKind::Bullet, 1).to_attribute();
    match kind % 18 {
        0 => edit::insert_text(document, caret, "x🐉"),
        1 => edit::insert_text(document, range, "one\ntwo\nthree"),
        2 | 3 => edit::delete_selection(document, range),
        4 | 5 => edit::delete_backward(document, caret, 1),
        6 => edit::delete_forward(document, caret, 1),
        7 => edit::split_paragraph(document, range, &is_followed_by_body),
        8 | 9 => edit::break_paragraph(document, caret, &is_followed_by_body),
        10 => edit::toggle_look(document, range, Look::BOLD),
        11 => edit::set_style(document, range, StyleRef::Heading(2)),
        12 => edit::set_alignment(document, range, Alignment::Center),
        13 => edit::set_attribute(document, caret, attribute::LIST, Some(&list)),
        14 => edit::set_text_columns(document, range, Some(2)),
        15 => {
            let (start, end) = document.ordered(range);
            edit::remove_blocks(document, caret, start.node, end.node)
        }
        16 => {
            let after = (detail % 4 > 0).then_some(range.anchor.node);
            let blocks = vec![paragraph("new"), paragraph("")];
            edit::insert_blocks(document, caret, after, blocks)
        }
        _ => {
            let end = document.node(caret.caret.node).unwrap().text_length();
            let replacement = TextReplacement {
                node: caret.caret.node,
                from: caret.caret.offset,
                to: CharOffset(end),
                text: "tiger".into(),
            };
            edit::replace_text(document, range, &[replacement])
        }
    }
}

fn caret_only(document: &Document, choice: Choice) -> Transaction {
    let caret = Selection::at(position(document, choice[1], choice[2]));
    edit::insert_line_break(document, caret, &Marks::default())
}

proptest! {
    #[test]
    fn whatever_is_edited_can_be_undone_and_redone(
        choices in proptest::collection::vec(any::<Choice>(), 1..40),
        place in any::<[u32; 2]>(),
    ) {
        let original = everything();
        let mut watched = Some(position(&original, place[0], place[1]));
        let mut history = History::new(original.clone(), Id::generate(), Id::generate());
        for choice in choices {
            let document = history.document();
            let transaction = if choice[0] % 19 == 18 {
                caret_only(document, choice)
            } else {
                arbitrary_edit(document, choice)
            };
            watched = watched.and_then(|position| transaction.map_position(position, Bias::After));
            let caret = transaction.selection_after;
            history.commit(transaction).unwrap();
            history.break_undo_group();
            let document = history.document();
            prop_assert_eq!(document.validate(), Ok(()));
            prop_assert!(caret.is_some_and(|selection| document.holds_selection(selection)));
            prop_assert!(watched.is_none_or(|position| document.holds_position(position)));
        }
        let last = history.document().clone();
        while history.undo(0).unwrap().is_some() {}
        prop_assert_eq!(history.document(), &original);
        while history.redo(0).unwrap().is_some() {}
        prop_assert_eq!(history.document(), &last);
    }
}
