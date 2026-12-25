use crate::page::Page;
use crate::sample::{build, container, image, paragraph};
use crate::table::table_of;
use scribe_core::edit::{self, is_followed_by_body};
use scribe_core::{
    Document, Id, ListItem, ListKind, Marks, Node, NodeKind, Numbers, Position, Selection,
    StyleRef, Transaction, attribute,
};
use std::collections::HashSet;

fn item(kind: ListKind, level: u8) -> Node {
    listed(paragraph("item"), ListItem::new(kind, level))
}

fn listed(node: Node, item: ListItem) -> Node {
    let list = Some(item.to_attribute());
    let attributes = node.attributes.with(attribute::LIST, list);
    Node { attributes, ..node }
}

fn starting_at(start: u16) -> Node {
    let item = ListItem {
        start: Some(start),
        ..ListItem::new(ListKind::Number, 0)
    };
    listed(paragraph("item"), item)
}

fn numbered(count: usize) -> Page {
    let nodes = (0..count).map(|_| item(ListKind::Number, 0)).collect();
    build(nodes).unwrap().into()
}

fn list_numbers(document: &Document) -> Vec<u32> {
    let numbers = Numbers::of(document);
    let number = |id| numbers.list_number(id).unwrap_or(0);
    document.blocks().map(|node| number(node.id)).collect()
}

struct Shown {
    list: Option<u32>,
    notes: Vec<(Id, Option<u32>)>,
    note: Option<u32>,
}

fn shown(document: &Document, numbers: &Numbers, id: Id) -> Option<Shown> {
    let node = document.node(id)?;
    let marks = document.footnote_marks().into_iter();
    Some(Shown {
        list: numbers.list_number(node.id),
        notes: marks
            .filter(|(_, place)| place.node == id)
            .map(|(note, _)| (note, numbers.footnote(note)))
            .collect(),
        note: numbers.footnote_starting_at(document, id),
    })
}

pub fn assert_marks_found(document: &Document) {
    let mut expected = Vec::new();
    for node in document.body_blocks() {
        let mut offset = 0;
        for run in node.text().map_or(&[][..], |text| text.runs()) {
            let object = run.marks.object.as_ref();
            if let Some(note) = object.and_then(|object| object.footnote()) {
                let places = offset..offset + run.length;
                expected.extend(places.map(|offset| (note, Position::new(node.id, offset))));
            }
            offset += run.length;
        }
    }
    assert_eq!(document.footnote_marks(), expected);
}

pub fn assert_followed(
    before: &Document,
    after: &Document,
    numbers: &mut Numbers,
    transaction: &Transaction,
) {
    assert_marks_found(after);
    let former = numbers.clone();
    let changed: HashSet<Id> = numbers.follow(after, transaction).into_iter().collect();
    assert_eq!(*numbers, Numbers::of(after));
    for node in after.blocks() {
        let now = shown(after, numbers, node.id).unwrap();
        let then = shown(before, &former, node.id);
        let list = then.as_ref().and_then(|then| then.list);
        let note = then.as_ref().and_then(|then| then.note);
        let had_marks = then.is_some_and(|then| then.notes == now.notes);
        if now.list != list || now.note != note {
            assert!(changed.contains(&node.id));
        } else if had_marks || now.notes.is_empty() {
            assert!(!changed.contains(&node.id));
        }
    }
}

fn followed(page: &mut Page, change: impl FnOnce(&Document) -> Transaction) -> Vec<usize> {
    let mut numbers = Numbers::of(&page.document);
    let before = page.document.clone();
    let transaction = edit::settled(&before, change(&before));
    let after = before.apply(&transaction).unwrap();
    assert_followed(&before, &after, &mut numbers.clone(), &transaction);
    let changed = numbers.follow(&after, &transaction);
    page.document = after;
    let mut indexes: Vec<usize> = changed
        .into_iter()
        .map(|id| page.document.block_index(id).unwrap())
        .collect();
    indexes.sort_unstable();
    indexes
}

#[test]
fn numbers_count_per_level_and_start_again_after_other_text() {
    use ListKind::{Bullet, Continuation, Number};
    let document = build(vec![
        item(Number, 0),
        item(Number, 1),
        item(Number, 1),
        item(Number, 0),
        item(Number, 1),
        item(Continuation, 0),
        item(Number, 0),
        item(Bullet, 0),
        item(Number, 0),
        paragraph("text"),
        item(Number, 0),
        starting_at(9),
        item(Number, 0),
    ]);
    let expected = [1, 1, 2, 2, 1, 0, 3, 0, 1, 0, 1, 9, 10];
    assert_eq!(list_numbers(&document.unwrap()), expected);
}

#[test]
fn a_table_inside_a_list_has_its_own_numbers() {
    let mut nodes = vec![item(ListKind::Number, 0)];
    nodes.extend(table_of(&[&["a", "b"]]).into_iter().map(|node| {
        if node.kind == NodeKind::Paragraph {
            listed(node, ListItem::new(ListKind::Number, 0))
        } else {
            node
        }
    }));
    nodes.push(item(ListKind::Number, 0));
    nodes.push(image());
    nodes.push(item(ListKind::Number, 0));
    let document = build(nodes).unwrap();
    assert_eq!(list_numbers(&document), [1, 1, 1, 2, 0, 1]);
}

#[test]
fn labels_change_with_the_level() {
    let number = |level, value| ListItem::new(ListKind::Number, level).label(Some(value));
    let first_level = [number(0, 12), number(3, 4)];
    assert_eq!(first_level, ["12.", "4."]);
    let letters = [1, 26, 27, 703].map(|value| number(1, value));
    assert_eq!(letters, ["a.", "z.", "aa.", "aaa."]);
    let roman = [1994, 4000].map(|value| number(2, value));
    assert_eq!(roman, ["mcmxciv.", "4000."]);
    let label = |kind, level| ListItem::new(kind, level).label(None);
    assert_ne!(label(ListKind::Bullet, 0), label(ListKind::Bullet, 1));
    let ticked = ListItem {
        checked: true,
        ..ListItem::new(ListKind::Task, 0)
    };
    assert_ne!(label(ListKind::Task, 0), ticked.label(None));
    assert_eq!(label(ListKind::Continuation, 0), "");
}

#[test]
fn only_paragraphs_with_another_number_are_reported() {
    let mut page = numbered(5);
    let caret = page.caret(2, 2);
    let letter = followed(&mut page, |document| {
        edit::insert_text(document, caret, "x")
    });
    assert!(letter.is_empty());
    let split = |document: &Document| edit::break_paragraph(document, caret, &is_followed_by_body);
    assert_eq!(followed(&mut page, split), [3, 4, 5]);
    let ended = page.whole(1, 1);
    let plain = |document: &Document| edit::set_attribute(document, ended, attribute::LIST, None);
    assert_eq!(followed(&mut page, plain), [1, 2, 3, 4, 5]);
    assert_eq!(list_numbers(&page.document), [1, 0, 1, 2, 3, 4]);
    let gone = page.whole(1, 1);
    let removed = |document: &Document| {
        let [first, last] = [gone.anchor.node, gone.caret.node];
        edit::remove_blocks(document, gone, first, last)
    };
    assert_eq!(followed(&mut page, removed), [1, 2, 3, 4]);
}

#[test]
fn bullets_and_later_lists_keep_their_numbers() {
    let mut nodes: Vec<Node> = (0..3).map(|_| item(ListKind::Bullet, 0)).collect();
    nodes.push(paragraph("text"));
    nodes.extend((0..3).map(|_| item(ListKind::Number, 0)));
    let mut page = Page::from(build(nodes).unwrap());
    for index in [0, 4] {
        let caret = page.caret(index, 1);
        let split =
            |document: &Document| edit::break_paragraph(document, caret, &is_followed_by_body);
        assert!(followed(&mut page, split).is_empty());
    }
}

#[test]
fn moving_an_item_among_its_siblings_changes_the_numbers_in_between() {
    let mut nodes: Vec<Node> = (0..6).map(|_| item(ListKind::Number, 0)).collect();
    nodes[1] = item(ListKind::Bullet, 0);
    let page = Page::from(build(nodes).unwrap());
    for (from, to) in [(1, 4), (4, 0), (0, 5), (5, 1)] {
        let mut page = page.clone();
        let id = page.block(from).id;
        let place = page.document.place_of(id).unwrap();
        let after = page.block(to).id;
        let moving = scribe_core::Operation::MoveNode {
            node: id,
            from_parent: None,
            from_after: place.after,
            to_parent: None,
            to_after: Some(after),
        };
        let mut transaction = Transaction::new(vec![moving]);
        transaction.selection_after = Some(page.caret(0, 0));
        assert!(!followed(&mut page, |_| transaction).is_empty());
    }
}

#[test]
fn a_new_note_changes_the_marks_and_notes_after_it() {
    let mut page = Page::of(&["one", "two", "three"]);
    for index in [2, 1] {
        let caret = page.caret(index, 1);
        page.change(|document| edit::insert_footnote(document, caret, &Marks::default()));
    }
    let caret = page.caret(0, 1);
    let noted = |document: &Document| edit::insert_footnote(document, caret, &Marks::default());
    assert_eq!(followed(&mut page, noted), [0, 1, 2, 3, 4, 5]);
    let first = page.caret(3, 0);
    let above = |document: &Document| edit::break_paragraph(document, first, &is_followed_by_body);
    let changed = followed(&mut page, above);
    let numbers = Numbers::of(&page.document);
    let starts = |index: usize| numbers.footnote_starting_at(&page.document, page.block(index).id);
    assert_eq!([3, 4, 5].map(starts), [Some(1), None, Some(2)]);
    assert!(changed.is_empty());
    let first = page.whole(3, 3);
    let removed = |document: &Document| {
        edit::remove_blocks(document, first, first.anchor.node, first.caret.node)
    };
    assert_eq!(followed(&mut page, removed), [3]);
}

fn captioned() -> Page {
    let mut nodes = vec![paragraph("one"), paragraph("two")];
    nodes.extend(table_of(&[&["a"]]));
    nodes.extend(table_of(&[&["b"]]));
    nodes.push(paragraph("end"));
    build(nodes).unwrap().into()
}

#[test]
fn captions_are_added_above_tables_and_numbered_in_order() {
    let mut page = captioned();
    let later = page.caret(3, 0);
    page.change(|document| edit::add_table_caption(document, later));
    assert_eq!(page.texts()[3], "Table 1: ");
    assert_eq!(page.block(3).style, StyleRef::Caption);
    let caret = page.caret(2, 0);
    let after = page.change(|document| edit::add_table_caption(document, caret));
    assert_eq!(after, page.caret(2, 9));
    assert_eq!(page.texts()[2..5], ["Table 1: ", "a", "Table 2: "]);
    let mut again = page.clone();
    let caret = page.caret(3, 0);
    page.assert_unchanged_by(|document| edit::add_table_caption(document, caret));
    let kept = again.change(|document| edit::add_table_caption(document, caret));
    assert_eq!(kept, page.caret(2, 9));
    let first = page.block(2).id;
    page.change(|document| edit::remove_blocks(document, caret, first, first));
    assert_eq!(page.texts()[2..4], ["a", "Table 1: "]);
}

fn caption(text: &str) -> Node {
    paragraph(text).styled(StyleRef::Caption)
}

#[test]
fn the_caret_keeps_its_place_when_a_caption_number_grows() {
    let mut nodes: Vec<Node> = (1..10).map(|_| caption("Table 1")).collect();
    nodes.push(caption("Table 1: x"));
    let mut page = Page::from(build(nodes).unwrap());
    let end = page.caret(9, 10);
    let letter = page.after(|document| edit::insert_text(document, end, "y"));
    assert_eq!(letter.texts()[9], "Table 1: xy");
    let digit = page.caret(9, 7);
    let caret = page.change(|document| edit::insert_text(document, digit, "7"));
    assert_eq!(page.texts()[8..], ["Table 9", "Table 10: x"]);
    assert_eq!(caret, page.caret(9, 8));
}

#[test]
fn captions_without_a_number_and_other_paragraphs_are_left_alone() {
    let page = build(vec![
        paragraph("Table 7"),
        caption("Table of names"),
        paragraph("Table 5").styled(StyleRef::Quote),
    ]);
    let mut page = Page::from(page.unwrap());
    let last = page.caret(2, 7);
    page.change(|document| edit::set_style(document, last, StyleRef::Caption));
    assert_eq!(page.texts(), ["Table 7", "Table of names", "Table 1"]);
    let first = page.caret(0, 0);
    page.change(|document| edit::set_style(document, first, StyleRef::Caption));
    assert_eq!(page.texts(), ["Table 1", "Table of names", "Table 2"]);
}

#[test]
fn a_caption_in_a_removed_note_no_longer_counts() {
    let mut page = Page::of(&["one"]);
    let caret = page.caret(0, 3);
    let inside = page.change(|document| edit::insert_footnote(document, caret, &Marks::default()));
    page.change(|document| edit::insert_text(document, inside, "Table 1"));
    let note = page.caret(1, 0);
    page.change(|document| edit::set_style(document, note, StyleRef::Caption));
    let mut nodes = vec![container(NodeKind::Callout)];
    nodes.push(caption("Table 4").inside(nodes[0].id));
    let boxed = build(nodes).unwrap();
    page.change(|document| edit::paste_fragment(document, caret, &boxed));
    let texts = page.texts().join("|");
    assert!(
        texts.contains("Table 1") && texts.contains("Table 2"),
        "{texts}"
    );
    let (_, start) = page.document.footnote_marks()[0];
    let mark = Selection {
        anchor: start,
        caret: Position::new(start.node, start.offset.0 + 1),
    };
    page.change(|document| edit::delete_selection(document, mark));
    assert!(!page.texts().join("|").contains("Table 2"));
}

#[test]
fn captions_are_not_visited_by_an_edit_elsewhere() {
    let mut nodes: Vec<Node> = (0..200).map(|_| paragraph("text")).collect();
    nodes[100] = caption("Table 5: ships");
    let page = Page::from(build(nodes).unwrap());
    let settled = |change: &dyn Fn(&Document) -> Transaction| {
        edit::settled(&page.document, change(&page.document)).operations
    };
    let typing = |index, offset, text: &str| {
        let caret = page.caret(index, offset);
        settled(&|document| edit::insert_text(document, caret, text))
    };
    assert_eq!(typing(3, 1, "x").len(), 1);
    assert_eq!(typing(100, 12, "x").len(), 1);
    let caret = page.caret(3, 1);
    let split = |document: &Document| edit::break_paragraph(document, caret, &is_followed_by_body);
    assert_eq!(
        settled(&split).len(),
        split(&page.document).operations.len()
    );
    assert!(typing(100, 7, "1").len() > 1);
}
