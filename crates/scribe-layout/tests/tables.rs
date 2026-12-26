#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used)]

mod support;

use scribe_core::edit::{self, Side};
use scribe_core::style::{BoxChanges, BoxStyleRef, Shading, TablePart, TableStyle};
use scribe_core::{
    CellSide, Id, Node, NodeKind, PageSetup, Position, Selection, StyleSheet, attribute,
};
use scribe_layout::{DocumentLayout, Movement, Overlays, PulledSize, Sheet, TableBorder};
use scribe_scene::{Color, Layer, LinePattern, Point, Rectangle};
use support::tables::*;
use support::*;

const LONG: &str = "several words that do not fit on a single line of a narrow cell";

fn contains(outer: Rectangle, inner: Rectangle) -> bool {
    outer.x <= inner.x
        && outer.y <= inner.y
        && outer.right() >= inner.right() - 0.01
        && outer.bottom() >= inner.bottom() - 0.01
}

fn middle(area: Rectangle) -> Point {
    Point {
        x: area.x + area.width / 2.0,
        y: area.y + area.height / 2.0,
    }
}

fn caret(layout: &mut DocumentLayout, text: &str) -> Rectangle {
    let position = at(layout.document(), block_of(layout.document(), text), 0);
    layout.caret_rectangle(position).unwrap()
}

fn hit(layout: &mut DocumentLayout, point: Point) -> String {
    let node = layout.hit_test(point).unwrap().node;
    text_of(layout, node)
}

fn text_of(layout: &DocumentLayout, node: Id) -> String {
    let node = layout.document().node(node).unwrap();
    node.text().unwrap().as_str().to_owned()
}

fn row_of(layout: &DocumentLayout, row: usize) -> Id {
    table_in(layout.document()).row_id(row).unwrap()
}

fn spanning(text: &str, name: &'static str) -> NewCell {
    NewCell {
        attributes: vec![(name, "2")],
        ..NewCell::from(text)
    }
}

#[test]
fn cells_are_laid_out_side_by_side() {
    let mut layout = lay_out_all(&letters());
    let area = |layout: &DocumentLayout, text| cell_area(layout, text);
    let (first, second) = (area(&layout, "aaa"), area(&layout, "bbb"));
    let below = area(&layout, "ddd");
    assert_eq!(second.x, first.right());
    assert_eq!(second.y, first.y);
    assert_near(below.y.into(), first.bottom().into(), 0.01);
    assert_eq!(caret(&mut layout, "aaa").y, caret(&mut layout, "bbb").y);
    for text in LETTERS.concat() {
        let cell = area(&layout, text);
        assert!(contains(cell, caret(&mut layout, text)));
        assert_eq!(hit(&mut layout, middle(cell)), text);
    }
    assert!(caret(&mut layout, "after").y >= area(&layout, "iii").bottom());
    assert!(caret(&mut layout, "before").bottom() <= first.y);
    assert_near(area(&layout, "ccc").right().into(), WIDTH.into(), 0.01);
}

#[test]
fn long_text_wraps_and_makes_its_row_taller() {
    let mut layout = lay_out_all(&letters());
    let before = cell_area(&layout, "aaa").height;
    let document = layout.document().clone();
    let caret = Selection::at(at(&document, block_of(&document, "bbb"), 0));
    apply(&mut layout, &edit::insert_text(&document, caret, LONG));
    let long = format!("{LONG}bbb");
    assert!(cell_area(&layout, "aaa").height > 2.0 * before);
    assert_eq!(
        cell_area(&layout, &long).height,
        cell_area(&layout, "aaa").height
    );
    assert_near(
        cell_area(&layout, "ddd").y.into(),
        cell_area(&layout, &long).bottom().into(),
        0.01,
    );
}

#[test]
fn merged_cells_span_their_rows_and_columns() {
    let rows = vec![
        vec![spanning("wide", attribute::COLUMN_SPAN), "c".into()],
        vec![
            NewCell {
                text: LONG.into(),
                attributes: vec![(attribute::ROW_SPAN, "2")],
            },
            "e".into(),
            "f".into(),
        ],
        vec!["h".into(), "i".into()],
    ];
    let mut layout = lay_out_all(&between(table_nodes(None, rows)));
    let area = |layout: &DocumentLayout, text| cell_area(layout, text);
    let wide = area(&layout, "wide");
    assert_near(wide.width.into(), f64::from(WIDTH) * 2.0 / 3.0, 0.01);
    assert_eq!(area(&layout, "c").x, wide.right());
    let tall = area(&layout, LONG);
    let (upper, lower) = (area(&layout, "e"), area(&layout, "h"));
    assert_eq!(tall.y, upper.y);
    assert_near(tall.bottom().into(), lower.bottom().into(), 0.01);
    assert_eq!(upper.height, area(&layout, "f").height);
    assert!(lower.height > upper.height);
    let low_inside = Point {
        x: tall.x + 5.0,
        y: tall.bottom() - 2.0,
    };
    assert_eq!(hit(&mut layout, low_inside), LONG);
    assert_eq!(hit(&mut layout, middle(lower)), "h");
    let from = at(layout.document(), block_of(layout.document(), "wide"), 1);
    let moved = |layout: &mut DocumentLayout, from, to| layout.moved(from, to, Some(300.0));
    let e = moved(&mut layout, from, Movement::Down);
    assert_eq!(text_of(&layout, e.node), "e");
    let up = moved(&mut layout, e, Movement::Up);
    assert_eq!(text_of(&layout, up.node), "wide");
}

#[test]
fn a_changed_row_moves_the_end_of_the_cell_that_spans_it() {
    let rows = vec![
        vec![
            NewCell {
                text: LONG.into(),
                attributes: vec![(attribute::ROW_SPAN, "2")],
            },
            "b".into(),
        ],
        vec!["d".into()],
        vec!["e".into(), "f".into()],
    ];
    let mut layout = lay_out_on(
        &between(table_nodes(None, rows)),
        scribe_layout::Sheet::endless(300.0),
    );
    finish(&mut layout);
    let before = cell_area(&layout, LONG);
    let document = layout.document().clone();
    let caret = Selection::at(at(&document, block_of(&document, "b"), 0));
    let enter = edit::insert_text(&document, caret, "two\u{2028}lines ");
    apply(&mut layout, &enter);
    let after = cell_area(&layout, LONG);
    assert_near(after.height.into(), before.height.into(), 0.01);
    assert_near(
        cell_area(&layout, "e").y.into(),
        after.bottom().into(),
        0.01,
    );
    assert_near(
        cell_area(&layout, "d").bottom().into(),
        after.bottom().into(),
        0.01,
    );
}

#[test]
fn text_moves_to_the_middle_or_bottom_of_a_taller_row() {
    let mut layout = lay_out_all(&letters());
    let row = row_of(&layout, 0);
    set(&mut layout, row, attribute::ROW_HEIGHT, "90");
    let area = cell_area(&layout, "aaa");
    assert_eq!(area.height, 120.0);
    let top = caret(&mut layout, "aaa").y;
    let cell = cell_with(layout.document(), "aaa").id;
    set(&mut layout, cell, attribute::VERTICAL_ALIGNMENT, "middle");
    let centre = middle(caret(&mut layout, "aaa")).y;
    assert_near(centre.into(), middle(area).y.into(), 1.0);
    set(&mut layout, cell, attribute::VERTICAL_ALIGNMENT, "bottom");
    let bottom = caret(&mut layout, "aaa");
    assert_near((area.bottom() - bottom.bottom()).into(), 5.0, 1.0);
    assert_eq!(hit(&mut layout, middle(bottom)), "aaa");
    let written = frame(&layout).layer(Layer::Text).glyphs.clone();
    let baseline = |text: &str| written.iter().find(|run| &*run.text == text);
    assert!(baseline("aaa").unwrap().origin.y > baseline("bbb").unwrap().origin.y + 50.0);
    set(&mut layout, cell, attribute::VERTICAL_ALIGNMENT, "top");
    assert_eq!(caret(&mut layout, "aaa").y, top);
}

#[test]
fn a_table_in_a_cell_is_laid_out_within_it() {
    let mut nodes = table_nodes(None, cells(&LETTERS));
    let holder = nodes
        .iter()
        .find(|node| node.text().is_some_and(|text| text.as_str() == "eee"));
    let holder = holder.unwrap().parent;
    nodes.extend(table_nodes(holder, cells(&[&["1", "2"], &["3", "4"]])));
    let mut layout = lay_out_all(&between(nodes));
    let outer = cell_area(&layout, "eee");
    for text in ["1", "2", "3", "4"] {
        let inner = cell_area(&layout, text);
        assert!(contains(outer, inner));
        assert_eq!(hit(&mut layout, middle(inner)), text);
    }
    assert!(caret(&mut layout, "eee").bottom() <= cell_area(&layout, "1").y);
    assert_eq!(cell_area(&layout, "ddd").height, outer.height);
    let mut position = at(layout.document(), block_of(layout.document(), "eee"), 0);
    let x = layout.caret_x(position);
    for expected in ["1", "3", "hhh", "after"] {
        position = layout.moved(position, Movement::Down, x);
        assert_eq!(text_of(&layout, position.node), expected);
    }
    for expected in ["hhh", "3", "1", "eee", "bbb", "before"] {
        position = layout.moved(position, Movement::Up, x);
        assert_eq!(text_of(&layout, position.node), expected);
    }
}

#[test]
fn widths_alignment_and_indent_place_the_table() {
    let mut layout = lay_out_all(&letters());
    let table = table_in(layout.document()).id();
    let across = |layout: &DocumentLayout| {
        let (first, last) = (cell_area(layout, "aaa"), cell_area(layout, "ccc"));
        (first.x, last.right())
    };
    set(
        &mut layout,
        table,
        attribute::COLUMN_WIDTHS,
        "1000,1000,3000",
    );
    assert_eq!(across(&layout), (0.0, 300.0));
    assert_near(cell_area(&layout, "bbb").width.into(), 60.0, 0.01);
    set(&mut layout, table, attribute::TABLE_ALIGNMENT, "center");
    assert_eq!(across(&layout), (150.0, 450.0));
    let second = middle(cell_area(&layout, "bbb"));
    assert_eq!(hit(&mut layout, second), "bbb");
    set(&mut layout, table, attribute::TABLE_ALIGNMENT, "end");
    assert_eq!(across(&layout), (300.0, 600.0));
    set(&mut layout, table, attribute::TABLE_ALIGNMENT, "start");
    set(&mut layout, table, attribute::TABLE_INDENT, "1000");
    assert_eq!(across(&layout), (60.0, 360.0));
}

#[test]
fn padding_moves_the_text_and_makes_the_row_taller() {
    let mut layout = lay_out_all(&letters());
    let (area, letter) = (cell_area(&layout, "aaa"), caret(&mut layout, "aaa"));
    let cell = cell_with(layout.document(), "aaa").id;
    set(&mut layout, cell, attribute::PADDING, "15 6 30 24");
    let (wider, moved) = (cell_area(&layout, "aaa"), caret(&mut layout, "aaa"));
    assert_near((moved.x - letter.x).into(), 24.0, 0.01);
    assert_near((moved.y - letter.y).into(), 15.0, 0.01);
    assert_near((wider.height - area.height).into(), 50.0, 0.01);
    assert_near(
        cell_area(&layout, "ddd").y.into(),
        wider.bottom().into(),
        0.01,
    );
}

#[test]
fn only_the_chosen_paragraphs_keep_their_full_colour() {
    let layout = lay_out_all(&letters());
    let document = layout.document();
    let block = document.block_at(block_of(document, "eee")).unwrap().id;
    let shown_in = |in_full_color| {
        let overlays = Overlays {
            in_full_color,
            ..Overlays::default()
        };
        let frame = frame_with(&layout, overlays, 1.0);
        let runs = &frame.layer(Layer::Text).glyphs;
        let strong = runs.iter().filter(|run| run.color.alpha == 1.0);
        strong.map(|run| run.text.to_string()).collect::<Vec<_>>()
    };
    let around_the_table = 2;
    assert_eq!(shown_in(None).len(), 9 + around_the_table);
    let caret = Selection::at(Position::new(block, 1));
    assert_eq!(shown_in(Some(caret)), ["eee"]);
}

#[test]
fn guides_are_kept_apart_from_printed_borders() {
    let mut layout = lay_out_all(&letters());
    let fills = |layout: &DocumentLayout| frame(layout).layer(Layer::Borders).fills.clone();
    assert_eq!(fills(&layout).len(), 9 * 4);
    assert!(fills(&layout).iter().all(|fill| fill.color == line_color()));
    let table = table_in(layout.document()).id();
    set(&mut layout, table, attribute::TABLE_BORDERS, "none");
    let bare = frame(&layout);
    assert!(bare.layer(Layer::Borders).fills.is_empty());
    assert!(bare.layer(Layer::HiddenBorders).lines.is_empty());
    let overlays = Overlays {
        table_guides: true,
        ..Overlays::default()
    };
    let guided = frame_with(&layout, overlays, 1.0);
    let lines = &guided.layer(Layer::HiddenBorders).lines;
    assert_eq!(lines.len(), 9 * 4);
    assert_eq!(lines[0].pattern, LinePattern::Dotted);
    assert!(guided.layer(Layer::Borders).fills.is_empty());
}

#[test]
fn borders_are_drawn_with_their_own_style_thickness_and_colour() {
    let mut layout = lay_out_all(&letters());
    let cell = cell_with(layout.document(), "eee").id;
    let area = cell_area(&layout, "eee");
    set(
        &mut layout,
        cell,
        CellSide::Top.border_attribute(),
        "solid 3.00 #c00000",
    );
    set(
        &mut layout,
        cell,
        CellSide::Left.border_attribute(),
        "dashed 1.50 #0000ff",
    );
    let frame = frame(&layout);
    let borders = frame.layer(Layer::Borders);
    let is_red = |fill: &&scribe_scene::Fill| fill.color == Color::rgb(192, 0, 0);
    let red: Vec<_> = borders.fills.iter().filter(is_red).collect();
    assert_eq!(red.len(), 2);
    assert_eq!(red[0].area, red[1].area);
    assert_eq!(red[0].area.height, 4.0);
    assert_near(red[0].area.width.into(), area.width.into(), 5.0);
    assert_near(red[0].area.y.into(), f64::from(area.y) + 20.0, 2.0);
    assert_eq!(borders.lines.len(), 2);
    assert_eq!(borders.lines[0], borders.lines[1]);
    assert_eq!(borders.lines[0].pattern, LinePattern::Dashed);
    assert_eq!(borders.lines[0].area.width, 2.0);
    assert_near(
        borders.lines[0].area.x.into(),
        f64::from(area.x) + 100.0,
        2.0,
    );
}

#[test]
fn one_side_of_a_merged_cell_can_have_different_borders() {
    let rows = vec![
        vec![spanning("wide", attribute::COLUMN_SPAN)],
        vec![
            NewCell {
                attributes: vec![(CellSide::Top.border_attribute(), "dashed 1.50 #0000ff")],
                ..NewCell::from("left")
            },
            "right".into(),
        ],
    ];
    let layout = lay_out_all(&between(table_nodes(None, rows)));
    let half = cell_area(&layout, "left");
    let frame = frame(&layout);
    let lines = &frame.layer(Layer::Borders).lines;
    assert_eq!(lines.len(), 2);
    for line in lines {
        assert_near(line.area.width.into(), half.width.into(), 4.0);
        assert_near(line.area.y.into(), f64::from(half.y) + 20.0, 2.0);
    }
}

#[test]
fn text_stays_readable_on_any_cell_colour() {
    let mut layout = lay_out_all(&letters());
    let cell = cell_with(layout.document(), "aaa").id;
    let laid_out = layout.paragraphs_laid_out();
    set(&mut layout, cell, attribute::SHADING, "#101040");
    let color_of = |layout: &DocumentLayout, text: &str| {
        let frame = frame(layout);
        let runs = &frame.layer(Layer::Text).glyphs;
        runs.iter().find(|run| &*run.text == text).unwrap().color
    };
    let shading = |layout: &DocumentLayout| frame(layout).layer(Layer::Shading).fills.clone();
    assert_eq!(shading(&layout).len(), 1);
    assert_eq!(shading(&layout)[0].color, Color::rgb(16, 16, 64));
    assert_eq!(color_of(&layout, "aaa"), PALETTE.page);
    assert_eq!(color_of(&layout, "bbb"), PALETTE.text);
    set(&mut layout, cell, attribute::SHADING, "#ffe0a0");
    assert_eq!(color_of(&layout, "aaa"), PALETTE.text);
    set(&mut layout, cell, attribute::SHADING, "none");
    assert!(shading(&layout).is_empty());
    assert_eq!(layout.paragraphs_laid_out(), laid_out);
}

#[test]
fn the_total_row_stays_bold_when_the_table_grows() {
    let rows: [&[&str]; 3] = [&["minimum"], &["minimum"], &["minimum"]];
    let mut layout = lay_out_all(&between(table_nodes(None, cells(&rows))));
    let width = |layout: &mut DocumentLayout, block: usize| {
        let end = at(layout.document(), block, 7);
        layout.caret_x(end).unwrap()
    };
    let regular = width(&mut layout, 3);
    let table = table_in(layout.document()).id();
    set(&mut layout, table, attribute::SHOWN_PARTS, "total");
    assert!(width(&mut layout, 3) > regular + 1.0);
    assert_eq!(width(&mut layout, 2), regular);
    let document = layout.document().clone();
    let last = Selection::at(at(&document, 3, 0));
    let grown = edit::insert_table_row(&document, last, Side::After);
    apply(&mut layout, &grown);
    assert_eq!(width(&mut layout, 3), regular);
}

#[test]
fn boxes_and_tables_can_hold_each_other() {
    let callout = with(
        Node::container(NodeKind::Callout),
        attribute::CALLOUT_KIND,
        "tip",
    );
    let outer = callout.id;
    let mut nodes = vec![callout];
    nodes.extend(table_nodes(Some(outer), cells(&LETTERS)));
    let holder = nodes
        .iter()
        .find(|node| node.text().is_some_and(|text| text.as_str() == "eee"));
    let inner = Node::container(NodeKind::Callout).inside(holder.unwrap().parent.unwrap());
    let inner_id = inner.id;
    nodes.push(inner);
    nodes.push(plain("deep").inside(inner_id));
    let mut layout = lay_out_all(&between(nodes));
    let around = layout.box_areas(outer)[0];
    for text in LETTERS.concat() {
        assert!(contains(around, cell_area(&layout, text)));
    }
    let deep = layout.box_areas(inner_id)[0];
    assert!(contains(cell_area(&layout, "eee"), deep));
    assert!(contains(deep, caret(&mut layout, "deep")));
    let shading = frame(&layout).layer(Layer::Shading).fills.clone();
    assert_eq!(shading.len(), 2);
    assert!(shading[0].area.height > shading[1].area.height);
}

#[test]
fn a_selection_over_cells_marks_whole_cells() {
    let layout = lay_out_all(&letters());
    let document = layout.document();
    let selection = Selection {
        anchor: at(document, block_of(document, "bbb"), 1),
        caret: at(document, block_of(document, "ddd"), 2),
    };
    let expected: Vec<Rectangle> = ["aaa", "bbb", "ddd", "eee"]
        .iter()
        .map(|text| cell_area(&layout, text))
        .collect();
    assert_eq!(layout.selection_rectangles(selection), expected);
    let overlays = Overlays {
        selection: Some(selection),
        ..Overlays::default()
    };
    let marked = frame_with(&layout, overlays, 1.0);
    assert_eq!(marked.layer(Layer::Selection).fills.len(), 4);
}

#[test]
fn a_cell_chosen_as_a_whole_is_marked_without_a_selection_beyond_it() {
    let layout = lay_out_all(&letters());
    let caret = at(layout.document(), block_of(layout.document(), "bbb"), 1);
    let marked = |whole_cells| {
        let overlays = Overlays {
            selection: Some(Selection::at(caret)),
            whole_cells,
            ..Overlays::default()
        };
        let frame = frame_with(&layout, overlays, 1.0);
        frame.layer(Layer::Selection).fills.len()
    };
    assert_eq!((marked(false), marked(true)), (0, 1));
}

#[test]
fn borders_are_found_near_the_mouse() {
    let layout = lay_out_all(&letters());
    let area = cell_area(&layout, "eee");
    let table = table_in(layout.document()).id();
    let beside = Point {
        x: area.right() + 3.0,
        ..middle(area)
    };
    let after = TableBorder::AfterColumn { table, column: 1 };
    assert_eq!(layout.table_border_at(beside), Some(after));
    let below = Point {
        y: area.bottom() - 3.0,
        ..middle(area)
    };
    let row = TableBorder::BelowRow { table, row: 1 };
    assert_eq!(layout.table_border_at(below), Some(row));
    assert_eq!(layout.table_border_at(middle(area)), None);
}

#[test]
fn a_row_taller_than_the_view_is_drawn_where_its_text_has_ended() {
    let tall = "word\u{2028}".repeat(200);
    let rows: [&[&str]; 1] = [&["short", &tall]];
    let mut layout = lay_out_all(&between(table_nodes(None, cells(&rows))));
    layout.scroll_to(2_000.0);
    let before = (layout.top(), cell_area(&layout, "short"));
    assert!(!frame(&layout).layer(Layer::Borders).fills.is_empty());
    let document = layout.document().clone();
    let first = Selection::at(at(&document, 0, 0));
    apply(
        &mut layout,
        &edit::insert_text(&document, first, "\u{2028}"),
    );
    assert!(layout.top() > before.0 + 1.0);
    assert_near(
        cell_area(&layout, "short").y.into(),
        before.1.y.into(),
        0.01,
    );
}

#[test]
fn a_letter_measures_only_the_rows_it_can_change() {
    const ROWS: usize = 400;
    let mut rows: Vec<Vec<NewCell>> = (0..ROWS)
        .map(|row| {
            (0..10)
                .map(|column| format!("{row} {column}").as_str().into())
                .collect()
        })
        .collect();
    rows[200][0].attributes = vec![(attribute::ROW_SPAN, "3")];
    rows[201].remove(0);
    rows[202].remove(0);
    let mut layout = lay_out_all(&between(table_nodes(None, rows)));
    for (text, most_rows) in [("0 0", 1), ("200 0", 1), ("200 5", 2), ("399 9", 1)] {
        let document = layout.document().clone();
        let place = at(&document, block_of(&document, text), 0);
        layout.centre(place);
        for typed in ["x", "\u{2028}\u{2028}"] {
            let document = layout.document().clone();
            let (laid_out, measured) = (layout.paragraphs_laid_out(), layout.rows_measured());
            let change = edit::insert_text(&document, Selection::at(place), typed);
            apply(&mut layout, &change);
            assert_eq!(layout.paragraphs_laid_out(), laid_out + 1);
            let rows = layout.rows_measured() - measured;
            assert!(rows <= most_rows, "{text} {typed:?}: {rows}");
        }
    }
}

#[test]
fn cells_widen_when_the_only_wide_row_goes() {
    let rows: [&[&str]; 3] = [&[LONG], &["b", "c"], &["d"]];
    let mut layout = lay_out_all(&between(table_nodes(None, cells(&rows))));
    let height = cell_area(&layout, LONG).height;
    let document = layout.document().clone();
    let selection = Selection::at(at(&document, block_of(&document, "b"), 0));
    apply(&mut layout, &edit::delete_table_rows(&document, selection));
    finish(&mut layout);
    let fresh = lay_out_all(layout.document());
    assert!(cell_area(&layout, LONG).height < height);
    for text in [LONG, "d"] {
        assert_eq!(cell_area(&layout, text), cell_area(&fresh, text));
    }
}

#[test]
fn a_changed_table_style_changes_every_table_that_uses_it() {
    let styled = |id: Id| {
        let mut nodes = table_nodes(None, cells(&LETTERS));
        let table = with(nodes.remove(0), attribute::TABLE_STYLE, id.to_string());
        nodes.insert(0, table);
        nodes[1] = with(nodes[1].clone(), attribute::HEADER, "true");
        nodes
    };
    let id = Id::generate();
    let mut nodes = styled(id);
    nodes.push(plain("between"));
    nodes.extend(styled(id));
    let mut layout = lay_out_all(&document_of(nodes));
    let style = |color: &str, bold| {
        let mut style = TableStyle::default();
        let header = style.own_mut(TablePart::HeaderRow);
        header.shading = Shading::from_text(color);
        header.bold = bold;
        style
    };
    let mut sheet = StyleSheet::default();
    sheet.change(|styles| styles.tables.add(id, "Mine", style("#1f5fbf", false)));
    layout.set_styles(sheet.resolved().clone());
    finish(&mut layout);
    let shades = |layout: &DocumentLayout| {
        let frame = frame(layout);
        let fills = &frame.layer(Layer::Shading).fills;
        fills.iter().map(|fill| fill.color).collect::<Vec<_>>()
    };
    assert_eq!(shades(&layout), vec![Color::rgb(31, 95, 191); 6]);
    let written = frame(&layout).layer(Layer::Text).glyphs.clone();
    let colors = |text| {
        let runs = written.iter().filter(move |run| &*run.text == text);
        runs.map(|run| run.color).collect::<Vec<_>>()
    };
    assert_eq!(colors("aaa"), [PALETTE.page; 2]);
    assert_eq!(colors("ddd"), [PALETTE.text; 2]);
    let end = at(layout.document(), 0, 3);
    let narrow = layout.caret_x(end).unwrap();
    sheet.change(|styles| styles.tables.set(id, style("#2e7d32", true)));
    layout.set_styles(sheet.resolved().clone());
    finish(&mut layout);
    assert_eq!(shades(&layout), vec![Color::rgb(46, 125, 50); 6]);
    assert!(layout.caret_x(end).unwrap() > narrow);
}

#[test]
fn text_in_a_table_looks_like_the_box_around_it() {
    let callout = with(
        Node::container(NodeKind::Callout),
        attribute::CALLOUT_KIND,
        "note",
    );
    let outer = callout.id;
    let mut nodes = vec![callout, plain("minimum").inside(outer)];
    nodes.extend(table_nodes(Some(outer), cells(&[&["minimum"]])));
    nodes.push(plain("minimum"));
    let mut layout = lay_out_all(&document_of(nodes));
    let mut sheet = StyleSheet::default();
    let bold = BoxChanges {
        bold: Some(true),
        ..BoxChanges::default()
    };
    sheet.change(|styles| {
        styles.boxes.set_changes(BoxStyleRef::Note, bold);
    });
    layout.set_styles(sheet.resolved().clone());
    let mut width = |block: usize| {
        let [start, end] = [0, 7].map(|offset| at(layout.document(), block, offset));
        layout.caret_x(end).unwrap() - layout.caret_x(start).unwrap()
    };
    assert_near(width(1).into(), width(0).into(), 0.01);
    assert!(width(1) > width(2) + 1.0);
}

#[test]
fn the_marked_cells_are_the_selected_ones() {
    let mut rows = cells(&LETTERS);
    rows[0][1].attributes = vec![(attribute::ROW_SPAN, "2")];
    rows[1].remove(1);
    let mut nodes = table_nodes(None, rows);
    let holder = nodes
        .iter()
        .find(|node| node.text().is_some_and(|text| text.as_str() == "hhh"));
    let holder = holder.unwrap().parent;
    nodes.extend(table_nodes(
        holder,
        cells(&[&["one", "two"], &["six", "ten"]]),
    ));
    let document = between(nodes);
    let texts = [
        "aaa", "bbb", "ccc", "ddd", "fff", "ggg", "hhh", "one", "two", "six", "ten",
    ];
    for sheet in [Sheet::endless(600.0), Sheet::pages(&PageSetup::default())] {
        let mut layout = lay_out_on(&document, sheet);
        finish(&mut layout);
        for (from, to) in texts
            .iter()
            .flat_map(|from| texts.iter().map(move |to| (from, to)))
        {
            let selection = Selection {
                anchor: at(&document, block_of(&document, from), 0),
                caret: at(&document, block_of(&document, to), 0),
            };
            let selected = document.selected_cells(selection);
            if selected.is_empty() {
                continue;
            }
            let areas = selected.iter().flat_map(|cell| layout.cell_areas(cell.id));
            let mut expected: Vec<Rectangle> = areas.collect();
            let mut marked = layout.selection_rectangles(selection);
            for areas in [&mut expected, &mut marked] {
                areas
                    .sort_by(|one, other| (one.y, one.x).partial_cmp(&(other.y, other.x)).unwrap());
            }
            assert_eq!(marked, expected, "{from} to {to}");
        }
    }
}

fn doubled(cell: Id, layout: &mut DocumentLayout) {
    for side in CellSide::ALL {
        set(layout, cell, side.border_attribute(), "double 1.50 #c00000");
    }
}

fn red_lines(layout: &DocumentLayout) -> Vec<Rectangle> {
    let shown = frame(layout);
    let fills = shown.layer(Layer::Borders).fills.iter();
    let red = fills.filter(|fill| fill.color == Color::rgb(192, 0, 0));
    let mut areas: Vec<Rectangle> = Vec::new();
    for area in red.map(|fill| fill.area) {
        if !areas.contains(&area) {
            areas.push(area);
        }
    }
    areas
}

fn overlaps(one: Rectangle, other: Rectangle) -> bool {
    one.x < other.right()
        && other.x < one.right()
        && one.y < other.bottom()
        && other.y < one.bottom()
}

fn is_covered(areas: &[Rectangle], x: f32, y: f32) -> bool {
    let spot = Rectangle::new(x + 0.25, y + 0.25, 0.5, 0.5);
    areas.iter().any(|area| overlaps(*area, spot))
}

#[test]
fn a_double_border_is_an_outer_and_an_inner_frame() {
    let mut layout = lay_out_all(&letters());
    let cell = cell_with(layout.document(), "eee").id;
    doubled(cell, &mut layout);
    let lines = red_lines(&layout);
    assert_eq!(lines.len(), 8);
    let left = lines.iter().map(|area| area.x).fold(f32::MAX, f32::min);
    let top = lines.iter().map(|area| area.y).fold(f32::MAX, f32::min);
    let right = lines.iter().map(|area| area.right()).fold(0.0, f32::max);
    let bottom = lines.iter().map(|area| area.bottom()).fold(0.0, f32::max);
    let single = 2.0;
    for step in 0..6 {
        let along = step as f32;
        for (x, y) in [
            (left + along, top),
            (left, top + along),
            (right - 1.0 - along, top),
            (left + along, bottom - 1.0),
            (right - 1.0, bottom - 1.0 - along),
        ] {
            assert!(is_covered(&lines, x, y), "{x} {y}");
        }
        for (x, y) in [
            (left + single + along, top + single),
            (left + single, top + single + along),
            (right - 1.0 - single - along, bottom - 1.0 - single),
        ] {
            assert!(!is_covered(&lines, x, y), "{x} {y}");
        }
    }
    let inner = 2.0 * single;
    assert!(is_covered(&lines, left + inner, top + inner));
    assert!(!is_covered(
        &lines,
        left + inner + single,
        top + inner + single
    ));
}

#[test]
fn other_borders_stop_at_a_double_one() {
    let mut layout = lay_out_all(&letters());
    let [dashed, double] = ["ddd", "eee"].map(|text| cell_with(layout.document(), text).id);
    for side in CellSide::ALL {
        set(
            &mut layout,
            dashed,
            side.border_attribute(),
            "dashed 1.50 #0000ff",
        );
    }
    doubled(double, &mut layout);
    let red = red_lines(&layout);
    let left = red.iter().map(|area| area.x).fold(f32::MAX, f32::min);
    let shown = frame(&layout);
    let blue = &shown.layer(Layer::Borders).lines;
    assert!(blue.iter().any(|line| line.area.right() == left));
    assert!(blue.iter().all(|line| line.area.right() <= left));
    let black = shown.layer(Layer::Borders).fills.iter();
    for fill in black.filter(|fill| fill.color == line_color()) {
        assert!(!red.iter().any(|area| overlaps(*area, fill.area)));
    }
}

#[test]
fn double_borders_open_into_each_other_where_they_meet() {
    let mut layout = lay_out_all(&letters());
    for text in LETTERS.concat() {
        let cell = cell_with(layout.document(), text).id;
        doubled(cell, &mut layout);
    }
    let lines = red_lines(&layout);
    let area = cell_area(&layout, "eee");
    let table_top = cell_area(&layout, "aaa").y;
    let crossing = corner_of(area);
    let at_the_top = crossing.y - area.y + table_top;
    assert!(!is_covered(&lines, crossing.x, crossing.y));
    assert!(!is_covered(&lines, crossing.x, at_the_top));
    assert!(is_covered(&lines, crossing.x, at_the_top - 2.0));
}

#[test]
fn a_double_line_below_a_merged_cell_opens_only_downwards() {
    let double = |text: &str| NewCell {
        attributes: CellSide::ALL
            .map(|side| (side.border_attribute(), "double 1.50 #c00000"))
            .to_vec(),
        ..NewCell::from(text)
    };
    let mut wide = double("wide");
    wide.attributes.push((attribute::COLUMN_SPAN, "2"));
    let rows = vec![vec![wide], vec![double("left"), double("right")]];
    let layout = lay_out_all(&between(table_nodes(None, rows)));
    let lines = red_lines(&layout);
    let corner = corner_of(cell_area(&layout, "right"));
    assert!(is_covered(&lines, corner.x, corner.y - 2.0));
    assert!(!is_covered(&lines, corner.x, corner.y));
    assert!(!is_covered(&lines, corner.x, corner.y + 2.0));
    assert!(is_covered(&lines, corner.x - 2.0, corner.y + 2.0));
}

fn corner_of(area: Rectangle) -> Point {
    Point {
        x: area.x.round() + 100.0,
        y: area.y.round() + 20.0,
    }
}

fn fit(layout: &mut DocumentLayout) {
    let table = table_in(layout.document()).id();
    let shares = layout.shares_fitting_content(table).unwrap();
    let selection = Selection::at(at(layout.document(), 1, 0));
    let change = edit::set_column_shares(layout.document(), selection, table, &shares);
    apply(layout, &change);
}

fn lines_in(layout: &mut DocumentLayout, block: usize) -> usize {
    let id = layout.document().block_at(block).unwrap().id;
    layout.paragraph(id).unwrap().layout().lines().len()
}

#[test]
fn fitting_to_content_keeps_every_cell_on_one_line_and_narrows_the_table() {
    let rows: [&[&str]; 2] = [
        &["aaa", "a few words in this cell", "ccc"],
        &["d", "e", "f"],
    ];
    let mut layout = lay_out_all(&between(table_nodes(None, cells(&rows))));
    fit(&mut layout);
    let right = cell_area(&layout, "ccc").right();
    assert!(right < WIDTH);
    let wide = cell_area(&layout, "a few words in this cell").width;
    assert!(wide > 2.0 * cell_area(&layout, "aaa").width);
    for block in 1..=6 {
        assert_eq!(lines_in(&mut layout, block), 1);
    }
    let before = cell_area(&layout, "aaa").width;
    fit(&mut layout);
    assert_near(cell_area(&layout, "aaa").width.into(), before.into(), 0.1);
}

#[test]
fn text_too_long_for_the_page_shares_what_the_short_columns_leave() {
    let story = "long story ".repeat(60);
    let rows: [&[&str]; 1] = [&["aaa", &story, "ccc"]];
    let mut layout = lay_out_all(&between(table_nodes(None, cells(&rows))));
    fit(&mut layout);
    assert_eq!(lines_in(&mut layout, 1), 1);
    assert!(lines_in(&mut layout, 2) > 1);
    assert_near(cell_area(&layout, "ccc").right().into(), WIDTH.into(), 0.5);
}

#[test]
fn fitting_counts_indents_spans_and_turned_text() {
    let turned = NewCell {
        attributes: vec![(attribute::TEXT_DIRECTION, "up")],
        ..NewCell::from("turned words")
    };
    let wide = "this text spans both of the columns below it";
    let rows = vec![
        vec![spanning(wide, attribute::COLUMN_SPAN)],
        vec![turned, NewCell::from("indented")],
    ];
    let mut layout = lay_out_all(&between(table_nodes(None, rows)));
    let indented = layout.document().block_at(3).unwrap().id;
    set(&mut layout, indented, attribute::INDENT_START, "30");
    fit(&mut layout);
    assert_eq!(lines_in(&mut layout, 1), 1);
    assert_eq!(lines_in(&mut layout, 3), 1);
    let turned = cell_area(&layout, "turned words");
    assert!(turned.height > turned.width / 2.0);
    let whole = cell_area(&layout, wide).width;
    let below = turned.width + cell_area(&layout, "indented").width;
    assert_near(whole.into(), below.into(), 0.1);
}

#[test]
fn rows_become_as_tall_as_the_tallest_of_them() {
    let rows: [&[&str]; 3] = [
        &["aaa", LONG, "ccc"],
        &["ddd", "eee", "fff"],
        &["g", "h", "i"],
    ];
    let mut layout = lay_out_all(&between(table_nodes(None, cells(&rows))));
    let tallest = cell_area(&layout, "aaa").height;
    assert!(tallest > 1.5 * cell_area(&layout, "ddd").height);
    let rows: Vec<Id> = (0..2).map(|row| row_of(&layout, row)).collect();
    let points = layout.tallest_row(&rows).unwrap();
    let selection = Selection::at(at(layout.document(), 1, 0));
    let change = edit::set_row_heights(layout.document(), selection, &rows, points);
    apply(&mut layout, &change);
    let height = |text| f64::from(cell_area(&layout, text).height);
    assert_near(height("ddd"), tallest.into(), 0.2);
    assert_near(height("aaa"), tallest.into(), 0.2);
    assert!(height("g") < f64::from(tallest) / 1.5);
}

fn pulled(layout: &DocumentLayout, text: &str, by: f32) -> (Vec<f64>, Vec<f64>) {
    let area = cell_area(layout, text);
    let from = Point {
        x: area.right(),
        ..middle(area)
    };
    let border = layout.table_border_at(from).unwrap();
    let grabbed = layout.grab_border(border, from).unwrap();
    let to = Point {
        x: from.x + by,
        ..from
    };
    let table = table_in(layout.document());
    let before = layout.document().column_shares(&table);
    match layout.pull_border(&grabbed, to) {
        PulledSize::Columns { shares, .. } => (before, shares),
        PulledSize::Row { .. } => panic!("a border beside a cell belongs to its column"),
    }
}

#[test]
fn a_pulled_border_takes_from_the_next_column_and_leaves_both_wide_enough() {
    let layout = lay_out_all(&letters());
    let width = f64::from(cell_area(&layout, "aaa").width) * 3.0;
    let (before, after) = pulled(&layout, "aaa", 30.0);
    assert_near(after[0] - before[0], 30.0 / width, 0.001);
    assert_near(after[0] + after[1], before[0] + before[1], 1e-9);
    assert_near(after[2], before[2], 1e-9);
    for far in [-4000.0, 4000.0] {
        let (_, after) = pulled(&layout, "aaa", far);
        let narrowest = after[0].min(after[1]);
        assert_near(narrowest * width, 28.0, 0.2);
    }
}

#[test]
fn the_outer_border_never_leaves_the_room_and_moves_both_sides_of_a_centred_table() {
    let mut layout = lay_out_all(&letters());
    let (before, after) = pulled(&layout, "ccc", 4000.0);
    assert_near(after[2], before[2], 1e-9);
    let (before, start) = pulled(&layout, "ccc", -20.0);
    let table = table_in(layout.document()).id();
    set(&mut layout, table, attribute::TABLE_ALIGNMENT, "center");
    let (_, centred) = pulled(&layout, "ccc", -20.0);
    assert_near(before[2] - centred[2], 2.0 * (before[2] - start[2]), 1e-6);
}
