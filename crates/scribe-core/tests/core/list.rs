use crate::page::Page;
use crate::sample::{build, image, paragraph};
use scribe_core::edit::{self, is_followed_by_body};
use scribe_core::{
    Document, ListItem, ListKind, Node, Selection, StyleRef, Transaction, attribute,
};
use serde_json::json;

fn item(list: ListItem) -> Node {
    with_list(paragraph("item"), list.to_attribute())
}

fn with_list(node: Node, list: serde_json::Value) -> Node {
    let attributes = node.attributes.with(attribute::LIST, Some(list));
    Node { attributes, ..node }
}

fn plain(kind: ListKind, level: u8) -> ListItem {
    ListItem::new(kind, level)
}

fn page_of(nodes: Vec<Node>) -> Page {
    build(nodes).unwrap().into()
}

fn lists<const COUNT: usize>(page: &Page) -> [Option<ListItem>; COUNT] {
    std::array::from_fn(|index| page.block(index).list())
}

fn typed(selection: Selection) -> impl Fn(&Document) -> Transaction {
    move |document| edit::start_typed_format(document, selection, &is_followed_by_body)
}

#[test]
fn lists_are_switched_on_changed_and_off_for_the_selected_paragraphs() {
    let bullet = |level| Some(plain(ListKind::Bullet, level));
    let number = |level| Some(plain(ListKind::Number, level));
    let nodes = vec![
        paragraph("item"),
        item(plain(ListKind::Bullet, 2)),
        paragraph("item"),
    ];
    let page = page_of(nodes);
    let two = page.between((0, 0), (1, 1));
    let toggled = |page: &Page, kind| page.after(|document| edit::toggle_list(document, two, kind));
    let page = toggled(&page, ListKind::Bullet);
    assert_eq!(lists(&page), [bullet(0), bullet(2), None]);
    assert!(edit::is_list(&page.document, two, ListKind::Bullet));
    let page = toggled(&page, ListKind::Number);
    assert_eq!(lists(&page), [number(0), number(2), None]);
    assert_eq!(lists(&toggled(&page, ListKind::Number)), [None; 3]);
    let removed = page.after(|document| edit::remove_list(document, two));
    assert_eq!(lists(&removed), [None; 3]);
}

#[test]
fn switching_a_list_on_keeps_what_its_items_already_have() {
    let ticked = ListItem {
        checked: true,
        ..plain(ListKind::Task, 1)
    };
    let page = page_of(vec![item(ticked), paragraph("item")]);
    let all = page.whole(0, 1);
    let page = page.after(|document| edit::toggle_list(document, all, ListKind::Task));
    assert_eq!(lists(&page), [Some(ticked), Some(plain(ListKind::Task, 0))]);
}

#[test]
fn images_take_no_part_in_a_list() {
    let page = page_of(vec![paragraph("one"), image(), paragraph("two")]);
    let all = page.whole(0, 2);
    let toggled =
        |page: &Page| page.after(|document| edit::toggle_list(document, all, ListKind::Bullet));
    let listed = toggled(&page);
    let bullet = Some(plain(ListKind::Bullet, 0));
    assert_eq!(lists(&listed), [bullet, None, bullet]);
    assert_eq!(toggled(&listed).document, page.document);
}

#[test]
fn the_level_stays_within_its_limits_and_only_moves_list_items() {
    let page = page_of(vec![item(plain(ListKind::Bullet, 0)), paragraph("item")]);
    let can = |page: &Page, block, steps| {
        edit::can_change_list_level(&page.document, page.caret(block, 0), steps)
    };
    assert!(!can(&page, 0, -1) && !can(&page, 1, 1) && can(&page, 0, 1));
    let both = page.between((0, 0), (1, 1));
    let page = page.after(|document| edit::change_list_level(document, both, 1));
    assert_eq!(lists(&page), [Some(plain(ListKind::Bullet, 1)), None]);
    let first = page.caret(0, 0);
    let page = page.after(|document| edit::change_list_level(document, first, 100));
    assert_eq!(lists(&page), [Some(plain(ListKind::Bullet, 8))]);
    assert!(!can(&page, 0, 1));
}

#[test]
fn ticking_selected_tasks_ticks_all_of_them_first() {
    let task = item(plain(ListKind::Task, 0));
    let mut page = page_of(vec![
        task,
        item(plain(ListKind::Task, 0)),
        item(plain(ListKind::Bullet, 0)),
    ]);
    let checked = |page: &Page| lists::<3>(page).map(|item| item.unwrap().checked);
    let (first, all) = (page.caret(0, 0), page.between((0, 0), (2, 1)));
    for (selection, expected) in [
        (first, [true, false, false]),
        (all, [true, true, false]),
        (all, [false, false, false]),
    ] {
        page.change(|document| edit::toggle_checked(document, selection));
        assert_eq!(checked(&page), expected);
    }
}

#[test]
fn the_first_selected_number_can_be_set() {
    let number = plain(ListKind::Number, 0);
    let page = page_of(vec![
        item(number),
        item(number),
        item(plain(ListKind::Bullet, 0)),
    ]);
    let backwards = page.between((1, 2), (0, 1));
    let mut started = page.clone();
    let after = started.change(|document| edit::set_list_start(document, backwards, Some(7)));
    let seven = ListItem {
        start: Some(7),
        ..number
    };
    assert_eq!(lists(&started), [Some(seven), Some(number)]);
    assert_eq!(after, backwards);
    for start in [None, Some(0)] {
        let back = started.after(|document| edit::set_list_start(document, backwards, start));
        assert_eq!(back.document, page.document);
    }
    let bullet = page.caret(2, 0);
    page.assert_unchanged_by(|document| edit::set_list_start(document, bullet, Some(7)));
}

#[test]
fn typing_a_marker_and_a_space_starts_a_list() {
    let checked = ListItem {
        checked: true,
        ..plain(ListKind::Task, 0)
    };
    let from = |start| ListItem {
        start: Some(start),
        ..plain(ListKind::Number, 0)
    };
    for (marker, expected) in [
        ("- ", plain(ListKind::Bullet, 0)),
        ("* ", plain(ListKind::Bullet, 0)),
        ("1. ", plain(ListKind::Number, 0)),
        ("12) ", from(12)),
        ("9999. ", from(9999)),
        ("[] ", plain(ListKind::Task, 0)),
        ("[x] ", checked),
    ] {
        let mut page = Page::of(&[&format!("{marker}rest")]);
        let caret = page.caret(0, marker.len() as u32);
        let after = page.change(typed(caret));
        assert_eq!(lists(&page), [Some(expected)], "{marker}");
        assert_eq!(page.texts(), ["rest"]);
        assert_eq!(after, page.caret(0, 0));
    }
    for text in [
        "-- ", "0. ", ". ", "1a. ", "+1. ", "99999. ", "a ", " ", "-", "-\u{a0}",
    ] {
        let page = Page::of(&[text]);
        page.assert_unchanged_by(typed(page.caret(0, page.block(0).text_length())));
    }
}

#[test]
fn headings_and_other_lists_keep_a_typed_marker() {
    let heading = page_of(vec![paragraph("1. ").styled(StyleRef::Heading(1))]);
    heading.assert_unchanged_by(typed(heading.caret(0, 3)));
    let listed = |kind, level| {
        page_of(vec![with_list(
            paragraph("[ ] "),
            plain(kind, level).to_attribute(),
        )])
    };
    let numbered = listed(ListKind::Number, 0);
    numbered.assert_unchanged_by(typed(numbered.caret(0, 4)));
    let nested = listed(ListKind::Bullet, 2);
    let nested = nested.after(typed(nested.caret(0, 4)));
    assert_eq!(lists(&nested), [Some(plain(ListKind::Task, 2))]);
}

#[test]
fn typing_an_angle_bracket_and_a_space_starts_a_quote() {
    let page = Page::of(&["> "]);
    let page = page.after(typed(page.caret(0, 2)));
    assert_eq!(page.block(0).style, StyleRef::Quote);
    assert_eq!(page.texts(), [""]);
}

#[test]
fn unknown_list_kinds_survive_what_does_not_replace_them() {
    let terms = json!({"kind": "definition", "term": 1});
    let page = page_of(vec![with_list(paragraph("item"), terms)]);
    let caret = page.caret(0, 0);
    page.assert_unchanged_by(|document| edit::change_list_level(document, caret, 1));
    page.assert_unchanged_by(|document| edit::toggle_checked(document, caret));
    page.assert_unchanged_by(|document| edit::set_list_start(document, caret, Some(2)));
    page.assert_unchanged_by(|document| edit::remove_list(document, caret));
}
