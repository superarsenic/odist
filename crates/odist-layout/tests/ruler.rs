#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used)]

mod support;

use odist_core::{ListItem, ListKind, Node, PageSetup, attribute};
use odist_layout::{Arrangement, DocumentLayout, Indent, Paper, Ruled, Sheet, layout_units};
use serde_json::json;
use support::tables::{between, cells, table_nodes};
use support::*;

const ALL: [Indent; 3] = [Indent::Start, Indent::End, Indent::FirstLine];

fn on(sheet: Sheet, nodes: Vec<Node>) -> DocumentLayout {
    let mut layout = lay_out_on(&document_of(nodes), sheet);
    finish(&mut layout);
    layout
}

fn on_paper(nodes: Vec<Node>) -> DocumentLayout {
    on(Sheet::pages(&PageSetup::default()), nodes)
}

fn ruled(layout: &mut DocumentLayout, block: usize) -> Ruled {
    let caret = at(layout.document(), block, 0);
    layout.ruled(caret).unwrap()
}

fn indented(text: &str) -> Node {
    let node = with(plain(text), attribute::INDENT_START, 36);
    let node = with(node, attribute::INDENT_END, 24);
    with(node, attribute::FIRST_LINE_INDENT, -18)
}

#[test]
fn the_marks_stand_at_the_indents_and_are_read_back() {
    let mut layout = on_paper(vec![plain("plain"), indented("indented")]);
    let usual = ruled(&mut layout, 0);
    assert_eq!(usual.column_left, 0.0);
    assert_eq!(usual.place_of(Indent::Start), Some(0.0));
    assert_eq!(usual.place_of(Indent::End), Some(usual.column_width));
    let own = ruled(&mut layout, 1);
    let end = own.column_width - layout_units(24.0);
    let expected = [layout_units(36.0), end, layout_units(18.0)];
    for (indent, place) in ALL.into_iter().zip(expected) {
        assert_near(own.place_of(indent).unwrap().into(), place.into(), 0.01);
    }
    let read = ALL.map(|indent| own.points_at(indent, own.place_of(indent).unwrap()));
    assert_eq!(read, [Some(36.0), Some(24.0), Some(-18.0)]);
}

#[test]
fn a_mark_stays_inside_the_text() {
    let mut layout = on_paper(vec![indented("indented")]);
    let own = ruled(&mut layout, 0);
    assert_eq!(own.points_at(Indent::Start, -500.0), Some(0.0));
    assert_eq!(own.points_at(Indent::End, 5000.0), Some(0.0));
    assert_eq!(own.points_at(Indent::FirstLine, -500.0), Some(-36.0));
    for indent in ALL {
        let furthest = if indent == Indent::End { -9e3 } else { 9e3 };
        let points = own.points_at(indent, furthest).unwrap();
        assert!(points > 100.0 && layout_units(points) < own.column_width * 0.61);
    }
}

#[test]
fn text_from_right_to_left_has_its_marks_on_the_other_side() {
    let mut layout = on_paper(vec![indented("שלום עולם")]);
    let own = ruled(&mut layout, 0);
    let start = own.place_of(Indent::Start).unwrap();
    assert_near((own.column_width - start).into(), 48.0, 0.01);
    assert_near(own.place_of(Indent::End).unwrap().into(), 32.0, 0.01);
    assert!(own.place_of(Indent::FirstLine).unwrap() > start);
    assert_eq!(own.points_at(Indent::Start, start), Some(36.0));
}

#[test]
fn a_list_keeps_its_room_for_signs_and_has_no_first_line() {
    let item = ListItem::new(ListKind::Bullet, 1).to_attribute();
    let mut layout = on_paper(vec![with(plain("entry"), attribute::LIST, item)]);
    let own = ruled(&mut layout, 0);
    assert_eq!(own.place_of(Indent::FirstLine), None);
    let start = own.place_of(Indent::Start).unwrap();
    assert!(start > 20.0);
    assert_eq!(own.points_at(Indent::Start, start), Some(0.0));
    let further = start + layout_units(12.0);
    assert_eq!(own.points_at(Indent::Start, further), Some(12.0));
}

#[test]
fn the_ruler_follows_the_column_the_page_and_the_cell() {
    let setup = PageSetup {
        columns: 2,
        ..PageSetup::default()
    };
    let lines = (0..50).map(|_| plain("line")).collect();
    let mut layout = on(Sheet::pages(&setup), lines);
    let [first, second] = [0, 49].map(|block| ruled(&mut layout, block));
    assert_eq!(first.column_left, 0.0);
    assert!(second.column_left > first.column_width);
    assert_eq!(second.place_of(Indent::Start), Some(second.column_left));

    let first_is_alone = false;
    let paper = Paper::new(&PageSetup::default());
    let paper = paper.arranged(Arrangement::Facing { first_is_alone });
    let broken = with(plain("next"), attribute::BREAK, "page");
    let mut layout = on(Sheet::Pages(paper.clone()), vec![plain("one"), broken]);
    assert_eq!(ruled(&mut layout, 0).page_left, 0.0);
    let right = ruled(&mut layout, 1);
    assert!(right.page_left > paper.width);
    assert_eq!(right.column_left, right.page_left);

    let mut layout = lay_out_on(
        &between(table_nodes(None, cells(&[&["a", "b"]]))),
        Sheet::pages(&PageSetup::default()),
    );
    let [before, first, second] = [0, 1, 2].map(|block| ruled(&mut layout, block));
    let width = |ruled: &Ruled| {
        ruled.place_of(Indent::End).unwrap() - ruled.place_of(Indent::Start).unwrap()
    };
    assert!(width(&first) < width(&before) / 2.0);
    assert!(second.place_of(Indent::Start) > first.place_of(Indent::End));
}

#[test]
fn tab_stops_stand_on_the_ruler_where_their_text_begins() {
    let stops = json!([{"at": 72}, {"at": 200, "kind": "end"}]);
    let tabbed = |text| with(plain(text), attribute::TAB_STOPS, stops.clone());
    let indented = with(tabbed("\tb"), attribute::INDENT_START, 36);
    let mut layout = on_paper(vec![tabbed("a\tb"), indented, plain("\t\tc")]);
    for block in [0, 1] {
        let own = ruled(&mut layout, block);
        let caret = at(layout.document(), block, 2 - block as u32);
        let x = layout.caret_x(caret).unwrap();
        assert_near(own.place_of_tab(72.0).unwrap().into(), x.into(), 0.01);
        assert_eq!(own.tab_at(x), Some(72.0));
        assert_eq!(own.tab_at(-50.0), Some(1.0));
        assert_eq!(own.place_of_tab(2000.0), None);
    }
    let usual = ruled(&mut layout, 2);
    let caret = at(layout.document(), 2, 2);
    let places = usual.usual_tabs(&layout.tab_stops(caret));
    assert_near(
        places[1].into(),
        layout.caret_x(caret).unwrap().into(),
        0.01,
    );
    let caret = at(layout.document(), 0, 0);
    let after = usual.usual_tabs(&layout.tab_stops(caret));
    assert_eq!(after[0], usual.place_of_tab(216.0).unwrap());
}
