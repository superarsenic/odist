#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used)]

mod support;

use scribe_core::{Node, PageSetup, Selection, StyleRef, attribute};
use scribe_layout::{Composition, DocumentLayout, Overlays, Sheet};
use scribe_scene::{Fill, Layer};
use support::tables::*;
use support::*;

fn finished(nodes: Vec<Node>, sheet: Sheet) -> DocumentLayout {
    let mut layout = lay_out_on(&document_of(nodes), sheet);
    finish(&mut layout);
    layout
}

fn drawn(layout: &DocumentLayout, scale: f32) -> Vec<Fill> {
    let overlays = Overlays::default();
    let frame = frame_with(layout, overlays, scale);
    frame.layer(Layer::Text).fills.clone()
}

fn between_words() -> Vec<Node> {
    vec![plain("before"), Node::horizontal_line(), plain("after")]
}

#[test]
fn a_line_is_as_wide_as_the_text_and_lies_between_the_paragraphs() {
    for sheet in [Sheet::endless(WIDTH), Sheet::pages(&PageSetup::default())] {
        let mut layout = finished(between_words(), sheet);
        let lines = drawn(&layout, 1.0);
        let [line] = lines.as_slice() else {
            panic!("{lines:?}");
        };
        let id = layout.document().block_at(1).unwrap().id;
        let width = layout.paragraph(id).unwrap().layout().max_width().unwrap();
        assert_near(f64::from(line.area.width), f64::from(width), 1.0);
        assert_near(f64::from(line.area.height), 1.0, 0.01);
        let caret = |layout: &mut DocumentLayout, block: usize| {
            layout
                .caret_rectangle(at(layout.document(), block, 0))
                .unwrap()
        };
        let top = line.area.y - ORIGIN.y;
        assert!(top > caret(&mut layout, 0).bottom());
        assert!(top < caret(&mut layout, 2).y);
    }
}

#[test]
fn a_line_is_never_thinner_than_a_pixel_and_can_be_told_from_the_page() {
    let layout = finished(between_words(), Sheet::endless(WIDTH));
    for scale in [1.0, 1.25, 1.5, 2.0] {
        let line = drawn(&layout, scale)[0];
        let pixels = line.area.height * scale;
        assert!(pixels > 0.99);
        assert_near(f64::from(pixels), f64::from(pixels.round()), 0.01);
        assert_ne!(line.color, PALETTE.page);
        assert_near(f64::from(line.color.alpha), 1.0, 0.0);
    }
}

#[test]
fn a_quoted_line_is_as_narrow_as_the_quote() {
    let quoted = Node::horizontal_line().styled(StyleRef::Quote);
    let layout = finished(vec![Node::horizontal_line(), quoted], Sheet::endless(WIDTH));
    let lines = drawn(&layout, 1.0);
    assert!(lines[1].area.x > lines[0].area.x);
    assert!(lines[1].area.right() < lines[0].area.right());
}

#[test]
fn the_line_with_the_caret_is_outlined_and_a_selected_one_is_shaded() {
    let layout = finished(between_words(), Sheet::endless(WIDTH));
    let line = drawn(&layout, 1.0)[0].area;
    let outline = frame_with(&layout, caret_at(at(layout.document(), 1, 0)), 1.0);
    let edges = &outline.layer(Layer::Input).fills;
    assert_eq!(edges.len(), 4);
    assert!(edges.iter().all(|edge| edge.color == PALETTE.caret));
    assert!(edges[0].area.y < line.y && edges[1].area.y > line.y);
    let without_caret = Overlays {
        selection: Some(Selection::at(at(layout.document(), 1, 0))),
        ..Overlays::default()
    };
    let between_blinks = frame_with(&layout, without_caret, 1.0);
    assert_eq!(&between_blinks.layer(Layer::Input).fills, edges);
    let beside = frame_with(&layout, caret_at(at(layout.document(), 0, 0)), 1.0);
    assert_eq!(beside.layer(Layer::Input).fills.len(), 1);
    let selection = Selection {
        anchor: at(layout.document(), 0, 2),
        caret: at(layout.document(), 2, 2),
    };
    let overlays = Overlays {
        selection: Some(selection),
        ..caret_at(selection.caret)
    };
    let selected = frame_with(&layout, overlays, 1.0);
    let shades = &selected.layer(Layer::Selection).fills;
    let is_behind = |fill: &&Fill| {
        fill.area.y < line.y && fill.area.bottom() > line.y && fill.area.width >= line.width
    };
    assert_eq!(shades.iter().filter(is_behind).count(), 1);
}

#[test]
fn a_line_in_a_turned_cell_is_turned_with_it() {
    let nodes = table_nodes(None, cells(&[&["a", "b"]]));
    let mut document = document_of(nodes);
    let cell = cell_with(&document, "a").id;
    let beside = document.block_at(0).unwrap().id;
    let insertion = scribe_core::Transaction::new(vec![scribe_core::Operation::InsertNode {
        after: Some(beside),
        node: Node::horizontal_line().inside(cell).into(),
    }]);
    document = document.apply(&insertion).unwrap();
    let mut layout = lay_out(&document);
    set(&mut layout, cell, attribute::TEXT_DIRECTION, "up");
    finish(&mut layout);
    let line = drawn(&layout, 1.0)[0].area;
    assert!(line.height > line.width);
}

#[test]
fn a_line_gives_way_to_letters_that_are_being_composed() {
    let mut layout = finished(vec![Node::horizontal_line()], Sheet::endless(WIDTH));
    layout.set_composition(Some(Composition {
        position: at(layout.document(), 0, 0),
        text: "かな".into(),
        caret: 2,
    }));
    assert_eq!(drawn(&layout, 1.0), []);
    layout.set_composition(None);
    assert_eq!(drawn(&layout, 1.0).len(), 1);
}
