use crate::Direction;
use crate::page::Page;
use scribe_core::{CellPlace, Position, Table, TableCell, TableExtent};

pub fn extent_of_object(kind: char) -> Option<TableExtent> {
    match kind {
        'r' => Some(TableExtent::Row),
        'C' => Some(TableExtent::Column),
        't' => Some(TableExtent::Table),
        _ => None,
    }
}

pub fn cell_away(
    page: &Page,
    from: Position,
    step: TableExtent,
    direction: Direction,
    count: u32,
) -> Option<Position> {
    let document = page.document();
    let table = document.table_at(from.node)?;
    let start = document.cell_holding(&table, from.node)?;
    let mut cell = start;
    for _ in 0..count {
        let Some(next) = next_cell(&table, start, cell, step, direction) else {
            break;
        };
        cell = next;
    }
    if cell.id == start.id {
        return None;
    }
    document.start_of_cell(cell.id)
}

fn next_cell<'t>(
    table: &'t Table,
    start: &TableCell,
    cell: &TableCell,
    step: TableExtent,
    direction: Direction,
) -> Option<&'t TableCell> {
    let CellPlace {
        mut row,
        mut column,
    } = start.place;
    match (step, direction) {
        (TableExtent::Table, _) => return None,
        (TableExtent::Cell, Direction::Forward) => return table.next_cell(cell.id),
        (TableExtent::Cell, Direction::Backward) => return table.previous_cell(cell.id),
        (TableExtent::Row, Direction::Forward) => row = cell.end_row(),
        (TableExtent::Row, Direction::Backward) => row = cell.place.row.checked_sub(1)?,
        (TableExtent::Column, Direction::Forward) => column = cell.end_column(),
        (TableExtent::Column, Direction::Backward) => column = cell.place.column.checked_sub(1)?,
    }
    let is_inside = row < table.row_count() && column < table.column_count();
    is_inside
        .then(|| table.nearest_cell(CellPlace { row, column }))
        .flatten()
}
