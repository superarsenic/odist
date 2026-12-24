use crate::page::Page;
use crate::sample::{at, build, comment, custom, document_of, image, marked, paragraph};
use crate::table::{between_paragraphs, first_table, table_of, three_by_three};
use crate::table_edit::{assert_rectangular, cell_of, row_of, size, with_attribute};
use scribe_core::edit::{self, BorderEdges, Side, SortOrder};
use scribe_core::style::{BorderLine, LineStyle, TableStyles};
use scribe_core::{
    AnnotationMark, AnnotationRole, AnnotationSet, CellPlace, Content, Document, Id, Look,
    MAX_TABLE_DEPTH, Marks, NodeKind, Operation, Selection, TableExtent, Transaction, attribute,
};
use serde_json::json;
use std::cmp::Ordering;
use std::sync::Arc;

fn tables(document: &Document) -> Vec<Id> {
    let mut open: Vec<Id> = document.roots().iter().rev().copied().collect();
    let mut found = Vec::new();
    while let Some(id) = open.pop() {
        let node = document.node(id).unwrap();
        if node.kind == NodeKind::Table {
            found.push(id);
        }
        open.extend(node.children().iter().rev());
    }
    found
}

fn two_by_two() -> Page {
    between_paragraphs(table_of(&[&["a", "b"], &["c", "d"]]))
}

fn with_table(page: &Page, block: usize, rows: usize, columns: usize) -> Page {
    let caret = page.caret(block, 0);
    page.after(|document| edit::insert_table(document, caret, rows, columns))
}

fn typed(page: &Page, block: usize, text: &str) -> Page {
    let caret = page.caret(block, 0);
    page.after(|document| edit::insert_text(document, caret, text))
}

fn merged(page: &Page, first: usize, last: usize) -> Page {
    let area = page.whole(first, last);
    page.after(|document| edit::merge_cells(document, area))
}

fn spans(page: &Page, row: usize, column: usize) -> (usize, usize) {
    let table = first_table(&page.document);
    let cell = table.owner(CellPlace { row, column }).unwrap();
    (cell.row_span, cell.column_span)
}

#[test]
fn a_new_table_takes_the_place_of_an_empty_paragraph_and_holds_the_caret() {
    let mut page = Page::of(&["before", "", "after"]);
    let caret = page.caret(1, 0);
    let after = page.change(|document| edit::insert_table(document, caret, 2, 3));
    assert_eq!(size(&page), (2, 3));
    assert_eq!(page.document.block_count(), 8);
    assert_eq!(after, page.caret(1, 0));
}

#[test]
fn a_new_table_keeps_the_break_of_the_paragraph_it_replaces() {
    let mut empty = paragraph("");
    let own_break = Some(json!("page"));
    empty.attributes = empty.attributes.with(attribute::BREAK, own_break.clone());
    let nodes = vec![paragraph("before"), empty, paragraph("after")];
    let page = with_table(&build(nodes).unwrap().into(), 1, 1, 1);
    let table = first_table(&page.document).id();
    let table = page.document.node(table).unwrap();
    assert_eq!(table.attributes.get(attribute::BREAK).cloned(), own_break);
}

#[test]
fn a_table_at_the_end_is_followed_by_a_paragraph() {
    let page = with_table(&Page::of(&["only"]), 0, 1, 2);
    assert_eq!(page.texts(), ["only", "", "", ""]);
    assert_eq!(page.block(3).parent, None);
    let alone = with_table(&Page::of(&[""]), 0, 1, 1);
    assert_eq!(alone.document.block_count(), 3);
    let text = Page::of(&["x"]);
    for (rows, columns) in [(0, 2), (2, 0), (100_001, 1), (usize::MAX, 2)] {
        text.assert_unchanged_by(|document| {
            edit::insert_table(document, text.caret(0, 0), rows, columns)
        });
    }
}

#[test]
fn a_table_can_be_placed_inside_a_cell() {
    let page = with_table(&two_by_two(), 2, 1, 2);
    assert_eq!(
        page.texts(),
        ["before", "a", "b", "", "", "", "c", "d", "after"]
    );
    assert_eq!(tables(&page.document).len(), 2);
    assert_eq!(page.block(5).parent, page.block(2).parent);
    let empty = with_table(&Page::of(&["x"]), 0, 1, 1);
    let nested = with_table(&empty, 1, 1, 1);
    assert_eq!(nested.document.block_count(), 4);
    assert_eq!(tables(&nested.document).len(), 2);
    assert_ne!(nested.block(1).parent, nested.block(2).parent);
}

#[test]
fn tables_stop_nesting_at_a_fixed_depth() {
    let mut page = Page::of(&[""]);
    let mut caret = page.caret(0, 0);
    for depth in 1..=MAX_TABLE_DEPTH {
        caret = page.change(|document| edit::insert_table(document, caret, 1, 1));
        assert_eq!(tables(&page.document).len(), depth);
    }
    page.assert_unchanged_by(|document| edit::insert_table(document, caret, 1, 1));
}

#[test]
fn outer_commands_carry_nested_tables_along() {
    let page = typed(&with_table(&two_by_two(), 1, 1, 1), 2, "in");
    let texts = ["before", "a", "in", "", "b", "c", "d", "after"];
    assert_eq!(page.texts(), texts);
    let first = page.caret(1, 0);
    let down = page.after(|document| edit::move_table_rows(document, first, Side::After));
    assert_eq!(
        down.texts(),
        ["before", "c", "d", "a", "in", "", "b", "after"]
    );
    let right = page.after(|document| edit::move_table_columns(document, first, Side::After));
    assert_eq!(
        right.texts(),
        ["before", "b", "a", "in", "", "d", "c", "after"]
    );
    assert_eq!(tables(&merged(&page, 1, 4).document).len(), 2);
    let last = page.caret(5, 0);
    let split = page.after(|document| edit::split_table(document, last));
    assert_eq!(tables(&split.document).len(), 3);
}

#[test]
fn merged_cells_keep_their_text_and_split_again() {
    let page = three_by_three();
    let can_merge = |selection| edit::can_merge_cells(&page.document, selection);
    assert!(!can_merge(page.caret(1, 0)) && can_merge(page.whole(1, 5)));
    let area = page.between((5, 0), (1, 0));
    let joined = page.after(|document| edit::merge_cells(document, area));
    assert_eq!(
        joined.texts(),
        [
            "before", "a", "b", "d", "e", "c", "f", "g", "h", "i", "after"
        ]
    );
    assert_eq!((size(&joined), spans(&joined, 0, 0)), ((3, 3), (2, 2)));
    let can_split = |block| edit::can_split_cell(&joined.document, joined.caret(block, 0));
    assert!(can_split(1) && !can_split(5));
    let caret = joined.caret(1, 0);
    let split = joined.after(|document| edit::split_cell(document, caret));
    assert_eq!(size(&split), (3, 3));
    assert_eq!(first_table(&split.document).cells().len(), 9);
}

#[test]
fn merging_whole_rows_leaves_no_row_empty() {
    let rows = merged(&three_by_three(), 1, 6);
    assert_eq!((size(&rows), spans(&rows, 0, 0)), ((2, 3), (1, 3)));
    let all = merged(&three_by_three(), 1, 9);
    assert_eq!((size(&all), spans(&all, 0, 0)), ((1, 3), (1, 3)));
}

#[test]
fn empty_cells_add_no_lines_when_they_merge() {
    let page = between_paragraphs(table_of(&[&["", "x", ""]]));
    assert_eq!(merged(&page, 1, 3).texts(), ["before", "x", "after"]);
    let page = between_paragraphs(table_of(&[&["", ""]]));
    assert_eq!(merged(&page, 1, 2).texts(), ["before", "", "after"]);
}

#[test]
fn a_merged_cell_keeps_the_borders_around_the_cells_it_was_made_of() {
    let page = three_by_three();
    let area = page.whole(1, 5);
    let thick = Some(BorderLine {
        style: LineStyle::Solid,
        width: 2.0,
        color: None,
    });
    let boxed =
        page.after(|document| edit::set_borders(document, area, BorderEdges::OUTSIDE, thick));
    let joined = merged(&boxed, 1, 5);
    let caret = joined.caret(1, 0);
    let styles = TableStyles::default();
    let drawn = edit::edges_drawn_with(&joined.document, caret, thick, &styles);
    assert_eq!(drawn, BorderEdges::OUTSIDE);
}

#[test]
fn a_cell_divides_without_moving_the_cells_around_it() {
    let page = three_by_three();
    let middle = page.caret(5, 0);
    let divided = page.after(|document| edit::divide_cell(document, middle, 2, 3));
    assert_eq!(
        divided.texts(),
        [
            "before", "a", "b", "c", "d", "e", "", "", "f", "", "", "", "g", "h", "i", "after"
        ]
    );
    assert_eq!(size(&divided), (4, 5));
    assert_eq!(spans(&divided, 0, 1), (1, 3));
    assert_eq!(spans(&divided, 1, 0), (2, 1));
    assert_eq!(spans(&divided, 1, 4), (2, 1));
    let table = first_table(&divided.document);
    let shares = divided.document.column_shares(&table);
    assert!((shares[0] - 1.0 / 3.0).abs() < 0.001 && (shares[1] - 1.0 / 9.0).abs() < 0.001);
    page.assert_unchanged_by(|document| edit::divide_cell(document, middle, 1, 1));
    let outside = page.caret(0, 0);
    page.assert_unchanged_by(|document| edit::divide_cell(document, outside, 2, 2));
}

#[test]
fn a_merged_cell_divides_along_the_grid_it_covers() {
    let page = merged(&three_by_three(), 1, 5);
    let caret = page.caret(1, 0);
    let halves = page.after(|document| edit::divide_cell(document, caret, 1, 2));
    assert_eq!(size(&halves), (3, 3));
    assert_eq!(
        (spans(&halves, 0, 0), spans(&halves, 0, 1)),
        ((2, 1), (2, 1))
    );
    let uneven = page.after(|document| edit::divide_cell(document, caret, 3, 3));
    assert_eq!(size(&uneven), (4, 4));
}

#[test]
fn rows_added_by_dividing_keep_the_settings_of_their_row() {
    let page = two_by_two();
    let caret = page.caret(1, 0);
    let page = page.after(|document| edit::toggle_row_breaks(document, caret));
    let page = with_attribute(&page, row_of(&page, 0), attribute::HEADER, json!("true"));
    let having = |page: &Page, name: &str| {
        [0, 1, 2].map(|row| {
            let row = page.document.node(row_of(page, row)).unwrap();
            row.attributes.get(name).is_some()
        })
    };
    let divided = page.after(|document| edit::divide_cell(document, caret, 2, 1));
    assert_eq!(having(&divided, attribute::ROW_BREAKS), [true, true, false]);
    assert_eq!(having(&divided, attribute::HEADER), [true, true, false]);
    let copied =
        page.after(|document| edit::duplicate_table_part(document, caret, TableExtent::Row));
    assert_eq!(having(&copied, attribute::ROW_BREAKS), [true, true, false]);
    assert_eq!(copied.texts()[1..5], ["a", "b", "a", "b"]);
}

#[test]
fn rows_and_columns_move_past_their_neighbours() {
    let page = three_by_three();
    let rows = |selection, side| {
        let page = page.after(|document| edit::move_table_rows(document, selection, side));
        page.texts()[1..10].concat()
    };
    let columns = |selection, side| {
        let page = page.after(|document| edit::move_table_columns(document, selection, side));
        page.texts()[1..10].concat()
    };
    assert_eq!(rows(page.caret(2, 0), Side::After), "defabcghi");
    assert_eq!(rows(page.whole(4, 7), Side::Before), "defghiabc");
    assert_eq!(columns(page.caret(1, 0), Side::After), "bacedfhgi");
    assert_eq!(columns(page.whole(2, 3), Side::Before), "bcaefdhig");
    page.assert_unchanged_by(|document| {
        edit::move_table_rows(document, page.caret(1, 0), Side::Before)
    });
    page.assert_unchanged_by(|document| {
        edit::move_table_columns(document, page.caret(3, 0), Side::After)
    });
}

#[test]
fn moving_takes_merged_cells_along_whole() {
    let page = merged(&three_by_three(), 1, 4);
    let first = page.caret(1, 0);
    let down = page.after(|document| edit::move_table_rows(document, first, Side::After));
    assert_eq!(down.texts()[1], "g");
    assert_eq!((size(&down), spans(&down, 1, 0)), ((3, 3), (2, 1)));
    let right = page.after(|document| edit::move_table_columns(document, first, Side::After));
    assert_eq!((size(&right), spans(&right, 0, 1)), ((3, 3), (2, 1)));
}

#[test]
fn column_widths_move_with_their_columns() {
    let page = three_by_three();
    let (first, table) = (page.caret(1, 0), first_table(&page.document).id());
    let page =
        page.after(|document| edit::set_column_shares(document, first, table, &[0.2, 0.3, 0.5]));
    let moved = page.after(|document| edit::move_table_columns(document, first, Side::After));
    let shares = moved.document.column_shares(&first_table(&moved.document));
    assert_eq!(shares, [0.3, 0.2, 0.5]);
}

#[test]
fn a_header_stays_at_the_top_when_rows_move_past_it() {
    let page = three_by_three();
    let first = page.caret(1, 0);
    let page = page.after(|document| edit::toggle_header_rows(document, first));
    let having = |page: &Page| {
        [0, 1, 2].map(|row| {
            let row = page.document.node(row_of(page, row)).unwrap();
            row.attributes.get(attribute::HEADER).is_some()
        })
    };
    let moved = |page: &Page, block, side| {
        let caret = page.caret(block, 0);
        page.after(|document| edit::move_table_rows(document, caret, side))
    };
    let down = moved(&page, 1, Side::After);
    let up = moved(&page, 4, Side::Before);
    for page in [&down, &up] {
        assert_eq!(page.texts()[1..5], ["d", "e", "f", "a"]);
        assert_eq!(having(page), [true, false, false]);
    }
    assert_eq!(moved(&down, 4, Side::Before).document, page.document);
    assert_eq!(having(&moved(&page, 7, Side::Before)), [true, false, false]);
    let two = page.whole(1, 4);
    let two = page.after(|document| edit::toggle_header_rows(document, two));
    let count = |page: &Page| first_table(&page.document).header_row_count();
    let before = count(&two);
    assert_eq!(count(&moved(&two, 7, Side::Before)), before);
    assert_eq!(count(&moved(&two, 1, Side::After)), before);
}

fn column(cells: &[&str]) -> Page {
    let rows: Vec<[&str; 2]> = cells.iter().map(|cell| [*cell, "x"]).collect();
    let rows: Vec<&[&str]> = rows.iter().map(<[&str; 2]>::as_slice).collect();
    between_paragraphs(table_of(&rows))
}

fn sorted(page: &Page, selection: Selection, order: SortOrder) -> Vec<String> {
    let compare = |one: &str, other: &str| one.cmp(other);
    let page = page.after(|document| edit::sort_table_rows(document, selection, order, &compare));
    let texts = page.texts();
    let cells = texts[1..texts.len() - 1].iter().step_by(2);
    cells.map(|text| (*text).to_owned()).collect()
}

#[test]
fn rows_are_sorted_by_the_column_of_the_caret() {
    let names = column(&["pear", "", "apple", "fig"]);
    let first = names.caret(1, 0);
    assert_eq!(
        sorted(&names, first, SortOrder::Ascending),
        ["apple", "fig", "pear", ""]
    );
    assert_eq!(
        sorted(&names, first, SortOrder::Descending),
        ["pear", "fig", "apple", ""]
    );
    let second = names.caret(2, 0);
    assert_eq!(
        sorted(&names, second, SortOrder::Ascending),
        ["pear", "", "apple", "fig"]
    );
}

#[test]
fn numbers_are_sorted_by_value_and_words_among_them_as_text() {
    let ascending = |cells: &[&str]| {
        let page = column(cells);
        sorted(&page, page.caret(1, 0), SortOrder::Ascending)
    };
    assert_eq!(
        ascending(&["$1,200", "\u{2212}15", "9.5", "100 %", "(20)"]),
        ["(20)", "\u{2212}15", "9.5", "100 %", "$1,200"]
    );
    assert_eq!(
        ascending(&["1.200", "1300", "0,5"]),
        ["0,5", "1.200", "1300"]
    );
    assert_eq!(ascending(&["9", "10", "word"]), ["10", "9", "word"]);
}

#[test]
fn rows_that_compare_equal_stay_in_order_both_ways() {
    let page = between_paragraphs(table_of(&[&["1", "a"], &["1.0", "b"], &["1", "c"]]));
    for order in [SortOrder::Ascending, SortOrder::Descending] {
        page.assert_unchanged_by(|document| {
            edit::sort_table_rows(document, page.caret(1, 0), order, &|_, _| Ordering::Equal)
        });
    }
}

#[test]
fn sorting_leaves_headers_and_unselected_rows_alone() {
    let page = column(&["z name", "c", "b", "a"]);
    let page = page.after(|document| edit::toggle_header_rows(document, page.caret(1, 0)));
    assert_eq!(
        sorted(&page, page.caret(3, 0), SortOrder::Ascending),
        ["z name", "a", "b", "c"]
    );
    assert_eq!(
        sorted(&page, page.whole(3, 5), SortOrder::Ascending),
        ["z name", "b", "c", "a"]
    );
    let tall = merged(&page, 3, 5);
    assert!(!edit::can_sort_rows(&tall.document, tall.caret(3, 0)));
}

#[test]
fn text_becomes_a_table_and_turns_back() {
    let bold = marked("bold", Marks::of(Look::BOLD));
    let bold = bold.text().unwrap();
    let mut first = paragraph("a\t");
    let halves = first.text().unwrap().joined(bold);
    first.content = Content::Text(halves.clone());
    let nodes = vec![first, paragraph("c"), paragraph("rest")];
    let page = Page::from(build(nodes).unwrap());
    let selection = page.between((0, 0), (2, 0));
    let table = page.after(|document| edit::text_to_table(document, selection));
    assert_eq!(table.texts(), ["a", "bold", "c", "", "rest"]);
    assert_eq!(table.block(1).text(), Some(bold));
    let caret = table.caret(1, 0);
    let mut back = table.clone();
    let shown = back.change(|document| edit::table_to_text(document, caret));
    assert_eq!(back.texts(), ["a\tbold", "c\t", "rest"]);
    assert_eq!(back.block(0).text(), Some(&halves));
    assert_eq!(shown, back.between((0, 0), (1, 2)));
    assert!(tables(&back.document).is_empty());
}

#[test]
fn commas_separate_cells_only_when_every_paragraph_agrees() {
    let converted = |texts: &[&str]| {
        let page = Page::of(texts);
        let end = page.block(texts.len() - 1).text_length();
        let all = page.between((0, 0), (texts.len() - 1, end));
        let page = page.after(|document| edit::text_to_table(document, all));
        page.texts().join("|")
    };
    assert_eq!(converted(&["a, b", "c, d"]), "a|b|c|d|");
    assert_eq!(converted(&["é🐉 ; b", "c;d"]), "é🐉|b|c|d|");
    assert_eq!(converted(&["Well, yes", "No"]), "Well, yes|No|");
    assert_eq!(converted(&["one, two"]), "one, two|");
    let page = three_by_three();
    let can = |selection| edit::can_convert_to_table(&page.document, selection);
    assert!(can(page.caret(2, 0)) && !can(page.between((2, 0), (3, 1))));
}

#[test]
fn a_table_made_after_another_stays_apart_from_it() {
    let mut nodes = table_of(&[&["x"]]);
    nodes.extend([paragraph("a\tb"), paragraph("end")]);
    let page = Page::from(build(nodes).unwrap());
    let caret = page.caret(1, 0);
    let page = page.after(|document| edit::text_to_table(document, caret));
    assert_eq!(page.texts(), ["x", "", "a", "b", "end"]);
    assert_eq!(tables(&page.document).len(), 2);
}

#[test]
fn a_table_that_holds_more_than_text_does_not_turn_into_text() {
    let beast = custom("acme.beast");
    let content = paragraph("beast").inside(beast.id);
    for inner in [vec![image()], vec![beast, content]] {
        let mut nodes = table_of(&[&["a", "b"]]);
        let cell = nodes.iter().find(|node| node.kind == NodeKind::Cell);
        let cell = cell.unwrap().id;
        let mut inner = inner.into_iter();
        nodes.extend(inner.next().map(|first| first.inside(cell)));
        nodes.extend(inner);
        let page = between_paragraphs(nodes);
        let caret = page.caret(1, 0);
        assert!(!edit::can_convert_to_text(&page.document, caret));
        page.assert_unchanged_by(|document| edit::table_to_text(document, caret));
    }
}

#[test]
fn a_table_splits_above_the_caret_and_joins_again() {
    let page = three_by_three();
    let can_split = |block| edit::can_split_table(&page.document, page.caret(block, 0));
    assert!(!can_split(2) && can_split(5));
    let kept = page.block(5).id;
    let middle = page.caret(5, 0);
    let split = page.after(|document| edit::split_table(document, middle));
    assert_eq!(
        split.texts(),
        [
            "before", "a", "b", "c", "", "d", "e", "f", "g", "h", "i", "after"
        ]
    );
    assert_eq!(split.block(6).id, kept);
    let first = split.caret(1, 0);
    let joined = split.after(|document| edit::join_tables(document, first));
    assert_eq!(joined.document, page.document);
    assert!(!edit::can_join_tables(&joined.document, first));
    let narrow = split.after(|document| edit::delete_table_columns(document, first));
    let caret = narrow.caret(1, 0);
    let widened = narrow.after(|document| edit::join_tables(document, caret));
    assert_eq!(size(&widened), (3, 3));
}

#[test]
fn a_split_goes_above_merged_cells() {
    let page = merged(&three_by_three(), 4, 7);
    assert_eq!(page.texts()[8], "h");
    let last = page.caret(8, 0);
    let split = page.after(|document| edit::split_table(document, last));
    assert_eq!(split.texts()[4..6], ["", "d"]);
    assert_rectangular(&split.document);
}

#[test]
fn joining_tables_leaves_a_paragraph_in_the_cell_around_them() {
    let outer = with_table(&Page::of(&["x"]), 0, 1, 1);
    let nested = with_table(&outer, 1, 2, 1);
    let second = nested.caret(2, 0);
    let split = nested.after(|document| edit::split_table(document, second));
    let last = split.block(4).id;
    let page = split.after(|document| edit::remove_blocks(document, second, last, last));
    let first = page.caret(1, 0);
    let joined = page.after(|document| edit::join_tables(document, first));
    assert_eq!(tables(&joined.document).len(), 2);
    assert_eq!(joined.block(3).parent, split.block(2).parent);
}

#[test]
fn formulas_follow_their_cells_into_another_table() {
    let page = between_paragraphs(table_of(&[&["1", "2"], &["3", ""], &["4", "5"]]));
    let formula = |page: &Page, block: usize| {
        let caret = page.caret(block, 0);
        edit::formula_at(&page.document, caret).map(str::to_owned)
    };
    let caret = page.caret(4, 0);
    let broken = page.after(|document| edit::set_formula(document, caret, "A1+A2"));
    let page = page.after(|document| edit::set_formula(document, caret, "A2+B3"));
    let split = page.after(|document| edit::split_table(document, caret));
    assert_eq!(formula(&split, 5).as_deref(), Some("A1+B2"));
    let first = split.caret(1, 0);
    let joined = split.after(|document| edit::join_tables(document, first));
    assert_eq!(formula(&joined, 4).as_deref(), Some("A2+B3"));
    let split = broken.after(|document| edit::split_table(document, caret));
    assert_eq!(formula(&split, 5).as_deref(), Some("#REF!+A1"));
    let order = SortOrder::Descending;
    let sorted =
        page.after(|document| edit::sort_table_rows(document, page.caret(1, 0), order, &str::cmp));
    assert_eq!(sorted.texts()[1..7], ["4", "5", "3", "8", "1", "2"]);
    assert_eq!(formula(&sorted, 4).as_deref(), Some("A2+B1"));
}

fn annotated(page: &Page, node: Id) -> (Page, AnnotationSet) {
    let record = comment();
    let marks = AnnotationSet::default().with(AnnotationMark {
        annotation: record.id,
        role: AnnotationRole::Range,
    });
    let operations = vec![
        Operation::InsertAnnotation(Arc::new(record)),
        Operation::SetNodeAnnotations {
            node,
            from: AnnotationSet::default(),
            to: marks.clone(),
        },
    ];
    let changed = page.document.apply(&Transaction::new(operations));
    (changed.unwrap().into(), marks)
}

#[test]
fn annotations_of_cells_rows_and_tables_are_kept() {
    let page = two_by_two();
    let (on_cell, marks) = annotated(&page, cell_of(&page, 2));
    let joined = merged(&on_cell, 1, 2);
    let cell = joined.document.node(cell_of(&joined, 1)).unwrap();
    assert_eq!(cell.annotations, marks);
    let row = row_of(&page, 0);
    let (on_row, marks) = annotated(&page, row);
    let first = page.caret(1, 0);
    let moved = on_row.after(|document| edit::move_table_rows(document, first, Side::After));
    assert_eq!(moved.document.node(row).unwrap().annotations, marks);
    let text = on_row.after(|document| edit::table_to_text(document, first));
    assert_eq!(text.block(1).annotations, marks);
}

#[test]
fn unknown_blocks_survive_merging() {
    let mut nodes = table_of(&[&["a", ""]]);
    let last = nodes.iter().rfind(|node| node.kind == NodeKind::Cell);
    let last = last.unwrap().id;
    let beast = custom("acme.beast").inside(last);
    let id = beast.id;
    nodes.extend([beast, paragraph("beast").inside(id)]);
    let joined = merged(&between_paragraphs(nodes), 1, 2);
    let beast = joined.document.node(id).unwrap();
    assert_eq!(beast.parent, Some(cell_of(&joined, 1)));
}

#[test]
fn text_with_tabs_becomes_a_table_to_paste() {
    assert_eq!(edit::table_from_tabs("no tabs"), None);
    let cells = edit::table_from_tabs("a\tb\r\nc\n").unwrap();
    assert_eq!(Page::from(cells.clone()).texts(), ["a", "b", "c", ""]);
    let page = Page::from(document_of(&["onetwo"]));
    let caret = Selection::at(at(&page.document, 0, 3));
    let mut pasted = page.clone();
    let after = pasted.change(|document| edit::paste_fragment(document, caret, &cells));
    assert_eq!(pasted.texts(), ["one", "a", "b", "c", "", "two"]);
    assert_eq!(after, pasted.caret(5, 0));
}

#[test]
fn a_merge_too_large_to_be_shown_is_refused() {
    let row: &[&str] = &["x", "x"];
    let page = between_paragraphs(table_of(&vec![row; 1001]));
    let column = |last: usize| page.between((1, 0), (last * 2 + 1, 0));
    assert!(edit::can_merge_cells(&page.document, column(999)));
    page.assert_unchanged_by(|document| edit::merge_cells(document, column(1000)));
}

fn ragged(rows: usize, columns: usize) -> Vec<scribe_core::Node> {
    let wide = vec!["x"; columns];
    let mut cells: Vec<&[&str]> = vec![&["x"]; rows];
    cells[0] = &wide;
    table_of(&cells)
}

#[test]
fn text_with_too_many_places_does_not_become_a_table() {
    let text = |rows: usize| format!("{}\n{}", "\t".repeat(999), "x\n".repeat(rows - 1));
    assert!(edit::table_from_tabs(&text(100)).is_some());
    assert_eq!(edit::table_from_tabs(&text(101)), None);
    let page = |rows: usize| {
        let text = text(rows);
        let lines: Vec<&str> = text.lines().collect();
        Page::of(&lines)
    };
    let fits = page(100);
    assert!(edit::can_convert_to_table(
        &fits.document,
        fits.whole(0, 99)
    ));
    let large = page(101);
    let all = large.whole(0, 100);
    assert!(!edit::can_convert_to_table(&large.document, all));
    large.assert_unchanged_by(|document| edit::text_to_table(document, all));
}

#[test]
fn tables_that_would_need_too_many_cells_do_not_join() {
    let joined = |columns: usize| {
        let wide = vec!["x"; columns];
        let mut nodes = table_of(&[&wide]);
        nodes.push(paragraph(""));
        nodes.extend(table_of(&vec![&["x"] as &[&str]; 400]));
        nodes.push(paragraph("end"));
        let page = Page::from(build(nodes).unwrap());
        let caret = page.caret(0, 0);
        let can_join = edit::can_join_tables(&page.document, caret);
        let after = page.after(|document| edit::join_tables(document, caret));
        assert_eq!(can_join, after.document != page.document);
        can_join
    };
    assert!(joined(200));
    assert!(!joined(1000));
}

#[test]
fn pasted_cells_are_refused_when_they_need_too_many_others() {
    let wide = between_paragraphs(ragged(2, 1000));
    let tall = build(table_of(&vec![&["y"] as &[&str]; 1000])).unwrap();
    let last = wide.caret(1001, 0);
    let end = wide.caret(1000, 0);
    for caret in [last, end] {
        wide.assert_unchanged_by(|document| edit::paste_fragment(document, caret, &tall));
        wide.assert_unchanged_by(|document| {
            edit::insert_table_part(document, caret, &tall, TableExtent::Row, Side::After)
        });
    }
    let uneven = build(ragged(1000, 1000)).unwrap();
    let small = two_by_two();
    let caret = small.caret(1, 0);
    small.assert_unchanged_by(|document| edit::paste_fragment(document, caret, &uneven));
    let uneven = between_paragraphs(ragged(1000, 1000));
    let rows = uneven.between((1, 0), (1999, 0));
    uneven.assert_unchanged_by(|document| edit::insert_table_rows(document, rows, Side::After));
}

#[test]
fn a_large_table_is_pasted_whole() {
    let row: &[&str] = &["y"; 10];
    let large = build(table_of(&vec![row; 1200])).unwrap();
    let page = two_by_two();
    let caret = page.caret(1, 0);
    let pasted = page.after(|document| edit::paste_fragment(document, caret, &large));
    assert_eq!(size(&pasted), (1200, 10));
}

#[test]
fn a_long_text_fills_only_the_first_of_the_selected_cells() {
    let page = two_by_two();
    let area = page.whole(1, 4);
    let filled = |length: usize| {
        let long = "y".repeat(length);
        let cell = build(table_of(&[&[&long]])).unwrap();
        let page = page.after(|document| edit::paste_fragment(document, area, &cell));
        page.texts().iter().filter(|text| **text == long).count()
    };
    assert_eq!(filled(2_500_000), 4);
    assert_eq!(filled(2_500_001), 1);
}
