#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used)]

mod support;

use odist_core::edit::{self, ContentsSetting};
use odist_core::style::ParagraphChanges;
use odist_core::{
    ChapterHeadings, Document, Id, Node, PageSetup, PagesOfHeadings, ParagraphBreak, Position,
    Selection, StyleRef, StyleSheet, Transaction, attribute,
};
use odist_layout::{Changes, DocumentLayout, Movement, Sheet};
use odist_scene::{Layer, Point};
use std::sync::Arc;
use support::*;

fn heading(level: u8, text: &str) -> Node {
    plain(text).styled(StyleRef::Heading(level))
}

fn book() -> Vec<Node> {
    vec![
        Node::contents(),
        heading(1, "First"),
        plain("words"),
        heading(2, "Second"),
        heading(4, "Hidden"),
    ]
}

fn block(layout: &DocumentLayout, index: usize) -> Id {
    layout.document().block_at(index).unwrap().id
}

fn listed(layout: &mut DocumentLayout) -> String {
    let id = block(layout, 0);
    let written = layout.paragraph(id).unwrap();
    written.layout().shown_text().to_owned()
}

fn apply(layout: &mut DocumentLayout, transaction: &Transaction) {
    let document = layout.document().apply(transaction).unwrap();
    layout.update(document, &Changes::of(transaction));
}

#[test]
fn the_headings_are_listed_down_to_the_chosen_level() {
    let mut layout = lay_out_all(&document_of(book()));
    assert_eq!(listed(&mut layout), "First\nSecond");
    let mut nodes = book();
    nodes[0] = with(Node::contents(), attribute::CONTENTS_LEVELS, 1);
    assert_eq!(listed(&mut lay_out_all(&document_of(nodes))), "First");
    let mut nodes = book();
    nodes[0] = with(Node::contents(), attribute::CONTENTS_LEVELS, 6);
    let mut layout = lay_out_all(&document_of(nodes));
    assert_eq!(listed(&mut layout), "First\nSecond\nHidden");
    let id = block(&layout, 0);
    let written = layout.paragraph(id).unwrap();
    let starts = written.layout().lines().iter().map(|line| line.runs[0].x);
    assert!(
        starts
            .collect::<Vec<_>>()
            .is_sorted_by(|one, next| one < next)
    );
}

#[test]
fn the_list_follows_every_change_of_a_heading() {
    let mut layout = lay_out_all(&document_of(book()));
    let first = Position::new(block(&layout, 1), 5);
    let typed = edit::insert_text(layout.document(), Selection::at(first), " part");
    apply(&mut layout, &typed);
    assert_eq!(listed(&mut layout), "First part\nSecond");
    finish(&mut layout);
    let words = Selection::at(Position::new(block(&layout, 2), 0));
    let styled = edit::set_style(layout.document(), words, StyleRef::Heading(1));
    apply(&mut layout, &styled);
    finish(&mut layout);
    assert_eq!(listed(&mut layout), "First part\nwords\nSecond");
    let fresh = lay_out_all(layout.document());
    assert_eq!(layout.content_height(), fresh.content_height());
}

#[test]
fn a_list_laid_out_in_the_background_from_old_headings_is_refused() {
    let mut nodes: Vec<Node> = (0..200).map(|_| plain("words")).collect();
    nodes.extend([Node::contents(), heading(1, "Old")]);
    let mut layout = lay_out(&document_of(nodes));
    let pool = Waiting::default();
    layout.continue_in_background(&pool, &no_wake());
    let title = block(&layout, 201);
    let typed = edit::insert_text(
        layout.document(),
        Selection::at(Position::new(title, 3)),
        "er",
    );
    apply(&mut layout, &typed);
    pool.finish();
    layout.take_finished();
    finish(&mut layout);
    let contents = block(&layout, 200);
    let written = layout.paragraph(contents).unwrap();
    assert_eq!(written.layout().shown_text(), "Older");
}

#[test]
fn a_point_on_an_entry_finds_its_heading_and_the_caret_stays_on_the_block() {
    for sheet in [Sheet::endless(WIDTH), Sheet::pages(&PageSetup::default())] {
        let mut layout = lay_out_on(&document_of(book()), sheet);
        finish(&mut layout);
        let contents = block(&layout, 0);
        for (line, heading) in [(0, 1), (1, 3)] {
            let area = layout.line_area(contents, line).unwrap().area;
            let left = if line == 0 { 4.0 } else { 40.0 };
            let point = Point {
                x: area.x + left,
                y: area.y + area.height / 2.0,
            };
            let (found, _) = layout.contents_entry_at(point).unwrap();
            assert_eq!(found, (layout.document().id(), block(&layout, heading)));
            let hit = layout.hit_test(point).unwrap();
            assert_eq!(hit, Position::new(contents, 0));
            let beside = Point {
                x: area.x + 400.0,
                ..point
            };
            assert!(layout.contents_entry_at(beside).is_none());
        }
    }
}

#[test]
fn every_movement_leaves_the_list() {
    let mut nodes = book();
    nodes.insert(0, plain("above"));
    let mut layout = lay_out_all(&document_of(nodes));
    let start = Position::new(block(&layout, 1), 0);
    for (movement, expected) in [
        (Movement::Left, 0),
        (Movement::WordLeft, 0),
        (Movement::Up, 0),
        (Movement::Right, 2),
        (Movement::WordRight, 2),
        (Movement::Down, 2),
        (Movement::LineEnd, 1),
    ] {
        let reached = layout.moved(start, movement, None);
        assert_eq!(reached.node, block(&layout, expected), "{movement:?}");
        assert!(layout.document().holds_position(reached), "{movement:?}");
    }
}

#[test]
fn a_long_list_goes_on_over_several_pages() {
    let mut nodes = vec![Node::contents()];
    nodes.extend((0..150).map(|number| heading(1, &format!("Heading {number}"))));
    let mut layout = lay_out_on(&document_of(nodes), Sheet::pages(&PageSetup::default()));
    finish(&mut layout);
    let contents = block(&layout, 0);
    let page_of =
        |layout: &mut DocumentLayout, line| layout.line_area(contents, line).unwrap().page.unwrap();
    assert_eq!(page_of(&mut layout, 0), 0);
    assert!(page_of(&mut layout, 149) >= 2);
}

#[test]
fn a_block_without_entries_says_what_it_is() {
    let layout = lay_out_all(&document_of(vec![Node::contents(), plain("words")]));
    let shown = frame(&layout);
    let runs = &shown.layer(Layer::Text).glyphs;
    let text: String = runs.iter().map(|run| &*run.text).collect();
    assert!(text.contains("contents"), "{text}");
}

#[test]
fn a_list_of_the_project_takes_its_own_chapter_from_the_page() {
    let other = document_of(vec![heading(1, "Other"), heading(2, "Deeper")]);
    let mut nodes = book();
    nodes[0] = Node::contents_of_project();
    let mut layout = lay_out_all(&document_of(nodes));
    assert!(layout.lists_project());
    assert_eq!(listed(&mut layout), "First\nSecond");
    let styles = StyleSheet::default();
    let headings_of = |document: &Document, name: &str| {
        ChapterHeadings::of(document, name.into(), styles.resolved())
    };
    let bare = document_of(vec![plain("words")]);
    let titled = document_of(vec![
        plain("words"),
        plain("A title").styled(StyleRef::Title),
    ]);
    let only_a_list = document_of(vec![
        plain("Contents").styled(StyleRef::Title),
        Node::contents_of_project(),
    ]);
    let headings = [
        headings_of(&only_a_list, "contents"),
        headings_of(&other, "other"),
        headings_of(&bare, "bare"),
        headings_of(&titled, "titled"),
        headings_of(layout.document(), "own"),
    ];
    assert!(layout.show_project_headings(headings.clone().into()));
    assert!(!layout.show_project_headings(headings.into()));
    let expected = "other\nOther\nDeeper\nbare\nA title\nown\nFirst\nSecond";
    assert_eq!(listed(&mut layout), expected);
    let contents = block(&layout, 0);
    let levels = layout.listed_headings(contents).into_iter();
    let levels: Vec<u8> = levels.map(|entry| entry.level).collect();
    assert_eq!(levels, [1, 2, 3, 1, 1, 1, 2, 3]);
    let on = Selection::at(Position::new(contents, 0));
    let off = ContentsSetting::ChapterTitles(false);
    let without = edit::set_contents(layout.document(), on, off);
    apply(&mut layout, &without);
    let end = Position::new(block(&layout, 1), 5);
    let typed = edit::insert_text(layout.document(), Selection::at(end), " part");
    apply(&mut layout, &typed);
    assert_eq!(listed(&mut layout), "Other\nDeeper\nFirst part\nSecond");
    let contents = block(&layout, 0);
    let area = layout.line_area(contents, 0).unwrap().area;
    let point = Point {
        x: area.x + 4.0,
        y: area.y + area.height / 2.0,
    };
    let (found, _) = layout.contents_entry_at(point).unwrap();
    assert_eq!(found, (other.id(), other.block_at(0).unwrap().id));
}

#[test]
fn every_level_wears_its_own_style() {
    let document = document_of(book());
    let mut sheet = StyleSheet::default();
    let changes = ParagraphChanges {
        font_size: Some(30.0),
        ..ParagraphChanges::default()
    };
    sheet.change(|styles| {
        styles
            .paragraphs
            .set_changes(StyleRef::Contents(2), changes);
    });
    let mut layout = lay_out_all(&document);
    let heights = |layout: &mut DocumentLayout| {
        let id = block(layout, 0);
        [0, 1].map(|line| layout.line_area(id, line).unwrap().area.height)
    };
    let before = heights(&mut layout);
    layout.set_styles(sheet.resolved().clone());
    finish(&mut layout);
    let after = heights(&mut layout);
    assert_near(before[0].into(), after[0].into(), 0.01);
    assert!(after[1] > before[1] * 1.5, "{before:?} {after:?}");
}

#[test]
fn page_numbers_stand_at_the_edge_and_never_move_the_entries() {
    let mut nodes = book();
    let long = "word ".repeat(60);
    nodes.push(heading(1, &long));
    let mut layout = lay_out_all(&document_of(nodes));
    let document = layout.document().id();
    let headings = [block(&layout, 1), block(&layout, 3), block(&layout, 5)];
    let pages = |numbers: [&str; 3]| {
        let numbers = headings.into_iter().zip(numbers);
        let numbers = numbers.map(|(id, number)| ((document, id), number.to_owned()));
        Some(Arc::new(PagesOfHeadings {
            in_chapter: Arc::new(numbers.collect()),
            widest: "0000".into(),
            ..PagesOfHeadings::default()
        }))
    };
    let edges = |layout: &DocumentLayout| {
        let shown = frame(layout);
        let runs = &shown.layer(Layer::Text).glyphs;
        let ends = |number: &str| {
            let run = runs.iter().find(|run| *run.text == *number).unwrap();
            run.origin.x
        };
        (ends("7"), ends("8"), ends("9"))
    };
    assert!(layout.show_pages_of_headings(pages(["7", "8", "9"])));
    finish(&mut layout);
    let (first, second, third) = edges(&layout);
    assert_near(first.into(), second.into(), 1.0);
    assert_near(first.into(), third.into(), 1.0);
    assert!(first > WIDTH * 0.9, "{first}");
    let height = layout.content_height();
    assert!(layout.show_pages_of_headings(pages(["1007", "1008", "1009"])));
    finish(&mut layout);
    assert_eq!(layout.content_height(), height);
}

#[test]
fn the_page_number_of_an_arabic_heading_stands_at_the_left() {
    let mut nodes = book();
    nodes.push(heading(1, "مرحبا"));
    let mut layout = lay_out_all(&document_of(nodes));
    let place = (layout.document().id(), block(&layout, 5));
    let pages = PagesOfHeadings {
        in_chapter: Arc::new([(place, "7".to_owned())].into()),
        widest: "0000".into(),
        ..PagesOfHeadings::default()
    };
    layout.show_pages_of_headings(Some(Arc::new(pages)));
    finish(&mut layout);
    let shown = frame(&layout);
    let runs = &shown.layer(Layer::Text).glyphs;
    let number = runs.iter().find(|run| *run.text == *"7").unwrap();
    assert!(number.origin.x < WIDTH * 0.2, "{}", number.origin.x);
}

#[test]
fn on_pages_the_numbers_follow_the_headings() {
    let mut nodes = book();
    nodes[3] = with(nodes[3].clone(), attribute::BREAK, "page");
    let setup = PageSetup {
        first_page_number: 5,
        ..PageSetup::default()
    };
    let mut layout = lay_out_all(&document_of(nodes));
    let numbers = |layout: &DocumentLayout| {
        let pages = layout.headings().pages.clone();
        let entries = layout.headings().of_chapter().to_vec();
        let number = |entry: &odist_core::ContentsEntry| {
            let pages = pages.as_ref()?;
            let place = (entry.document, entry.heading);
            pages.in_chapter.get(&place).cloned()
        };
        entries.iter().filter_map(number).collect::<Vec<_>>()
    };
    assert!(!layout.number_headings());
    layout.set_sheet(Sheet::pages(&setup));
    assert!(layout.number_headings());
    assert!(numbers(&layout).is_empty());
    finish(&mut layout);
    let height = layout.content_height();
    assert!(layout.number_headings());
    finish(&mut layout);
    assert_eq!(numbers(&layout), ["5", "6", "6"]);
    assert_eq!(layout.content_height(), height);
    assert!(!layout.number_headings());
    let words = Selection::at(Position::new(block(&layout, 1), 0));
    let parted = edit::insert_break(layout.document(), words, ParagraphBreak::Page, &|_| true);
    apply(&mut layout, &parted);
    layout.number_headings();
    finish(&mut layout);
    layout.number_headings();
    assert_eq!(numbers(&layout), ["6", "7", "7"]);
    layout.set_sheet(Sheet::Endless {
        width: WIDTH,
        margin: 0.0,
    });
    assert!(layout.number_headings());
    assert!(numbers(&layout).is_empty());
}
