use super::builder::Builder;
use super::table_rows::{Side, caret_place};
use crate::calculation::CellContent;
use crate::{
    CellArea, CellPlace, Document, Id, Place, Selection, Table, TableCell, Transaction, attribute,
};
use std::cmp::Ordering;
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SortOrder {
    Ascending,
    Descending,
}

struct Swap {
    first: Range<usize>,
    second: Range<usize>,
}

fn swap(
    selected: Range<usize>,
    count: usize,
    side: Side,
    widened: impl Fn(Range<usize>) -> Range<usize>,
) -> Option<Swap> {
    let moved = widened(selected);
    let beside = match side {
        Side::Before => moved.start.checked_sub(1)?,
        Side::After => Some(moved.end).filter(|end| *end < count)?,
    };
    let passed = widened(beside..beside + 1);
    Some(match side {
        Side::Before => Swap {
            first: passed,
            second: moved,
        },
        Side::After => Swap {
            first: moved,
            second: passed,
        },
    })
}

fn rows_around(table: &Table, rows: Range<usize>) -> Range<usize> {
    let last_column = table.column_count().saturating_sub(1);
    let CellArea { top, bottom, .. } = table.area_between(
        CellPlace {
            row: rows.start,
            column: 0,
        },
        CellPlace {
            row: rows.end - 1,
            column: last_column,
        },
    );
    top..bottom + 1
}

fn columns_around(table: &Table, columns: Range<usize>) -> Range<usize> {
    let last_row = table.row_count().saturating_sub(1);
    let CellArea { left, right, .. } = table.area_between(
        CellPlace {
            row: 0,
            column: columns.start,
        },
        CellPlace {
            row: last_row,
            column: columns.end - 1,
        },
    );
    left..right + 1
}

pub fn move_table_rows(document: &Document, selection: Selection, side: Side) -> Transaction {
    let mut builder = Builder::new(document, selection);
    let Some(table) = document.table_around(selection) else {
        return builder.finish_keeping_selection();
    };
    let area = document.selected_area(&table, selection);
    let selected = area.top..area.bottom + 1;
    let around = |rows| rows_around(&table, rows);
    if let Some(swap) = swap(selected, table.row_count(), side, around) {
        let ids = |rows: &Range<usize>| rows.clone().filter_map(|row| table.row_id(row));
        let header_of = |row| {
            let row = document.node(row)?;
            row.attributes.get(attribute::HEADER).cloned()
        };
        let places = ids(&swap.first).chain(ids(&swap.second)).map(header_of);
        let headers: Vec<_> = places.collect();
        let moved: Vec<Id> = ids(&swap.second).chain(ids(&swap.first)).collect();
        let mut after = table.row_id(swap.second.end - 1);
        for row in swap.first.filter_map(|row| table.row_id(row)) {
            let parent = Some(table.id());
            builder.move_node(row, Place { parent, after });
            after = Some(row);
        }
        for (row, header) in moved.into_iter().zip(headers) {
            builder.set_attribute(row, attribute::HEADER, header);
        }
    }
    builder.finish_keeping_selection()
}

pub fn move_table_columns(document: &Document, selection: Selection, side: Side) -> Transaction {
    let mut builder = Builder::new(document, selection);
    let Some(table) = document.table_around(selection) else {
        return builder.finish_keeping_selection();
    };
    let area = document.selected_area(&table, selection);
    let selected = area.left..area.right + 1;
    let around = |columns| columns_around(&table, columns);
    let Some(swap) = swap(selected, table.column_count(), side, around) else {
        return builder.finish_keeping_selection();
    };
    for row in 0..table.row_count() {
        let cells = table.cells_of_row(row);
        let within =
            |columns: &Range<usize>, cell: &TableCell| columns.contains(&cell.place.column);
        let mut passed = cells.iter().rev();
        let Some(passed) = passed.find(|cell| within(&swap.second, cell)) else {
            continue;
        };
        let mut after = Some(passed.id);
        for cell in cells.iter().filter(|cell| within(&swap.first, cell)) {
            let parent = table.row_id(row);
            builder.move_node(cell.id, Place { parent, after });
            after = Some(cell.id);
        }
    }
    let mut shares = document.column_shares(&table);
    if let Some(swapped) = shares.get_mut(swap.first.start..swap.second.end) {
        swapped.rotate_left(swap.first.len());
    }
    builder.keep_shares(&table, &shares);
    builder.finish_keeping_selection()
}

fn sorted_range(document: &Document, table: &Table, selection: Selection) -> Range<usize> {
    let area = document.selected_area(table, selection);
    let headers = table.header_row_count();
    if area.bottom > area.top {
        area.top.max(headers)..area.bottom + 1
    } else {
        headers..table.row_count()
    }
}

fn is_sortable(table: &Table, rows: &Range<usize>) -> bool {
    let holds_whole_cells = |row: usize| {
        (0..table.column_count()).all(|column| {
            let cell = table.owner(CellPlace { row, column });
            cell.is_some_and(|cell| cell.row_span == 1)
        })
    };
    rows.len() > 1 && rows.clone().all(holds_whole_cells)
}

pub fn can_sort_rows(document: &Document, selection: Selection) -> bool {
    document
        .table_around(selection)
        .is_some_and(|table| is_sortable(&table, &sorted_range(document, &table, selection)))
}

struct SortedRow {
    id: Id,
    text: String,
    content: CellContent,
}

pub fn sort_table_rows(
    document: &Document,
    selection: Selection,
    order: SortOrder,
    compare_texts: &dyn Fn(&str, &str) -> Ordering,
) -> Transaction {
    let mut builder = Builder::new(document, selection);
    let table = document.table_around(selection);
    let Some(table) = table.filter(|_| can_sort_rows(document, selection)) else {
        return builder.finish_keeping_selection();
    };
    let range = sorted_range(document, &table, selection);
    let column = caret_place(document, &table, selection).column;
    let read = |row: usize| {
        let cell = table.owner(CellPlace { row, column })?.id;
        Some(SortedRow {
            id: table.row_id(row)?,
            text: document.text_of_cell(cell),
            content: document.content_of_cell(cell),
        })
    };
    let mut rows: Vec<SortedRow> = range.clone().filter_map(read).collect();
    let holds_words = |row: &SortedRow| row.content == CellContent::Words;
    let is_numeric = !rows.iter().any(holds_words);
    let mark = document.decimal_mark_of_table(&table);
    let compare = |one: &SortedRow, other: &SortedRow| {
        let ordering = match (one.content, other.content) {
            (CellContent::Blank, CellContent::Blank) => return Ordering::Equal,
            (CellContent::Blank, _) => return Ordering::Greater,
            (_, CellContent::Blank) => return Ordering::Less,
            (CellContent::Number(one), CellContent::Number(other)) if is_numeric => {
                one.value(|| mark).total_cmp(&other.value(|| mark))
            }
            _ => compare_texts(&one.text, &other.text),
        };
        match order {
            SortOrder::Ascending => ordering,
            SortOrder::Descending => ordering.reverse(),
        }
    };
    rows.sort_by(compare);
    let before = range.start.checked_sub(1);
    let mut after = before.and_then(|row| table.row_id(row));
    for row in rows {
        let parent = Some(table.id());
        builder.move_node(row.id, Place { parent, after });
        after = Some(row.id);
    }
    builder.finish_keeping_selection()
}
