use super::builder::{Builder, empty_paragraph};
use super::table_shape::RowPlaces;
use crate::table::{MAX_PLACES_AT_ONCE, shares_text};
use crate::{
    CellArea, CellPlace, CellSide, Document, Id, MAX_TABLE_SPAN, Node, NodeKind, Place, Position,
    Selection, Table, TableCell, Transaction, UndoGrouping, attribute,
};

fn is_empty_paragraph(node: &Node) -> bool {
    node.kind == NodeKind::Paragraph && node.text_length() == 0
}

pub fn can_merge_cells(document: &Document, selection: Selection) -> bool {
    document.table_around(selection).is_some_and(|table| {
        let area = document.selected_area(&table, selection);
        let (rows, columns) = area.size();
        rows.max(columns) <= MAX_TABLE_SPAN
            && rows * columns <= MAX_PLACES_AT_ONCE
            && table.cells_in(area).len() > 1
    })
}

pub fn merge_cells(document: &Document, selection: Selection) -> Transaction {
    let mut builder = Builder::new(document, selection);
    let table = document.table_around(selection);
    let Some(table) = table.filter(|_| can_merge_cells(document, selection)) else {
        return builder.finish_keeping_selection();
    };
    let area = document.selected_area(&table, selection);
    let cells = table.cells_in(area);
    let Some((target, others)) = cells.split_first() else {
        return builder.finish_keeping_selection();
    };
    let caret = builder.gather(target.id, others);
    builder.keep_outer_borders(document, &table, target.id, area);
    let (rows, columns) = area.size();
    builder.set_span(target.id, attribute::ROW_SPAN, rows);
    builder.set_span(target.id, attribute::COLUMN_SPAN, columns);
    builder.drop_empty_rows(table.id());
    builder.finish(UndoGrouping::Separate, caret.unwrap_or(selection.caret))
}

impl Builder {
    fn gather(&mut self, target: Id, others: &[TableCell]) -> Option<Position> {
        let own = self.document().siblings(Some(target)).to_vec();
        let mut last = own.last().copied();
        let mut first_moved = None;
        for cell in others {
            for child in self.document().siblings(Some(cell.id)).to_vec() {
                let node = self.node(child);
                if node.is_some_and(|node| !is_empty_paragraph(&node)) {
                    self.move_node(
                        child,
                        Place {
                            parent: Some(target),
                            after: last.replace(child),
                        },
                    );
                    first_moved = first_moved.or(Some(child));
                }
            }
            if let Some(cell) = self.node(cell.id) {
                self.add_annotations(target, &cell.annotations);
            }
            self.remove_tree(cell.id);
        }
        if let ([only], Some(moved)) = (own.as_slice(), first_moved) {
            let gives_way = self
                .node(*only)
                .is_some_and(|node| is_empty_paragraph(&node));
            if gives_way && self.node(moved).is_some_and(|node| !node.is_container()) {
                self.remove_node(*only);
            }
        }
        if let Some(last) = last {
            self.ensure_paragraph_after(last);
        }
        self.document().start_of_cell(target)
    }

    pub(super) fn ensure_paragraph_after(&mut self, id: Id) {
        let Some(node) = self.node(id) else {
            return;
        };
        let siblings = self.document().siblings(node.parent);
        let index = siblings.iter().position(|sibling| *sibling == id);
        let next = index.and_then(|index| siblings.get(index + 1)).copied();
        let next = next.and_then(|next| self.node(next));
        let needs_paragraph = match next {
            Some(next) => next.is_container(),
            None => node.is_container(),
        };
        if needs_paragraph {
            self.insert_nodes(Some(id), vec![empty_paragraph(node.parent)]);
        }
    }

    fn keep_outer_borders(
        &mut self,
        original: &Document,
        table: &Table,
        target: Id,
        area: CellArea,
    ) {
        let (first, last) = area.corners();
        let right = CellPlace {
            column: last.column,
            ..first
        };
        let bottom = CellPlace {
            row: last.row,
            ..first
        };
        for (place, side) in [(right, CellSide::Right), (bottom, CellSide::Bottom)] {
            let name = side.border_attribute();
            let cell = table.nearest_cell(place);
            let cell = cell.and_then(|cell| original.node(cell.id));
            if let Some(cell) = cell {
                self.set_attribute(target, name, cell.attributes.get(name).cloned());
            }
        }
    }
}

pub fn can_split_cell(document: &Document, selection: Selection) -> bool {
    document.table_around(selection).is_some_and(|table| {
        let cells = table.cells_in(document.selected_area(&table, selection));
        cells
            .iter()
            .any(|cell| cell.row_span * cell.column_span > 1)
    })
}

pub fn split_cell(document: &Document, selection: Selection) -> Transaction {
    let mut builder = Builder::new(document, selection);
    let table = document.table_around(selection);
    let Some(table) = table.filter(|_| can_split_cell(document, selection)) else {
        return builder.finish_keeping_selection();
    };
    builder.split_merged(&table, document.selected_area(&table, selection));
    builder.finish(UndoGrouping::Separate, selection.caret)
}

struct Division {
    columns_of: Vec<usize>,
}

impl Division {
    fn of(table: &Table, cell: &TableCell, wanted: usize, shares: &[f64]) -> Self {
        let mut columns_of = vec![1; table.column_count()];
        let width = |columns_of: &[usize], column: usize| {
            let share = shares.get(column).copied().unwrap_or_default();
            share / columns_of.get(column).copied().unwrap_or(1) as f64
        };
        for _ in cell.column_span..wanted {
            let first = cell.place.column;
            let widest = (first + 1..cell.end_column()).fold(first, |widest, column| {
                if width(&columns_of, column) > width(&columns_of, widest) {
                    column
                } else {
                    widest
                }
            });
            if let Some(count) = columns_of.get_mut(widest) {
                *count += 1;
            }
        }
        Self { columns_of }
    }

    fn columns_in(&self, cell: &TableCell) -> usize {
        let columns = self.columns_of.get(cell.place.column..cell.end_column());
        columns.unwrap_or_default().iter().sum()
    }

    fn shares(&self, shares: &[f64]) -> Option<Vec<f64>> {
        let divides_a_column = self.columns_of.iter().any(|count| *count > 1);
        let pairs = self.columns_of.iter().zip(shares);
        let divided =
            pairs.flat_map(|(count, share)| std::iter::repeat_n(share / *count as f64, *count));
        divides_a_column.then(|| divided.collect())
    }
}

pub fn divide_cell(
    document: &Document,
    selection: Selection,
    rows: usize,
    columns: usize,
) -> Transaction {
    let mut builder = Builder::new(document, selection);
    let table = document.table_around(selection);
    let is_possible = rows.min(columns) > 0
        && rows.max(columns) <= MAX_TABLE_SPAN
        && (2..=MAX_PLACES_AT_ONCE).contains(&(rows * columns));
    let Some(table) = table.filter(|_| is_possible) else {
        return builder.finish_keeping_selection();
    };
    let Some(cell) = document.cell_holding(&table, selection.caret.node).copied() else {
        return builder.finish_keeping_selection();
    };
    let shares = document.column_shares(&table);
    let division = Division::of(&table, &cell, columns, &shares);
    let added_rows = rows.saturating_sub(cell.row_span);
    for other in table.cells().iter().filter(|other| other.id != cell.id) {
        let is_beside = other.place.row < cell.end_row() && other.end_row() >= cell.end_row();
        let height = other.row_span + if is_beside { added_rows } else { 0 };
        builder.change_span(other.id, attribute::ROW_SPAN, other.row_span, height);
        let width = division.columns_in(other);
        builder.change_span(other.id, attribute::COLUMN_SPAN, other.column_span, width);
    }
    let grid = (cell.row_span + added_rows, division.columns_in(&cell));
    builder.add_tiles(&table, &cell, (rows, columns), grid);
    if let Some(shares) = division.shares(&shares) {
        let widths = Some(shares_text(&shares).into());
        builder.set_attribute(table.id(), attribute::COLUMN_WIDTHS, widths);
    }
    builder.finish(UndoGrouping::Separate, selection.caret)
}

impl Builder {
    fn change_span(&mut self, cell: Id, name: &str, before: usize, after: usize) {
        if before != after {
            self.set_span(cell, name, after);
        }
    }

    fn add_tiles(
        &mut self,
        table: &Table,
        cell: &TableCell,
        (rows, columns): (usize, usize),
        (grid_rows, grid_columns): (usize, usize),
    ) {
        let look = self.look_of(Some(cell));
        let mut last_row = table.row_id(cell.end_row() - 1);
        for down in 0..rows {
            let top = grid_rows * down / rows;
            let height = grid_rows * (down + 1) / rows - top;
            let mut places = if top < cell.row_span {
                RowPlaces::of(table, cell.place.row + top)
            } else {
                let added = last_row.and_then(|row| self.add_row_like(table.id(), row));
                last_row = added.or(last_row);
                added.map(RowPlaces::of_new_row)
            };
            for across in 0..columns {
                let left = grid_columns * across / columns;
                let width = grid_columns * (across + 1) / columns - left;
                if down + across == 0 {
                    self.change_span(cell.id, attribute::ROW_SPAN, cell.row_span, height);
                    self.change_span(cell.id, attribute::COLUMN_SPAN, cell.column_span, width);
                } else if let Some(places) = &mut places {
                    let tile = self.add_cell(places, cell.place.column + 1, look.clone());
                    self.change_span(tile, attribute::ROW_SPAN, 1, height);
                    self.change_span(tile, attribute::COLUMN_SPAN, 1, width);
                }
            }
        }
    }

    fn add_row_like(&mut self, table: Id, divided: Id) -> Option<Id> {
        let divided = self.node(divided)?;
        let row = Node::container(NodeKind::Row).inside(Some(table));
        let attributes = [attribute::HEADER, attribute::ROW_BREAKS]
            .into_iter()
            .fold(row.attributes.clone(), |attributes, name| {
                attributes.with(name, divided.attributes.get(name).cloned())
            });
        let id = row.id;
        self.insert_nodes(Some(divided.id), vec![Node { attributes, ..row }]);
        Some(id)
    }
}
