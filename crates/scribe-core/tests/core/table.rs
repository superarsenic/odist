use crate::page::Page;
use crate::sample::{build, container, paragraph};
use proptest::prelude::*;
use scribe_core::edit;
use scribe_core::{
    Alignment, CellArea, CellPlace, Document, Id, Look, MAX_TABLE_SPAN, Node, NodeKind, Selection,
    Table, TableExtent, attribute,
};
use serde_json::{Value, json};
use std::sync::Arc;

pub fn table_of(rows: &[&[&str]]) -> Vec<Node> {
    let table = container(NodeKind::Table);
    let id = table.id;
    let mut nodes = vec![table];
    for texts in rows {
        let row = container(NodeKind::Row).inside(id);
        let row_id = row.id;
        nodes.push(row);
        for text in *texts {
            let cell = container(NodeKind::Cell).inside(row_id);
            nodes.push(paragraph(text).inside(cell.id));
            nodes.push(cell);
        }
    }
    nodes
}

pub fn between_paragraphs(table: Vec<Node>) -> Page {
    let mut nodes = vec![paragraph("before")];
    nodes.extend(table);
    nodes.push(paragraph("after"));
    build(nodes).unwrap().into()
}

pub fn three_by_three() -> Page {
    let rows: [&[&str]; 3] = [&["a", "b", "c"], &["d", "e", "f"], &["g", "h", "i"]];
    between_paragraphs(table_of(&rows))
}

pub fn first_table(document: &Document) -> Arc<Table> {
    let root = |id: &&Id| document.node(**id).unwrap().kind == NodeKind::Table;
    document
        .table(*document.roots().iter().find(root).unwrap())
        .unwrap()
}

pub fn with_span(page: &Page, block: usize, name: &str, value: Value) -> Page {
    let cell = page.block(block).parent.unwrap();
    let nodes = nodes_of(&page.document)
        .into_iter()
        .map(|node| {
            if node.id == cell {
                let attributes = node.attributes.with(name, Some(value.clone()));
                Node { attributes, ..node }
            } else {
                node
            }
        })
        .collect();
    build(nodes).unwrap().into()
}

fn nodes_of(document: &Document) -> Vec<Node> {
    let mut nodes = Vec::new();
    let mut open: Vec<Id> = document.roots().iter().rev().copied().collect();
    while let Some(id) = open.pop() {
        let node = document.node(id).unwrap();
        open.extend(node.children().iter().rev());
        nodes.push(Node::clone(node));
    }
    nodes
}

fn cell_texts(page: &Page, selection: Selection) -> Vec<String> {
    let cells = page.document.selected_cells(selection);
    cells
        .iter()
        .map(|cell| {
            let first = page.document.first_block_within(cell.id).unwrap();
            first.text().unwrap().as_str().to_owned()
        })
        .collect()
}

#[test]
fn a_table_is_read_as_a_grid() {
    let page = three_by_three();
    let page = with_span(&page, 1, attribute::COLUMN_SPAN, json!(2));
    let page = with_span(&page, 1, attribute::ROW_SPAN, json!("2"));
    let table = first_table(&page.document);
    assert_eq!((table.row_count(), table.column_count()), (3, 5));
    let merged = table.cells()[0];
    assert_eq!((merged.row_span, merged.column_span), (2, 2));
    let places: Vec<(usize, usize)> = table
        .cells()
        .iter()
        .map(|cell| (cell.place.row, cell.place.column))
        .collect();
    let expected = [
        (0, 0),
        (0, 2),
        (0, 3),
        (1, 2),
        (1, 3),
        (1, 4),
        (2, 0),
        (2, 1),
        (2, 2),
    ];
    assert_eq!(places, expected);
    let owner = |row, column| table.owner(CellPlace { row, column }).map(|cell| cell.id);
    assert_eq!(owner(1, 1), Some(merged.id));
    assert_eq!(owner(0, 4), None);
    assert_eq!(table.next_cell(merged.id), Some(&table.cells()[1]));
    assert_eq!(table.previous_cell(merged.id), None);
    let far = CellPlace { row: 9, column: 9 };
    assert_eq!(table.nearest_cell(far), table.cells().last());
}

#[test]
fn oversized_and_unreadable_spans_stay_inside_the_table() {
    let page = between_paragraphs(table_of(&[&["wide", "x"]]));
    let page = with_span(&page, 1, attribute::COLUMN_SPAN, json!("99999999"));
    let page = with_span(&page, 1, attribute::ROW_SPAN, json!("-4"));
    let page = with_span(&page, 2, attribute::COLUMN_SPAN, json!(1000));
    let page = with_span(&page, 2, attribute::ROW_SPAN, json!("many"));
    let table = first_table(&page.document);
    assert_eq!(table.column_count(), MAX_TABLE_SPAN + 1);
    assert!(table.cells().iter().all(|cell| cell.row_span == 1));
}

#[test]
fn an_area_grows_around_merged_cells() {
    let page = with_span(&three_by_three(), 5, attribute::ROW_SPAN, json!(2));
    let table = first_table(&page.document);
    let place = |row, column| CellPlace { row, column };
    let area = table.area_between(place(1, 0), place(1, 1));
    let expected = CellArea {
        top: 1,
        left: 0,
        bottom: 2,
        right: 1,
    };
    assert_eq!(area, expected);
}

#[test]
fn a_selection_across_cells_is_a_rectangle() {
    let page = three_by_three();
    let middle = page.between((2, 0), (6, 0));
    assert_eq!(cell_texts(&page, middle), ["b", "c", "e", "f"]);
    assert!(cell_texts(&page, page.caret(2, 0)).is_empty());
    assert!(cell_texts(&page, page.between((0, 0), (2, 0))).is_empty());
    let cleared = page.after(|document| edit::delete_selection(document, middle));
    let expected = ["before", "a", "", "", "d", "", "", "g", "h", "i", "after"];
    assert_eq!(cleared.texts(), expected);
    let bold = page.after(|document| edit::toggle_look(document, middle, Look::BOLD));
    assert_eq!(bold.looks(4), [(1, Look::default())]);
    assert_eq!(bold.looks(6), [(1, Look::BOLD)]);
    let centred = page.after(|document| edit::set_alignment(document, middle, Alignment::Center));
    assert_eq!(centred.block(3).alignment(), Alignment::Center);
    assert_eq!(centred.block(4).alignment(), Alignment::Start);
    let mut replaced = page.clone();
    let caret = replaced.change(|document| edit::insert_text(document, middle, "x"));
    assert_eq!(replaced.texts()[1..5], ["a", "x", "", "d"]);
    assert_eq!(caret, page.caret(2, 1));
    let whole = page.between((1, 0), (9, 0));
    let emptied = page.after(|document| edit::delete_selection(document, whole));
    assert_eq!(first_table(&emptied.document).cells().len(), 9);
}

#[test]
fn a_selection_into_a_nested_table_covers_the_outer_cells() {
    let mut nodes = table_of(&[&["a", "b"], &["c", "d"]]);
    let holder = nodes.iter().find(|node| node.text_length() == 1);
    let holder = holder.unwrap().parent;
    let mut inner = table_of(&[&["1", "2"], &["3", "4"]]);
    inner[0].parent = holder;
    nodes.extend(inner);
    let page = between_paragraphs(nodes);
    assert_eq!(page.texts()[1..7], ["a", "1", "2", "3", "4", "b"]);
    let count = |from, to| cell_texts(&page, page.between((from, 0), (to, 0))).len();
    assert_eq!([count(3, 6), count(2, 5), count(1, 3)], [2, 4, 0]);
    let cleared =
        page.after(|document| edit::delete_selection(document, page.between((3, 0), (6, 0))));
    assert_eq!(cleared.texts(), ["before", "", "", "c", "d", "after"]);
}

#[test]
fn a_selection_extends_to_the_cell_row_column_and_table() {
    let page = three_by_three();
    let extended = |extent| page.document.extend_in_table(page.caret(5, 0), extent);
    assert_eq!(
        cell_texts(&page, extended(TableExtent::Row)),
        ["d", "e", "f"]
    );
    let column = extended(TableExtent::Column);
    assert_eq!(cell_texts(&page, column), ["b", "e", "h"]);
    assert_eq!(cell_texts(&page, extended(TableExtent::Table)).len(), 9);
    let cell = extended(TableExtent::Cell);
    assert_eq!(cell, page.between((5, 0), (5, 1)));
    let outside = page.caret(0, 0);
    let same = page.document.extend_in_table(outside, TableExtent::Row);
    assert_eq!(same, outside);
}

#[test]
fn a_known_grid_is_kept_until_the_table_changes() {
    let page = three_by_three();
    let table = first_table(&page.document);
    let typed = page.after(|document| edit::insert_text(document, page.caret(5, 0), "x\ny"));
    assert!(Arc::ptr_eq(&table, &first_table(&typed.document)));
    let cell = page.block(1).parent.unwrap();
    let set = |name: &str| scribe_core::Operation::SetAttribute {
        node: cell,
        name: name.into(),
        from: None,
        to: Some(json!(2)),
    };
    let coloured = page.document.apply_operation(&set("shading")).unwrap();
    assert!(Arc::ptr_eq(&table, &first_table(&coloured)));
    let wide = page
        .document
        .apply_operation(&set(attribute::COLUMN_SPAN))
        .unwrap();
    assert_eq!(first_table(&wide).column_count(), 4);
    let row = container(NodeKind::Row).inside(table.id());
    let cell = container(NodeKind::Cell).inside(row.id);
    let text = paragraph("new").inside(cell.id);
    let insert = |node: Node| scribe_core::Operation::InsertNode {
        after: None,
        node: Arc::new(node),
    };
    let operations = [row, cell, text].map(insert).to_vec();
    let longer = page
        .document
        .apply(&scribe_core::Transaction::new(operations))
        .unwrap();
    assert_eq!(first_table(&longer).row_count(), 4);
    assert_eq!(first_table(&page.document).row_count(), 3);
}

fn table_with_spans(rows: &[Vec<(usize, usize)>]) -> Document {
    let table = container(NodeKind::Table);
    let id = table.id;
    let mut nodes = vec![table];
    for cells in rows {
        let row = container(NodeKind::Row).inside(id);
        let row_id = row.id;
        nodes.push(row);
        for (row_span, column_span) in cells {
            let cell = container(NodeKind::Cell).inside(row_id);
            let attributes = cell
                .attributes
                .with(attribute::ROW_SPAN, Some(json!(row_span)))
                .with(attribute::COLUMN_SPAN, Some(json!(column_span)));
            nodes.push(paragraph("").inside(cell.id));
            nodes.push(Node { attributes, ..cell });
        }
    }
    nodes.push(paragraph("after"));
    build(nodes).unwrap()
}

fn covered_places(table: &Table) -> usize {
    let cells = table.cells().iter();
    cells.map(|cell| cell.row_span * cell.column_span).sum()
}

#[test]
fn spans_in_a_file_cannot_make_a_table_grow_without_limit() {
    let mut rows = vec![vec![(1000, 1); 2000]];
    rows.extend(vec![vec![(1, 1)]; 999]);
    let table = first_table(&table_with_spans(&rows));
    assert_eq!(table.cells().len(), 2999);
    assert!(covered_places(&table) <= 100_000 + 20 * 2999 + 2999);
    for cell in table.cells() {
        assert_eq!(table.owner(cell.place), Some(cell));
    }
    let wide = first_table(&table_with_spans(&vec![vec![(1, 1000)]; 5000]));
    assert_eq!(wide.column_count(), 1000);
    assert!(covered_places(&wide) <= 100_000 + 21 * 5000);
}

#[test]
fn a_copy_holds_only_the_spans_the_table_shows() {
    let mut rows = vec![vec![(1000, 1000)]];
    rows.extend(vec![vec![(1, 1)]; 999]);
    let document = table_with_spans(&rows);
    let first = first_table(&document).cells()[0].id;
    let caret = Selection::at(document.start_of_cell(first).unwrap());
    let copied = edit::copy_table_part(&document, caret, TableExtent::Row);
    let copied = first_table(&copied);
    assert_eq!((copied.row_count(), copied.column_count()), (1, 1));
}

#[test]
fn merging_a_whole_table_stays_within_the_limit() {
    let mut rows = vec![vec![(1000, 100)]];
    rows.extend(vec![vec![(1, 1)]; 999]);
    let table = first_table(&table_with_spans(&rows));
    let last = CellPlace {
        row: 999,
        column: 99,
    };
    assert_eq!(table.owner(last), table.cells().first());
}

proptest! {
    #[test]
    fn an_area_ends_where_no_merged_cell_reaches_out(
        rows in proptest::collection::vec(
            proptest::collection::vec((1_usize..4, 1_usize..4), 1..6), 1..8,
        ),
        ends in any::<[u8; 4]>(),
    ) {
        let table = first_table(&table_with_spans(&rows));
        let [top, left, bottom, right] = ends.map(usize::from);
        let place = |row: usize, column: usize| CellPlace {
            row: row % table.row_count(),
            column: column % table.column_count().max(1),
        };
        let (one, other) = (place(top, left), place(bottom, right));
        let mut expected = CellArea {
            top: one.row.min(other.row),
            left: one.column.min(other.column),
            bottom: one.row.max(other.row),
            right: one.column.max(other.column),
        };
        loop {
            let before = expected;
            for cell in table.cells_in(expected) {
                expected.top = expected.top.min(cell.place.row);
                expected.left = expected.left.min(cell.place.column);
                expected.bottom = expected.bottom.max(cell.end_row() - 1);
                expected.right = expected.right.max(cell.end_column() - 1);
            }
            if expected == before {
                break;
            }
        }
        prop_assert_eq!(table.area_between(one, other), expected);
    }
}
