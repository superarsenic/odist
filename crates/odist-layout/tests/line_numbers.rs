#![forbid(unsafe_code)]
#![allow(clippy::unwrap_used)]

mod support;

use odist_core::edit;
use odist_core::{Document, Id, Node, NodeKind, PageSetup, Position, Selection, attribute};
use odist_layout::{DocumentLayout, LineNumbers, NotePlace, Sheet};
use odist_scene::{Fill, Frame, GlyphRun, Layer, Rectangle};
use odist_text::LayoutStyle;
use support::notes::{note_text, with_marks, with_notes};
use support::tables::*;
use support::*;

const LONG: &str = "a paragraph long enough to wrap onto several display lines, because it keeps \
                    going and going well past the width of a single line of text in the editor";
const FROM_CARET: LineNumbers = LineNumbers {
    counts_from_caret: true,
    ..NUMBERS
};

fn texts(frame: &Frame) -> Vec<&str> {
    let numbers = &frame.layer(Layer::LineNumbers).glyphs;
    numbers.iter().map(|run| run.text.as_ref()).collect()
}

fn bars(frame: &Frame) -> &[Fill] {
    &frame.layer(Layer::ParagraphBars).fills
}

fn with_caret(layout: &DocumentLayout, block: usize, offset: u32, numbers: LineNumbers) -> Frame {
    let caret = at(layout.document(), block, offset);
    numbers_at(layout, 1.0, &LineNumbers { caret, ..numbers })
}

fn on_pages(document: &Document, columns: u8) -> DocumentLayout {
    let setup = PageSetup {
        columns,
        ..PageSetup::default()
    };
    let mut layout = lay_out_on(document, Sheet::pages(&setup));
    finish(&mut layout);
    layout
}

fn line(layout: &mut DocumentLayout, block: usize, line: usize) -> Rectangle {
    let id = layout.document().block_at(block).unwrap().id;
    let area = layout.line_area(id, line).unwrap().area;
    Rectangle {
        x: area.x + ORIGIN.x,
        y: area.y + ORIGIN.y,
        ..area
    }
}

fn line_count(layout: &mut DocumentLayout, block: usize) -> usize {
    let id = layout.document().block_at(block).unwrap().id;
    layout.paragraph(id).unwrap().layout().lines().len()
}

fn width_of(run: &GlyphRun) -> f32 {
    let style = LayoutStyle {
        size: run.size,
        ..LayoutStyle::default()
    };
    typesetter().lay_out(&run.text, &style, &[], None).lines()[0].width
}

#[test]
fn every_paragraph_has_its_number_beside_its_first_line() {
    let mut layout = lay_out_all(&document_of(vec![
        plain("one"),
        plain(LONG),
        plain("three"),
    ]));
    let frame = with_caret(&layout, 1, 90, NUMBERS);
    assert_eq!(texts(&frame), ["1", "2", "3"]);
    for (block, run) in frame.layer(Layer::LineNumbers).glyphs.iter().enumerate() {
        let id = layout.document().block_at(block).unwrap().id;
        let baseline = layout.paragraph(id).unwrap().layout().lines()[0].baseline;
        let first = line(&mut layout, block, 0);
        assert_near(run.origin.y.into(), (first.y + baseline).into(), 0.51);
        assert_near(
            (run.origin.x + width_of(run)).into(),
            (ORIGIN.x - 30.0).into(),
            0.01,
        );
        let is_current = block == 1;
        assert_eq!(
            run.color,
            [NUMBERS.color, NUMBERS.current][usize::from(is_current)]
        );
    }
}

#[test]
fn a_number_is_written_like_text_of_the_same_digits() {
    let mut layout = lay_out_all(&document_of((0..1_250).map(|_| plain("line")).collect()));
    layout.scroll_to(1e9);
    let frame = with_caret(&layout, 0, 0, NUMBERS);
    let run = frame.layer(Layer::LineNumbers).glyphs.last().unwrap();
    assert_eq!(run.text.as_ref(), "1250");
    let style = LayoutStyle {
        size: run.size,
        ..LayoutStyle::default()
    };
    let shaped = typesetter().lay_out(&run.text, &style, &[], None);
    let shaped = &shaped.lines()[0].runs[0];
    assert_eq!(shaped.glyphs.len(), run.glyphs.len());
    assert_eq!(shaped.clusters, run.clusters);
    for (shaped, written) in shaped.glyphs.iter().zip(run.glyphs.iter()) {
        assert_eq!(shaped.glyph, written.glyph);
        assert_near(written.x.into(), shaped.x.into(), 0.01);
    }
}

#[test]
fn numbers_from_the_caret_count_display_lines() {
    let paragraphs = ["one", "two", LONG, "last"].map(plain);
    let mut layout = lay_out_all(&document_of(paragraphs.to_vec()));
    let wrapped = line_count(&mut layout, 2);
    assert!(wrapped >= 2);
    let frame = with_caret(&layout, 1, 0, FROM_CARET);
    let labels = texts(&frame);
    assert_eq!(labels[..2], ["1", "2"]);
    let below: Vec<String> = (1..=wrapped + 1).map(|line| line.to_string()).collect();
    assert_eq!(labels[2..], below);
    assert_eq!(
        frame.layer(Layer::LineNumbers).glyphs[1].color,
        NUMBERS.current
    );

    let end = layout.document().block_at(2).unwrap().text_length();
    let frame = with_caret(&layout, 2, end, FROM_CARET);
    let labels = texts(&frame);
    assert_eq!(labels[wrapped], (wrapped - 1).to_string());
    assert_eq!(labels[wrapped + 1..], ["3", "1"]);
}

#[test]
fn numbers_count_on_from_a_caret_outside_the_view() {
    let document = document_of((0..200).map(|_| plain("line")).collect());
    let mut layout = lay_out_all(&document);
    layout.scroll_to(1e9);
    let frame = with_caret(&layout, 0, 0, FROM_CARET);
    assert_eq!(texts(&frame).last(), Some(&"199"));
    let shown = texts(&frame).len();
    let frame = with_caret(&layout, 0, 0, NUMBERS);
    assert_eq!(texts(&frame).last(), Some(&"200"));
    assert_eq!(bars(&frame).len(), shown);
}

#[test]
fn a_bar_joins_the_first_and_last_line_of_each_paragraph() {
    let mut layout = lay_out_all(&chapter(400));
    let long = (0..5)
        .find(|block| line_count(&mut layout, *block) >= 3)
        .unwrap();
    let frame = with_caret(&layout, long, 0, NUMBERS);
    let bar = bars(&frame)[long];
    let first = line(&mut layout, long, 0);
    let count = line_count(&mut layout, long);
    let last = line(&mut layout, long, count - 1);
    assert_near(bar.area.y.into(), (first.y + 2.0).into(), 0.51);
    assert_near(bar.area.bottom().into(), (last.bottom() - 2.0).into(), 0.51);
    assert_near(bar.area.right().into(), (first.x - 20.0).into(), 0.51);
    assert_eq!(bar.area.width, 2.0);
    let next = bars(&frame)[long + 1];
    assert!(next.area.y > bar.area.bottom());
    assert_eq!(next.area.x, bar.area.x);
    assert_eq!(bar.color, NUMBERS.current);
    assert_eq!(next.color, NUMBERS.color.with_alpha(0.45));

    let without = LineNumbers {
        paragraph_bars: false,
        ..NUMBERS
    };
    let frame = with_caret(&layout, long, 0, without);
    assert!(bars(&frame).is_empty());
    let run = &frame.layer(Layer::LineNumbers).glyphs[0];
    assert_near(
        (run.origin.x + width_of(run)).into(),
        (ORIGIN.x - 20.0).into(),
        0.01,
    );
}

#[test]
fn a_bar_goes_on_past_the_edges_of_the_view() {
    let mut layout = lay_out_all(&document_of(vec![plain(&LONG.repeat(40))]));
    let height = line(&mut layout, 0, 0).height;
    layout.scroll_to(f64::from(TOP_MARGIN + height * 4.0));
    let frame = with_caret(&layout, 0, 0, NUMBERS);
    let bar = bars(&frame)[0].area;
    assert!(bar.y < ORIGIN.y - height);
    assert!(bar.bottom() > ORIGIN.y + VIEW);
    assert!(texts(&frame).is_empty());
}

#[test]
fn bars_keep_their_distance_from_numbers_of_any_length() {
    let document = document_of((0..120).map(|_| plain("line")).collect());
    for columns in [1, 2] {
        let mut layout = on_pages(&document, columns);
        let mut lengths = std::collections::BTreeSet::new();
        for block in [0, 119] {
            layout.reveal(at(&document, block, 0), 0.0, 0.0);
            let page = layout.page_area(0).unwrap();
            let middle = ORIGIN.x + page.x + page.width / 2.0;
            let frame = with_caret(&layout, block, 0, NUMBERS);
            let runs = &frame.layer(Layer::LineNumbers).glyphs;
            assert_eq!(runs.len(), bars(&frame).len());
            for (run, bar) in runs.iter().zip(bars(&frame)) {
                let gap = if bar.area.x < middle {
                    bar.area.x - run.origin.x - width_of(run)
                } else {
                    run.origin.x - bar.area.right()
                };
                assert_near(gap.into(), 8.0, 0.51);
                lengths.insert(run.text.len());
            }
        }
        assert_eq!(lengths.into_iter().collect::<Vec<_>>(), [1, 2, 3]);
    }
}

#[test]
fn numbers_of_columns_stand_outside_the_sheet() {
    let nodes = (0..90).map(|_| plain(LONG)).collect();
    let document = document_of(nodes);
    for columns in 1..=3 {
        let layout = on_pages(&document, columns);
        let frame = with_caret(&layout, 0, 0, NUMBERS);
        let page = layout.page_area(0).unwrap();
        let (left, right) = (page.x + ORIGIN.x, page.right() + ORIGIN.x);
        let mut places: Vec<i32> = bars(&frame)
            .iter()
            .map(|bar| (bar.area.x - left) as i32)
            .collect();
        places.sort_unstable();
        places.dedup();
        let right_side = (right - left) as i32 + 20;
        let expected = match columns {
            1 => vec![-22],
            2 => vec![-22, right_side],
            _ => vec![-70, -22, right_side],
        };
        assert_eq!(places.len(), expected.len());
        for (place, expected) in places.iter().zip(expected) {
            assert!((place - expected).abs() <= 1, "{place} {expected}");
        }
        let room = layout.room_beside_sheet(true);
        for run in &frame.layer(Layer::LineNumbers).glyphs {
            assert!(run.origin.x >= left - room.left);
            assert!(run.origin.x + width_of(run) <= right + room.right);
            assert!(run.origin.x + width_of(run) < left || run.origin.x > right);
        }
    }
}

#[test]
fn a_paragraph_split_between_columns_has_a_bar_on_each_side() {
    let mut layout = on_pages(&document_of(vec![plain(&LONG.repeat(14))]), 2);
    let page = layout.page_area(0).unwrap();
    let count = line_count(&mut layout, 0);
    let last = line(&mut layout, 0, count - 1);
    let frame = with_caret(&layout, 0, 0, FROM_CARET);
    let bars = bars(&frame);
    assert_eq!(bars.len(), 2);
    assert!(bars[0].area.right() < page.x + ORIGIN.x);
    assert!(bars[1].area.x > page.right() + ORIGIN.x);
    assert_near(
        bars[1].area.bottom().into(),
        (last.bottom() - 2.0).into(),
        0.51,
    );
}

#[test]
fn only_the_first_cell_of_a_row_has_a_number() {
    for layout in [lay_out_all(&letters()), on_pages(&letters(), 1)] {
        let frame = with_caret(&layout, 5, 0, NUMBERS);
        assert_eq!(texts(&frame), ["1", "2", "5", "8", "11"]);
        assert_eq!(bars(&frame).len(), 5);
        assert_eq!(bars(&frame)[2].color, NUMBERS.current);
        let frame = with_caret(&layout, 5, 0, FROM_CARET);
        assert_eq!(texts(&frame), ["2", "1", "5", "1", "2"]);
    }
}

#[test]
fn a_row_below_a_merged_cell_has_the_number_of_its_own_first_cell() {
    let mut rows = cells(&LETTERS);
    rows[0][0].attributes = vec![(attribute::ROW_SPAN, "2")];
    rows[1].remove(0);
    let layout = lay_out_all(&between(table_nodes(None, rows)));
    let frame = with_caret(&layout, 0, 0, NUMBERS);
    assert_eq!(texts(&frame), ["1", "2", "5", "7", "10"]);
}

#[test]
fn numbers_beside_a_merged_cell_never_stand_on_each_other() {
    let mut rows = cells(&LETTERS);
    rows[0][0].attributes = vec![
        (attribute::ROW_SPAN, "2"),
        (attribute::VERTICAL_ALIGNMENT, "bottom"),
    ];
    rows[1].remove(0);
    let document = between(table_nodes(None, rows));
    for layout in [lay_out_all(&document), on_pages(&document, 1)] {
        for (caret, expected) in [
            (0, ["1", "5", "7", "10"]),
            (1, ["1", "2", "7", "10"]),
            (4, ["1", "5", "7", "10"]),
        ] {
            let frame = with_caret(&layout, caret, 0, NUMBERS);
            assert_eq!(texts(&frame), expected);
            let bars = bars(&frame);
            assert_eq!(bars.len(), expected.len());
            for pair in bars.windows(2) {
                assert!(pair[0].area.bottom() <= pair[1].area.y);
            }
        }
    }
}

#[test]
fn a_table_in_a_first_cell_has_numbers_and_one_in_another_cell_has_none() {
    for (cell, expected) in [
        (0, vec!["1", "2", "3", "5", "9", "12", "15"]),
        (1, vec!["1", "2", "9", "12", "15"]),
    ] {
        let mut nodes = table_nodes(None, cells(&LETTERS));
        let is_cell = |node: &&Node| node.kind == NodeKind::Cell;
        let id = nodes.iter().filter(is_cell).nth(cell).unwrap().id;
        let place = nodes.iter().position(|node| node.parent == Some(id));
        let inner = table_nodes(Some(id), cells(&[&["x", "y"], &["z", "w"]]));
        let after = place.unwrap() + 1;
        nodes.splice(after..after, inner);
        let layout = lay_out_all(&between(nodes));
        let frame = with_caret(&layout, 4, 0, NUMBERS);
        assert_eq!(texts(&frame), expected);
        let marked = bars(&frame)
            .iter()
            .position(|bar| bar.color == NUMBERS.current);
        assert_eq!(marked, Some([3, 1][cell]));
    }
}

#[test]
fn turned_text_has_one_number_and_a_bar_along_its_cell() {
    let mut rows = cells(&LETTERS);
    rows[1][0] = NewCell {
        text: "Quarterly results of the year".into(),
        attributes: vec![(attribute::TEXT_DIRECTION, "up")],
    };
    let mut nodes = table_nodes(None, rows);
    let first = nodes.iter().position(|node| {
        node.text()
            .is_some_and(|text| text.as_str().starts_with("Quarterly"))
    });
    let first = first.unwrap();
    nodes.insert(
        first + 1,
        plain("more").inside(nodes[first].parent.unwrap()),
    );
    for sheet in [Sheet::endless(WIDTH), Sheet::pages(&PageSetup::default())] {
        let mut layout = lay_out_on(&between(nodes.clone()), sheet);
        finish(&mut layout);
        let frame = with_caret(&layout, 5, 2, NUMBERS);
        assert_eq!(texts(&frame), ["1", "2", "5", "9", "12"]);
        let area = line(&mut layout, 4, 0);
        let bar = bars(&frame)[2];
        assert!(area.height > 3.0 * area.width);
        assert_near(bar.area.y.into(), (area.y + 2.0).into(), 0.51);
        assert_near(bar.area.bottom().into(), (area.bottom() - 2.0).into(), 0.51);
        assert_eq!(bar.color, NUMBERS.current);
        let frame = with_caret(&layout, 5, 2, FROM_CARET);
        assert_eq!(texts(&frame), ["2", "1", "5", "1", "2"]);
    }
}

#[test]
fn numbers_follow_what_is_edited() {
    let mut layout = lay_out_all(&letters());
    let start = Selection::at(at(layout.document(), 0, 0));
    let more = edit::insert_text(layout.document(), start, "new\nnew\n");
    apply(&mut layout, &more);
    let frame = with_caret(&layout, 0, 0, NUMBERS);
    assert_eq!(texts(&frame), ["1", "2", "3", "4", "7", "10", "13"]);
    let row = Selection::at(at(layout.document(), 6, 0));
    let without_row = edit::delete_table_rows(layout.document(), row);
    apply(&mut layout, &without_row);
    let frame = with_caret(&layout, 0, 0, NUMBERS);
    assert_eq!(texts(&frame), ["1", "2", "3", "4", "7", "10"]);
    let first_cell = Selection::at(at(layout.document(), 3, 0));
    let wrapped = edit::insert_text(layout.document(), first_cell, LONG);
    apply(&mut layout, &wrapped);
    let lines = line_count(&mut layout, 3);
    assert!(lines > 1);
    let frame = with_caret(&layout, 0, 0, FROM_CARET);
    assert_eq!(
        texts(&frame).last(),
        Some(&(4 + lines).to_string().as_str())
    );
}

#[test]
fn notes_are_numbered_after_the_text_wherever_they_stand() {
    let note = Id::generate();
    let marked = with_marks("text", &[note], "");
    let notes = vec![(note, vec![note_text("first"), note_text("second")])];
    let document = with_notes(vec![marked, plain("after")], notes);
    for place in [NotePlace::EndOfChapter, NotePlace::FootOfPage] {
        let mut layout = on_pages(&document, 1);
        layout.set_note_place(place);
        layout.set_view_height(2_000.0);
        finish(&mut layout);
        let frame = with_caret(&layout, 0, 0, NUMBERS);
        assert_eq!(texts(&frame), ["1", "2", "3", "4"], "{place:?}");
        assert_eq!(bars(&frame).len(), 4);
    }
}

#[test]
fn numbers_keep_their_size_when_the_document_is_zoomed() {
    let layout = on_pages(&document_of(vec![plain("line")]), 1);
    let page = layout.page_area(0).unwrap();
    let left = f64::from(page.x + ORIGIN.x);
    for zoom in [0.5, 1.0, 2.0] {
        let numbers = LineNumbers { zoom, ..NUMBERS };
        let frame = numbers_at(&layout, zoom, &numbers);
        let run = &frame.layer(Layer::LineNumbers).glyphs[0];
        let shown = |length: f64| length * f64::from(zoom);
        assert_near(shown(run.size.into()), 13.0, 0.001);
        let end = f64::from(run.origin.x + width_of(run));
        assert_near(shown(left - end), 30.0, 0.51);
        let bar = bars(&frame)[0].area;
        assert_near(shown(bar.width.into()), 2.0, 0.001);
        assert_near(shown(left - f64::from(bar.right())), 20.0, 1.01);
    }
}

#[test]
fn the_room_beside_the_sheet_fits_the_widest_columns() {
    let document = document_of(vec![plain("one"), plain("two")]);
    let room = |layout: &DocumentLayout, shows_numbers| {
        let room = layout.room_beside_sheet(shows_numbers);
        (room.left, room.right)
    };
    let endless = lay_out(&document);
    assert_eq!(room(&endless, true), (80.0, 80.0));
    assert_eq!(room(&endless, false), (32.0, 32.0));
    for (columns, expected) in [(1, (68.0, 28.0)), (2, (68.0, 68.0)), (3, (116.0, 68.0))] {
        let layout = on_pages(&document, columns);
        assert_eq!(room(&layout, true), expected);
        assert_eq!(room(&layout, false), (28.0, 28.0));
    }
    let mut layout = on_pages(&document, 1);
    let second = Selection::at(at(&document, 1, 0));
    let split = edit::set_text_columns(&document, second, Some(3));
    apply(&mut layout, &split);
    assert_eq!(room(&layout, true), (116.0, 68.0));
}

#[test]
fn a_caret_that_is_nowhere_leaves_plain_numbers() {
    let layout = lay_out_all(&document_of(vec![plain("one"), plain("two")]));
    let caret = Position::new(Id::generate(), 0);
    let frame = numbers_at(
        &layout,
        1.0,
        &LineNumbers {
            caret,
            ..FROM_CARET
        },
    );
    assert_eq!(texts(&frame), ["1", "2"]);
}
