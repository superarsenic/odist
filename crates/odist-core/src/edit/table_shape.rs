use super::builder::{Builder, empty_paragraph};
use crate::{
    Attributes, CellArea, CellPlace, Id, Node, NodeKind, Operation, Place, Table, TableCell,
    attribute,
};
use std::sync::Arc;

pub(super) struct RowPlaces<'a> {
    row: Id,
    cells: &'a [TableCell],
    last_added: Option<(usize, Id)>,
}

impl<'a> RowPlaces<'a> {
    pub(super) fn of(table: &'a Table, row: usize) -> Option<Self> {
        Some(Self {
            row: table.row_id(row)?,
            cells: table.cells_of_row(row),
            last_added: None,
        })
    }

    pub(super) fn of_new_row(row: Id) -> Self {
        Self {
            row,
            cells: &[],
            last_added: None,
        }
    }

    fn add(&mut self, column: usize, cell: Id) -> Place {
        let known = self.cells.iter().rev();
        let known = known
            .map(|cell| (cell.place.column, cell.id))
            .find(|(known, _)| *known < column);
        let before = known
            .into_iter()
            .chain(self.last_added)
            .max_by_key(|(column, _)| *column);
        self.last_added = Some((column, cell));
        Place {
            parent: Some(self.row),
            after: before.map(|(_, id)| id),
        }
    }
}

impl Builder {
    pub(super) fn set_span(&mut self, cell: Id, name: &str, span: usize) {
        self.set_attribute(cell, name, (span > 1).then(|| span.into()));
    }

    pub(super) fn remove_rows(&mut self, table: &Table, top: usize, bottom: usize) {
        let below = bottom + 1;
        let rows = CellArea {
            top,
            left: 0,
            bottom,
            right: table.column_count().saturating_sub(1),
        };
        let mut moved = Vec::new();
        for cell in table.cells_in(rows) {
            if cell.place.row < top {
                let covered = cell.end_row().min(below) - top;
                self.set_span(cell.id, attribute::ROW_SPAN, cell.row_span - covered);
            } else if cell.end_row() > below {
                moved.push(cell);
            }
        }
        moved.sort_by_key(|cell| cell.place.column);
        if let Some(mut places) = RowPlaces::of(table, below) {
            for cell in moved {
                self.set_span(cell.id, attribute::ROW_SPAN, cell.end_row() - below);
                self.move_node(cell.id, places.add(cell.place.column, cell.id));
            }
        }
        for row in (top..=bottom).rev().filter_map(|row| table.row_id(row)) {
            self.remove_tree(row);
        }
    }

    pub(super) fn remove_columns(&mut self, table: &Table, left: usize, right: usize) {
        let mut shares = self.document().column_shares(table);
        shares.drain(left..=right);
        self.keep_shares(table, &shares);
        let area = CellArea {
            top: 0,
            left,
            bottom: table.row_count().saturating_sub(1),
            right,
        };
        for cell in table.cells_in(area) {
            let covered = cell.end_column().min(right + 1) - cell.place.column.max(left);
            if covered == cell.column_span {
                self.remove_tree(cell.id);
            } else {
                self.set_span(cell.id, attribute::COLUMN_SPAN, cell.column_span - covered);
            }
        }
        self.drop_empty_rows(table.id());
    }

    pub(super) fn keep_shares(&mut self, table: &Table, shares: &[f64]) {
        if let Some(widths) = self.document().stretched_shares(table, shares) {
            self.set_attribute(table.id(), attribute::COLUMN_WIDTHS, Some(widths.into()));
        }
    }

    pub(super) fn drop_empty_rows(&mut self, table: Id) {
        let rows = self.document().siblings(Some(table)).iter().enumerate();
        let emptied: Vec<(usize, Id)> = rows
            .map(|(row, id)| (row, *id))
            .filter(|(_, id)| self.document().siblings(Some(*id)).is_empty())
            .collect();
        let Some(table) = self.document().table(table).filter(|_| !emptied.is_empty()) else {
            return;
        };
        for cell in table.cells().iter().filter(|cell| cell.row_span > 1) {
            let covered = cell.place.row..cell.end_row();
            let lost = emptied.iter().filter(|(row, _)| covered.contains(row));
            let span = cell.row_span - lost.count();
            if span < cell.row_span {
                self.set_span(cell.id, attribute::ROW_SPAN, span);
            }
        }
        for (_, row) in emptied.into_iter().rev() {
            self.remove_tree(row);
        }
    }

    pub(super) fn insert_rows(
        &mut self,
        table: &Table,
        boundary: usize,
        neighbour: usize,
        count: usize,
    ) -> Vec<Id> {
        if !self.may_fill(table, count, table.column_count()) {
            return Vec::new();
        }
        let mut looks = Vec::new();
        let mut column = 0;
        while column < table.column_count() {
            let above = boundary.checked_sub(1);
            let above = above.and_then(|row| table.owner(CellPlace { row, column }));
            if let Some(cell) = above.filter(|cell| cell.end_row() > boundary) {
                self.set_span(cell.id, attribute::ROW_SPAN, cell.row_span + count);
                column = cell.end_column();
                continue;
            }
            let place = CellPlace {
                row: neighbour,
                column,
            };
            looks.push(self.look_of(table.owner(place)));
            column += 1;
        }
        let attributes = self.attributes_of_a_new_row(table, boundary, neighbour);
        let mut after = boundary.checked_sub(1).and_then(|row| table.row_id(row));
        let mut added = Vec::with_capacity(count);
        for _ in 0..count {
            let row = Node {
                attributes: attributes.clone(),
                ..Node::container(NodeKind::Row).inside(Some(table.id()))
            };
            let id = row.id;
            let mut operations = vec![Operation::InsertNode {
                after: after.replace(id),
                node: Arc::new(row),
            }];
            let mut last = None;
            for look in &looks {
                let cell = new_cell(id, look.clone());
                let after = last.replace(cell.id);
                operations.extend(inserting_cell(after, cell));
            }
            self.push_all(operations);
            added.push(id);
        }
        added
    }

    fn attributes_of_a_new_row(
        &self,
        table: &Table,
        boundary: usize,
        neighbour: usize,
    ) -> Attributes {
        let attribute_of = |row, name| {
            let node = self.document().node(table.row_id(row)?)?;
            node.attributes.get(name).cloned()
        };
        let headers = table.header_row_count();
        let is_header = boundary == 0 || boundary < headers;
        let header = attribute_of(0, attribute::HEADER).filter(|_| is_header);
        let breaks = attribute_of(neighbour, attribute::ROW_BREAKS);
        Attributes::default()
            .with(attribute::HEADER, header)
            .with(attribute::ROW_BREAKS, breaks)
    }

    pub(super) fn insert_columns(
        &mut self,
        table: &Table,
        boundary: usize,
        neighbour: usize,
        count: usize,
    ) -> Vec<(usize, Id)> {
        if !self.may_fill(table, table.row_count(), count) {
            return Vec::new();
        }
        let mut shares = self.document().column_shares(table);
        let average = shares.iter().sum::<f64>() / shares.len().max(1) as f64;
        shares.splice(boundary..boundary, std::iter::repeat_n(average, count));
        self.keep_shares(table, &shares);
        let mut added = Vec::new();
        let mut operations = Vec::new();
        for row in 0..table.row_count() {
            let left = boundary.checked_sub(1);
            let left = left.and_then(|column| table.owner(CellPlace { row, column }));
            if let Some(cell) = left.filter(|cell| cell.end_column() > boundary) {
                if cell.place.row == row {
                    self.set_span(cell.id, attribute::COLUMN_SPAN, cell.column_span + count);
                }
                continue;
            }
            let Some(mut places) = RowPlaces::of(table, row) else {
                continue;
            };
            let place = CellPlace {
                row,
                column: neighbour,
            };
            let look = self.look_of(table.owner(place));
            for _ in 0..count {
                let cell = new_cell(places.row, look.clone());
                added.push((row, cell.id));
                let place = places.add(boundary, cell.id);
                operations.extend(inserting_cell(place.after, cell));
            }
        }
        self.push_all(operations);
        added
    }

    pub(super) fn split_merged(&mut self, table: &Table, area: CellArea) {
        let gaps = table.missing_places(area.top..area.bottom + 1, area.right + 1);
        if !self.may_fill(table, gaps, 1) {
            return;
        }
        let mut missing: Vec<(CellPlace, Option<TableCell>)> = Vec::new();
        for cell in table.cells_in(area) {
            self.set_span(cell.id, attribute::ROW_SPAN, 1);
            self.set_span(cell.id, attribute::COLUMN_SPAN, 1);
            let rows = cell.place.row..cell.end_row();
            let places = rows.flat_map(|row| {
                (cell.place.column..cell.end_column()).map(move |column| CellPlace { row, column })
            });
            let others = places.filter(|place| *place != cell.place);
            missing.extend(others.map(|place| (place, Some(cell))));
        }
        let gaps = (area.top..=area.bottom)
            .flat_map(|row| (0..=area.right).map(move |column| CellPlace { row, column }))
            .filter(|place| table.owner(*place).is_none());
        missing.extend(gaps.map(|place| (place, None)));
        missing.sort_by_key(|(place, _)| (place.row, place.column));
        let mut operations = Vec::new();
        for of_row in missing.chunk_by(|(one, _), (next, _)| one.row == next.row) {
            let row = of_row.first().map(|(place, _)| place.row);
            let Some(mut places) = row.and_then(|row| RowPlaces::of(table, row)) else {
                continue;
            };
            for (place, look) in of_row {
                let cell = new_cell(places.row, self.look_of(look.as_ref()));
                let place = places.add(place.column, cell.id);
                operations.extend(inserting_cell(place.after, cell));
            }
        }
        self.push_all(operations);
    }

    pub(super) fn add_cell(
        &mut self,
        places: &mut RowPlaces,
        column: usize,
        look: Attributes,
    ) -> Id {
        let cell = new_cell(places.row, look);
        let id = cell.id;
        let place = places.add(column, id);
        self.push_all(inserting_cell(place.after, cell).into());
        id
    }

    pub(super) fn look_of(&self, cell: Option<&TableCell>) -> Attributes {
        let node = cell.and_then(|cell| self.document().node(cell.id));
        let look = node.map(|node| node.attributes.clone()).unwrap_or_default();
        let own = [
            attribute::ROW_SPAN,
            attribute::COLUMN_SPAN,
            attribute::FORMULA,
        ];
        own.into_iter()
            .fold(look, |look, name| look.with(name, None))
    }
}

fn new_cell(row: Id, look: Attributes) -> Node {
    Node {
        attributes: look,
        ..Node::container(NodeKind::Cell).inside(Some(row))
    }
}

fn inserting_cell(after: Option<Id>, cell: Node) -> [Operation; 2] {
    let paragraph = empty_paragraph(Some(cell.id));
    [
        Operation::InsertNode {
            after,
            node: Arc::new(cell),
        },
        Operation::InsertNode {
            after: None,
            node: Arc::new(paragraph),
        },
    ]
}
