#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used)]

mod support;

use scribe_core::{Document, Id, Node, PageSetup, Position};
use scribe_layout::{DocumentLayout, Sheet};
use support::tables::*;
use support::*;

const HALF_A_LINE: f64 = 14.0;

fn middle(layout: &mut DocumentLayout, position: Position) -> f64 {
    let caret = layout.caret_rectangle(position).unwrap();
    layout.top() + f64::from(caret.y + caret.height / 2.0)
}

fn column_of(layout: &mut DocumentLayout, position: Position) -> u8 {
    let written = layout.paragraph(position.node).unwrap();
    let line = written.layout().line_at(position.offset);
    layout.line_area(position.node, line).unwrap().column
}

fn text_at(layout: &DocumentLayout, position: Position) -> String {
    let node = layout.document().node(position.node).unwrap();
    node.text().unwrap().as_str().to_owned()
}

fn beside(layout: &mut DocumentLayout, from: Position, right: bool) -> Option<Position> {
    let y = middle(layout, from);
    layout.column_beside(from, right, y)
}

fn place_of(document: &Document, text: &str) -> Position {
    at(document, block_of(document, text), 0)
}

#[test]
fn the_column_beside_is_reached_on_the_same_line_of_the_same_page() {
    let document = chapter(2500);
    let setup = PageSetup {
        columns: 3,
        ..PageSetup::default()
    };
    let mut layout = lay_out_on(&document, Sheet::pages(&setup));
    finish(&mut layout);
    let start = at(&document, 1, 0);
    let height = middle(&mut layout, start);
    let mut place = start;
    for column in 1..3 {
        place = layout.column_beside(place, true, height).unwrap();
        assert_eq!(column_of(&mut layout, place), column);
        assert!((middle(&mut layout, place) - height).abs() <= HALF_A_LINE);
    }
    assert_eq!(layout.column_beside(place, true, height), None);
    for _ in 1..3 {
        place = layout.column_beside(place, false, height).unwrap();
    }
    assert_eq!(place, start);
    assert_eq!(layout.column_beside(start, false, height), None);
}

#[test]
fn an_empty_column_and_text_without_pages_have_nothing_beside_them() {
    let document = document_of(vec![plain("one"), plain("two")]);
    let setup = PageSetup {
        columns: 2,
        ..PageSetup::default()
    };
    let start = at(&document, 0, 0);
    let mut paged = lay_out_on(&document, Sheet::pages(&setup));
    let reached = beside(&mut paged, start, true);
    let column = reached.map(|place| column_of(&mut paged, place));
    assert!(matches!(column, None | Some(1)), "{column:?}");
    let mut pageless = lay_out(&document);
    assert_eq!(beside(&mut pageless, start, true), None);
}

#[test]
fn the_cell_beside_is_reached_at_the_same_height() {
    let mut nodes = table_nodes(None, cells(&[&["a1", "b1", "c1"], &["d", "e", "f"]]));
    for name in ["a", "b"] {
        let first = nodes
            .iter()
            .position(|node| {
                node.text()
                    .is_some_and(|text| text.as_str() == format!("{name}1"))
            })
            .unwrap();
        let cell: Id = nodes[first].parent.unwrap();
        let more = [2, 3].map(|line| plain(&format!("{name}{line}")).inside(cell));
        let _: Vec<Node> = nodes.splice(first + 1..first + 1, more).collect();
    }
    let document = between(nodes);
    let mut layout = lay_out(&document);
    let start = place_of(&document, "a2");
    let height = middle(&mut layout, start);
    let second = layout.column_beside(start, true, height).unwrap();
    assert_eq!(text_at(&layout, second), "b2");
    let third = layout.column_beside(second, true, height).unwrap();
    assert_eq!(text_at(&layout, third), "c1");
    assert_eq!(layout.column_beside(third, true, height), None);
    let back = layout.column_beside(third, false, height).unwrap();
    let back = layout.column_beside(back, false, height).unwrap();
    assert_eq!(text_at(&layout, back), "a2");
    let outside = place_of(&document, "before");
    assert_eq!(beside(&mut layout, outside, true), None);
}

#[test]
fn a_column_beside_a_merged_cell_comes_after_all_that_it_covers() {
    let wide = NewCell {
        text: "wide".into(),
        attributes: vec![("colspan", "2")],
    };
    let rows = vec![
        vec![wide, NewCell::from("last")],
        vec!["d".into(), "e".into(), "f".into()],
    ];
    let document = between(table_nodes(None, rows));
    let mut layout = lay_out(&document);
    let wide = place_of(&document, "wide");
    let reached = beside(&mut layout, wide, true).unwrap();
    assert_eq!(text_at(&layout, reached), "last");
    let back = beside(&mut layout, reached, false).unwrap();
    assert_eq!(text_at(&layout, back), "wide");
}

#[test]
fn only_lines_wholly_in_view_are_listed() {
    let document = document_of(
        (0..60)
            .map(|index| plain(&format!("line {index}")))
            .collect(),
    );
    let mut layout = lay_out_all(&document);
    let all = layout.whole_lines_in_view(0.0, 0.0);
    assert_eq!(all[0], at(&document, 0, 0));
    let first = layout.caret_rectangle(all[0]).unwrap();
    layout.scroll_by(f64::from(first.y + first.height / 2.0));
    let shown = layout.whole_lines_in_view(0.0, 0.0);
    assert_eq!(shown[0], at(&document, 1, 0));
    for place in &shown {
        let caret = layout.caret_rectangle(*place).unwrap();
        assert!(caret.y >= 0.0 && f64::from(caret.bottom()) <= layout.view_height());
    }
    let last = document.block_index(shown.last().unwrap().node).unwrap();
    assert_eq!(shown.len(), last);
    let after = at(&document, last + 1, 0);
    let hidden = layout.caret_rectangle(after).unwrap();
    assert!(f64::from(hidden.bottom()) > layout.view_height());
}

#[test]
fn every_line_of_a_wrapped_paragraph_is_listed_by_its_start() {
    let document = document_of(vec![plain(&"some words ".repeat(40))]);
    let layout = lay_out_all(&document);
    let shown = layout.whole_lines_in_view(0.0, 0.0);
    assert!(shown.len() > 2);
    assert_eq!(shown[0], at(&document, 0, 0));
    assert!(shown.is_sorted_by_key(|place| place.offset));
}

#[test]
fn room_at_an_edge_is_kept_only_while_there_is_more_to_scroll() {
    const ROOM: f32 = 60.0;
    let lines = (0..60).map(|index| plain(&format!("line {index}")));
    let mut layout = lay_out_all(&document_of(lines.collect()));
    let near = |layout: &DocumentLayout| layout.whole_lines_in_view(ROOM, ROOM);
    let all = layout.whole_lines_in_view(0.0, 0.0);
    assert_eq!(near(&layout)[0], all[0]);
    assert!(near(&layout).len() < all.len());
    for distance in [200.0, f64::MAX] {
        layout.scroll_by(distance);
        let shown = near(&layout);
        let top = layout.top();
        for place in [shown[0], *shown.last().unwrap()] {
            layout.reveal(place, ROOM, ROOM);
            assert!((layout.top() - top).abs() < f64::EPSILON);
        }
    }
    let end = layout.whole_lines_in_view(0.0, 0.0);
    assert_eq!(near(&layout).last(), end.last());
}
