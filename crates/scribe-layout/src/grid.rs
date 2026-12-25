use crate::boxes::{Area, emphasized};
use crate::stack::Stack;
use crate::units::layout_units;
use crate::written::Room;
use scribe_core::{
    CellPlace, Document, Id, Look, Node, Table, TableCell, TableLook, VerticalAlignment,
};
use std::collections::BTreeSet;
use std::ops::Range;
use std::sync::Arc;

const NARROWEST_CELL_TEXT: f32 = 8.0;
const LOWEST_ROW: f32 = 10.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Padding {
    pub(crate) top: f32,
    pub(crate) right: f32,
    pub(crate) bottom: f32,
    pub(crate) left: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CellFrame {
    pub(crate) cell: TableCell,
    pub(crate) padding: Padding,
    pub(crate) emphasis: Look,
}

impl CellFrame {
    pub(crate) fn of(look: &TableLook<'_>, cell: &TableCell) -> Self {
        let padding = look.padding_of(cell.id);
        Self {
            cell: *cell,
            padding: Padding {
                top: layout_units(padding.top),
                right: layout_units(padding.right),
                bottom: layout_units(padding.bottom),
                left: layout_units(padding.left),
            },
            emphasis: look.emphasis_at(cell.place),
        }
    }

    pub(crate) fn area(&self, grid: &Grid, table: &Area) -> Area {
        let left = grid.column_edge(self.cell.place.column, table);
        let right = grid.column_edge(self.cell.end_column(), table);
        let padding = self.padding;
        let width = right - left - padding.left - padding.right;
        Area {
            left: left + padding.left,
            columns: table.columns,
            room: Room {
                width: width.max(NARROWEST_CELL_TEXT),
                text: emphasized(&table.boxed, self.emphasis),
                turned: None,
                tallest_picture: None,
                is_in_note: false,
            },
            boxed: table.boxed.clone(),
            emphasis: self.emphasis,
        }
    }

    pub(crate) fn last_row(&self) -> usize {
        self.cell.end_row() - 1
    }

    pub(crate) fn rows(&self) -> Range<usize> {
        self.cell.place.row..self.cell.end_row()
    }
}

#[derive(Debug, Default)]
pub(crate) struct Grid {
    pub(crate) table: Option<Arc<Table>>,
    pub(crate) rows: Stack,
    edges: Vec<f64>,
    chosen_heights: Vec<f32>,
    may_break: Vec<bool>,
    group_starts: Vec<usize>,
    header_end: usize,
    unsettled: BTreeSet<usize>,
}

impl Grid {
    pub(crate) fn read(&mut self, document: &Document, node: &Node, table: Arc<Table>) -> bool {
        let shares = document.column_shares(&table);
        let offset = node.table_offset(shares.iter().sum());
        let mut edge = offset;
        let mut edges = vec![edge];
        for share in shares {
            edge += share;
            edges.push(edge);
        }
        self.chosen_heights = (0..table.row_count())
            .map(|row| {
                let node = table.row_id(row).and_then(|row| document.node(row));
                node.map_or(0.0, |node| layout_units(node.minimum_row_height()))
            })
            .collect();
        self.may_break = (0..table.row_count())
            .map(|row| {
                let node = table.row_id(row).and_then(|row| document.node(row));
                node.is_some_and(|node| node.breaks_across_pages())
            })
            .collect();
        self.group_starts = group_starts(&table);
        let headers = table.header_row_count();
        let group = self.group_starts.partition_point(|&start| start < headers);
        self.header_end = self
            .group_starts
            .get(group)
            .copied()
            .unwrap_or(table.row_count());
        self.unsettled = (0..table.row_count()).collect();
        self.table = Some(table);
        let has_new_columns = self.edges != edges;
        self.edges = edges;
        has_new_columns
    }

    pub(crate) fn is_of(&self, table: &Arc<Table>) -> bool {
        self.table
            .as_ref()
            .is_some_and(|known| Arc::ptr_eq(known, table))
    }

    pub(crate) fn column_edge(&self, column: usize, area: &Area) -> f32 {
        let share = self.edges.get(column).or(self.edges.last());
        area.left + (share.copied().unwrap_or(0.0) * f64::from(area.room.width)) as f32
    }

    pub(crate) fn column_at(&self, x: f32, area: &Area) -> usize {
        let last = self.edges.len().saturating_sub(2);
        (1..=last)
            .take_while(|&column| self.column_edge(column, area) <= x)
            .count()
    }

    pub(crate) fn row_edge(&self, row: usize) -> f64 {
        self.rows.top(row.min(self.rows.len()))
    }

    pub(crate) fn height_of(&self, rows: Range<usize>) -> f64 {
        self.row_edge(rows.end) - self.row_edge(rows.start)
    }

    pub(crate) fn least_height(&self, row: usize) -> f32 {
        let chosen = self.chosen_heights.get(row).copied();
        chosen.unwrap_or(0.0).max(LOWEST_ROW)
    }

    pub(crate) fn chosen_height(&self, rows: Range<usize>) -> f32 {
        let rows = rows.start..rows.end.min(self.chosen_heights.len());
        self.chosen_heights
            .get(rows)
            .unwrap_or_default()
            .iter()
            .sum()
    }

    pub(crate) fn may_break(&self, row: usize) -> bool {
        self.may_break.get(row).copied().unwrap_or(false)
    }

    pub(crate) fn header_end(&self) -> usize {
        self.header_end
    }

    pub(crate) fn group_at(&self, row: usize, header_rows: usize) -> Range<usize> {
        if row < header_rows {
            return 0..header_rows;
        }
        let after = self.group_starts.partition_point(|&start| start <= row);
        let start = after
            .checked_sub(1)
            .and_then(|group| self.group_starts.get(group))
            .copied()
            .unwrap_or(0);
        let end = self.group_starts.get(after).copied();
        start..end.unwrap_or(self.may_break.len())
    }

    pub(crate) fn groups(&self, header_rows: usize) -> Vec<Range<usize>> {
        let mut groups = Vec::new();
        let mut row = 0;
        while row < self.may_break.len() {
            let group = self.group_at(row, header_rows);
            row = group.end;
            groups.push(group);
        }
        groups
    }

    pub(crate) fn cells_starting_in(&self, row: usize) -> &[TableCell] {
        self.table
            .as_ref()
            .map_or(&[], |table| table.cells_of_row(row))
    }

    pub(crate) fn owners_in(&self, row: usize) -> Vec<TableCell> {
        let Some(table) = &self.table else {
            return Vec::new();
        };
        let mut owners = Vec::new();
        let mut column = 0;
        while column < table.column_count() {
            match table.owner(CellPlace { row, column }) {
                Some(cell) => {
                    owners.push(*cell);
                    column = cell.end_column();
                }
                None => column += 1,
            }
        }
        owners
    }

    pub(crate) fn cells_in(&self, rows: Range<usize>) -> Vec<TableCell> {
        let Some(table) = &self.table else {
            return Vec::new();
        };
        let mut cells = self.owners_in(rows.start);
        cells.sort_by_key(|cell| (cell.place.row, cell.place.column));
        for row in rows.skip(1) {
            cells.extend_from_slice(table.cells_of_row(row));
        }
        cells
    }

    pub(crate) fn cell_beside(&self, cell: Id, below: bool, x: f32, area: &Area) -> Option<Id> {
        let table = self.table.as_ref()?;
        let here = table.cell(cell)?;
        let row = if below {
            Some(here.end_row()).filter(|&row| row < table.row_count())?
        } else {
            here.place.row.checked_sub(1)?
        };
        let column = self.column_at(x, area);
        let column = column.clamp(here.place.column, here.end_column() - 1);
        Some(table.nearest_cell(CellPlace { row, column })?.id)
    }

    pub(crate) fn cell_at(&self, row: usize, x: f32, area: &Area) -> Option<TableCell> {
        let column = self.column_at(x, area);
        let table = self.table.as_ref()?;
        table.nearest_cell(CellPlace { row, column }).copied()
    }

    pub(crate) fn unsettle(&mut self, row: usize) {
        self.unsettled.insert(row);
    }

    pub(crate) fn next_unsettled(&mut self) -> Option<usize> {
        self.unsettled.pop_first()
    }

    pub(crate) fn unsettle_below(&mut self, row: usize) {
        for owner in self.owners_in(row) {
            if owner.end_row() > row + 1 {
                self.unsettled.insert(owner.end_row() - 1);
            }
        }
    }
}

fn group_starts(table: &Table) -> Vec<usize> {
    let mut starts = Vec::new();
    let mut end = 0;
    for row in 0..table.row_count() {
        if row >= end {
            starts.push(row);
            end = row + 1;
        }
        let cells = table.cells_of_row(row).iter();
        end = cells.map(TableCell::end_row).fold(end, usize::max);
    }
    starts
}

pub(crate) fn share_above(alignment: VerticalAlignment) -> f32 {
    match alignment {
        VerticalAlignment::Top => 0.0,
        VerticalAlignment::Middle => 0.5,
        VerticalAlignment::Bottom => 1.0,
    }
}
