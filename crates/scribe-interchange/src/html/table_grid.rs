use super::budget::Budget;
use crate::ImportError;
use scribe_core::MAX_TABLE_SPAN;

const MOST_CELLS: usize = 50_000;

#[derive(Clone, Copy, Debug)]
pub struct SourceCell {
    pub index: usize,
    pub row_span: usize,
    pub column_span: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    pub index: Option<usize>,
    pub row: usize,
    pub column: usize,
    pub row_span: usize,
    pub column_span: usize,
}

#[derive(Debug, Default)]
pub struct Grid {
    pub slots: Vec<Slot>,
    pub rows: Vec<usize>,
    pub columns: Vec<usize>,
    pub written_columns: usize,
}

impl Grid {
    pub fn of(rows: &[Vec<SourceCell>], budget: &Budget) -> Result<Self, ImportError> {
        let (mut slots, written_columns) = placed(rows, budget)?;
        let kept_rows = starts_of(rows.len(), slots.iter().map(|slot| slot.row));
        let kept_columns = starts_of(written_columns, slots.iter().map(|slot| slot.column));
        if kept_rows.len().saturating_mul(kept_columns.len()) > MOST_CELLS {
            return Err(ImportError::TooLarge);
        }
        for slot in &mut slots {
            (slot.row, slot.row_span) = within(&kept_rows, slot.row, slot.row_span);
            (slot.column, slot.column_span) = within(&kept_columns, slot.column, slot.column_span);
        }
        fill_gaps(&mut slots, kept_rows.len(), kept_columns.len());
        Ok(Self {
            slots,
            rows: kept_rows,
            columns: kept_columns,
            written_columns,
        })
    }
}

fn placed(rows: &[Vec<SourceCell>], budget: &Budget) -> Result<(Vec<Slot>, usize), ImportError> {
    let mut slots = Vec::new();
    let mut free_from: Vec<usize> = Vec::new();
    for (row, cells) in rows.iter().enumerate() {
        budget.step()?;
        let rows_left = rows.len() - row;
        let mut column = 0;
        for cell in cells {
            let is_taken = |column: usize| free_from.get(column).is_some_and(|free| *free > row);
            while is_taken(column) {
                column += 1;
            }
            if column >= MAX_TABLE_SPAN {
                return Err(ImportError::TooLarge);
            }
            let widest = cell.column_span.clamp(1, MAX_TABLE_SPAN - column);
            let width = (0..widest).take_while(|at| !is_taken(column + at)).count();
            let row_span = match cell.row_span {
                0 => rows_left,
                span => span.min(rows_left),
            };
            let end = column + width;
            free_from.resize(free_from.len().max(end), 0);
            free_from[column..end].fill(row + row_span);
            slots.push(Slot {
                index: Some(cell.index),
                row,
                column,
                row_span,
                column_span: width,
            });
            column = end;
        }
    }
    Ok((slots, free_from.len()))
}

fn starts_of(count: usize, starts: impl Iterator<Item = usize>) -> Vec<usize> {
    let mut is_start = vec![false; count];
    for start in starts {
        is_start[start] = true;
    }
    (0..count).filter(|index| is_start[*index]).collect()
}

fn within(kept: &[usize], start: usize, span: usize) -> (usize, usize) {
    let before = |index: usize| kept.partition_point(|kept| *kept < index);
    let first = before(start);
    (first, before(start + span) - first)
}

fn fill_gaps(slots: &mut Vec<Slot>, rows: usize, columns: usize) {
    let mut is_taken = vec![false; rows * columns];
    for slot in &*slots {
        for row in slot.row..slot.row + slot.row_span {
            let start = row * columns + slot.column;
            is_taken[start..start + slot.column_span].fill(true);
        }
    }
    let gaps = (0..is_taken.len()).filter(|place| !is_taken[*place]);
    slots.extend(gaps.map(|place| Slot {
        index: None,
        row: place / columns,
        column: place % columns,
        row_span: 1,
        column_span: 1,
    }));
    slots.sort_unstable_by_key(|slot| (slot.row, slot.column));
}

#[cfg(test)]
mod tests {
    use super::{Grid, SourceCell};
    use crate::ImportError;
    use crate::html::budget::Budget;
    use proptest::prelude::*;

    type Spans = Vec<Vec<(usize, usize)>>;

    fn grid(rows: &Spans) -> Result<Grid, ImportError> {
        let cells = |row: &Vec<(usize, usize)>| {
            let cell = |(index, (row_span, column_span)): (usize, &(usize, usize))| SourceCell {
                index,
                row_span: *row_span,
                column_span: *column_span,
            };
            row.iter().enumerate().map(cell).collect()
        };
        let rows: Vec<Vec<SourceCell>> = rows.iter().map(cells).collect();
        Grid::of(&rows, &Budget::usual())
    }

    fn shape(rows: &Spans) -> Vec<(usize, usize, usize, usize, bool)> {
        let grid = grid(rows).unwrap();
        let slots = grid.slots.iter();
        slots
            .map(|slot| {
                let is_filled = slot.index.is_some();
                (
                    slot.row,
                    slot.column,
                    slot.row_span,
                    slot.column_span,
                    is_filled,
                )
            })
            .collect()
    }

    #[test]
    fn cells_move_beside_those_that_reach_down() {
        let read = shape(&vec![vec![(2, 1), (1, 1)], vec![(1, 1)]]);
        assert_eq!(
            read,
            [(0, 0, 2, 1, true), (0, 1, 1, 1, true), (1, 1, 1, 1, true)]
        );
    }

    #[test]
    fn gaps_are_filled_and_unused_rows_and_columns_left_out() {
        assert_eq!(
            shape(&vec![vec![(1, 1), (1, 1)], vec![(1, 1)]]).last(),
            Some(&(1, 1, 1, 1, false))
        );
        let wide = shape(&vec![vec![(1, 1000)], vec![], vec![(0, 5), (9, 1)]]);
        assert_eq!(
            wide,
            [(0, 0, 1, 2, true), (1, 0, 1, 1, true), (1, 1, 1, 1, true)]
        );
        assert!(shape(&vec![vec![], vec![]]).is_empty());
    }

    #[test]
    fn tables_beyond_the_limits_are_refused() {
        assert!(grid(&vec![vec![(1, 1); 1000]]).is_ok());
        let wide = grid(&vec![vec![(1, 1); 1001]]);
        assert_eq!(wide.unwrap_err(), ImportError::TooLarge);
        let large = grid(&vec![vec![(1, 1); 100]; 501]);
        assert_eq!(large.unwrap_err(), ImportError::TooLarge);
    }

    proptest! {
        #[test]
        fn every_place_belongs_to_one_cell(
            rows in prop::collection::vec(prop::collection::vec((0..5_usize, 0..5_usize), 0..5), 0..6)
        ) {
            let grid = grid(&rows).unwrap();
            let mut taken = vec![0; grid.rows.len() * grid.columns.len()];
            for slot in &grid.slots {
                prop_assert!(slot.row_span > 0 && slot.column_span > 0);
                for row in slot.row..slot.row + slot.row_span {
                    for column in slot.column..slot.column + slot.column_span {
                        taken[row * grid.columns.len() + column] += 1;
                    }
                }
            }
            prop_assert!(taken.iter().all(|count| *count == 1));
            let filled = grid.slots.iter().filter(|slot| slot.index.is_some()).count();
            prop_assert_eq!(filled, rows.iter().map(Vec::len).sum::<usize>());
        }
    }
}
