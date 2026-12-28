#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used)]

mod support;

use odist_core::{
    Document, Id, Node, NodeKind, Operation, PageSetup, Selection, Transaction, attribute, edit,
};
use odist_layout::{Caret, CaretShape, DocumentLayout, Movement, Overlays, Sheet};
use odist_scene::{Layer, Point, Rectangle, Turn};
use std::sync::Arc;
use support::tables::*;
use support::*;

const LONG: &str = "Quarterly results of the year";

fn middle(area: Rectangle) -> Point {
    Point {
        x: area.x + area.width / 2.0,
        y: area.y + area.height / 2.0,
    }
}

fn encloses(outer: Rectangle, inner: Rectangle) -> bool {
    inner.x >= outer.x - 0.1
        && inner.right() <= outer.right() + 0.1
        && inner.y >= outer.y - 0.1
        && inner.bottom() <= outer.bottom() + 0.1
}

fn table_with(text: &str, attributes: &[(&'static str, &'static str)]) -> Vec<Node> {
    let mut rows = cells(&LETTERS);
    rows[0][0] = NewCell {
        text: text.to_owned(),
        attributes: attributes.to_vec(),
    };
    table_nodes(None, rows)
}

fn sheets() -> [Sheet; 2] {
    [Sheet::endless(WIDTH), Sheet::pages(&PageSetup::default())]
}

fn ready(nodes: Vec<Node>, sheet: Sheet) -> DocumentLayout {
    let mut layout = lay_out_on(&between(nodes), sheet);
    finish(&mut layout);
    layout
}

fn caret(layout: &mut DocumentLayout, block: usize, offset: u32) -> Rectangle {
    let position = at(layout.document(), block, offset);
    layout.caret_rectangle(position).unwrap()
}

fn length_of(layout: &DocumentLayout, block: usize) -> u32 {
    layout.document().block_at(block).unwrap().text_length()
}

fn lines_of(layout: &mut DocumentLayout, block: usize) -> usize {
    let id = layout.document().block_at(block).unwrap().id;
    layout.paragraph(id).unwrap().layout().lines().len()
}

fn first_cell(layout: &DocumentLayout) -> Id {
    let table = table_in(layout.document());
    table.cells()[0].id
}

fn first_area(layout: &DocumentLayout) -> Rectangle {
    layout.cell_areas(first_cell(layout))[0]
}

fn first_row(layout: &DocumentLayout) -> Id {
    table_in(layout.document()).row_id(0).unwrap()
}

fn turn(layout: &mut DocumentLayout, direction: &str) {
    let cell = first_cell(layout);
    set(layout, cell, attribute::TEXT_DIRECTION, direction);
    finish(layout);
}

#[test]
fn turned_text_stays_in_its_cell_and_answers_the_mouse() {
    for sheet in sheets() {
        for direction in ["up", "down"] {
            let mut layout = ready(table_with(LONG, &[]), sheet.clone());
            let level = first_area(&layout).height;
            turn(&mut layout, direction);
            let cell = first_area(&layout);
            assert!(cell.height > 2.0 * level);
            let length = length_of(&layout, 1);
            for offset in 0..=length {
                let caret = caret(&mut layout, 1, offset);
                assert!(caret.width > caret.height);
                assert!(encloses(cell, caret), "{cell:?} {caret:?}");
                let expected = at(layout.document(), 1, offset);
                assert_eq!(layout.hit_test(middle(caret)), Some(expected));
            }
            let start = caret(&mut layout, 1, 0).y;
            let end = caret(&mut layout, 1, length).y;
            assert_eq!(end < start, direction == "up");
            let level_caret = caret(&mut layout, 2, 0);
            assert!(level_caret.width < level_caret.height);
            turn(&mut layout, "");
            assert_eq!(first_area(&layout).height, level);
        }
    }
}

#[test]
fn turned_text_wraps_to_a_chosen_row_height() {
    for sheet in sheets() {
        let direction = (attribute::TEXT_DIRECTION, "up");
        let mut layout = ready(table_with(LONG, &[direction]), sheet);
        let unwrapped = first_area(&layout).height;
        assert_eq!(lines_of(&mut layout, 1), 1);
        let row = first_row(&layout);
        set(&mut layout, row, attribute::ROW_HEIGHT, "75");
        finish(&mut layout);
        let area = first_area(&layout);
        assert_near(area.height.into(), 100.0, 2.0);
        assert!(area.height < unwrapped);
        assert!(lines_of(&mut layout, 1) > 1);
        let length = length_of(&layout, 1);
        let (start, end) = (caret(&mut layout, 1, 0), caret(&mut layout, 1, length));
        assert!(end.x > start.x);
        assert!(encloses(area, end));
    }
}

#[test]
fn turned_text_lines_up_with_the_end_of_a_taller_row() {
    for sheet in sheets() {
        for (direction, starts_at_bottom) in [("up", true), ("down", false)] {
            let mut nodes = table_with("aaa", &[(attribute::TEXT_DIRECTION, direction)]);
            nodes[1] = with(nodes[1].clone(), attribute::ROW_HEIGHT, 150);
            let mut layout = ready(nodes, sheet.clone());
            let area = first_area(&layout);
            assert_eq!(area.height, 200.0);
            let is_at_bottom = |caret: Rectangle| caret.y - area.y > area.bottom() - caret.bottom();
            assert_eq!(is_at_bottom(caret(&mut layout, 1, 0)), starts_at_bottom);
            let text = layout.document().block_at(1).unwrap().id;
            set(&mut layout, text, attribute::ALIGNMENT, "end");
            finish(&mut layout);
            let end = caret(&mut layout, 1, 3);
            assert_eq!(is_at_bottom(end), !starts_at_bottom);
            let distance = (end.y - area.y).min(area.bottom() - end.bottom());
            assert_near(distance.into(), 5.0, 3.0);
            assert_eq!(
                layout.hit_test(middle(end)),
                Some(at(layout.document(), 1, 3))
            );
            set(&mut layout, text, attribute::ALIGNMENT, "center");
            finish(&mut layout);
            let both = [0, 3].map(|offset| middle(caret(&mut layout, 1, offset)).y);
            let centre = f64::from(both[0] + both[1]) / 2.0;
            assert_near(centre, middle(area).y.into(), 1.5);
        }
    }
}

#[test]
fn vertical_alignment_moves_turned_text_across_its_cell() {
    let left_of = |alignment: &'static str| {
        let attributes = [
            (attribute::TEXT_DIRECTION, "up"),
            (attribute::VERTICAL_ALIGNMENT, alignment),
        ];
        let mut layout = ready(table_with("aaa", &attributes), Sheet::endless(WIDTH));
        let area = first_area(&layout);
        let caret = caret(&mut layout, 1, 0);
        (caret.x - area.x, area.right() - caret.right())
    };
    let (top, middle, bottom) = (left_of("top"), left_of("middle"), left_of("bottom"));
    assert_near(top.0.into(), 8.0, 1.0);
    assert_near(bottom.1.into(), 8.0, 1.0);
    assert_near(middle.0.into(), middle.1.into(), 1.0);
}

#[test]
fn arrow_keys_leave_turned_text_in_the_same_column() {
    let mut rows = cells(&LETTERS);
    rows[1][0] = NewCell {
        text: "A rather long heading for one narrow column".to_owned(),
        attributes: vec![(attribute::TEXT_DIRECTION, "up")],
    };
    let mut layout = ready(table_nodes(None, rows), Sheet::endless(WIDTH));
    assert_eq!(lines_of(&mut layout, 4), 1);
    let from = at(layout.document(), 4, 40);
    let below = layout.moved(from, Movement::Down, None);
    assert_eq!(below.node, at(layout.document(), 7, 0).node);
    let back = layout.moved(below, Movement::Up, None);
    assert_eq!(back.node, from.node);
    let above = layout.moved(back, Movement::Up, None);
    assert_eq!(above.node, at(layout.document(), 1, 0).node);
}

#[test]
fn a_second_paragraph_of_a_turned_cell_goes_beside_the_first() {
    for sheet in sheets() {
        for direction in ["up", "down"] {
            let mut layout = ready(
                table_with("aaa", &[(attribute::TEXT_DIRECTION, direction)]),
                sheet.clone(),
            );
            let document = layout.document().clone();
            let split =
                edit::split_paragraph(&document, Selection::at(at(&document, 1, 1)), &|_| true);
            apply(&mut layout, &split);
            assert!(layout.is_finished());
            let [first, second] = [1, 2].map(|block| caret(&mut layout, block, 0));
            assert_eq!(second.x > first.x, direction == "up");
            assert_near(middle(first).y.into(), middle(second).y.into(), 1.0);
            for block in [1, 2] {
                for offset in 0..=length_of(&layout, block) {
                    let area = caret(&mut layout, block, offset);
                    assert!(encloses(first_area(&layout), area));
                    let expected = at(layout.document(), block, offset);
                    assert_eq!(layout.hit_test(middle(area)), Some(expected));
                }
            }
        }
    }
}

#[test]
fn a_cell_with_a_box_is_not_turned() {
    let nodes = table_with("aaa", &[(attribute::TEXT_DIRECTION, "up")]);
    let mut layout = ready(nodes, Sheet::endless(WIDTH));
    assert!(caret(&mut layout, 1, 0).width > 3.0);
    let document = layout.document().clone();
    let callout = Node::container(NodeKind::Callout).inside(first_cell(&layout));
    let inside = plain("in a box").inside(callout.id);
    let first = document.block_at(1).unwrap().id;
    let boxed = Transaction::new(vec![
        Operation::InsertNode {
            after: Some(first),
            node: Arc::new(callout),
        },
        Operation::InsertNode {
            after: None,
            node: Arc::new(inside),
        },
    ]);
    apply(&mut layout, &boxed);
    finish(&mut layout);
    assert_eq!(caret(&mut layout, 1, 0).width, 2.0);
}

#[test]
fn turned_text_is_drawn_turned() {
    for sheet in sheets() {
        for (direction, turn) in [("up", Turn::Up), ("down", Turn::Down)] {
            let layout = ready(
                table_with("aaa", &[(attribute::TEXT_DIRECTION, direction)]),
                sheet.clone(),
            );
            let document = layout.document();
            let selection = Selection {
                anchor: at(document, 1, 0),
                caret: at(document, 1, 2),
            };
            let overlays = Overlays {
                selection: Some(selection),
                caret: Some(Caret {
                    position: at(document, 1, 0),
                    shape: CaretShape::Bar,
                    thickness: 2.0,
                }),
                ..Overlays::default()
            };
            let shown = frame_with(&layout, overlays, 1.0);
            let area = first_area(&layout);
            let area = Rectangle {
                x: area.x + 100.0,
                y: area.y + 20.0,
                ..area
            };
            let glyphs = &shown.layer(Layer::Text).glyphs;
            let turned: Vec<_> = glyphs.iter().filter(|run| run.turn == turn).collect();
            assert_eq!(turned.len(), 1);
            assert_eq!(&*turned[0].text, "aaa");
            let origin = turned[0].origin;
            assert!(area.contains(origin));
            assert_eq!(origin.x.fract(), 0.0);
            let near_start = if turn == Turn::Up {
                area.bottom() - origin.y
            } else {
                origin.y - area.y
            };
            assert_near(near_start.into(), 5.0, 1.5);
            let selected = &shown.layer(Layer::Selection).fills;
            assert_eq!(selected.len(), 1);
            assert!(selected[0].area.height > 5.0);
            assert!(encloses(area, selected[0].area));
            let caret = shown.layer(Layer::Input).fills[0].area;
            assert_eq!(caret.height, 2.0);
            assert_near(middle(caret).y.into(), origin.y.into(), 1.5);
        }
    }
}

#[test]
fn turned_underlines_and_highlights_run_along_the_text() {
    let mut nodes = table_with("aaa", &[(attribute::TEXT_DIRECTION, "up")]);
    let text = nodes
        .iter()
        .position(|node| node.text().is_some_and(|text| text.as_str() == "aaa"));
    let marks = odist_core::Marks {
        look: odist_core::Look::UNDERLINE,
        highlight: Some(odist_core::ColorChoice::Named(
            odist_core::NamedColor::Yellow,
        )),
        ..odist_core::Marks::default()
    };
    nodes[text.unwrap()].content =
        odist_core::Content::Text(odist_core::Text::marked("aaa", marks));
    let layout = ready(nodes, Sheet::endless(WIDTH));
    let shown = frame(&layout);
    let line = shown.layer(Layer::Underlines).fills[0].area;
    let highlight = shown.layer(Layer::Highlights).fills[0].area;
    assert!(line.height > 5.0 * line.width);
    assert_near(line.height.into(), highlight.height.into(), 1.0);
    assert!(highlight.x < line.x && highlight.right() > line.right());
}

#[test]
fn a_turned_cell_is_not_cut_by_the_end_of_a_page() {
    let words = "word ".repeat(60);
    for lines in 20..34 {
        let mut nodes = vec![plain(&vec!["line"; lines].join("\u{2028}"))];
        let mut table = table_with(&words, &[(attribute::TEXT_DIRECTION, "up")]);
        table[1] = with(table[1].clone(), attribute::ROW_BREAKS, "true");
        nodes.extend(table);
        let mut layout = lay_out_on(&document_of(nodes), Sheet::pages(&PageSetup::default()));
        finish(&mut layout);
        let areas = layout.cell_areas(first_cell(&layout));
        assert_eq!(areas.len(), 1);
        let text = layout.document().block_at(1).unwrap().id;
        let page = layout.page_of(at(layout.document(), 1, 0)).unwrap();
        let sheet = layout.page_area(page).unwrap();
        for offset in (0..300).step_by(7) {
            let caret = caret(&mut layout, 1, offset);
            assert!(encloses(sheet, caret) && encloses(areas[0], caret));
            assert_eq!(layout.hit_test(middle(caret)).unwrap().node, text);
        }
    }
}

#[test]
fn turned_text_in_a_row_that_continues_keeps_its_place() {
    let story = vec!["line"; 50].join("\u{2028}");
    let mut rows = cells(&LETTERS);
    rows[0][0].attributes = vec![(attribute::TEXT_DIRECTION, "up")];
    rows[0][1].text = story;
    let mut nodes = table_nodes(None, rows);
    nodes[1] = with(nodes[1].clone(), attribute::ROW_BREAKS, "true");
    let mut layout = ready(nodes, Sheet::pages(&PageSetup::default()));
    let areas = layout.cell_areas(first_cell(&layout));
    assert_eq!(areas.len(), 2);
    for offset in 0..=3 {
        let caret = caret(&mut layout, 1, offset);
        assert!(encloses(areas[0], caret));
        let expected = at(layout.document(), 1, offset);
        assert_eq!(layout.hit_test(middle(caret)), Some(expected));
    }
}

#[test]
fn a_letter_lays_out_only_the_paragraphs_of_its_turned_cell() {
    let direction = (attribute::TEXT_DIRECTION, "up");
    let mut rows = cells(&LETTERS);
    for row in &mut rows {
        row[0].attributes = vec![direction];
    }
    let mut layout = ready(table_nodes(None, rows), Sheet::endless(WIDTH));
    let document = layout.document().clone();
    let laid_out = layout.paragraphs_laid_out();
    let place = Selection::at(at(&document, 4, 1));
    apply(&mut layout, &edit::insert_text(&document, place, "x"));
    assert_eq!(layout.paragraphs_laid_out(), laid_out + 1);
    assert!(layout.is_finished());
}

#[test]
fn a_shorter_page_wraps_long_turned_text_again() {
    let words = "word ".repeat(60);
    let nodes = table_with(&words, &[(attribute::TEXT_DIRECTION, "up")]);
    let mut layout = ready(nodes, Sheet::pages(&PageSetup::default()));
    let tall = first_area(&layout).height;
    let mut setup = PageSetup::default();
    setup.margins.bottom += 100.0;
    layout.set_sheet(Sheet::pages(&setup));
    finish(&mut layout);
    let short = first_area(&layout).height;
    assert!(short < tall - 100.0);
    let mut fresh = lay_out_on(layout.document(), Sheet::pages(&setup));
    finish(&mut fresh);
    assert_eq!(first_area(&fresh).height, short);
}

fn turned_cell_of_two(first: &str, second: &str) -> Vec<Node> {
    let mut nodes = table_with(first, &[(attribute::TEXT_DIRECTION, "up")]);
    let place = nodes
        .iter()
        .position(|node| node.text().is_some_and(|text| text.as_str() == first));
    let place = place.unwrap();
    let cell = nodes[place].parent.unwrap();
    nodes.insert(place + 1, plain(second).inside(cell));
    nodes
}

fn assert_turned_like_new(layout: &mut DocumentLayout, blocks: std::ops::Range<usize>) {
    let mut fresh = lay_out_all(layout.document());
    assert_eq!(first_area(layout), first_area(&fresh));
    for block in blocks {
        let expected = caret(&mut fresh, block, 0);
        assert_eq!(caret(layout, block, 0), expected);
    }
}

#[test]
fn a_turned_cell_shrinks_when_its_longest_paragraph_goes() {
    let nodes = turned_cell_of_two("aaa", LONG);
    let mut layout = ready(nodes, Sheet::endless(WIDTH));
    let both = first_area(&layout).height;
    let second = layout.document().block_at(2).unwrap().id;
    let nodes = layout.document().node(second).unwrap().clone();
    let first = layout.document().block_at(1).unwrap().id;
    let removal = Transaction::new(vec![Operation::RemoveNode {
        after: Some(first),
        node: nodes,
    }]);
    apply(&mut layout, &removal);
    finish(&mut layout);
    assert!(first_area(&layout).height < both / 2.0);
    assert_turned_like_new(&mut layout, 1..3);
}

fn type_and_centre_lines(layout: &mut DocumentLayout, block: usize, text: &str) {
    let document = layout.document().clone();
    let typed = edit::insert_text(&document, Selection::at(at(&document, block, 0)), text);
    let centred = (0..20).map(|block| Operation::SetAttribute {
        node: document.block_at(block).unwrap().id,
        name: attribute::ALIGNMENT.into(),
        from: None,
        to: Some("center".into()),
    });
    let operations = typed.operations.iter().cloned().chain(centred);
    apply(layout, &Transaction::new(operations.collect()));
}

fn below_many_lines() -> Document {
    let mut nodes: Vec<Node> = (0..80).map(|_| plain("line")).collect();
    nodes.extend(turned_cell_of_two(LONG, "bb"));
    document_of(nodes)
}

#[test]
fn a_turned_cell_changed_during_background_work_is_laid_out_as_a_whole() {
    let mut layout = lay_out(&below_many_lines());
    let waiting = Waiting::default();
    layout.continue_in_background(&waiting, &no_wake());
    type_and_centre_lines(&mut layout, 81, "x");
    let estimated = first_area(&layout).height;
    waiting.finish();
    layout.take_finished();
    assert!(!layout.is_finished());
    assert_eq!(first_area(&layout).height, estimated);
    layout.continue_in_background(&waiting, &no_wake());
    waiting.finish();
    layout.take_finished();
    assert!(layout.is_finished());
    assert_ne!(first_area(&layout).height, estimated);
    assert_turned_like_new(&mut layout, 80..83);
}

#[test]
fn a_change_of_one_paragraph_orders_its_whole_turned_cell() {
    let mut layout = lay_out_all(&below_many_lines());
    type_and_centre_lines(&mut layout, 81, "many more words in the second paragraph ");
    assert!(!layout.is_finished());
    finish(&mut layout);
    assert_turned_like_new(&mut layout, 80..83);
}

#[test]
fn turned_text_ends_at_the_top_of_a_high_row_in_a_group_that_breaks() {
    let mut rows: Vec<Vec<NewCell>> = (0..40)
        .map(|row| vec!["joined".into(), format!("text {row}").as_str().into()])
        .collect();
    rows[0][0].attributes = vec![(attribute::ROW_SPAN, "40")];
    for row in &mut rows[1..] {
        row.remove(0);
    }
    rows[1][0].attributes = vec![(attribute::TEXT_DIRECTION, "up")];
    let mut nodes = table_nodes(None, rows);
    let mut of_rows = nodes.iter_mut().filter(|node| node.kind == NodeKind::Row);
    let high = of_rows.nth(1).unwrap();
    *high = with(high.clone(), attribute::ROW_HEIGHT, 150);
    let mut layout = ready(nodes, Sheet::pages(&PageSetup::default()));
    let area = cell_area(&layout, "text 1");
    assert_eq!(area.height, 200.0);
    let start = caret(&mut layout, 3, 0);
    assert_near(f64::from(area.bottom() - start.bottom()), 5.0, 1.5);
    let expected = at(layout.document(), 3, 0);
    assert_eq!(layout.hit_test(middle(start)), Some(expected));
    let drawn = frame(&layout);
    let glyphs = &drawn.layer(Layer::Text).glyphs;
    let run = glyphs.iter().find(|run| run.turn == Turn::Up).unwrap();
    assert_near((run.origin.y - 20.0).into(), start.bottom().into(), 1.5);
}

#[test]
fn every_part_of_a_turned_line_belongs_to_its_paragraph() {
    for direction in ["up", "down"] {
        let mut nodes = table_nodes(None, cells(&LETTERS));
        let first = nodes
            .iter()
            .position(|node| node.text().is_some_and(|text| text.as_str() == "aaa"))
            .unwrap();
        let cell = nodes[first].parent.unwrap();
        for text in ["third", "second"] {
            let spaced = with(plain(text), attribute::SPACE_AFTER, 24.0).inside(cell);
            nodes.insert(first + 1, spaced);
        }
        let mut layout = lay_out(&between(nodes));
        set(&mut layout, cell, attribute::TEXT_DIRECTION, direction);
        finish(&mut layout);
        for text in ["aaa", "second", "third"] {
            let position = at(layout.document(), block_of(layout.document(), text), 0);
            let line = layout.caret_rectangle(position).unwrap();
            for x in [line.x + 1.0, line.x + line.width / 2.0, line.right() - 1.0] {
                let hit = layout.hit_test(Point { x, y: line.y + 1.0 }).unwrap();
                assert_eq!(hit.node, position.node, "{direction} {text} {x} {line:?}");
            }
        }
    }
}
