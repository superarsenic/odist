use super::builder::Builder;
use crate::{
    CellPlace, Document, Id, NodeKind, Position, Selection, Table, Transaction, UndoGrouping,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    Before,
    After,
}

pub(super) struct Beside {
    pub(super) boundary: usize,
    pub(super) neighbour: usize,
}

impl Side {
    pub(super) fn beside(self, first: usize, last: usize) -> Beside {
        match self {
            Self::Before => Beside {
                boundary: first,
                neighbour: first,
            },
            Self::After => Beside {
                boundary: last + 1,
                neighbour: last,
            },
        }
    }

    fn nearest_added(self, boundary: usize, count: usize) -> usize {
        match self {
            Self::Before => boundary + count - 1,
            Self::After => boundary,
        }
    }
}

#[derive(Clone, Copy)]
enum Added {
    One,
    AsManyAsSelected,
}

impl Added {
    fn count(self, first: usize, last: usize) -> usize {
        match self {
            Self::One => 1,
            Self::AsManyAsSelected => last - first + 1,
        }
    }
}

pub fn insert_table_row(document: &Document, selection: Selection, side: Side) -> Transaction {
    insert_rows(document, selection, side, Added::One)
}

pub fn insert_table_rows(document: &Document, selection: Selection, side: Side) -> Transaction {
    insert_rows(document, selection, side, Added::AsManyAsSelected)
}

pub fn insert_table_column(document: &Document, selection: Selection, side: Side) -> Transaction {
    insert_columns(document, selection, side, Added::One)
}

pub fn insert_table_columns(document: &Document, selection: Selection, side: Side) -> Transaction {
    insert_columns(document, selection, side, Added::AsManyAsSelected)
}

fn insert_rows(document: &Document, selection: Selection, side: Side, added: Added) -> Transaction {
    let mut builder = Builder::new(document, selection);
    let Some(table) = document.table_around(selection) else {
        return builder.finish_keeping_selection();
    };
    let area = document.selected_area(&table, selection);
    let count = added.count(area.top, area.bottom);
    let beside = side.beside(area.top, area.bottom);
    builder.insert_rows(&table, beside.boundary, beside.neighbour, count);
    let row = side.nearest_added(beside.boundary, count);
    let column = caret_place(document, &table, selection).column;
    let changed = builder.document().table(table.id());
    let landing = changed.and_then(|table| {
        let cells = table.cells_of_row(row);
        let nearest = cells.iter().rev().find(|cell| cell.place.column <= column);
        nearest.or(cells.first()).map(|cell| cell.id)
    });
    finish_in_cell(builder, selection, landing)
}

fn insert_columns(
    document: &Document,
    selection: Selection,
    side: Side,
    added: Added,
) -> Transaction {
    let mut builder = Builder::new(document, selection);
    let Some(table) = document.table_around(selection) else {
        return builder.finish_keeping_selection();
    };
    let area = document.selected_area(&table, selection);
    let count = added.count(area.left, area.right);
    let beside = side.beside(area.left, area.right);
    let cells = builder.insert_columns(&table, beside.boundary, beside.neighbour, count);
    let wanted = caret_place(document, &table, selection).row;
    let below = cells.iter().map(|(row, _)| *row).find(|row| *row >= wanted);
    let row = below.or(cells.last().map(|(row, _)| *row));
    let mut of_row = cells.iter().filter(|(added, _)| Some(*added) == row);
    let landing = match side {
        Side::Before => of_row.next_back(),
        Side::After => of_row.next(),
    };
    finish_in_cell(builder, selection, landing.map(|(_, cell)| *cell))
}

pub fn delete_table_rows(document: &Document, selection: Selection) -> Transaction {
    let mut builder = Builder::new(document, selection);
    let Some(table) = document.table_around(selection) else {
        return builder.finish_keeping_selection();
    };
    let area = document.selected_area(&table, selection);
    if area.top == 0 && area.bottom + 1 == table.row_count() {
        return delete_table(document, selection);
    }
    let landing = CellPlace {
        row: area.top,
        column: caret_place(document, &table, selection).column,
    };
    builder.remove_rows(&table, area.top, area.bottom);
    finish_at_place(builder, selection, table.id(), landing)
}

pub fn delete_table_columns(document: &Document, selection: Selection) -> Transaction {
    let mut builder = Builder::new(document, selection);
    let Some(table) = document.table_around(selection) else {
        return builder.finish_keeping_selection();
    };
    let area = document.selected_area(&table, selection);
    if area.left == 0 && area.right + 1 == table.column_count() {
        return delete_table(document, selection);
    }
    let landing = CellPlace {
        row: caret_place(document, &table, selection).row,
        column: area.left,
    };
    builder.remove_columns(&table, area.left, area.right);
    finish_at_place(builder, selection, table.id(), landing)
}

pub fn delete_table(document: &Document, selection: Selection) -> Transaction {
    let mut builder = Builder::new(document, selection);
    let table = document.table_around(selection);
    let Some((table, place)) =
        table.and_then(|table| Some((table.id(), document.place_of(table.id())?)))
    else {
        return builder.finish_keeping_selection();
    };
    builder.remove_container(table);
    if place.parent.is_none() {
        builder.ensure_trailing_paragraph();
    }
    let changed = builder.document();
    let siblings = changed.siblings(place.parent);
    let before = siblings.iter().position(|id| Some(*id) == place.after);
    let next = siblings
        .get(before.map_or(0, |index| index + 1))
        .and_then(|id| changed.node(*id))
        .filter(|node| node.kind != NodeKind::Notes);
    let block = match next {
        Some(next) => changed.first_block_within(next.id).or(Some(next)),
        None => place
            .after
            .and_then(|id| changed.last_block_within(id).or_else(|| changed.node(id))),
    };
    let caret = block.map_or(selection.caret, |node| Position::new(node.id, 0));
    builder.finish(UndoGrouping::Separate, caret)
}

pub(super) fn caret_place(document: &Document, table: &Table, selection: Selection) -> CellPlace {
    let cell = document.cell_holding(table, selection.caret.node);
    cell.map(|cell| cell.place).unwrap_or_default()
}

pub(super) fn finish_at_place(
    builder: Builder,
    selection: Selection,
    table: Id,
    place: CellPlace,
) -> Transaction {
    let table = builder.document().table(table);
    let cell = table.and_then(|table| table.nearest_cell(place).map(|cell| cell.id));
    finish_in_cell(builder, selection, cell)
}

fn finish_in_cell(builder: Builder, selection: Selection, cell: Option<Id>) -> Transaction {
    let caret = cell.and_then(|cell| builder.document().start_of_cell(cell));
    builder.finish(UndoGrouping::Separate, caret.unwrap_or(selection.caret))
}
