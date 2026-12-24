use crate::flow::{BREAK_TOLERANCE, Cursor, Frames, Key, Unit, place_all};
use scribe_core::{Id, TableCell};
use std::ops::Range;

const LARGEST_HEADER_BESIDE_A_SPLIT_ROW: f32 = 0.5;

pub(crate) trait RowSource {
    fn rows_of(&self, table: Id, rows: Range<usize>) -> Vec<RowContent>;
}

pub(crate) struct RowContent {
    pub(crate) needed: f32,
    pub(crate) least: f32,
    pub(crate) cells: Vec<CellContent>,
}

pub(crate) struct CellContent {
    pub(crate) cell: TableCell,
    pub(crate) above: f32,
    pub(crate) below: f32,
    pub(crate) share_above: f32,
    pub(crate) keys: Vec<Key>,
    pub(crate) units: Vec<Unit>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RowGroup {
    pub(crate) table: Id,
    pub(crate) rows: Range<usize>,
    pub(crate) height: f32,
    pub(crate) first_row: f32,
    pub(crate) start: f32,
    pub(crate) breaks: bool,
    pub(crate) is_header: bool,
    pub(crate) header: f32,
    pub(crate) placed_page: u32,
    pub(crate) repeats: Vec<Cursor>,
    pub(crate) split: Option<Box<Split>>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Split {
    pub(crate) inset: f32,
    pub(crate) rows: Vec<PlacedRow>,
    pub(crate) cells: Vec<PlacedCell>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PlacedRow {
    pub(crate) top: Cursor,
    pub(crate) bottom: Cursor,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PlacedCell {
    pub(crate) cell: TableCell,
    pub(crate) drop: f32,
    pub(crate) keys: Vec<Key>,
    pub(crate) units: Vec<Unit>,
}

struct Ending {
    cell: usize,
    first_row: usize,
    share_above: f32,
    bottom: Cursor,
}

impl RowGroup {
    pub(crate) fn place(
        &mut self,
        frames: &Frames,
        entry: Cursor,
        kept: f32,
        source: &dyn RowSource,
    ) -> (Cursor, Cursor) {
        self.placed_page = entry.row.page;
        self.repeats.clear();
        self.split = None;
        let stays_together = !self.breaks && self.height <= frames.room();
        let needed = if stays_together {
            self.height
        } else {
            self.first_row
        };
        let mut at = frames.settled(frames.fit(frames.fit(entry, kept), needed));
        let repeats = self.header > 0.0
            && frames.starts_column(at)
            && self.header_leaves_room_for(needed, frames.room());
        let above = if repeats { self.header } else { 0.0 };
        if repeats {
            at = frames.fit(at, above + needed);
        }
        if at.y + above + self.height <= at.row.height + BREAK_TOLERANCE {
            if repeats {
                self.repeats.push(at);
            }
            let top = at.below(above);
            return (top, top.below(self.height));
        }
        self.split_from(at, frames, source)
    }

    fn header_leaves_room_for(&self, needed: f32, room: f32) -> bool {
        if needed <= room {
            self.header + needed <= room
        } else {
            self.header <= room * LARGEST_HEADER_BESIDE_A_SPLIT_ROW
        }
    }

    fn split_from(
        &mut self,
        at: Cursor,
        frames: &Frames,
        source: &dyn RowSource,
    ) -> (Cursor, Cursor) {
        let content = source.rows_of(self.table, self.rows.clone());
        let repeats = self.header > 0.0
            && content
                .iter()
                .all(|row| self.header_leaves_room_for(row.needed, frames.room()));
        let inset = if repeats { self.header } else { frames.inset };
        let inside = frames.with_inset(inset);
        let starts_with_header = repeats && frames.starts_column(at);
        let top = if starts_with_header {
            at.below(self.header)
        } else {
            at
        };
        let split = place_rows(content, self.rows.start, top, &inside, source);
        let exit = split.rows.last().map_or(top, |row| row.bottom);
        if starts_with_header {
            self.repeats.push(at);
        }
        let mut column = at;
        while repeats && column.is_in_earlier_column_than(exit) {
            column = inside.following(column);
            self.repeats.push(Cursor { y: 0.0, ..column });
        }
        self.split = Some(Box::new(split));
        (top, exit)
    }
}

fn place_rows(
    content: Vec<RowContent>,
    first: usize,
    top: Cursor,
    frames: &Frames,
    source: &dyn RowSource,
) -> Split {
    let count = content.len();
    let mut endings: Vec<Vec<Ending>> = std::iter::repeat_with(Vec::new).take(count).collect();
    let mut rows: Vec<PlacedRow> = Vec::with_capacity(count);
    let mut cells = Vec::new();
    for (index, row) in content.into_iter().enumerate() {
        let top = rows.last().map_or(top, |above| {
            frames.settled(frames.fit(above.bottom, row.needed))
        });
        for mut new in row.cells {
            let exit = place_all(&mut new.units, frames, top.below(new.above), source);
            let bottom = Cursor {
                y: (exit.y + new.below).min(exit.row.height),
                ..exit
            };
            let last = (new.cell.end_row() - 1 - first).min(count - 1);
            endings[last].push(Ending {
                cell: cells.len(),
                first_row: index,
                share_above: new.share_above,
                bottom,
            });
            cells.push(PlacedCell {
                cell: new.cell,
                drop: 0.0,
                keys: new.keys,
                units: new.units,
            });
        }
        let ending = &endings[index];
        let bottom = ending
            .iter()
            .map(|ending| ending.bottom)
            .fold(frames.advanced(top, row.least), Cursor::later);
        rows.push(PlacedRow { top, bottom });
        for ending in ending {
            if rows[ending.first_row].top.is_in_same_column_as(bottom) {
                let spare = (bottom.y - ending.bottom.y).max(0.0);
                cells[ending.cell].drop = spare * ending.share_above;
            }
        }
    }
    Split {
        inset: frames.inset,
        rows,
        cells,
    }
}
