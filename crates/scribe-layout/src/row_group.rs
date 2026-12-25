use crate::flow::{BREAK_TOLERANCE, Cursor, Frames, Key, Unit, place_all};
use scribe_core::{Id, TableCell};
use std::collections::BTreeSet;
use std::ops::Range;

const LARGEST_HEADER_BESIDE_A_SPLIT_ROW: f32 = 0.5;

pub(crate) trait RowSource {
    fn rows_of(&self, table: Id, rows: Range<usize>) -> Vec<RowContent>;
    fn count_placed(&self, cells: usize);
}

pub(crate) struct RowContent {
    pub(crate) needed: f32,
    pub(crate) least: f32,
    pub(crate) cells: Vec<PlacedCell>,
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
    pub(crate) marks: Vec<Id>,
    pub(crate) split: Option<Box<Split>>,
    pub(crate) changed: BTreeSet<usize>,
}

struct Read<'a> {
    source: &'a dyn RowSource,
    table: Id,
}

pub(crate) struct RowSizes {
    pub(crate) height: f32,
    pub(crate) first_row: f32,
    pub(crate) start: f32,
    pub(crate) header: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Split {
    frames: Frames,
    pub(crate) rows: Vec<PlacedRow>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PlacedRow {
    pub(crate) top: Cursor,
    pub(crate) bottom: Cursor,
    needed: f32,
    least: f32,
    last_page: u32,
    cells: Vec<PlacedCell>,
    endings: Vec<(usize, usize)>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PlacedCell {
    pub(crate) cell: TableCell,
    pub(crate) above: f32,
    pub(crate) below: f32,
    pub(crate) share_above: f32,
    pub(crate) last_row: usize,
    pub(crate) bottom: Cursor,
    pub(crate) drop: f32,
    pub(crate) spare: f32,
    pub(crate) keys: Vec<Key>,
    pub(crate) units: Vec<Unit>,
}

impl RowGroup {
    pub(crate) fn new(table: Id, rows: Range<usize>, sizes: &RowSizes) -> Self {
        Self {
            table,
            rows,
            height: sizes.height,
            first_row: sizes.first_row,
            start: sizes.start,
            header: sizes.header,
            breaks: false,
            is_header: false,
            placed_page: 0,
            repeats: Vec::new(),
            marks: Vec::new(),
            split: None,
            changed: BTreeSet::new(),
        }
    }

    pub(crate) fn change_row(&mut self, row: usize) {
        if self.split.is_some() {
            self.changed.insert(row);
        }
    }

    pub(crate) fn forget_split(&mut self) {
        self.split = None;
        self.changed.clear();
    }

    pub(crate) fn continue_from(&mut self, former: &mut Self) {
        if (self.table, &self.rows) == (former.table, &former.rows) {
            self.split = former.split.take();
            self.changed = std::mem::take(&mut former.changed);
        }
    }

    pub(crate) fn place(
        &mut self,
        frames: &Frames,
        entry: Cursor,
        kept: f32,
        source: &dyn RowSource,
    ) -> (Cursor, Cursor) {
        self.placed_page = entry.row.page;
        self.repeats.clear();
        let former = self.split.take();
        let changed = std::mem::take(&mut self.changed);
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
        let read = Read {
            source,
            table: self.table,
        };
        let split = match former {
            Some(mut split) => {
                split.read_again(self.rows.start, &changed, &read);
                split
            }
            None => {
                let content = source.rows_of(self.table, self.rows.clone());
                Box::new(Split::of(content, self.rows.start, frames))
            }
        };
        self.place_split(split, at, frames, source)
    }

    fn header_leaves_room_for(&self, needed: f32, room: f32) -> bool {
        if needed <= room {
            self.header + needed <= room
        } else {
            self.header <= room * LARGEST_HEADER_BESIDE_A_SPLIT_ROW
        }
    }

    fn place_split(
        &mut self,
        mut split: Box<Split>,
        at: Cursor,
        frames: &Frames,
        source: &dyn RowSource,
    ) -> (Cursor, Cursor) {
        let repeats = self.header > 0.0
            && split
                .rows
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
        split.place(top, &inside, source);
        let exit = split.rows.last().map_or(top, |row| row.bottom);
        if starts_with_header {
            self.repeats.push(at);
        }
        let mut column = at;
        while repeats && column.is_in_earlier_column_than(exit) {
            column = inside.following(column);
            self.repeats.push(Cursor { y: 0.0, ..column });
        }
        self.split = Some(split);
        (top, exit)
    }
}

impl Split {
    fn of(rows: Vec<RowContent>, first: usize, frames: &Frames) -> Self {
        let mut split = Self {
            frames: frames.clone(),
            rows: Vec::with_capacity(rows.len()),
        };
        split.rows.extend(rows.into_iter().map(PlacedRow::of));
        split.connect(first);
        split
    }

    fn connect(&mut self, first: usize) {
        let Some(last) = self.rows.len().checked_sub(1) else {
            return;
        };
        for row in &mut self.rows {
            row.endings.clear();
        }
        for row in 0..=last {
            for index in 0..self.rows[row].cells.len() {
                let cell = &mut self.rows[row].cells[index];
                cell.last_row = (cell.cell.end_row() - 1 - first).min(last);
                let last_row = cell.last_row;
                self.rows[last_row].endings.push((row, index));
            }
        }
    }

    fn read_again(&mut self, first: usize, changed: &BTreeSet<usize>, read: &Read<'_>) {
        let mut has_other_cells = false;
        for &row in changed {
            let Some(index) = row.checked_sub(first).filter(|&row| row < self.rows.len()) else {
                continue;
            };
            for content in read.source.rows_of(read.table, row..row + 1) {
                let known = &mut self.rows[index];
                has_other_cells |= known.cells.len() != content.cells.len();
                let endings = std::mem::take(&mut known.endings);
                let bottom = known.bottom;
                *known = PlacedRow {
                    endings,
                    bottom,
                    ..PlacedRow::of(content)
                };
                for cell in &mut known.cells {
                    cell.last_row = (cell.cell.end_row() - 1).saturating_sub(first);
                }
            }
        }
        if has_other_cells {
            self.connect(first);
        }
    }

    fn place(&mut self, top: Cursor, frames: &Frames, source: &dyn RowSource) {
        if self.frames != *frames {
            let changed_from = self.frames.first_page_unlike(frames);
            self.frames = frames.clone();
            for row in &mut self.rows {
                if row.last_page.max(row.bottom.row.page) >= changed_from {
                    row.top = Cursor::NOWHERE;
                }
            }
        }
        let is_unplaced = |(_, row): &(usize, &PlacedRow)| row.top == Cursor::NOWHERE;
        let rows = self.rows.iter().enumerate();
        let mut unsettled: BTreeSet<usize> = rows.filter(is_unplaced).map(|(row, _)| row).collect();
        if !self.rows.is_empty() {
            unsettled.insert(0);
        }
        while let Some(index) = unsettled.pop_first() {
            let top = match index.checked_sub(1) {
                Some(above) => {
                    let needed = self.rows[index].needed;
                    frames.settled(frames.fit(self.rows[above].bottom, needed))
                }
                None => top,
            };
            if self.rows[index].top != top {
                let row = &mut self.rows[index];
                source.count_placed(row.cells.len());
                row.place_cells(top, frames, source);
                let ends_below = row.cells.iter().map(|cell| cell.last_row);
                unsettled.extend(ends_below.filter(|&last| last > index));
            }
            if self.settle_bottom(index) && index + 1 < self.rows.len() {
                unsettled.insert(index + 1);
            }
        }
    }

    fn settle_bottom(&mut self, index: usize) -> bool {
        let row = &self.rows[index];
        let endings = row.endings.clone();
        let least = self.frames.advanced(row.top, row.least);
        let ends = endings
            .iter()
            .map(|&(row, cell)| self.rows[row].cells[cell].bottom);
        let bottom = ends.fold(least, Cursor::later);
        for (first_row, cell) in endings {
            let is_in_one_column = self.rows[first_row].top.is_in_same_column_as(bottom);
            let cell = &mut self.rows[first_row].cells[cell];
            cell.spare = if is_in_one_column {
                (bottom.y - cell.bottom.y).max(0.0)
            } else {
                0.0
            };
            cell.drop = cell.spare * cell.share_above;
        }
        let row = &mut self.rows[index];
        let has_moved = row.bottom != bottom;
        row.bottom = bottom;
        has_moved
    }

    pub(crate) fn inset(&self) -> f32 {
        self.frames.inset
    }

    pub(crate) fn cell(&self, row: usize, id: Id) -> Option<&PlacedCell> {
        let cells = &self.rows.get(row)?.cells;
        cells.iter().find(|placed| placed.cell.id == id)
    }
}

impl PlacedRow {
    pub(crate) fn cells(&self) -> &[PlacedCell] {
        &self.cells
    }

    fn of(content: RowContent) -> Self {
        Self {
            top: Cursor::NOWHERE,
            bottom: Cursor::NOWHERE,
            needed: content.needed,
            least: content.least,
            last_page: 0,
            cells: content.cells,
            endings: Vec::new(),
        }
    }

    fn place_cells(&mut self, top: Cursor, frames: &Frames, source: &dyn RowSource) {
        self.top = top;
        self.last_page = top.row.page;
        for cell in &mut self.cells {
            let exit = place_all(&mut cell.units, frames, top.below(cell.above), source);
            cell.bottom = Cursor {
                y: (exit.y + cell.below).min(exit.row.height),
                ..exit
            };
            self.last_page = self.last_page.max(exit.row.page);
        }
    }
}
