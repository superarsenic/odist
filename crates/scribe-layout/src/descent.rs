use crate::blocks::Blocks;
use crate::grid::Grid;
use crate::stack::Stack;
use scribe_core::{Id, Node, TableCell};
use std::sync::Arc;

#[derive(Clone, Copy, Debug)]
pub(crate) struct LeafPlace {
    pub(crate) id: Id,
    pub(crate) index: usize,
    pub(crate) top: f64,
    pub(crate) is_in_table: bool,
}

#[derive(Debug)]
pub(crate) struct SeenTable {
    pub(crate) id: Id,
    pub(crate) rows_top: f64,
    pub(crate) cells: Vec<TableCell>,
}

#[derive(Debug, Default)]
pub(crate) struct Seen {
    pub(crate) leaves: Vec<LeafPlace>,
    pub(crate) boxes: Vec<Id>,
    pub(crate) tables: Vec<SeenTable>,
}

struct Window {
    top: f64,
    bottom: f64,
}

impl Blocks {
    pub(crate) fn seen_between(&self, top: f64, bottom: f64) -> Seen {
        let mut seen = Seen::default();
        let window = Window { top, bottom };
        self.see_children(self.items(), 0.0, &window, false, &mut seen);
        seen
    }

    fn see_children(
        &self,
        stack: &Stack,
        base: f64,
        window: &Window,
        is_in_table: bool,
        seen: &mut Seen,
    ) {
        let first = stack.index_at(window.top - base).unwrap_or(0);
        for index in first..stack.len() {
            let top = base + stack.top(index);
            if index > first && top >= window.bottom {
                break;
            }
            let place = LeafPlace {
                id: stack.children()[index],
                index,
                top,
                is_in_table,
            };
            self.see(place, window, seen);
        }
    }

    fn see(&self, place: LeafPlace, window: &Window, seen: &mut Seen) {
        let inside = place.top + f64::from(self.above(place.id));
        if let Some(grid) = self.grid(place.id) {
            self.see_rows(place.id, grid, inside, window, seen);
        } else if let Some(stack) = self.stack(Some(place.id)) {
            if self.framing(place.id).is_some() {
                seen.boxes.push(place.id);
            }
            self.see_children(stack, inside, window, place.is_in_table, seen);
        } else {
            seen.leaves.push(place);
        }
    }

    fn see_rows(&self, id: Id, grid: &Grid, base: f64, window: &Window, seen: &mut Seen) {
        let Some(first) = grid.rows.index_at(window.top - base) else {
            return;
        };
        let below = (first + 1..grid.rows.len())
            .find(|&row| base + grid.row_edge(row) >= window.bottom)
            .unwrap_or(grid.rows.len());
        let cells = grid.cells_in(first..below);
        for cell in &cells {
            let top = base + grid.row_edge(cell.place.row) + self.drop_of(cell.id);
            if let Some(stack) = self.stack(Some(cell.id)) {
                let inside = top + f64::from(self.above(cell.id));
                self.see_children(stack, inside, window, true, seen);
            }
        }
        seen.tables.push(SeenTable {
            id,
            rows_top: base,
            cells,
        });
    }

    pub(crate) fn leaf_at(&self, x: f32, y: f64) -> Option<LeafPlace> {
        self.leaf_in(self.items(), 0.0, x, y)
    }

    fn leaf_in(&self, stack: &Stack, base: f64, x: f32, y: f64) -> Option<LeafPlace> {
        let first = stack.index_at(y - base)?;
        let nearest = (first..stack.len()).chain((0..first).rev());
        nearest
            .map(|index| LeafPlace {
                id: stack.children()[index],
                index,
                top: base + stack.top(index),
                is_in_table: false,
            })
            .find_map(|place| self.leaf_within(place, x, y))
    }

    fn leaf_within(&self, place: LeafPlace, x: f32, y: f64) -> Option<LeafPlace> {
        let inside = place.top + f64::from(self.above(place.id));
        if let Some(grid) = self.grid(place.id) {
            let row = grid.rows.index_at(y - inside)?;
            let cell = grid.cell_at(row, x, self.area_of(place.id)?)?;
            let top = inside + grid.row_edge(cell.place.row) + self.drop_of(cell.id);
            let text = top + f64::from(self.above(cell.id));
            return self.leaf_in(self.stack(Some(cell.id))?, text, x, y);
        }
        match self.stack(Some(place.id)) {
            Some(stack) => self.leaf_in(stack, inside, x, y),
            None => Some(place),
        }
    }

    pub(crate) fn top_of(&self, id: Id) -> Option<f64> {
        let mut top = 0.0;
        let mut current = id;
        loop {
            let parent = self.parent_of(current);
            if let Some(cell) = self.cell_frame(current) {
                let table = self.parent_of(parent?)?;
                top += self.grid(table)?.row_edge(cell.cell.place.row) + self.drop_of(current);
                top += f64::from(self.above(table));
                current = table;
                continue;
            }
            let stack = self.stack(parent)?;
            top += stack.top(stack.index_of(current, usize::MAX)?);
            match parent {
                Some(parent) => {
                    top += f64::from(self.above(parent));
                    current = parent;
                }
                None => return Some(top),
            }
        }
    }

    pub(crate) fn leaf_beside(&self, id: Id, below: bool, x: f32) -> Option<Id> {
        let mut current = id;
        loop {
            let parent = self.parent_of(current);
            if self.cell_frame(current).is_some() {
                let table = self.parent_of(parent?)?;
                let area = self.area_of(table)?;
                if let Some(cell) = self.grid(table)?.cell_beside(current, below, x, area) {
                    return self.edge_leaf(cell, below, x);
                }
                current = table;
                continue;
            }
            let stack = self.stack(parent)?;
            let index = stack.index_of(current, usize::MAX)?;
            let beside = if below {
                Some(index + 1).filter(|&next| next < stack.len())
            } else {
                index.checked_sub(1)
            };
            if let Some(beside) = beside {
                return self.edge_leaf(stack.children()[beside], below, x);
            }
            current = parent?;
        }
    }

    fn edge_leaf(&self, id: Id, first: bool, x: f32) -> Option<Id> {
        let mut leaf = id;
        while let Some(stack) = self.stack(Some(leaf)) {
            leaf = match self.grid(leaf) {
                Some(grid) => {
                    let last = grid.rows.len().checked_sub(1)?;
                    let row = if first { 0 } else { last };
                    grid.cell_at(row, x, self.area_of(leaf)?)?.id
                }
                None if first => *stack.children().first()?,
                None => *stack.children().last()?,
            };
        }
        Some(leaf)
    }

    pub(crate) fn stale_leaves(&self) -> Vec<(usize, Id, &Arc<Node>)> {
        let mut stale = Vec::new();
        self.collect_stale(self.items(), &mut stale);
        stale
    }

    fn collect_stale<'a>(&'a self, stack: &Stack, stale: &mut Vec<(usize, Id, &'a Arc<Node>)>) {
        for (index, &id) in stack.children().iter().enumerate() {
            if let Some(inside) = self.stack(Some(id)) {
                self.collect_stale(inside, stale);
            } else if self.is_stale(id)
                && let Some(node) = self.node(id)
            {
                stale.push((index, id, node));
            }
        }
    }
}
