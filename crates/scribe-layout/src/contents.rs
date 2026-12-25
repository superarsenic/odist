use crate::blocks::Blocks;
use crate::flow::{Content, Cursor, Key, Leaf, LineMark, Lines, Part, Unit, on_grid};
use crate::grid::Grid;
use crate::row_group::{PlacedCell, RowContent, RowGroup, RowSizes, RowSource};
use crate::stack::Stack;
use scribe_core::{Id, NodeKind, TableCell};
use std::ops::Range;

pub(crate) struct RowPlace {
    table: Id,
    pub(crate) row: usize,
}

#[derive(Default)]
struct Units {
    keys: Vec<Key>,
    units: Vec<Unit>,
}

impl Units {
    fn add(&mut self, key: Key, unit: Option<Unit>) {
        if let Some(unit) = unit {
            self.keys.push(key);
            self.units.push(unit);
        }
    }

    fn add_turned(&mut self, cell: Id, length: f32, marks: Vec<LineMark>) {
        let leaf = Leaf {
            id: cell,
            before: 0.0,
            after: 0.0,
            lines: Lines::even(1, length),
            keeps_with_next: false,
            is_caption: false,
            has_caption: false,
            marks,
            fragments: Vec::new(),
        };
        let part = Part::Turned;
        self.add(
            Key { id: cell, part },
            Some(Unit::new(Content::Text(leaf), 1, None)),
        );
    }
}

impl RowSource for Blocks {
    fn rows_of(&self, table: Id, rows: Range<usize>) -> Vec<RowContent> {
        let Some(grid) = self.grid(table) else {
            return Vec::new();
        };
        let header = self.header_rows(table);
        rows.map(|row| RowContent {
            needed: self.needed_by_row(grid, row, header),
            least: on_grid(grid.least_height(row)),
            cells: self.cells_starting_in(grid, row),
        })
        .collect()
    }

    fn count_placed(&self, cells: usize) {
        self.count_placed_cells(cells);
    }
}

impl Blocks {
    pub(crate) fn header_rows(&self, table: Id) -> usize {
        let is_nested = self.ancestors(table).any(|around| {
            let node = self.node(around);
            self.cell_frame(around).is_some()
                || node.is_some_and(|node| node.kind == NodeKind::Footnote)
        });
        match self.grid(table) {
            Some(grid) if !is_nested => grid.header_end(),
            _ => 0,
        }
    }

    pub(crate) fn outermost_row(&self, id: Id) -> Option<RowPlace> {
        let around = std::iter::once(id).chain(self.ancestors(id));
        let cell = around.filter(|around| self.cell_frame(*around).is_some());
        let cell = cell.last()?;
        Some(RowPlace {
            table: self.parent_of(self.parent_of(cell)?)?,
            row: self.cell_frame(cell)?.cell.place.row,
        })
    }

    pub(crate) fn first_key_of(&self, id: Id) -> Option<Key> {
        if let Some(place) = self.outermost_row(id) {
            let grid = self.grid(place.table)?;
            let group = grid.group_at(place.row, self.header_rows(place.table));
            return rows_key(grid, &group);
        }
        let is_container = self.stack(Some(id)).is_some();
        let part = if is_container {
            Part::Start
        } else {
            Part::Text
        };
        Some(Key { id, part })
    }

    pub(crate) fn collect_keys(&self, id: Id, keys: &mut Vec<Key>) {
        let Some(stack) = self.stack(Some(id)) else {
            keys.push(Key {
                id,
                part: Part::Text,
            });
            return;
        };
        keys.push(Key {
            id,
            part: Part::Start,
        });
        if let Some(grid) = self.grid(id) {
            let groups = grid.groups(self.header_rows(id));
            self.count_cells(grid.rows.len());
            keys.extend(groups.iter().filter_map(|group| rows_key(grid, group)));
        } else {
            for child in stack.children() {
                self.collect_keys(*child, keys);
            }
        }
        keys.push(Key {
            id,
            part: Part::End,
        });
    }

    pub(crate) fn unit_of_rows(&self, first: Id, likely: usize) -> Option<Unit> {
        let table = self.parent_of(first)?;
        let grid = self.grid(table)?;
        let row = grid.rows.index_of(first, likely)?;
        let header_rows = self.header_rows(table);
        let group = grid.group_at(row, header_rows);
        Some(self.unit_of_group(table, grid, group, header_rows))
    }

    fn unit_of_group(
        &self,
        table: Id,
        grid: &Grid,
        rows: Range<usize>,
        header_rows: usize,
    ) -> Unit {
        let first = rows.start;
        let is_header = first < header_rows;
        let height = on_grid(grid.height_of(rows.clone()) as f32);
        let first_row = self.needed_by_row(grid, first, header_rows);
        let header = if is_header { 0..0 } else { 0..header_rows };
        let may_break = |row: usize| !is_header && grid.may_break(row);
        let sizes = RowSizes {
            height,
            first_row,
            start: if may_break(first) { first_row } else { height },
            header: on_grid(grid.height_of(header) as f32),
        };
        let group = RowGroup {
            marks: self.marks_in_rows(table, rows.clone()),
            breaks: rows.clone().any(may_break),
            is_header,
            ..RowGroup::new(table, rows, &sizes)
        };
        let columns = self.area_of(table).map_or(1, |area| area.columns);
        Unit::new(Content::Rows(group), columns, None)
    }

    fn needed_by_row(&self, grid: &Grid, row: usize, header_rows: usize) -> f32 {
        let cells = grid.cells_starting_in(row).iter();
        self.count_cells(cells.len());
        on_grid(if grid.may_break(row) && row >= header_rows {
            cells
                .map(|cell| self.start_of_cell(cell.id))
                .fold(0.0, f32::max)
        } else {
            cells
                .map(|cell| self.height_of(cell.id))
                .fold(grid.least_height(row), f32::max)
        })
    }

    fn start_of_cell(&self, cell: Id) -> f32 {
        if self.is_turned_cell(cell) {
            return self.height_of(cell);
        }
        let padding = self
            .cell_frame(cell)
            .map_or(0.0, |frame| frame.padding.top + frame.padding.bottom);
        let first = self.first_leaf(cell);
        let line = first.map_or(0.0, |leaf| self.height_to_second_line(leaf));
        padding + line
    }

    fn cells_starting_in(&self, grid: &Grid, row: usize) -> Vec<PlacedCell> {
        let content_of = |cell: &TableCell| {
            let padding = self.cell_frame(cell.id)?.padding;
            let mut inside = Units::default();
            if self.is_turned_cell(cell.id) {
                let length = self.stack(Some(cell.id))?.height() as f32;
                let marks = self.stack(Some(cell.id))?.children().iter();
                let marks = marks.flat_map(|paragraph| self.marks_of(*paragraph));
                let marks = marks.map(|mark| LineMark { line: 0, ..mark });
                inside.add_turned(cell.id, length, marks.collect());
            } else {
                for child in self.stack(Some(cell.id))?.children() {
                    self.collect_units(*child, &mut inside);
                }
            }
            Some(PlacedCell {
                cell: *cell,
                above: on_grid(padding.top),
                below: on_grid(padding.bottom),
                share_above: self.share_above_text(cell.id),
                last_row: cell.end_row() - 1,
                bottom: Cursor::NOWHERE,
                spare: 0.0,
                drop: 0.0,
                keys: inside.keys,
                units: inside.units,
            })
        };
        let cells = grid.cells_starting_in(row).iter();
        self.count_cells(cells.len());
        cells.filter_map(content_of).collect()
    }

    pub(crate) fn units_of_note(&self, note: Id) -> (Vec<Key>, Vec<Unit>) {
        let mut inside = Units::default();
        let blocks = self.stack(Some(note)).map_or(&[][..], Stack::children);
        for block in blocks {
            self.collect_units(*block, &mut inside);
        }
        (inside.keys, inside.units)
    }

    fn collect_units(&self, id: Id, units: &mut Units) {
        let key_of = |part| Key { id, part };
        let Some(stack) = self.stack(Some(id)) else {
            let key = key_of(Part::Text);
            units.add(key, self.unit(key, 0));
            return;
        };
        let (start, end) = (key_of(Part::Start), key_of(Part::End));
        units.add(start, self.unit(start, 0));
        if let Some(grid) = self.grid(id) {
            for group in grid.groups(0) {
                if let Some(key) = rows_key(grid, &group) {
                    units.add(key, Some(self.unit_of_group(id, grid, group, 0)));
                }
            }
        } else {
            for child in stack.children() {
                self.collect_units(*child, units);
            }
        }
        units.add(end, self.unit(end, 0));
    }
}

fn rows_key(grid: &Grid, group: &Range<usize>) -> Option<Key> {
    let id = *grid.rows.children().get(group.start)?;
    Some(Key {
        id,
        part: Part::Rows,
    })
}
