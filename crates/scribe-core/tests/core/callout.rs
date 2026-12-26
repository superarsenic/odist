use crate::page::Page;
use crate::sample::{build, container, paragraph};
use scribe_core::edit::{self, Side, is_followed_by_body};
use scribe_core::style::BoxStyleRef;
use scribe_core::{
    ColorChoice, Document, Id, Marks, NamedColor, NodeKind, ParagraphBreak, Selection, Transaction,
    attribute,
};

fn toggled(selection: Selection, style: BoxStyleRef) -> impl Fn(&Document) -> Transaction {
    move |document| edit::toggle_callout(document, selection, style)
}

fn taken_out(selection: Selection) -> impl Fn(&Document) -> Transaction {
    move |document| edit::remove_callout(document, selection)
}

fn boxed(page: &Page, first: usize, last: usize) -> Page {
    page.after(toggled(page.whole(first, last), BoxStyleRef::Note))
}

fn kinds(page: &Page) -> Vec<String> {
    let kind_of = |parent: Id| {
        let holder = page.document.node(parent)?;
        let kind = holder.attributes.get(attribute::CALLOUT_KIND)?;
        kind.as_str().map(str::to_owned)
    };
    let blocks = page.document.blocks();
    blocks
        .map(|block| block.parent.and_then(kind_of).unwrap_or_default())
        .collect()
}

fn callout_count(page: &Page) -> usize {
    let nodes = page.document.roots().iter();
    nodes
        .filter(|id| page.document.node(**id).unwrap().kind == NodeKind::Callout)
        .count()
}

#[test]
fn paragraphs_are_boxed_restyled_and_taken_out() {
    let mut page = Page::of(&["one", "two", "three"]);
    let original = page.document.clone();
    page.change(toggled(page.whole(0, 1), BoxStyleRef::Tip));
    assert_eq!(kinds(&page), ["tip", "tip", ""]);
    assert_eq!(page.block(0).parent, page.block(1).parent);
    page.change(toggled(page.caret(1, 0), BoxStyleRef::Warning));
    assert_eq!(kinds(&page), ["warning", "warning", ""]);
    page.change(toggled(page.caret(0, 0), BoxStyleRef::Warning));
    assert_eq!(page.document, original);
}

#[test]
fn the_whole_document_can_be_one_box() {
    let page = boxed(&Page::of(&["one", "two"]), 0, 1);
    assert_eq!(kinds(&page), ["note", "note"]);
    let page = page.after(taken_out(page.caret(1, 0)));
    assert_eq!(callout_count(&page), 0);
}

#[test]
fn a_selection_that_ends_before_the_text_of_a_paragraph_leaves_it_out() {
    let page = Page::of(&["one", "two"]);
    let selection = page.between((0, 0), (1, 0));
    let page = page.after(toggled(selection, BoxStyleRef::Note));
    assert_eq!(kinds(&page), ["note", ""]);
}

#[test]
fn a_table_goes_into_a_box_as_a_whole_and_holds_boxes_in_its_cells() {
    let page = Page::of(&["before", "after"]);
    let caret = page.caret(0, 0);
    let page = page.after(|document| edit::insert_table(document, caret, 1, 2));
    let page = page.after(toggled(page.caret(1, 0), BoxStyleRef::Tip));
    assert_eq!(kinds(&page), ["", "tip", "", ""]);
    let across = page.between((0, 0), (2, 0));
    let page = page.after(toggled(across, BoxStyleRef::Sidebar));
    assert_eq!(kinds(&page), ["sidebar", "tip", "", ""]);
    let callout = page.block(0).parent.unwrap();
    assert!(page.document.is_within(page.block(2).id, callout));
    assert_eq!(page.block(3).parent, None);
    let page = page.after(taken_out(page.caret(0, 0)));
    assert_eq!(kinds(&page), ["", "tip", "", ""]);
}

#[test]
fn a_box_around_text_and_notes_only_takes_the_text() {
    let page = Page::of(&["one", "two"]);
    let caret = page.caret(0, 3);
    let page = page.after(|document| edit::insert_footnote(document, caret, &Marks::default()));
    let last = page.document.block_count() - 1;
    let selection = page.between((0, 1), (last, 0));
    let page = page.after(toggled(selection, BoxStyleRef::Note));
    assert!(page.block(0).parent.is_some());
    assert_eq!(page.block(0).parent, page.block(1).parent);
    assert!(
        page.document
            .footnote_holding(page.block(last).id)
            .is_some()
    );
}

#[test]
fn enter_on_an_empty_last_paragraph_leaves_the_box() {
    let mut page = boxed(&Page::of(&["one"]), 0, 0);
    let enter = |selection| {
        move |document: &Document| edit::break_paragraph(document, selection, &is_followed_by_body)
    };
    let caret = page.change(enter(page.caret(0, 3)));
    assert_eq!(kinds(&page), ["note", "note"]);
    let caret = page.change(enter(caret));
    assert_eq!(kinds(&page), ["note", ""]);
    assert_eq!(caret, page.caret(1, 0));
}

#[test]
fn paragraphs_are_added_above_and_below_a_box() {
    let mut page = boxed(&Page::of(&["one"]), 0, 0);
    let beside = |selection, side| {
        move |document: &Document| edit::insert_beside_callout(document, selection, side)
    };
    let caret = page.change(beside(page.caret(0, 0), Side::Before));
    assert_eq!(kinds(&page), ["", "note"]);
    assert_eq!(caret, page.caret(0, 0));
    let caret = page.change(beside(page.caret(1, 0), Side::After));
    assert_eq!(kinds(&page), ["", "note", ""]);
    assert_eq!(caret, page.caret(2, 0));
    page.assert_unchanged_by(beside(caret, Side::After));
}

#[test]
fn columns_and_breaks_move_onto_the_box_and_back() {
    let page = Page::of(&["one", "two", "three"]);
    let two = page.whole(1, 2);
    let start = page.caret(1, 0);
    let page = page
        .after(|document| edit::set_text_columns(document, two, Some(2)))
        .after(|document| {
            edit::insert_break(document, start, ParagraphBreak::Page, &is_followed_by_body)
        });
    let around = boxed(&page, 1, 2);
    let callout = around.block(1).parent.unwrap();
    let callout = around.document.node(callout).unwrap();
    assert_eq!(callout.columns(), Some(2));
    assert_eq!(callout.own_break(), Some(ParagraphBreak::Page));
    assert_eq!(around.block(1).columns(), None);
    assert_eq!(around.block(1).own_break(), None);
    let out = around.after(taken_out(start));
    assert_eq!(out.document, page.document);
}

#[test]
fn a_box_keeps_its_own_label() {
    let page = boxed(&Page::of(&["one", "two"]), 0, 0);
    let caret = page.caret(0, 0);
    let callout = page.block(0).parent.unwrap();
    let named = |title: &'static str| {
        move |document: &Document| {
            edit::set_callout_title(document, caret, callout, title, Some("Note"))
        }
    };
    let title = |page: &Page| {
        let callout = page.document.node(callout).unwrap();
        callout.attributes.get(attribute::CALLOUT_TITLE).cloned()
    };
    let renamed = page.after(named("  Note: <mind>\nthe gap "));
    assert_eq!(title(&renamed), Some("Note: <mind> the gap".into()));
    assert_eq!(renamed.after(named("Note")).document, page.document);
    assert_eq!(renamed.after(named(" ")).document, page.document);
    page.assert_unchanged_by(named("Note"));
    let tip = renamed.after(toggled(caret, BoxStyleRef::Tip));
    assert_eq!(title(&tip), title(&renamed));
}

#[test]
fn one_box_gets_a_colour_of_its_own_and_loses_it() {
    let page = boxed(&Page::of(&["one", "two"]), 0, 0);
    let colored = |selection, color| {
        move |document: &Document| edit::set_callout_color(document, selection, color)
    };
    let red = Some(ColorChoice::Named(NamedColor::Red));
    let tinted = page.after(colored(page.caret(0, 0), red));
    let callout = tinted.block(0).parent.unwrap();
    let callout = tinted.document.node(callout).unwrap();
    assert_eq!(
        callout.attributes.get(attribute::CALLOUT_COLOR).unwrap(),
        "red"
    );
    let plain = tinted.after(colored(page.caret(0, 0), None));
    assert_eq!(plain.document, page.document);
    page.assert_unchanged_by(colored(page.caret(1, 0), red));
}

#[test]
fn notes_are_never_boxed_together() {
    let mut page = Page::of(&["one"]);
    for _ in 0..2 {
        let caret = page.caret(0, 0);
        page.change(|document| edit::insert_footnote(document, caret, &Marks::default()));
    }
    let both = page.whole(1, 2);
    assert!(!edit::can_toggle_callout(&page.document, both));
    page.assert_unchanged_by(toggled(both, BoxStyleRef::Note));
}

fn nested_in(levels: usize) -> Option<Page> {
    let mut parent = None;
    let mut nodes = Vec::new();
    for _ in 0..levels {
        let callout = container(NodeKind::Callout).inside(parent);
        parent = Some(callout.id);
        nodes.push(callout);
    }
    nodes.extend([paragraph("one").inside(parent), paragraph("two")]);
    build(nodes).ok().map(Into::into)
}

#[test]
fn a_box_is_refused_only_where_nesting_ends() {
    let deepest = (0..).take_while(|levels| nested_in(*levels).is_some());
    let deepest = deepest.last().unwrap();
    let full = nested_in(deepest).unwrap();
    assert!(!edit::can_toggle_callout(&full.document, full.whole(0, 1)));
    full.assert_unchanged_by(toggled(full.whole(0, 1), BoxStyleRef::Note));
    let page = nested_in(deepest - 1).unwrap();
    let page = page.after(toggled(page.whole(0, 1), BoxStyleRef::Note));
    assert_eq!(kinds(&page)[1], "note");
}

#[test]
fn a_box_without_a_kind_counts_as_a_note() {
    let callout = container(NodeKind::Callout);
    let nodes = vec![paragraph("boxed").inside(callout.id), callout];
    let page = Page::from(build(nodes).unwrap());
    let caret = page.caret(0, 0);
    let has = |style| edit::has_callout_style(&page.document, caret, style);
    assert!(has(BoxStyleRef::Note));
    assert!(!has(BoxStyleRef::Tip));
    let page = page.after(toggled(caret, BoxStyleRef::Note));
    assert_eq!(callout_count(&page), 0);
}
