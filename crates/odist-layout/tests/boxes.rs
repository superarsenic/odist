#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used)]

mod support;

use odist_core::edit;
use odist_core::style::{BoxChanges, BoxEdge, BoxStyleRef};
use odist_core::{
    ColorChoice, Document, Id, Node, NodeKind, PageSetup, Position, Rgb, Selection, StyleSheet,
    Transaction, attribute,
};
use odist_layout::{Changes, DocumentLayout, Sheet};
use odist_scene::{Color, Layer, Point, Rectangle};
use support::*;

const PADDING: f32 = 14.0;

fn boxed(kind: &str) -> Node {
    with(
        Node::container(NodeKind::Callout),
        attribute::CALLOUT_KIND,
        kind,
    )
}

fn sheets() -> [Sheet; 2] {
    [Sheet::endless(WIDTH), Sheet::pages(&PageSetup::default())]
}

fn four_with_a_box_around_two(kind: &str) -> (Document, Id) {
    let callout = boxed(kind);
    let id = callout.id;
    let nodes = vec![
        plain("before"),
        callout,
        plain("one").inside(id),
        plain("two").inside(id),
        plain("after"),
    ];
    (document_of(nodes), id)
}

fn line(layout: &mut DocumentLayout, block: usize) -> Rectangle {
    let id = layout.document().block_at(block).unwrap().id;
    layout.line_area(id, 0).unwrap().area
}

fn contains(outer: Rectangle, inner: Rectangle) -> bool {
    outer.x <= inner.x
        && outer.y <= inner.y
        && outer.right() >= inner.right() - 0.01
        && outer.bottom() >= inner.bottom() - 0.01
}

fn set(layout: &mut DocumentLayout, node: Id, name: &str, value: &str) {
    let before = layout.document().node(node).unwrap();
    let from = before.attributes.get(name).cloned();
    let change = Transaction::new(vec![odist_core::Operation::SetAttribute {
        node,
        name: name.into(),
        from,
        to: Some(value.into()),
    }]);
    apply(layout, &change);
}

fn apply(layout: &mut DocumentLayout, transaction: &Transaction) {
    let document = layout.document().apply(transaction).unwrap();
    layout.update(document, &Changes::of(transaction));
}

fn fills(layout: &DocumentLayout, layer: Layer) -> Vec<odist_scene::Fill> {
    frame(layout).layer(layer).fills.clone()
}

#[test]
fn a_box_is_drawn_around_its_paragraphs() {
    for sheet in sheets() {
        let (document, id) = four_with_a_box_around_two("note");
        let mut layout = lay_out_on(&document, sheet);
        let areas = layout.box_areas(id);
        assert_eq!(areas.len(), 1);
        let area = areas[0];
        let lines: Vec<Rectangle> = (0..4).map(|block| line(&mut layout, block)).collect();
        assert!(contains(area, lines[1]) && contains(area, lines[2]));
        assert_eq!(lines[1].x, lines[0].x + PADDING);
        assert_eq!(lines[1].width, lines[0].width - 2.0 * PADDING);
        assert!(lines[2].y >= lines[1].bottom());
        assert!(lines[0].bottom() <= area.y && lines[3].y >= area.bottom());
        assert!((area.bottom() - lines[2].bottom() - 8.0).abs() < 0.02);
        let second = at(&document, 2, 0);
        let middle = Point {
            x: lines[2].x,
            y: lines[2].y + 5.0,
        };
        assert_eq!(layout.hit_test(middle), Some(second));
        assert_eq!(layout.caret_rectangle(second).unwrap().x, lines[2].x);
        let glyphs = frame(&layout).layer(Layer::Text).glyphs.clone();
        let two = glyphs.iter().find(|run| &*run.text == "two").unwrap();
        assert_eq!(two.origin.x, 100.0 + lines[2].x);
        assert_eq!(fills(&layout, Layer::Shading).len(), 1);
        assert_eq!(fills(&layout, Layer::Borders).len(), 1);

        let labelled = lines[1].y - area.y;
        set(&mut layout, id, attribute::CALLOUT_KIND, "sidebar");
        let bare = line(&mut layout, 1).y - layout.box_areas(id)[0].y;
        assert_eq!(bare, 8.0);
        assert!(bare < labelled - 5.0);
    }
}

#[test]
fn a_long_label_wraps_and_pushes_the_text_down() {
    for sheet in sheets() {
        let (document, id) = four_with_a_box_around_two("sidebar");
        let mut layout = lay_out_on(&document, sheet);
        assert_eq!(layout.box_label_area(id), None);
        let bare = line(&mut layout, 1).y;
        set(&mut layout, id, attribute::CALLOUT_TITLE, "Aside");
        let label = layout.box_label_area(id).unwrap();
        assert!(contains(layout.box_areas(id)[0], label));
        assert!((line(&mut layout, 1).y - bare - label.height).abs() < 0.05);
        let inside = Point {
            x: label.x + 3.0,
            y: label.y + 3.0,
        };
        assert_eq!(layout.box_label_at(inside), Some(id));
        let outside = Point {
            y: label.bottom() + 1.0,
            ..inside
        };
        assert_eq!(layout.box_label_at(outside), None);
        let long = "many words ".repeat(40);
        set(&mut layout, id, attribute::CALLOUT_TITLE, &long);
        let longer = layout.box_label_area(id).unwrap();
        assert!(longer.height > 2.0 * label.height);
        assert!(line(&mut layout, 1).y >= longer.bottom() - 0.05);
    }
}

#[test]
fn a_box_longer_than_a_page_continues_on_the_next_one() {
    let callout = boxed("tip");
    let id = callout.id;
    let mut nodes = vec![callout];
    nodes.extend((0..81).map(|_| plain("line").inside(id)));
    let mut layout = lay_out_on(&document_of(nodes), sheets()[1].clone());
    let areas = layout.box_areas(id);
    assert!(areas.len() >= 2);
    for (page, area) in areas.iter().enumerate() {
        let page = layout.page_area(u32::try_from(page).unwrap()).unwrap();
        assert!(contains(page, *area));
    }
    for block in 0..81 {
        let line = line(&mut layout, block);
        let around = areas.iter().filter(|area| contains(**area, line));
        assert_eq!(around.count(), 1, "{block}");
    }
    layout.scroll_to(f64::from(areas[1].y) + 100.0);
    assert!(!fills(&layout, Layer::Shading).is_empty());
}

#[test]
fn a_box_that_begins_above_the_view_is_still_drawn() {
    let callout = boxed("tip");
    let id = callout.id;
    let mut nodes = vec![callout];
    nodes.extend((0..200).map(|_| plain("line").inside(id)));
    for sheet in sheets() {
        let mut layout = lay_out_on(&document_of(nodes.clone()), sheet);
        layout.scroll_to(2_000.0);
        let shading = fills(&layout, Layer::Shading);
        assert!(!shading.is_empty());
        assert!(shading.iter().any(|fill| fill.area.bottom() > 100.0));
    }
}

#[test]
fn boxes_in_boxes_are_set_in_twice_and_drawn_above() {
    let outer = boxed("note");
    let inner = boxed("warning").inside(outer.id);
    let (outside, inside) = (outer.id, inner.id);
    let nodes = vec![
        outer,
        plain("one").inside(outside),
        inner,
        plain("two").inside(inside),
        plain("after"),
    ];
    for sheet in sheets() {
        let mut layout = lay_out_on(&document_of(nodes.clone()), sheet);
        let (outer, inner) = (layout.box_areas(outside)[0], layout.box_areas(inside)[0]);
        assert!(contains(outer, inner));
        assert_eq!(
            line(&mut layout, 1).x,
            line(&mut layout, 2).x + 2.0 * PADDING
        );
        let shading = fills(&layout, Layer::Shading);
        assert_eq!(shading.len(), 2);
        assert!(shading[0].area.height > shading[1].area.height);
    }
}

#[test]
fn the_look_of_a_box_changes_its_text() {
    let (document, id) = four_with_a_box_around_two("note");
    let mut layout = lay_out_all(&document);
    let laid_out = layout.paragraphs_laid_out();
    let plain_height = line(&mut layout, 1).height;
    let mut sheet = StyleSheet::default();
    let change = |sheet: &mut StyleSheet, changes: BoxChanges| {
        sheet.change(|styles| styles.boxes.set_changes(BoxStyleRef::Note, changes));
    };
    let navy = Rgb {
        red: 0,
        green: 0,
        blue: 90,
    };
    let changes = BoxChanges {
        size_tenths: Some(Some(220)),
        background: Some(Some(ColorChoice::Exact(navy))),
        edge: Some(BoxEdge::Box),
        bold: Some(true),
        ..BoxChanges::default()
    };
    change(&mut sheet, changes);
    layout.set_styles(sheet.resolved().clone());
    finish(&mut layout);
    assert!(layout.paragraphs_laid_out() >= laid_out);
    assert!(line(&mut layout, 1).height > 1.5 * plain_height);
    assert_eq!(line(&mut layout, 0).height, plain_height);
    let shading = fills(&layout, Layer::Shading);
    assert_eq!(shading[0].color, Color::rgb(0, 0, 90));
    assert_eq!(fills(&layout, Layer::Borders).len(), 4);
    let frame = frame(&layout);
    let runs = &frame.layer(Layer::Text).glyphs;
    let color_of = |text: &str| runs.iter().find(|run| &*run.text == text).unwrap().color;
    assert_eq!(color_of("one"), PALETTE.page);
    assert_eq!(color_of("before"), PALETTE.text);
    set(&mut layout, id, attribute::CALLOUT_COLOR, "green");
    let tinted = fills(&layout, Layer::Shading)[0].color;
    assert!(tinted.green > tinted.red && tinted.red > 0.8);
    set(&mut layout, id, attribute::CALLOUT_COLOR, "#00005a");
    let own_navy = fills(&layout, Layer::Shading)[0].color;
    assert!(own_navy.blue > own_navy.red && own_navy.red > 0.8);
}

#[test]
fn a_new_colour_of_a_box_lays_no_paragraph_out() {
    let (document, id) = four_with_a_box_around_two("note");
    let mut layout = lay_out_all(&document);
    let laid_out = layout.paragraphs_laid_out();
    let before = fills(&layout, Layer::Shading)[0].color;
    set(&mut layout, id, attribute::CALLOUT_COLOR, "red");
    assert_ne!(fills(&layout, Layer::Shading)[0].color, before);
    assert_eq!(layout.paragraphs_laid_out(), laid_out);
}

#[test]
fn a_letter_in_a_long_box_places_only_its_paragraph() {
    let callout = boxed("tip");
    let id = callout.id;
    let mut nodes = vec![callout];
    nodes.extend((0..1_000).map(|_| plain("some words").inside(id)));
    let document = document_of(nodes);
    let mut layout = lay_out_on(&document, sheets()[1].clone());
    finish(&mut layout);
    let (laid_out, placed) = (layout.paragraphs_laid_out(), layout.items_placed());
    let caret = Selection::at(at(&document, 500, 3));
    apply(&mut layout, &edit::insert_text(&document, caret, "x"));
    assert_eq!(layout.paragraphs_laid_out(), laid_out + 1);
    assert_eq!(layout.items_placed(), placed + 1);
}

#[test]
fn a_box_of_an_item_with_columns_is_as_wide_as_one() {
    let (document, id) = four_with_a_box_around_two("tip");
    let two = PageSetup {
        columns: 2,
        ..PageSetup::default()
    };
    let mut layout = lay_out_on(&document, Sheet::pages(&two));
    let narrow = layout.box_areas(id)[0].width;
    let caret = Selection::at(at(&document, 1, 0));
    let wide = edit::set_text_columns(&document, caret, Some(1));
    apply(&mut layout, &wide);
    assert!(layout.box_areas(id)[0].width > 2.0 * narrow);
    let area = layout.box_areas(id)[0];
    assert!(contains(area, line(&mut layout, 1)));
}

#[test]
fn up_and_down_keep_the_place_across_the_edge_of_a_box() {
    let (document, _) = four_with_a_box_around_two("note");
    let mut layout = lay_out_all(&document);
    let from = at(&document, 0, 3);
    let x = layout.caret_x(from);
    let down = layout.moved(from, odist_layout::Movement::Down, x);
    let carets = [from, down].map(|position: Position| layout.caret_rectangle(position).unwrap().x);
    assert_eq!(down.node, at(&document, 1, 0).node);
    assert!((carets[0] - carets[1]).abs() < 10.0);
    assert!(down.offset.0 < 3);
}

#[test]
fn a_block_of_an_extension_has_a_frame_and_its_fields_have_labels() {
    for sheet in sheets() {
        let titled = |kind: &str, title: &str| {
            let node = Node::container(NodeKind::from_name(kind));
            with(node, attribute::CALLOUT_TITLE, title)
        };
        let block = with(
            titled("acme.ttrpg/monster", "Monster"),
            attribute::CALLOUT_KIND,
            "sidebar",
        );
        let named = titled(NodeKind::FIELD, "").inside(block.id);
        let traits = titled(NodeKind::FIELD, "Traits").inside(block.id);
        let (block_id, named_id, traits_id) = (block.id, named.id, traits.id);
        let nodes = vec![
            plain("before"),
            block,
            named,
            plain("Goblin").inside(named_id),
            traits,
            plain("Sneaky").inside(traits_id),
            plain("after"),
        ];
        let mut layout = lay_out_on(&document_of(nodes), sheet);
        let area = layout.box_areas(block_id)[0];
        let lines: Vec<Rectangle> = (0..4).map(|block| line(&mut layout, block)).collect();
        assert!(contains(area, lines[1]) && contains(area, lines[2]));
        assert_eq!(lines[1].x, lines[0].x + PADDING);
        assert_eq!(lines[2].x, lines[1].x);
        assert_eq!(layout.box_label_area(named_id), None);
        let title = layout.box_label_area(block_id).unwrap();
        let label = layout.box_label_area(traits_id).unwrap();
        assert!(lines[1].y >= title.bottom() - 0.05);
        assert!(label.y >= lines[1].bottom() && lines[2].y >= label.bottom() - 0.05);
        let on_label = Point {
            x: label.x + 3.0,
            y: label.y + 3.0,
        };
        assert_eq!(layout.box_label_at(on_label), None);
        assert_eq!(fills(&layout, Layer::Shading).len(), 1);
    }
}
