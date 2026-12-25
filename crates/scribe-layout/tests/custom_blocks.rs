#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used)]

mod support;

use scribe_core::{Content, Node, NodeKind, PageSetup, Selection, Text, attribute, edit};
use scribe_layout::{Composition, DocumentLayout, Sheet};
use scribe_scene::{GlyphRun, Layer};
use support::tables::*;
use support::*;

const LABEL: &str = "portrait (acme.ttrpg) · width: 40";

fn portrait() -> Node {
    let kind = NodeKind::Unknown("acme.ttrpg/portrait".into());
    with(Node::new(kind, Content::Leaf), "width", 40)
}

fn finished(nodes: Vec<Node>, sheet: Sheet) -> DocumentLayout {
    let mut layout = lay_out_on(&document_of(nodes), sheet);
    finish(&mut layout);
    layout
}

fn grey_runs(layout: &DocumentLayout) -> Vec<GlyphRun> {
    let runs = frame(layout).layer(Layer::Text).glyphs.clone();
    let runs = runs.into_iter();
    runs.filter(|run| run.color == PALETTE.line_numbers)
        .collect()
}

fn grey_text(layout: &DocumentLayout) -> String {
    let runs = grey_runs(layout);
    runs.iter().map(|run| &*run.text).collect()
}

#[test]
fn an_empty_block_of_an_unknown_type_shows_its_type_in_grey() {
    for sheet in [Sheet::endless(WIDTH), Sheet::pages(&PageSetup::default())] {
        let nodes = vec![plain("before"), portrait(), plain("after")];
        let mut layout = finished(nodes, sheet);
        assert_eq!(grey_text(&layout), LABEL);
        let own = layout.caret_rectangle(at(layout.document(), 1, 0)).unwrap();
        let run = &grey_runs(&layout)[0];
        assert_near(f64::from(run.origin.x), f64::from(100.0 + own.x), 1.0);
        let baseline = run.origin.y - 20.0;
        assert!((own.y..own.bottom()).contains(&baseline));
    }
}

#[test]
fn the_label_follows_the_alignment_and_is_not_text_of_the_document() {
    let centered = with(portrait(), attribute::ALIGNMENT, "center");
    let mut layout = finished(vec![centered], Sheet::endless(WIDTH));
    assert_eq!(grey_text(&layout), LABEL);
    assert!(grey_runs(&layout)[0].origin.x > 180.0);
    let id = layout.document().block_at(0).unwrap().id;
    assert_eq!(layout.paragraph(id).unwrap().layout().len().0, 0);
}

#[test]
fn a_label_gives_way_to_text_and_to_letters_that_are_being_composed() {
    let written = Node {
        content: Content::Text(Text::plain("words")),
        ..portrait()
    };
    assert_eq!(
        grey_text(&finished(vec![written], Sheet::endless(WIDTH))),
        ""
    );
    let mut layout = finished(vec![portrait()], Sheet::endless(WIDTH));
    layout.set_composition(Some(Composition {
        position: at(layout.document(), 0, 0),
        text: "かな".into(),
        caret: 2,
    }));
    assert_eq!(grey_text(&layout), "");
    layout.set_composition(None);
    assert_eq!(grey_text(&layout), LABEL);
}

#[test]
fn a_label_wraps_in_a_narrow_cell_and_makes_room_for_its_lines() {
    let mut rows = cells(&LETTERS);
    rows[0][1].text = "replaced".into();
    let mut nodes = table_nodes(None, rows);
    let index = nodes
        .iter()
        .position(|node| node.text().is_some_and(|text| text.as_str() == "replaced"))
        .unwrap();
    let cell = nodes[index].parent.unwrap();
    nodes[index] = with(portrait(), "name", "The miller of the old mill").inside(cell);
    let layout = finished(nodes, Sheet::endless(WIDTH));
    let area = layout.cell_areas(cell)[0];
    let runs = grey_runs(&layout);
    let mut lines: Vec<f32> = runs.iter().map(|run| run.origin.y).collect();
    lines.dedup();
    assert!(lines.len() > 1);
    for run in &runs {
        assert!(run.origin.x - 100.0 >= area.x);
        assert!(run.origin.y - 20.0 < area.bottom());
    }
}

#[test]
fn a_block_in_a_list_has_its_marker_instead_and_one_in_turned_text_nothing() {
    let item = with(
        portrait(),
        attribute::LIST,
        serde_json::json!({"kind": "bullet"}),
    );
    assert_eq!(grey_text(&finished(vec![item], Sheet::endless(WIDTH))), "");
    let mut rows = cells(&LETTERS);
    rows[0][0].attributes = vec![(attribute::TEXT_DIRECTION, "up")];
    let mut nodes = table_nodes(None, rows);
    let cell = nodes[3].parent.unwrap();
    nodes[3] = portrait().inside(cell);
    assert_eq!(grey_text(&finished(nodes, Sheet::endless(WIDTH))), "");
}

#[test]
fn a_label_changes_with_the_fields_of_its_block() {
    let mut layout = finished(vec![plain("before"), portrait()], Sheet::endless(WIDTH));
    let id = layout.document().block_at(1).unwrap().id;
    set(&mut layout, id, "width", "60");
    finish(&mut layout);
    assert_eq!(grey_text(&layout), "portrait (acme.ttrpg) · width: 60");
    let all = Selection {
        anchor: at(layout.document(), 0, 0),
        caret: at(layout.document(), 1, 0),
    };
    let centered = edit::set_alignment(layout.document(), all, scribe_core::Alignment::Center);
    let before = grey_runs(&layout)[0].origin.x;
    apply(&mut layout, &centered);
    finish(&mut layout);
    assert!(grey_runs(&layout)[0].origin.x > before + 50.0);
}
