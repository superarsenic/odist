use crate::page::Page;
use crate::table::{between_paragraphs, first_table, table_of, three_by_three};
use scribe_core::edit::{self, Side, TablePosition};
use scribe_core::{Node, Selection, TableAlignment, attribute};
use serde_json::json;
use std::sync::Arc;

fn shares(page: &Page) -> Vec<f64> {
    page.document.column_shares(&first_table(&page.document))
}

fn table_node(page: &Page) -> &Arc<Node> {
    let table = first_table(&page.document).id();
    page.document.node(table).unwrap()
}

fn rows(page: &Page) -> Vec<&Arc<Node>> {
    let rows = table_node(page).children().iter();
    rows.map(|row| page.document.node(*row).unwrap()).collect()
}

fn width(page: &Page) -> f64 {
    shares(page).iter().sum()
}

fn is_near(one: f64, other: f64) -> bool {
    (one - other).abs() < 0.001
}

#[track_caller]
fn assert_shares(page: &Page, expected: &[f64]) {
    let shares = shares(page);
    let are_near =
        shares.len() == expected.len() && shares.iter().zip(expected).all(|(a, b)| is_near(*a, *b));
    assert!(are_near, "{shares:?}");
}

fn with_shares(page: &Page, shares: &[f64]) -> Page {
    let table = first_table(&page.document).id();
    let caret = page.caret(1, 0);
    page.after(|document| edit::set_column_shares(document, caret, table, shares))
}

#[test]
fn a_table_gets_a_width_an_alignment_and_an_indent() {
    let page = between_paragraphs(table_of(&[&["a", "b"], &["c", "d"]]));
    let caret = page.caret(1, 0);
    let placed = |width, alignment, indent| {
        let position = TablePosition {
            width,
            alignment,
            indent,
        };
        page.after(|document| edit::set_table_position(document, caret, position))
    };
    let centred = placed(0.5, TableAlignment::Center, 0.3);
    assert!(is_near(width(&centred), 0.5));
    assert!(is_near(table_node(&centred).table_offset(0.5), 0.25));
    let at_end = placed(0.5, TableAlignment::End, 0.0);
    assert!(is_near(table_node(&at_end).table_offset(0.5), 0.5));
    let indented = placed(1.0, TableAlignment::Start, 0.1);
    assert!(is_near(width(&indented), 0.9));
    assert!(is_near(table_node(&indented).table_offset(0.9), 0.1));
    assert!(width(&placed(7.0, TableAlignment::Start, 7.0)) <= 1.0);
    assert!(width(&placed(f64::NAN, TableAlignment::Start, f64::NAN)) <= 1.0);
    let usual = TablePosition::default();
    page.assert_unchanged_by(|document| edit::set_table_position(document, caret, usual));
    let outside = page.caret(0, 0);
    let half = TablePosition {
        width: 0.5,
        ..usual
    };
    page.assert_unchanged_by(|document| edit::set_table_position(document, outside, half));
}

#[test]
fn a_column_gets_an_exact_width_and_the_others_make_room() {
    let page = three_by_three();
    let sized = |selection: Selection, share| {
        page.after(|document| edit::set_column_width(document, selection, share))
    };
    let third = 1.0 / 3.0;
    assert_shares(&sized(page.caret(2, 0), 0.1), &[third, 0.1, third]);
    assert_shares(&sized(page.caret(2, 0), 0.6), &[0.2, 0.6, 0.2]);
    assert_shares(&sized(page.whole(1, 2), 0.25), &[0.25, 0.25, third]);
    assert_shares(&sized(page.caret(1, 0), 5.0), &[0.98, 0.01, 0.01]);
}

#[test]
fn heights_and_page_breaks_apply_to_the_selected_rows() {
    let page = three_by_three();
    let middle = page.caret(5, 0);
    let height = |page: &Page, points| {
        page.after(|document| edit::set_selected_row_heights(document, middle, points))
    };
    let heights = |page: &Page| -> Vec<f64> {
        let rows = rows(page).into_iter();
        rows.map(|row| row.minimum_row_height()).collect()
    };
    let tall = height(&page, 40.0);
    assert_eq!(heights(&tall), [0.0, 40.0, 0.0]);
    assert_eq!(heights(&height(&page, 1e9)), [0.0, 5000.0, 0.0]);
    assert_eq!(height(&tall, 0.0).document, page.document);
    let area = page.whole(1, 5);
    let toggled = |page: &Page| page.after(|document| edit::toggle_row_breaks(document, area));
    let breaking = toggled(&page);
    let breaks = |selection| edit::rows_break_across_pages(&breaking.document, selection);
    assert!(breaks(area) && breaks(page.caret(1, 0)));
    assert!(!breaks(page.caret(7, 0)) && !breaks(page.whole(1, 7)));
    assert!(!breaks(page.caret(0, 0)));
    assert_eq!(toggled(&breaking).document, page.document);
}

#[test]
fn a_caret_stands_for_all_rows_and_a_selection_for_its_own() {
    let page = three_by_three();
    let count = |selection| edit::selected_rows(&page.document, selection).len();
    assert_eq!(count(page.caret(5, 0)), 3);
    assert_eq!(count(page.whole(1, 5)), 2);
    assert_eq!(count(page.caret(0, 0)), 0);
}

#[test]
fn column_widths_follow_added_and_deleted_columns() {
    let page = three_by_three();
    let sized = with_shares(&page, &[0.2, 0.3, 0.1]);
    assert_shares(&sized, &[0.2, 0.3, 0.1]);
    let first = sized.caret(1, 0);
    let wider = sized.after(|document| edit::insert_table_column(document, first, Side::After));
    assert!(is_near(width(&wider), 0.6));
    let second = sized.caret(2, 0);
    let narrower = sized.after(|document| edit::delete_table_columns(document, second));
    assert_shares(&narrower, &[0.4, 0.2]);
    let two = sized.whole(1, 2);
    let even = sized.after(|document| edit::distribute_columns(document, two));
    assert_shares(&even, &[0.25, 0.25, 0.1]);
    let all = sized.after(|document| edit::distribute_columns(document, first));
    assert_shares(&all, &[0.2, 0.2, 0.2]);
    let tall = sized.after(|document| edit::set_selected_row_heights(document, first, 40.0));
    let reset = tall.after(|document| edit::reset_table_sizes(document, first));
    assert_eq!(reset.document, page.document);
}

#[test]
fn a_property_of_cells_is_set_on_all_selected_ones() {
    let page = three_by_three();
    let middle = json!("middle");
    let name = attribute::VERTICAL_ALIGNMENT;
    let changed = page.after(|document| {
        edit::set_cell_attribute(document, page.whole(2, 6), name, Some(&middle))
    });
    let table = first_table(&changed.document);
    let having = table.cells().iter().filter(|cell| {
        let node = changed.document.node(cell.id).unwrap();
        node.attributes.get(name) == Some(&middle)
    });
    assert_eq!(having.count(), 4);
}
