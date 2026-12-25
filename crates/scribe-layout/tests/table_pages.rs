#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used)]

mod support;

use scribe_core::{
    CellSide, Document, Node, NodeKind, PageSetup, Selection, StyleRef, Text, attribute, edit,
};
use scribe_layout::{DocumentLayout, Overlays, Sheet};
use scribe_scene::{Layer, Point, Rectangle};
use support::tables::*;
use support::*;

const LINE: &str = "\u{2028}";

fn in_columns(document: &Document, columns: u8) -> DocumentLayout {
    let setup = PageSetup {
        columns,
        ..PageSetup::default()
    };
    let mut layout = lay_out_on(document, Sheet::pages(&setup));
    finish(&mut layout);
    layout
}

fn on_pages(document: &Document) -> DocumentLayout {
    in_columns(document, 1)
}

fn named_rows(count: usize) -> Vec<Vec<NewCell>> {
    let cell = |row: usize, column: &str| NewCell::from(format!("{row}{column}").as_str());
    (0..count)
        .map(|row| vec![cell(row, "a"), cell(row, "b")])
        .collect()
}

fn story(lines: usize) -> String {
    let lines: Vec<String> = (0..lines).map(|line| format!("line {line}")).collect();
    lines.join(LINE)
}

fn with_row(mut nodes: Vec<Node>, row: usize, name: &str) -> Vec<Node> {
    let mut rows = nodes.iter_mut().filter(|node| node.kind == NodeKind::Row);
    let node = rows.nth(row).unwrap();
    *node = with(node.clone(), name, "true");
    nodes
}

fn headed(rows: Vec<Vec<NewCell>>) -> Vec<Node> {
    with_row(table_nodes(None, rows), 0, attribute::HEADER)
}

fn areas(layout: &DocumentLayout, text: &str) -> Vec<Rectangle> {
    layout.cell_areas(cell_with(layout.document(), text).id)
}

fn text_area(layout: &DocumentLayout, page: u32) -> Rectangle {
    let sheet = layout.page_area(page).unwrap();
    let setup = PageSetup::default().in_points().margins;
    let [top, bottom] = [setup.top, setup.bottom].map(|points| points as f32 * 96.0 / 72.0);
    Rectangle::new(
        sheet.x,
        sheet.y + top,
        sheet.width,
        sheet.height - top - bottom,
    )
}

fn holds(outer: Rectangle, inner: Rectangle) -> bool {
    inner.y >= outer.y - 0.6 && inner.bottom() <= outer.bottom() + 0.6
}

fn page_holding(layout: &DocumentLayout, area: Rectangle) -> Option<u32> {
    let pages = 0..layout.page_count().unwrap().pages;
    pages
        .into_iter()
        .find(|page| holds(text_area(layout, *page), area))
}

fn page_of(layout: &mut DocumentLayout, text: &str) -> u32 {
    let position = at(layout.document(), block_of(layout.document(), text), 0);
    layout.page_of(position).unwrap()
}

fn caret(layout: &mut DocumentLayout, text: &str, offset: u32) -> Rectangle {
    let block = block_of(layout.document(), text);
    let position = at(layout.document(), block, offset);
    layout.caret_rectangle(position).unwrap()
}

fn assert_found(layout: &mut DocumentLayout, text: &str, offset: u32) {
    let area = caret(layout, text, offset);
    let hit = layout.hit_test(Point {
        x: area.x + 0.5,
        y: area.y + area.height / 2.0,
    });
    let block = block_of(layout.document(), text);
    assert_eq!(hit, Some(at(layout.document(), block, offset)));
}

fn type_at(layout: &mut DocumentLayout, text: &str, typed: &str) {
    let document = layout.document().clone();
    let place = Selection::at(at(&document, block_of(&document, text), 0));
    apply(layout, &edit::insert_text(&document, place, typed));
}

#[test]
fn a_row_moves_whole_to_the_next_page() {
    let mut layout = on_pages(&between(table_nodes(None, named_rows(60))));
    let mut pages = Vec::new();
    let mut bottom = f32::NEG_INFINITY;
    for row in 0..60 {
        let text = format!("{row}a");
        let area = areas(&layout, &text);
        assert_eq!(area.len(), 1);
        let page = page_holding(&layout, area[0]).unwrap();
        assert_eq!(page_of(&mut layout, &text), page);
        if pages.last() == Some(&page) {
            assert_near(area[0].y.into(), bottom.into(), 0.02);
        }
        bottom = area[0].bottom();
        pages.push(page);
        assert_found(&mut layout, &text, 1);
        assert_found(&mut layout, &format!("{row}b"), 1);
    }
    assert!(pages.is_sorted() && pages[59] > 0);
}

#[test]
fn a_header_row_repeats_at_the_top_of_every_page() {
    let mut layout = on_pages(&between(headed(named_rows(90))));
    let height = areas(&layout, "0a")[0].height;
    assert!(frame(&layout).layer(Layer::RepeatedRows).glyphs.is_empty());
    for page in 1..layout.page_count().unwrap().pages {
        let sheet = layout.page_area(page).unwrap();
        layout.scroll_to(layout.top() + f64::from(sheet.y));
        let top = text_area(&layout, page).y;
        let first_row = (1..90).find(|row| areas(&layout, &format!("{row}a"))[0].y >= top);
        let first = areas(&layout, &format!("{}a", first_row.unwrap()))[0];
        assert_near(first.y.into(), f64::from(top + height), 0.02);
        let shown = frame(&layout);
        let repeated = &shown.layer(Layer::RepeatedRows).glyphs;
        let of_page = repeated.iter().filter(|run| {
            let y = run.origin.y - 20.0;
            y > top && y < top + height
        });
        let texts: Vec<&str> = of_page.map(|run| &*run.text).collect();
        assert_eq!(texts, ["0a", "0b"]);
        let shading = &shown.layer(Layer::Shading).fills;
        let fills = shading
            .iter()
            .filter(|fill| (fill.area.y - 20.0 - top).abs() < 1.0);
        assert_eq!(fills.count(), 2);
    }
}

#[test]
fn a_changed_header_moves_the_rows_of_every_page() {
    let mut layout = on_pages(&between(headed(named_rows(120))));
    type_at(&mut layout, "0a", &format!("more{LINE}"));
    let fresh = on_pages(layout.document());
    for row in 1..120 {
        let text = format!("{row}a");
        assert_eq!(areas(&layout, &text), areas(&fresh, &text));
    }
}

#[test]
fn a_header_and_a_caption_never_stand_alone_at_the_end_of_a_page() {
    for has_caption in [false, true] {
        let mut moved = 0;
        for lines in 26..38 {
            let mut nodes = vec![plain(&story(lines))];
            if has_caption {
                let caption = Node::paragraph(Text::plain("caption"));
                nodes.push(Node {
                    style: StyleRef::Caption,
                    ..caption
                });
            }
            nodes.extend(headed(named_rows(3)));
            nodes.push(plain("after"));
            let mut layout = on_pages(&document_of(nodes));
            let page = page_of(&mut layout, "0a");
            assert_eq!(page_of(&mut layout, "1a"), page);
            if has_caption {
                assert_eq!(page_of(&mut layout, "caption"), page);
            }
            moved += page;
        }
        assert!((1..12).contains(&moved));
    }
}

#[test]
fn a_row_that_may_break_continues_on_the_next_page() {
    let long = story(12);
    let rows = || vec![vec!["short".into(), NewCell::from(long.as_str())]];
    let document = |breaks: bool| {
        let table = table_nodes(None, rows());
        let table = if breaks {
            with_row(table, 0, attribute::ROW_BREAKS)
        } else {
            table
        };
        let mut nodes = vec![plain(&story(30))];
        nodes.extend(table);
        nodes.push(plain("after"));
        document_of(nodes)
    };
    let mut whole = on_pages(&document(false));
    assert_eq!(page_of(&mut whole, "short"), 1);
    assert_eq!(areas(&whole, &long).len(), 1);
    let mut broken = on_pages(&document(true));
    assert_eq!(page_of(&mut broken, "short"), 0);
    let parts = areas(&broken, &long);
    assert_eq!(parts, {
        let mut short = areas(&broken, "short");
        for (area, part) in short.iter_mut().zip(&parts) {
            (area.x, area.width) = (part.x, part.width);
        }
        short
    });
    assert_eq!(parts.len(), 2);
    for (page, part) in parts.iter().enumerate() {
        assert!(holds(text_area(&broken, page as u32), *part));
    }
    for offset in (0..long.chars().count() as u32).step_by(5) {
        let area = caret(&mut broken, &long, offset);
        assert!(parts.iter().any(|part| holds(*part, area)));
        assert_found(&mut broken, &long, offset);
    }
    assert!(caret(&mut broken, "after", 0).y >= parts[1].bottom());
}

#[test]
fn a_row_higher_than_a_page_goes_on_below_the_repeated_header() {
    let tall = story(90);
    let mut rows = named_rows(3);
    rows[1][1] = tall.as_str().into();
    let mut layout = on_pages(&between(headed(rows)));
    let header = areas(&layout, "0a")[0].height;
    let parts = areas(&layout, &tall);
    assert!(parts.len() >= 3);
    for (page, part) in parts.iter().enumerate() {
        let page = text_area(&layout, page as u32);
        assert!(holds(page, *part));
        assert!(part.y >= page.y + header - 0.02);
    }
    for part in &parts[1..parts.len() - 1] {
        let page = page_holding(&layout, *part).unwrap();
        assert_near(
            part.bottom().into(),
            text_area(&layout, page).bottom().into(),
            0.02,
        );
    }
    let count = tall.chars().count() as u32;
    for offset in (0..count).step_by(40) {
        let area = caret(&mut layout, &tall, offset);
        assert!(parts.iter().any(|part| holds(*part, area)));
    }
    let last = parts[parts.len() - 1];
    assert_near(areas(&layout, "2a")[0].y.into(), last.bottom().into(), 0.02);
}

#[test]
fn borders_and_shading_are_closed_where_a_page_ends() {
    let tall = story(40);
    let rows = vec![vec![NewCell {
        attributes: vec![(attribute::SHADING, "#ffe0a0")],
        ..tall.as_str().into()
    }]];
    let mut layout = on_pages(&between(table_nodes(None, rows)));
    layout.scroll_to(0.0);
    layout.set_view_height(2_400.0);
    let parts = areas(&layout, &tall);
    assert_eq!(parts.len(), 2);
    let shown = frame(&layout);
    let shading = &shown.layer(Layer::Shading).fills;
    assert_eq!(shading.len(), 2);
    let lines = &shown.layer(Layer::Borders).fills;
    assert_eq!(lines.len(), 8);
    for (part, fill) in parts.iter().zip(shading) {
        assert_near(fill.area.y.into(), f64::from(part.y) + 20.0, 0.6);
        assert_near(fill.area.height.into(), part.height.into(), 1.1);
        for y in [part.y, part.bottom()] {
            let is_there = |line: &&scribe_scene::Fill| {
                line.area.height == 1.0 && (line.area.y - 20.0 - y).abs() <= 1.0
            };
            assert_eq!(lines.iter().filter(is_there).count(), 1);
        }
    }
}

#[test]
fn merged_cells_go_on_across_the_end_of_a_page() {
    let mut rows = named_rows(40);
    rows[0][0].attributes = vec![(attribute::ROW_SPAN, "40")];
    for row in &mut rows[1..] {
        row.remove(0);
    }
    let mut layout = on_pages(&between(table_nodes(None, rows)));
    let parts = areas(&layout, "0a");
    assert_eq!(parts.len(), 2);
    assert_near(parts[0].y.into(), areas(&layout, "0b")[0].y.into(), 0.02);
    assert_near(
        parts[1].bottom().into(),
        areas(&layout, "39b")[0].bottom().into(),
        0.02,
    );
    for row in 0..40 {
        let text = format!("{row}b");
        let area = areas(&layout, &text);
        assert_eq!(area.len(), 1);
        assert!(page_holding(&layout, area[0]).is_some());
        assert_found(&mut layout, &text, 0);
    }
    let below = Point {
        x: parts[1].x + 10.0,
        y: parts[1].bottom() - 3.0,
    };
    let hit = layout.hit_test(below).unwrap();
    let block = block_of(layout.document(), "0a");
    assert_eq!(hit.node, at(layout.document(), block, 0).node);
}

#[test]
fn a_nested_table_breaks_between_its_rows() {
    let mut nodes = with_row(
        table_nodes(None, cells(&[&["outer", "beside"]])),
        0,
        attribute::ROW_BREAKS,
    );
    let holder = nodes
        .iter()
        .find(|node| node.text().is_some_and(|text| text.as_str() == "outer"));
    let holder = holder.unwrap().parent;
    nodes.extend(table_nodes(holder, named_rows(45)));
    let mut layout = on_pages(&between(nodes));
    let outer = areas(&layout, "outer");
    assert_eq!(outer.len(), 2);
    let mut seen = [false; 2];
    for row in 0..45 {
        let text = format!("{row}b");
        let area = areas(&layout, &text)[0];
        let part = outer.iter().position(|part| holds(*part, area)).unwrap();
        seen[part] = true;
        assert_found(&mut layout, &text, 0);
    }
    assert_eq!(seen, [true; 2]);
}

#[test]
fn a_table_in_a_box_and_a_box_in_a_table_cross_the_end_of_a_page() {
    let callout = Node::container(NodeKind::Callout);
    let outer = callout.id;
    let mut nodes = vec![callout];
    nodes.extend(table_nodes(Some(outer), named_rows(45)));
    let layout = on_pages(&between(nodes));
    let around = layout.box_areas(outer);
    assert_eq!(around.len(), 2);
    for row in 0..45 {
        let area = areas(&layout, &format!("{row}a"))[0];
        assert!(around.iter().any(|part| holds(*part, area)));
    }

    let tall = story(40);
    let table = table_nodes(None, cells(&[&["first", "beside"]]));
    let mut nodes = with_row(table, 0, attribute::ROW_BREAKS);
    let holder = nodes
        .iter()
        .find(|node| node.text().is_some_and(|text| text.as_str() == "first"));
    let inner = Node::container(NodeKind::Callout).inside(holder.unwrap().parent.unwrap());
    let inner_id = inner.id;
    nodes.push(inner);
    nodes.push(plain(&tall).inside(inner_id));
    let layout = on_pages(&between(nodes));
    let (cell, inside) = (areas(&layout, "first"), layout.box_areas(inner_id));
    assert_eq!((cell.len(), inside.len()), (2, 2));
    assert!(std::iter::zip(&cell, &inside).all(|(cell, inside)| holds(*cell, *inside)));
    assert_eq!(frame(&layout).layer(Layer::Shading).fills.len(), 2);
}

#[test]
fn a_table_follows_the_columns_of_the_page() {
    let mut layout = in_columns(&between(headed(named_rows(45))), 2);
    let first = areas(&layout, "0a")[0];
    let last = areas(&layout, "44a")[0];
    assert!(last.x > first.right());
    assert_eq!(layout.page_count().unwrap().pages, 1);
    let shown = frame(&layout);
    assert_eq!(shown.layer(Layer::RepeatedRows).glyphs.len(), 2);
    for row in 0..45 {
        assert_found(&mut layout, &format!("{row}b"), 0);
    }
}

#[test]
fn selected_cells_are_marked_on_every_page() {
    let mut layout = on_pages(&between(table_nodes(None, named_rows(60))));
    let document = layout.document().clone();
    let selection = Selection {
        anchor: at(&document, block_of(&document, "0a"), 0),
        caret: at(&document, block_of(&document, "59a"), 0),
    };
    layout.scroll_to(0.0);
    layout.set_view_height(3_600.0);
    assert_eq!(layout.page_count().unwrap().pages, 3);
    assert_eq!(layout.selection_rectangles(selection).len(), 60);
    let overlays = Overlays {
        selection: Some(selection),
        ..Overlays::default()
    };
    let marked = frame_with(&layout, overlays, 1.0);
    assert_eq!(marked.layer(Layer::Selection).fills.len(), 60);
    layout.set_view_height(500.0);
    let marked = frame_with(&layout, overlays, 1.0);
    assert!((5..20).contains(&marked.layer(Layer::Selection).fills.len()));
}

#[test]
fn text_stays_at_the_bottom_of_a_cell_on_pages() {
    let mut rows = named_rows(2);
    rows[0][1] = story(6).as_str().into();
    rows[0][0].attributes = vec![(attribute::VERTICAL_ALIGNMENT, "bottom")];
    let mut layout = on_pages(&between(table_nodes(None, rows)));
    let area = areas(&layout, "0a")[0];
    let text = caret(&mut layout, "0a", 0);
    assert_near(f64::from(area.bottom() - text.bottom()), 5.0, 1.0);
    assert_found(&mut layout, "0a", 0);
}

#[test]
fn a_letter_reads_only_the_cells_of_its_row() {
    const ROWS: usize = 400;
    const COLUMNS: usize = 10;
    let mut rows: Vec<Vec<NewCell>> = (0..ROWS)
        .map(|row| {
            let name = |column: usize| (row * COLUMNS + column).to_string();
            (0..COLUMNS)
                .map(|column| name(column).as_str().into())
                .collect()
        })
        .collect();
    rows[200][0].attributes = vec![(attribute::ROW_SPAN, "3")];
    rows[201].remove(0);
    rows[202].remove(0);
    let mut layout = on_pages(&between(headed(rows)));
    for text in ["10", "2000", "2005", "3999"] {
        let document = layout.document().clone();
        let place = at(&document, block_of(&document, text), 0);
        layout.centre(place);
        for (typed, most_placed) in [("i", 3), ("\u{2028}\u{2028}", ROWS as u64 + 3)] {
            let document = layout.document().clone();
            let laid_out = layout.paragraphs_laid_out();
            let (read, placed) = (layout.cells_read(), layout.items_placed());
            let change = edit::insert_text(&document, Selection::at(place), typed);
            apply(&mut layout, &change);
            assert_eq!(layout.paragraphs_laid_out(), laid_out + 1);
            let read = layout.cells_read() - read;
            assert!(read <= 4 * COLUMNS as u64, "{text} {typed:?}: {read} cells");
            let placed = layout.items_placed() - placed;
            assert!(placed <= most_placed, "{text} {typed:?}: {placed} placed");
        }
    }
}

#[test]
fn moving_up_and_down_crosses_the_end_of_a_page() {
    let mut layout = on_pages(&between(headed(named_rows(60))));
    let start = block_of(layout.document(), "0b");
    let mut position = at(layout.document(), start, 0);
    let x = layout.caret_x(position);
    for row in 1..60 {
        position = layout.moved(position, scribe_layout::Movement::Down, x);
        let expected = block_of(layout.document(), &format!("{row}b"));
        assert_eq!(position.node, at(layout.document(), expected, 0).node);
    }
}

#[test]
fn a_caption_moves_when_the_row_below_it_grows() {
    let mut nodes = vec![plain(&story(31))];
    let caption = Node::paragraph(Text::plain("caption"));
    nodes.push(Node {
        style: StyleRef::Caption,
        ..caption
    });
    nodes.extend(table_nodes(None, named_rows(2)));
    let mut layout = on_pages(&document_of(nodes));
    assert_eq!(page_of(&mut layout, "caption"), 0);
    type_at(&mut layout, "0a", &LINE.repeat(3));
    assert_eq!(page_of(&mut layout, "caption"), 1);
}

#[test]
fn a_broken_table_moves_with_a_page_more_before_it() {
    let tall = story(60);
    let table = table_nodes(None, cells(&[&["first", &tall]]));
    let mut nodes = vec![plain("before")];
    nodes.extend(with_row(table, 0, attribute::ROW_BREAKS));
    nodes[1] = with(nodes[1].clone(), attribute::BREAK, "page");
    let mut layout = on_pages(&document_of(nodes));
    let placed = layout.items_placed();
    let former = areas(&layout, &tall);
    type_at(&mut layout, "before", &LINE.repeat(40));
    assert_eq!(layout.items_placed(), placed + 1);
    let moved = areas(&layout, &tall);
    assert_eq!(former.len(), moved.len());
    let last = tall.chars().count() as u32;
    for (offset, part) in [(0, moved[0]), (last, moved[moved.len() - 1])] {
        assert!(holds(part, caret(&mut layout, &tall, offset)));
        assert_found(&mut layout, &tall, offset);
    }
    let fresh = on_pages(layout.document());
    let distance = layout.top() - fresh.top();
    for (part, fresh) in std::iter::zip(areas(&layout, &tall), areas(&fresh, &tall)) {
        assert_near(f64::from(part.y) + distance, fresh.y.into(), 0.02);
    }
}

#[test]
fn text_stays_at_the_bottom_of_a_row_in_a_group_that_breaks() {
    let mut rows = named_rows(40);
    rows[0][0].attributes = vec![(attribute::ROW_SPAN, "40")];
    for row in &mut rows[1..] {
        row.remove(0);
    }
    rows[1][0].attributes = vec![(attribute::VERTICAL_ALIGNMENT, "bottom")];
    let nodes = table_nodes(None, rows);
    let row = nodes.iter().filter(|node| node.kind == NodeKind::Row);
    let second = row.map(|node| node.id).nth(1).unwrap();
    let tall = |node: Node| {
        if node.id == second {
            with(node, attribute::ROW_HEIGHT, "90")
        } else {
            node
        }
    };
    let mut layout = on_pages(&between(nodes.into_iter().map(tall).collect()));
    let area = areas(&layout, "1b")[0];
    assert_eq!(area.height, 120.0);
    let text = caret(&mut layout, "1b", 0);
    assert_near(f64::from(area.bottom() - text.bottom()), 5.0, 1.0);
    assert_found(&mut layout, "1b", 0);
}

#[test]
fn opening_a_table_reads_every_cell_a_few_times_at_most() {
    const ROWS: usize = 300;
    let layout = on_pages(&between(table_nodes(None, named_rows(ROWS))));
    let read = layout.cells_read();
    assert!(read <= 10 * ROWS as u64, "{read} cells");
}

const JOINED_ROWS: usize = 400;
const JOINED_COLUMNS: usize = 6;

fn joined_rows() -> Vec<Node> {
    let name = |row: usize, column: usize| format!("{row}-{column}");
    let cells = |row: usize| {
        let first = usize::from(row > 0);
        let names = (first..JOINED_COLUMNS).map(|column| name(row, column));
        names.map(|name| NewCell::from(name.as_str())).collect()
    };
    let mut rows: Vec<Vec<NewCell>> = (0..JOINED_ROWS).map(cells).collect();
    rows[0][0].attributes = vec![(attribute::ROW_SPAN, "400")];
    table_nodes(None, rows)
}

#[test]
fn a_frame_visits_only_the_visible_cells_of_joined_rows() {
    for sheet in [Sheet::endless(600.0), Sheet::pages(&PageSetup::default())] {
        let mut layout = lay_out_on(&between(joined_rows()), sheet);
        finish(&mut layout);
        layout.set_view_height(500.0);
        for text in ["1-1", "200-1", "399-1"] {
            let document = layout.document().clone();
            layout.centre(at(&document, block_of(&document, text), 0));
            let seen = layout.cells_seen();
            let shown = frame(&layout);
            let seen = layout.cells_seen() - seen;
            let in_two_pages = 2 * 40 * JOINED_COLUMNS as u64;
            assert!((50..=in_two_pages).contains(&seen), "{text}: {seen} cells");
            let borders = &shown.layer(Layer::Borders).fills;
            assert!(borders.len() <= 4 * seen as usize);
            let is_in_view =
                |fill: &scribe_scene::Fill| fill.area.bottom() >= 20.0 && fill.area.y <= 520.0;
            assert!(borders.iter().all(is_in_view));
        }
    }
}

#[test]
fn a_letter_in_joined_rows_places_only_its_own_row() {
    let mut layout = on_pages(&between(joined_rows()));
    for (row, text) in [(0, "0-3"), (200, "200-1"), (399, "399-5")] {
        let document = layout.document().clone();
        let place = at(&document, block_of(&document, text), 0);
        layout.centre(place);
        let rows_below = (JOINED_ROWS - row) as u64;
        for (typed, rows) in [("i", 1), (LINE, rows_below), ("i", 1)] {
            let document = layout.document().clone();
            let (read, placed) = (layout.cells_read(), layout.cells_placed());
            let change = edit::insert_text(&document, Selection::at(place), typed);
            apply(&mut layout, &change);
            let read = layout.cells_read() - read;
            assert!(read <= 6 * JOINED_COLUMNS as u64, "{text}: {read} read");
            let placed = layout.cells_placed() - placed;
            let most = rows * JOINED_COLUMNS as u64;
            assert!((1..=most).contains(&placed), "{text}: {placed} placed");
        }
    }
    let mut fresh = on_pages(layout.document());
    fresh.scroll_to(0.0);
    layout.scroll_to(0.0);
    for row in 0..JOINED_ROWS {
        let text = format!("{row}-2");
        assert_eq!(areas(&layout, &text), areas(&fresh, &text));
    }
}

#[test]
fn a_boxed_table_follows_the_columns_of_the_page() {
    let callout = Node::container(NodeKind::Callout);
    let outer = callout.id;
    let mut nodes = vec![callout];
    nodes.extend(
        headed(named_rows(45))
            .into_iter()
            .map(|node| match node.parent {
                None => node.inside(outer),
                Some(_) => node,
            }),
    );
    let mut layout = in_columns(&between(nodes), 2);
    let around = layout.box_areas(outer);
    assert_eq!(around.len(), 2);
    assert!(around[1].x > around[0].right());
    let height = areas(&layout, "0a")[0].height;
    let mut rows_in = [0; 2];
    for row in 0..45 {
        let area = areas(&layout, &format!("{row}a"))[0];
        let is_inside = |part: &Rectangle| {
            holds(*part, area) && area.x >= part.x && area.right() <= part.right()
        };
        let column = around.iter().position(is_inside).unwrap();
        rows_in[column] += 1;
        let is_first_below = column == 1 && rows_in[1] == 1;
        if is_first_below {
            assert_near(area.y.into(), f64::from(around[1].y + height), 0.02);
        }
        assert_found(&mut layout, &format!("{row}b"), 0);
    }
    assert!(rows_in.iter().all(|&rows| rows > 5));
}

#[test]
fn balancing_columns_places_only_the_joined_rows_of_the_last_page() {
    let mut nodes = joined_rows();
    nodes.push(with(plain("after"), attribute::COLUMNS, 1));
    let mut layout = in_columns(&document_of(nodes), 2);
    for text in ["0-3", "200-1", "399-5"] {
        let placed = layout.cells_placed();
        type_at(&mut layout, text, "i");
        let placed = layout.cells_placed() - placed;
        let every_cell = (JOINED_ROWS * JOINED_COLUMNS) as u64;
        assert!((1..every_cell).contains(&placed), "{text}: {placed} placed");
    }
}

fn above_one_column(mut nodes: Vec<Node>) -> DocumentLayout {
    nodes.push(with(plain("after"), attribute::COLUMNS, 1));
    in_columns(&document_of(nodes), 2)
}

#[test]
fn joined_rows_are_balanced_like_separate_ones() {
    let row = |row: usize| vec![format!("{row}-0"), format!("{row}-1")];
    let table = |joins: bool| {
        let rows = (0..75).map(|index| {
            let texts = row(index).into_iter();
            let mut cells: Vec<NewCell> = texts.map(|text| NewCell::from(text.as_str())).collect();
            if joins && index == 0 {
                cells[1].attributes = vec![(attribute::ROW_SPAN, "75")];
            } else if joins {
                cells.remove(1);
            }
            cells
        });
        table_nodes(None, rows.collect())
    };
    let mut joined = above_one_column(table(true));
    let mut separate = above_one_column(table(false));
    for index in 0..75 {
        let text = format!("{index}-0");
        let (one, other) = (areas(&joined, &text), areas(&separate, &text));
        assert_eq!((one.len(), other.len()), (1, 1));
        assert_eq!(one[0].x, other[0].x);
        assert_near(one[0].y.into(), other[0].y.into(), 0.5);
        assert_near(one[0].height.into(), other[0].height.into(), 0.5);
    }
    let [one, other] = [&mut joined, &mut separate].map(|layout| caret(layout, "after", 0));
    assert_near(one.y.into(), other.y.into(), 0.5);
    assert_eq!(page_of(&mut joined, "after"), 1);
}

#[test]
fn a_tall_merged_cell_stays_above_the_text_below_its_columns() {
    let tall = story(85);
    let mut rows = named_rows(10);
    rows[0][0] = NewCell {
        text: tall.clone(),
        attributes: vec![(attribute::ROW_SPAN, "10")],
    };
    for row in &mut rows[1..] {
        row.remove(0);
    }
    let mut layout = above_one_column(table_nodes(None, rows));
    let after = caret(&mut layout, "after", 0);
    assert_eq!(page_of(&mut layout, "after"), 1);
    let parts = areas(&layout, &tall);
    assert_eq!(parts.len(), 4);
    let difference = parts[2].height - parts[3].height;
    assert!((0.0..60.0).contains(&difference), "{difference}");
    for offset in (0..tall.chars().count() as u32).step_by(8) {
        let line = caret(&mut layout, &tall, offset);
        assert!(line.bottom() <= after.y);
        assert!(parts.iter().any(|part| holds(*part, line)));
    }
}

#[test]
fn rows_below_a_high_empty_one_stay_above_the_text_below_their_columns() {
    let mut rows = named_rows(20);
    rows[0][0].attributes = vec![(attribute::ROW_SPAN, "20")];
    for row in &mut rows[1..] {
        row.remove(0);
    }
    let mut table = with_row(table_nodes(None, rows), 1, attribute::ROW_BREAKS);
    let mut of_rows = table.iter_mut().filter(|node| node.kind == NodeKind::Row);
    let high = of_rows.nth(1).unwrap();
    *high = with(high.clone(), attribute::ROW_HEIGHT, 1_000);
    let mut nodes = vec![plain(&story(25))];
    nodes.extend(table);
    let mut layout = above_one_column(nodes);
    assert_eq!(page_of(&mut layout, "1b"), 0);
    assert_eq!(page_of(&mut layout, "2b"), 1);
    let after = caret(&mut layout, "after", 0);
    let last = areas(&layout, "19b")[0];
    assert!(last.x > areas(&layout, "2b")[0].x);
    for row in 2..20 {
        let area = areas(&layout, &format!("{row}b"))[0];
        assert!(area.bottom() <= after.y);
    }
}

#[test]
fn a_table_with_double_borders_is_closed_at_the_end_of_a_page() {
    let mut nodes = table_nodes(None, named_rows(60));
    let borders = "double 1.50 #c00000";
    nodes[0] = with(nodes[0].clone(), attribute::TABLE_BORDERS, "none");
    for node in nodes.iter_mut().filter(|node| node.kind == NodeKind::Cell) {
        for side in CellSide::ALL {
            *node = with(node.clone(), side.border_attribute(), borders);
        }
    }
    let mut layout = on_pages(&between(nodes));
    let page = page_of(&mut layout, "59a");
    let first_below = (0..60).find(|row| page_of(&mut layout, &format!("{row}a")) == page);
    let row = first_below.unwrap();
    layout.scroll_to(0.0);
    layout.centre(at(layout.document(), 2 * row + 1, 0));
    let next = areas(&layout, &format!("{row}b"))[0];
    let last = areas(&layout, &format!("{}b", row - 1))[0];
    let shown = frame(&layout);
    let red = &shown.layer(Layer::Borders).fills;
    let is_covered = |y: f32| {
        let (x, y) = (next.x.round() + 100.5, y.round() + 20.5);
        red.iter().any(|fill| {
            let area = fill.area;
            (area.x..area.right()).contains(&x) && (area.y..area.bottom()).contains(&y)
        })
    };
    assert!(is_covered(next.y - 2.0) && !is_covered(next.y));
    assert!(is_covered(last.bottom() + 2.0) && !is_covered(last.bottom()));
}
