use crate::page::Page;
use crate::sample::{build, container, image, paragraph};
use scribe_core::edit::{self, is_followed_by_body};
use scribe_core::{Document, Id, NodeKind, ParagraphBreak, Selection, StyleRef, Transaction};

fn broken(selection: Selection, kind: ParagraphBreak) -> impl Fn(&Document) -> Transaction {
    move |document| edit::insert_break(document, selection, kind, &is_followed_by_body)
}

fn unbroken(selection: Selection) -> impl Fn(&Document) -> Transaction {
    move |document| edit::remove_breaks(document, selection)
}

fn breaks(page: &Page) -> Vec<Option<ParagraphBreak>> {
    page.document
        .blocks()
        .map(|node| node.own_break())
        .collect()
}

fn with_a_box(texts_before: &[&str], texts_inside: &[&str]) -> (Page, Id) {
    let callout = container(NodeKind::Callout);
    let id = callout.id;
    let before = texts_before.iter().map(|text| paragraph(text));
    let inside = texts_inside.iter().map(|text| paragraph(text).inside(id));
    let nodes = before.chain([callout]).chain(inside).collect();
    (build(nodes).unwrap().into(), id)
}

#[test]
fn a_break_marks_the_paragraph_at_the_caret_and_goes_away_again() {
    let page = Page::of(&["one", "two words"]);
    let caret = page.caret(1, 0);
    let marked = page.after(broken(caret, ParagraphBreak::Page));
    assert_eq!(breaks(&marked), [None, Some(ParagraphBreak::Page)]);
    let section = marked.after(broken(caret, ParagraphBreak::Section));
    assert_eq!(breaks(&section), [None, Some(ParagraphBreak::Section)]);
    let again = marked.after(broken(caret, ParagraphBreak::Page));
    assert_eq!(again.document, page.document);
}

#[test]
fn a_break_in_the_text_takes_the_rest_of_the_paragraph_along() {
    let mut page = Page::of(&["one", "two words"]);
    let caret = page.change(broken(page.caret(1, 4), ParagraphBreak::Page));
    assert_eq!(page.texts(), ["one", "two ", "words"]);
    assert_eq!(breaks(&page), [None, None, Some(ParagraphBreak::Page)]);
    assert_eq!(caret, page.caret(2, 0));
}

#[test]
fn the_first_paragraph_gets_an_empty_one_before_its_break() {
    let page = Page::of(&["one", "two"]);
    let page = page.after(broken(page.caret(0, 0), ParagraphBreak::Page));
    assert_eq!(page.texts(), ["", "one", "two"]);
    assert_eq!(breaks(&page), [None, Some(ParagraphBreak::Page), None]);
}

#[test]
fn a_break_replaces_the_selected_text() {
    let page = Page::of(&["one", "two", "three"]);
    let selection = page.between((0, 1), (2, 2));
    let page = page.after(broken(selection, ParagraphBreak::PageSection));
    assert_eq!(page.texts(), ["o", "ree"]);
    assert_eq!(breaks(&page), [None, Some(ParagraphBreak::PageSection)]);
}

#[test]
fn a_break_at_the_end_of_a_heading_is_followed_by_body_text() {
    let heading = paragraph("one").styled(StyleRef::Heading(1));
    let page: Page = build(vec![heading]).unwrap().into();
    let page = page.after(broken(page.caret(0, 3), ParagraphBreak::Page));
    assert_eq!(page.block(1).style, StyleRef::Body);
    assert_eq!(breaks(&page), [None, Some(ParagraphBreak::Page)]);
}

#[test]
fn a_box_carries_the_break_of_all_its_text() {
    let (page, callout) = with_a_box(&["one"], &["two", "three"]);
    let caret = page.caret(2, 2);
    let marked = page.after(broken(caret, ParagraphBreak::Page));
    let of_box = |page: &Page| page.document.node(callout).unwrap().own_break();
    assert_eq!(marked.texts(), ["one", "two", "three"]);
    assert_eq!(of_box(&marked), Some(ParagraphBreak::Page));
    assert_eq!(breaks(&marked), [None; 3]);
    let again = marked.after(broken(caret, ParagraphBreak::Page));
    assert_eq!(again.document, page.document);
    assert_eq!(marked.after(unbroken(caret)).document, page.document);
}

#[test]
fn nothing_breaks_before_a_box_or_an_image_that_comes_first() {
    let (page, _) = with_a_box(&[], &["one", "two"]);
    let caret = page.caret(1, 0);
    assert!(!edit::can_insert_break(&page.document, caret));
    page.assert_unchanged_by(broken(caret, ParagraphBreak::Page));
    let page: Page = build(vec![image(), image()]).unwrap().into();
    assert!(!edit::can_insert_break(&page.document, page.caret(0, 0)));
    let marked = page.after(broken(page.caret(1, 0), ParagraphBreak::Page));
    assert_eq!(breaks(&marked), [None, Some(ParagraphBreak::Page)]);
}

#[test]
fn breaks_are_removed_from_every_selected_paragraph() {
    let page = Page::of(&["one", "two", "three"]);
    let marked = page
        .after(broken(page.caret(1, 0), ParagraphBreak::Page))
        .after(broken(page.caret(2, 0), ParagraphBreak::PageSection));
    let all = page.whole(0, 2);
    assert_eq!(marked.after(unbroken(all)).document, page.document);
    page.assert_unchanged_by(unbroken(all));
}
