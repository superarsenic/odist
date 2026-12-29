use crate::page::Page;
use crate::sample::{at, build, paragraph};
use odist_core::edit::{self, LinkedText};
use odist_core::{CharOffset, Document, Id, Look, Marks, Position, Selection};

const MAP: &str = "https://example.org/a";
const OTHER: &str = "https://example.org/b";

fn between(document: &Document, from: u32, to: u32) -> Selection {
    let node = document.block_at(0).unwrap().id;
    Selection {
        anchor: Position::new(node, from),
        caret: Position::new(node, to),
    }
}

fn linked() -> Page {
    let mut page: Page = build(vec![paragraph("see the map now")]).unwrap().into();
    page.change(|document| edit::set_link(document, between(document, 4, 11), Some(MAP)));
    page
}

fn linked_part(document: &Document, address: &str) -> String {
    let text = document.block_at(0).unwrap().text().unwrap();
    let shown = |(at, letter): (usize, char)| {
        let marks = text.marks_at(CharOffset(at as u32)).unwrap();
        if marks.link.as_deref() == Some(address) {
            letter
        } else {
            '-'
        }
    };
    text.as_str().chars().enumerate().map(shown).collect()
}

fn embolden(page: &mut Page, from: u32, to: u32) {
    page.change(|document| edit::toggle_look(document, between(document, from, to), Look::BOLD));
}

#[test]
fn text_typed_inside_a_link_belongs_to_it_and_text_at_its_ends_does_not() {
    for (from, to, expected) in [
        (7, 7, "----theX map----"),
        (4, 4, "-----the map----"),
        (11, 11, "----the map-----"),
        (5, 6, "----tXe map----"),
        (4, 11, "---------"),
    ] {
        let mut page = linked();
        page.change(|document| edit::insert_text(document, between(document, from, to), "X"));
        assert_eq!(linked_part(&page.document, MAP), expected);
    }
}

#[test]
fn formatting_never_removes_a_link() {
    let mut page = linked();
    let before = page.document.clone();
    embolden(&mut page, 4, 7);
    assert_eq!(linked_part(&page.document, MAP), "----the map----");
    page.change(|document| {
        let all = between(document, 0, 15);
        edit::change_formatting(document, all, &|_, _| Marks::default())
    });
    assert!(page.document == before);
}

#[test]
fn the_link_beside_the_caret_is_found_changed_and_removed_as_a_whole() {
    let mut page = linked();
    embolden(&mut page, 4, 7);
    let node = page.document.block_at(0).unwrap().id;
    let whole = LinkedText {
        node,
        from: CharOffset(4),
        to: CharOffset(11),
        address: MAP.into(),
    };
    let at = |page: &Page, offset| edit::link_at(&page.document, Position::new(node, offset));
    for offset in [4, 8, 11] {
        assert_eq!(at(&page, offset).as_ref(), Some(&whole));
    }
    assert_eq!((at(&page, 3), at(&page, 12)), (None, None));
    let found = |from, to| edit::link_in(&page.document, between(&page.document, from, to));
    assert_eq!(found(0, 15), Some(whole));
    assert_eq!((found(0, 4), found(11, 15)), (None, None));
    page.change(|document| edit::set_link(document, between(document, 6, 6), Some(OTHER)));
    assert_eq!(linked_part(&page.document, OTHER), "----the map----");
    let text = page.document.block_at(0).unwrap().text().unwrap().clone();
    assert!(
        text.marks_at(CharOffset(4))
            .unwrap()
            .look
            .contains(Look::BOLD)
    );
    page.change(|document| edit::set_link(document, between(document, 8, 11), None));
    assert_eq!(linked_part(&page.document, OTHER), "----the -------");
    page.change(|document| edit::set_link(document, between(document, 6, 6), None));
    assert_eq!(linked_part(&page.document, OTHER), "---------------");
}

#[test]
fn between_two_links_the_following_one_counts() {
    let mut page = linked();
    page.change(|document| edit::set_link(document, between(document, 11, 15), Some(OTHER)));
    let place = between(&page.document, 11, 11).caret;
    let found = edit::link_at(&page.document, place).unwrap();
    assert_eq!((&*found.address, found.from), (OTHER, CharOffset(11)));
}

#[test]
fn a_name_is_inserted_as_a_link() {
    let mut page: Page = build(vec![paragraph("see ")]).unwrap().into();
    page.change(|document| {
        let end = between(document, 4, 4);
        edit::insert_linked_text(document, end, "the map", MAP, &Marks::default())
    });
    assert_eq!(linked_part(&page.document, MAP), "----the map");
}

#[test]
fn a_duplicate_is_another_document_whose_own_links_lead_into_itself() {
    let mut document = build(vec![paragraph("to a heading"), paragraph("elsewhere")]).unwrap();
    let other = Id::generate();
    let own = format!(
        "odist:{}#{}",
        document.id(),
        document.block_at(1).unwrap().id
    );
    let foreign = format!("odist:{other}");
    for (index, address) in [&own, &foreign].into_iter().enumerate() {
        let selection = Selection {
            anchor: at(&document, index, 0),
            caret: at(&document, index, 2),
        };
        let linked = edit::set_link(&document, selection, Some(address));
        document = document.apply(&linked).unwrap();
    }
    let copy = document.duplicate();
    assert_ne!(copy.id(), document.id());
    let link = |document: &Document, index: usize| {
        let node = document.block_at(index).unwrap();
        node.text().unwrap().runs()[0].marks.link.clone().unwrap()
    };
    let expected = own.replace(&document.id().to_string(), &copy.id().to_string());
    assert_eq!(*link(&copy, 0), *expected);
    assert_eq!(*link(&copy, 1), *foreign);
    assert_eq!(*link(&document, 0), *own);
    assert_eq!(copy.plain_text(), document.plain_text());
}

#[test]
fn every_link_of_a_document_is_found_once_however_it_is_formatted() {
    let mut page = linked();
    embolden(&mut page, 6, 9);
    let node = page.document.block_at(0).unwrap().id;
    page.change(|document| edit::set_link(document, between(document, 11, 15), Some(OTHER)));
    let link = |from, to, address: &str| LinkedText {
        node,
        from: CharOffset(from),
        to: CharOffset(to),
        address: address.into(),
    };
    assert_eq!(
        edit::all_links(&page.document),
        [link(4, 11, MAP), link(11, 15, OTHER)]
    );
}
