#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used)]

mod support;

use odist_core::{Document, Id, Node, NodeKind, PageSetup, Position, attribute};
use odist_layout::{Arrangement, DocumentLayout, Movement, Paper, Sheet};
use odist_scene::{Frame, Layer, Point, Rectangle};
use support::notes::{ids, note_text, with_marks, with_notes};
use support::tables::{cells, table_nodes};
use support::*;

const IN_PAIRS: Arrangement = Arrangement::Facing {
    first_is_alone: false,
};
const AS_IN_A_BOOK: Arrangement = Arrangement::Facing {
    first_is_alone: true,
};
const HIGH_ENOUGH_FOR_ALL: f32 = 100_000.0;
const WORDS: &str = "several words that together fill more than one line of a column on the page ";

fn mixed_chapter() -> Document {
    let notes = ids(2);
    let callout = with(Node::container(NodeKind::Callout), "kind", "tip");
    let inside = callout.id;
    let mut nodes = vec![plain("The first paragraph")];
    nodes.push(with_marks(WORDS, &notes[..1], WORDS));
    nodes.extend((0..12).map(|_| with(plain(&WORDS.repeat(12)), attribute::COLUMNS, 2)));
    nodes.push(callout);
    nodes.extend((0..9).map(|_| plain(&WORDS.repeat(9)).inside(inside)));
    let rows: Vec<Vec<String>> = (0..60)
        .map(|row| vec![format!("row {row}"), WORDS.repeat(2)])
        .collect();
    let rows: Vec<Vec<&str>> = rows
        .iter()
        .map(|row| row.iter().map(String::as_str).collect())
        .collect();
    let rows: Vec<&[&str]> = rows.iter().map(Vec::as_slice).collect();
    let mut table = table_nodes(None, cells(&rows));
    table[1] = with(table[1].clone(), "header", "true");
    nodes.extend(table);
    nodes.push(with(plain("On a new page"), attribute::BREAK, "page"));
    nodes.push(with_marks(WORDS, &notes[1..], WORDS));
    nodes.extend((0..9).map(|_| plain(&WORDS.repeat(9))));
    let texts = [WORDS.repeat(3), WORDS.repeat(120)];
    let notes = notes.into_iter().zip(texts);
    with_notes(
        nodes,
        notes
            .map(|(id, text)| (id, vec![note_text(&text)]))
            .collect(),
    )
}

fn sheet(arrangement: Arrangement) -> Sheet {
    Sheet::Pages(Paper::new(&PageSetup::default()).arranged(arrangement))
}

fn arranged(document: &Document, arrangement: Arrangement) -> DocumentLayout {
    let mut layout = lay_out_on(document, sheet(arrangement));
    finish(&mut layout);
    layout
}

fn pages(layout: &DocumentLayout) -> Vec<Rectangle> {
    let count = layout.page_count().unwrap().pages;
    let pages = (0..count).map(|page| layout.page_area(page).unwrap());
    pages.collect()
}

fn lines(layout: &mut DocumentLayout) -> Vec<(Position, u32, Rectangle)> {
    let blocks: Vec<Id> = layout.document().blocks().map(|node| node.id).collect();
    let mut lines = Vec::new();
    for node in blocks {
        let starts: Vec<_> = layout.paragraph(node).unwrap().layout().lines().to_vec();
        for (index, line) in starts.iter().enumerate() {
            let shown = layout.line_area(node, index).unwrap();
            let offset = line.start;
            lines.push((Position { node, offset }, shown.page.unwrap(), shown.area));
        }
    }
    lines
}

fn on_their_pages(layout: &DocumentLayout, frame: &Frame) -> Vec<(Layer, String, usize, Point)> {
    let pages = pages(layout);
    let placed = |x: f32, y: f32| {
        let (x, y) = (x - ORIGIN.x, y - ORIGIN.y);
        let page = pages
            .iter()
            .position(|page| page.contains(Point { x, y }))
            .unwrap();
        let from = Point {
            x: x - pages[page].x,
            y: y - pages[page].y,
        };
        (page, from)
    };
    let mut things = Vec::new();
    for (layer, content) in frame.layers() {
        for run in &content.glyphs {
            let (page, at) = placed(run.origin.x, run.origin.y);
            things.push((layer, run.text.to_string(), page, at));
        }
        for fill in content.fills.iter().filter(|_| layer != Layer::Sheets) {
            let area = fill.area;
            let (page, at) = placed(area.x + area.width / 2.0, area.y + area.height / 2.0);
            things.push((layer, format!("{:?}", fill.color), page, at));
        }
    }
    things
}

#[test]
fn pages_stand_in_pairs_with_the_first_one_alone_or_not() {
    let document = mixed_chapter();
    let single = pages(&arranged(&document, Arrangement::OnePerRow));
    assert!(single.len() > 5);
    assert!(single.iter().all(|page| page.x == single[0].x));
    for (arrangement, before) in [(IN_PAIRS, 0), (AS_IN_A_BOOK, 1)] {
        let layout = arranged(&document, arrangement);
        let pages = pages(&layout);
        assert_eq!(pages.len(), single.len());
        for (index, page) in pages.iter().enumerate() {
            let is_right = (index + before) % 2 == 1;
            assert_eq!(page.x > single[0].right() - 1.0, is_right);
            assert_near(page.y.into(), single[(index + before) / 2].y.into(), 0.01);
        }
        let last = pages.last().unwrap();
        assert!(layout.content_height() > f64::from(last.bottom()));
        assert!(layout.content_height() < f64::from(last.bottom() + 60.0));
    }
}

#[test]
fn every_page_looks_the_same_in_every_arrangement() {
    let document = mixed_chapter();
    let mut single = arranged(&document, Arrangement::OnePerRow);
    single.set_view_height(HIGH_ENOUGH_FOR_ALL);
    let expected = on_their_pages(&single, &frame(&single));
    let kinds = [
        Layer::Text,
        Layer::Shading,
        Layer::PageNumbers,
        Layer::RepeatedRows,
    ];
    for kind in kinds {
        assert!(
            expected.iter().any(|(layer, ..)| *layer == kind),
            "{kind:?}"
        );
    }
    for arrangement in [IN_PAIRS, AS_IN_A_BOOK] {
        let laid_out = single.paragraphs_laid_out();
        single.set_sheet(sheet(arrangement));
        assert_eq!(single.paragraphs_laid_out(), laid_out);
        let shown = on_their_pages(&single, &frame(&single));
        assert_eq!(shown.len(), expected.len());
        for (one, other) in shown.iter().zip(&expected) {
            assert_eq!((&one.0, &one.1, one.2), (&other.0, &other.1, other.2));
            assert_near(one.3.x.into(), other.3.x.into(), 1.01);
            assert_near(one.3.y.into(), other.3.y.into(), 1.01);
        }
    }
}

#[test]
fn every_line_is_found_where_it_is_shown() {
    let document = mixed_chapter();
    for arrangement in [Arrangement::OnePerRow, IN_PAIRS, AS_IN_A_BOOK] {
        let mut layout = arranged(&document, arrangement);
        for (position, page, area) in lines(&mut layout) {
            let sheet = layout.page_area(page).unwrap();
            assert!(area.x >= sheet.x && area.x < sheet.right());
            assert!(area.y >= sheet.y && area.bottom() <= sheet.bottom());
            let point = Point {
                x: area.x + 1.0,
                y: area.y + area.height / 2.0,
            };
            assert_eq!(layout.hit_test(point), Some(position));
            let caret = layout.caret_rectangle(position).unwrap();
            assert_near(caret.x.into(), area.x.into(), 0.01);
        }
    }
}

#[test]
fn a_view_that_shows_a_part_draws_both_pages_of_a_row() {
    let document = mixed_chapter();
    let mut layout = arranged(&document, IN_PAIRS);
    let right = layout.page_area(3).unwrap();
    layout.scroll_to(f64::from(right.y + 200.0));
    let shown = frame(&layout);
    let sheets = &shown.layer(Layer::Sheets).fills;
    assert_eq!(sheets.len(), 4);
    let top = layout.top();
    layout.set_sheet(sheet(IN_PAIRS));
    assert_eq!(layout.top(), top);
}

#[test]
fn the_line_at_the_top_stays_when_the_arrangement_changes() {
    let document = mixed_chapter();
    let from_page = |layout: &DocumentLayout| layout.page_area(2).unwrap().y;
    for arrangement in [IN_PAIRS, AS_IN_A_BOOK] {
        let mut layout = arranged(&document, Arrangement::OnePerRow);
        let third = layout.page_area(2).unwrap();
        layout.scroll_to(f64::from(third.y + 300.0));
        assert_near(from_page(&layout).into(), -300.0, 0.1);
        layout.set_sheet(sheet(arrangement));
        assert_near(from_page(&layout).into(), -300.0, 0.1);
    }
}

#[test]
fn up_and_down_go_through_the_text_and_not_across_the_pages() {
    let document = document_of(vec![plain(&WORDS.repeat(120))]);
    let mut layout = arranged(&document, IN_PAIRS);
    let start = at(&document, 0, 0);
    let lines = lines(&mut layout);
    let mut caret = start;
    for (expected, ..) in &lines[1..] {
        caret = layout.moved(caret, Movement::Down, Some(0.0));
        assert_eq!(caret, *expected);
    }
    assert!(layout.page_of(caret) >= Some(1));
    for (expected, ..) in lines.iter().rev().skip(1) {
        caret = layout.moved(caret, Movement::Up, Some(0.0));
        assert_eq!(caret, *expected);
    }
}

#[test]
fn numbers_and_bars_stand_outside_both_pages() {
    let document = mixed_chapter();
    for arrangement in [IN_PAIRS, AS_IN_A_BOOK] {
        let mut layout = arranged(&document, arrangement);
        layout.set_view_height(HIGH_ENOUGH_FOR_ALL);
        let (left, right) = (layout.page_area(2), layout.page_area(3));
        let (one, other) = (left.unwrap(), right.unwrap());
        let (from, to) = (one.x.min(other.x), one.right().max(other.right()));
        let frame = numbers_at(&layout, 1.0, &NUMBERS);
        let is_outside = |x: f32| x < from + ORIGIN.x || x > to + ORIGIN.x;
        let numbers = &frame.layer(Layer::LineNumbers).glyphs;
        let bars = &frame.layer(Layer::ParagraphBars).fills;
        assert!(numbers.iter().all(|run| is_outside(run.origin.x)));
        assert!(bars.iter().all(|bar| is_outside(bar.area.x)));
        assert!(bars.iter().any(|bar| bar.area.x < from + ORIGIN.x));
        assert!(bars.iter().any(|bar| bar.area.x > to + ORIGIN.x));
        let room = layout.room_beside_sheet(true);
        let furthest = bars.iter().map(|bar| bar.area.x).fold(0.0, f32::max);
        assert!(furthest < to + ORIGIN.x + room.right);
    }
}
