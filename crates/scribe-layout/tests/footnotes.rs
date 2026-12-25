#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used)]

mod support;

use scribe_core::edit;
use scribe_core::{
    Document, Id, Marks, Node, NodeKind, Position, Selection, Transaction, attribute,
};
use scribe_layout::{Changes, DocumentLayout, Movement};
use scribe_scene::{Layer, Point, Rectangle};
use support::notes::*;
use support::tables::apply;
use support::*;

fn middle(area: Rectangle) -> Point {
    Point {
        x: area.x + area.width / 2.0,
        y: area.y + area.height / 2.0,
    }
}

fn chapter_with_two_notes() -> (Document, Vec<Id>) {
    let notes = ids(2);
    let body = vec![
        with_marks("some words", &notes[..1], " and more"),
        with_marks("other words", &notes[1..], ""),
    ];
    let texts = [vec![note_text("the first note")], vec![note_text("two")]];
    let texts = notes.iter().copied().zip(texts).collect();
    (with_notes(body, texts), notes)
}

#[test]
fn notes_stand_below_the_text_and_a_line_with_their_numbers_beside_them() {
    let (document, notes) = chapter_with_two_notes();
    let mut layout = lay_out_all(&document);
    let last = layout.line_area(at(&document, 1, 0).node, 0).unwrap().area;
    let rules = layout.notes_rule_areas();
    assert_eq!(rules.len(), 1);
    let mut above = rules[0].bottom();
    assert!(rules[0].y > last.bottom() && rules[0].width > 50.0);
    for note in notes {
        let paragraph = first_of(&document, note);
        let number = layout.footnote_number_area(paragraph).unwrap();
        let text = layout.caret_rectangle(Position::new(paragraph, 0)).unwrap();
        assert!(number.right() < text.x && number.x >= 0.0);
        assert!(text.y > above);
        above = text.bottom();
        assert_eq!(layout.footnote_number_at(middle(number)), Some(note));
        assert_eq!(layout.footnote_number_at(middle(text)), None);
    }
    let shown = frame(&layout);
    let lines = &shown.layer(Layer::Borders).fills;
    assert!(lines.iter().any(|fill| fill.color == PALETTE.line_numbers));
}

#[test]
fn a_chapter_without_notes_has_no_line_for_them() {
    let layout = lay_out_all(&chapter(100));
    assert!(layout.notes_rule_areas().is_empty());
}

#[test]
fn a_mark_shows_its_number_without_making_the_line_higher() {
    let notes = ids(10);
    let body = notes.iter().map(|note| with_marks("word", &[*note], ""));
    let texts = notes.iter().map(|note| (*note, vec![note_text("note")]));
    let document = with_notes(body.chain([plain("word")]).collect(), texts.collect());
    let mut layout = lay_out_all(&document);
    let area = |layout: &mut DocumentLayout, block| {
        layout.footnote_mark_area(at(&document, block, 4)).unwrap()
    };
    let (one, ten) = (area(&mut layout, 0), area(&mut layout, 9));
    assert!(ten.width > 1.5 * one.width);
    let height = |layout: &mut DocumentLayout, block| {
        let node = at(&document, block, 0).node;
        layout.line_area(node, 0).unwrap().area.height
    };
    assert_eq!(height(&mut layout, 0), height(&mut layout, 10));
    assert_eq!(layout.footnote_mark_at(middle(one)), Some(notes[0]));
    assert_eq!(layout.footnote_mark_at(Point { x: 1.0, y: 60.0 }), None);
    let shown = frame(&layout);
    assert!(shown.layer(Layer::Shading).fills.is_empty());
}

#[test]
fn a_new_note_renumbers_the_ones_after_it_and_undo_brings_them_back() {
    let (document, notes) = chapter_with_two_notes();
    let mut layout = lay_out_all(&document);
    let before = frame(&layout);
    let place = Selection::at(at(&document, 0, 2));
    let insertion = edit::insert_footnote(&document, place, &Marks::default());
    apply(&mut layout, &insertion);
    finish(&mut layout);
    let fresh = lay_out_all(layout.document());
    assert_eq!(frame(&layout), frame(&fresh));
    assert_ne!(frame(&layout), before);
    assert_eq!(layout.numbers().footnote(notes[1]), Some(3));
    apply(
        &mut layout,
        &Transaction::new(insertion.inverted_operations().collect()),
    );
    finish(&mut layout);
    assert_eq!(frame(&layout), before);
}

#[test]
fn removing_the_last_mark_of_a_paragraph_removes_its_note() {
    let (document, _) = chapter_with_two_notes();
    let mut layout = lay_out_all(&document);
    let end = Selection::at(at(&document, 1, 12));
    let removal = edit::delete_backward(&document, end, 1);
    apply(&mut layout, &edit::settled(&document, removal));
    finish(&mut layout);
    assert_eq!(layout.document().block_count(), 3);
    assert_eq!(frame(&layout), frame(&lay_out_all(layout.document())));
}

#[test]
fn typing_in_a_note_lays_out_only_that_paragraph() {
    let (document, notes) = chapter_with_two_notes();
    let mut layout = lay_out_all(&document);
    let laid_out = layout.paragraphs_laid_out();
    let place = Position::new(first_of(&document, notes[0]), 3);
    let typed = edit::insert_text(&document, Selection::at(place), "x");
    apply(&mut layout, &typed);
    assert_eq!(layout.paragraphs_laid_out(), laid_out + 1);
    assert!(layout.is_finished());
    let caret = layout.caret_rectangle(place).unwrap();
    let hit = Point {
        x: caret.x + 0.5,
        y: caret.y + 3.0,
    };
    assert_eq!(layout.hit_test(hit), Some(place));
}

#[test]
fn the_caret_moves_from_the_text_into_the_notes_and_over_a_mark() {
    let (document, notes) = chapter_with_two_notes();
    let mut layout = lay_out_all(&document);
    let before = at(&document, 1, 11);
    let after = layout.moved(before, Movement::Right, None);
    assert_eq!(after, at(&document, 1, 12));
    let below = layout.moved(before, Movement::Down, None);
    assert_eq!(below.node, first_of(&document, notes[0]));
}

#[test]
fn the_number_of_a_note_that_starts_with_a_list_stands_outside_the_list() {
    let note = Id::generate();
    let entry = with(
        note_text("entry"),
        attribute::LIST,
        serde_json::json!({"kind": "number", "level": 0}),
    );
    let body = vec![with_marks("words", &[note], "")];
    let document = with_notes(body, vec![(note, vec![entry])]);
    let mut layout = lay_out_all(&document);
    let paragraph = first_of(&document, note);
    let number = layout.footnote_number_area(paragraph).unwrap();
    let marker = layout.marker_area(paragraph).unwrap();
    assert!(number.right() < marker.x && number.x >= 0.0);
}

#[test]
fn the_number_of_a_note_in_hebrew_stands_on_the_right() {
    let note = Id::generate();
    let body = vec![with_marks("שלום", &[note], "")];
    let document = with_notes(body, vec![(note, vec![note_text("עולם")])]);
    let mut layout = lay_out_all(&document);
    let paragraph = first_of(&document, note);
    let number = layout.footnote_number_area(paragraph).unwrap();
    let text = layout.caret_rectangle(Position::new(paragraph, 0)).unwrap();
    assert!(number.x > text.x && number.right() <= WIDTH);
}

#[test]
fn a_paragraph_that_no_longer_starts_its_note_loses_the_number() {
    let note = Id::generate();
    let holder = Node::container(NodeKind::Notes);
    let footnote = Node {
        id: note,
        ..Node::container(NodeKind::Footnote).inside(holder.id)
    };
    let first = note_text("first").inside(note);
    let new = note_text("new").inside(note);
    let start = [with_marks("text", &[note], ""), holder, footnote];
    let chapter = |blocks: &[Node]| document_of([&start, blocks].concat());
    let mut layout = lay_out_all(&chapter(std::slice::from_ref(&first)));
    let document = chapter(&[new, first]);
    layout.update(document.clone(), &Changes::unknown());
    finish(&mut layout);
    assert_eq!(frame(&layout), frame(&lay_out_all(&document)));
}
