use crate::sample::{at, between, block, document_of, everything, texts};
use scribe_core::{Id, Position, Selection};
use std::cmp::Ordering;

const EVERY_TEXT: [&str; 10] = [
    "title",
    "boxed",
    "still boxed",
    "",
    "left",
    "right",
    "scaly 🐉",
    "",
    "end",
    "a note",
];

#[test]
fn blocks_come_in_document_order() {
    let document = everything();
    assert_eq!(texts(&document), EVERY_TEXT);
    assert_eq!(document.block_count(), EVERY_TEXT.len());
    assert_eq!(document.paragraphs().count(), EVERY_TEXT.len() - 2);
    for (index, node) in document.blocks().enumerate() {
        assert_eq!(document.block_index(node.id), Some(index));
        assert_eq!(document.block_at(index), Some(node));
    }
    assert_eq!(document.block_at(EVERY_TEXT.len()), None);
}

#[test]
fn neighbours_agree_with_the_order() {
    let document = everything();
    let ids: Vec<Id> = document.blocks().map(|node| node.id).collect();
    assert_eq!(document.first_block().unwrap().id, ids[0]);
    assert_eq!(document.last_block().unwrap().id, ids[ids.len() - 1]);
    for pair in ids.windows(2) {
        assert_eq!(document.next_block(pair[0]).unwrap().id, pair[1]);
        assert_eq!(document.previous_block(pair[1]).unwrap().id, pair[0]);
    }
    assert_eq!(document.next_block(ids[ids.len() - 1]), None);
    assert_eq!(document.previous_block(ids[0]), None);
    assert_eq!(document.next_paragraph(ids[2]).unwrap().id, ids[4]);
    assert_eq!(document.previous_paragraph(ids[4]).unwrap().id, ids[2]);
}

#[test]
fn positions_compare_the_same_with_and_without_the_index() {
    let indexed = everything();
    let count = indexed.block_count();
    let fresh = everything();
    let ids: Vec<Id> = fresh.blocks().map(|node| node.id).collect();
    for one in 0..count {
        for other in 0..count {
            let expected = Some(one.cmp(&other));
            let (a, b) = (at(&indexed, one, 0), at(&indexed, other, 0));
            assert_eq!(indexed.compare_positions(a, b), expected);
            assert_eq!(fresh.compare_nodes(ids[one], ids[other]), expected);
        }
    }
    let node = block(&indexed, 0).id;
    let order = indexed.compare_positions(Position::new(node, 3), Position::new(node, 1));
    assert_eq!(order, Some(Ordering::Greater));
    assert_eq!(indexed.compare_nodes(node, Id::generate()), None);
}

#[test]
fn a_container_comes_before_what_it_holds() {
    let document = everything();
    let inside = block(&document, 1);
    let callout = inside.parent.unwrap();
    assert_eq!(
        document.compare_nodes(callout, inside.id),
        Some(Ordering::Less)
    );
    assert_eq!(
        document.compare_nodes(inside.id, callout),
        Some(Ordering::Greater)
    );
    assert_eq!(document.first_block_within(callout).unwrap().id, inside.id);
    assert_eq!(
        document.last_block_within(callout).unwrap().id,
        block(&document, 2).id
    );
    assert_eq!(document.blocks_within(callout).count(), 2);
}

#[test]
fn the_path_leads_from_the_root_to_the_node() {
    let document = everything();
    let left = block(&document, 4);
    let path = document.path(left.id);
    let kinds: Vec<&str> = path
        .iter()
        .map(|id| document.node(*id).unwrap().kind.name())
        .collect();
    assert_eq!(kinds, ["table", "row", "cell", "paragraph"]);
    assert!(document.is_within(left.id, path[0]));
    assert!(!document.is_within(path[0], left.id));
    assert!(document.footnote_holding(block(&document, 9).id).is_some());
    assert!(document.footnote_holding(left.id).is_none());
    let place = document.place_of(block(&document, 2).id).unwrap();
    assert_eq!(place.after, Some(block(&document, 1).id));
}

#[test]
fn the_text_of_a_selection_reaches_across_blocks_in_either_direction() {
    let document = everything();
    let selection = between(&document, (6, 5), (1, 2));
    let expected = "xed\nstill boxed\nleft\nright\nscaly";
    assert_eq!(document.selected_text(selection), expected);
    let turned = Selection {
        anchor: selection.caret,
        caret: selection.anchor,
    };
    assert_eq!(document.selected_text(turned), expected);
    assert_eq!(document.selected_spans(selection).len(), 6);
}

#[test]
fn line_breaks_are_copied_as_new_lines_and_objects_left_out() {
    let document = document_of(&["a\u{2028}b\u{FFFC}c"]);
    let selection = between(&document, (0, 0), (0, 5));
    assert_eq!(document.selected_text(selection), "a\nbc");
}

#[test]
fn a_position_outside_the_document_selects_nothing() {
    let document = document_of(&["né"]);
    assert!(document.holds_position(at(&document, 0, 2)));
    assert!(!document.holds_position(at(&document, 0, 3)));
    assert!(!document.holds_position(Position::new(Id::generate(), 0)));
    let selection = between(&document, (0, 0), (0, 3));
    assert!(document.selected_spans(selection).is_empty());
}
