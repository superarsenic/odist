use crate::boxes::PlacedArea;
use crate::document_layout::DocumentLayout;
use crate::flow::{Content, Cursor, FlowArea, Frames, Key, Leaf, Part, Unit, areas_between};
use crate::footnotes::NOTES_GAP;
use crate::places::{InColumn, LinePlace, Piece, PlacedBox, Things};
use crate::row_group::{PlacedCell, PlacedRow, RowGroup, Split};
use crate::sheet::Paper;
use crate::stack::Stack;
use crate::tables::{PlacedRows, RowsPlace};
use odist_core::{Id, Position};
use odist_scene::Point;
use std::ops::{Range, RangeInclusive};

#[derive(Clone, Copy)]
pub(crate) struct Level<'a> {
    pub(crate) frames: &'a Frames,
    keys: &'a [Key],
    units: &'a [Unit],
    pages: u32,
    drop: f32,
    spare: f32,
    inset: f32,
}

impl<'a> Level<'a> {
    fn page(&self, page: u32) -> u32 {
        page.wrapping_add(self.pages)
    }

    pub(crate) fn placed(&self, cursor: Cursor) -> Cursor {
        let mut placed = cursor.below(self.drop);
        placed.row.page = self.page(cursor.row.page);
        placed
    }

    fn of_group(&self, unit: &Unit, group: &RowGroup) -> Self {
        let moved = unit.entry_page().wrapping_sub(group.placed_page);
        Self {
            pages: self.pages.wrapping_add(moved),
            inset: group
                .split
                .as_ref()
                .map_or(self.inset, |split| split.inset()),
            ..*self
        }
    }

    fn drop_of_turned(&self, layout: &DocumentLayout, paragraph: Id) -> f32 {
        self.drop + self.spare * layout.blocks.share_above_turned(paragraph)
    }

    fn rows_on(&self, pages: &RangeInclusive<u32>, split: &Split) -> Range<usize> {
        let page_of = |cursor: Cursor| self.page(cursor.row.page);
        let rows = &split.rows;
        let first = rows.partition_point(|row| page_of(row.bottom) < *pages.start());
        let count = rows[first..].partition_point(|row| page_of(row.top) <= *pages.end());
        first..first + count
    }

    fn inside(&self, cell: &'a PlacedCell) -> Self {
        Self {
            keys: &cell.keys,
            units: &cell.units,
            drop: self.drop + cell.drop,
            spare: cell.spare,
            ..*self
        }
    }
}

pub(crate) enum Found<'a> {
    Unit(Level<'a>, usize),
    Whole {
        table: Id,
        rows_top: f64,
        page: u32,
        column: u8,
        x: f32,
    },
}

#[derive(Clone, Copy, PartialEq, PartialOrd)]
struct Spot {
    page: u32,
    row_top: f32,
    column: u8,
    y: f32,
}

impl Spot {
    fn of(cursor: Cursor) -> Self {
        Self {
            page: cursor.row.page,
            row_top: cursor.row.top,
            column: cursor.column,
            y: cursor.row.top + cursor.y,
        }
    }

    fn of_area(area: &FlowArea) -> Self {
        Self {
            page: area.page,
            row_top: area.row_top,
            column: area.column,
            y: area.y,
        }
    }

    fn is_in_same_column_as(&self, other: &Self) -> bool {
        (self.page, self.row_top, self.column) == (other.page, other.row_top, other.column)
    }
}

struct Stretch {
    unit: usize,
    fragment: usize,
    at: Spot,
    columns: u8,
}

pub(crate) struct PageThings<'a> {
    pub(crate) own: Things<'a>,
    pub(crate) repeated: Things<'a>,
}

struct Walk<'a> {
    layout: &'a DocumentLayout,
    paper: &'a Paper,
    pages: RangeInclusive<u32>,
    found: PageThings<'a>,
}

impl<'a> Walk<'a> {
    fn unit(&mut self, level: Level<'a>, index: usize, is_nested: bool) {
        let unit = &level.units[index];
        match &unit.content {
            Content::Text(leaf) => self.text(&level, index, leaf),
            Content::Start(_) if is_nested => self.nested_box(&level, index),
            Content::Rows(group) => self.rows(&level, unit, group),
            Content::Start(_) | Content::End(_) => {}
        }
    }

    fn text(&mut self, level: &Level<'_>, index: usize, leaf: &Leaf) {
        let unit = &level.units[index];
        if level.keys[index].part == Part::Turned {
            self.turned(level, unit, leaf);
            return;
        }
        for (number, fragment) in leaf.fragments.iter().enumerate() {
            let page = level.page(unit.page_of(fragment));
            if self.pages.contains(&page) {
                let y = fragment.y + level.drop - leaf.lines.top(fragment.first_line);
                self.found.own.pieces.push(Piece {
                    id: leaf.id,
                    index,
                    lines: leaf.lines_of(number),
                    column: column_of(self.paper, page, fragment.column, fragment.columns),
                    text_top: self.paper.text_top(page) + f64::from(y),
                });
            }
        }
    }

    fn turned(&mut self, level: &Level<'_>, unit: &Unit, leaf: &Leaf) {
        let blocks = &self.layout.blocks;
        let paragraphs = blocks.stack(Some(leaf.id)).map_or(&[][..], Stack::children);
        let Some(fragment) = leaf.fragments.first() else {
            return;
        };
        let page = level.page(unit.page_of(fragment));
        if !self.pages.contains(&page) {
            return;
        }
        for (index, &id) in paragraphs.iter().enumerate() {
            let y = fragment.y + level.drop_of_turned(self.layout, id);
            self.found.own.pieces.push(Piece {
                id,
                index,
                lines: 0..blocks.line_count(id),
                column: column_of(self.paper, page, fragment.column, fragment.columns),
                text_top: self.paper.text_top(page) + f64::from(y),
            });
        }
    }

    fn nested_box(&mut self, level: &Level<'_>, index: usize) {
        let id = level.keys[index].id;
        if self.layout.blocks.framing(id).is_some()
            && let Some(areas) = self.layout.box_areas_from(level, index)
        {
            self.found.own.boxes.push(PlacedBox { id, areas });
        }
    }

    fn rows(&mut self, level: &Level<'a>, unit: &'a Unit, group: &'a RowGroup) {
        let outer = *level;
        let level = level.of_group(unit, group);
        let (paper, table) = (self.paper, group.table);
        let header = 0..self.layout.blocks.header_rows(table);
        for repeat in &group.repeats {
            let place = level.placed(*repeat);
            if self.pages.contains(&place.row.page) {
                let top = y_of(paper, place);
                let seen = self.layout.blocks.seen_in_rows(table, header.clone(), top);
                let column = column_of(paper, place.row.page, place.column, place.row.columns);
                self.layout.add_seen(seen, column, &mut self.found.repeated);
            }
        }
        let Some(split) = &group.split else {
            let place = outer.placed(unit.at());
            if self.pages.contains(&place.row.page) {
                let top = y_of(paper, place);
                let rows = group.rows.clone();
                let seen = self.layout.blocks.seen_in_rows(table, rows, top);
                let column = column_of(paper, place.row.page, place.column, place.row.columns);
                self.layout.add_seen(seen, column, &mut self.found.own);
            }
            return;
        };
        let visible = level.rows_on(&self.pages, split);
        let Some(grid) = self
            .layout
            .blocks
            .grid(table)
            .filter(|_| !visible.is_empty())
        else {
            return;
        };
        let first = group.rows.start;
        let rows = first + visible.start..first + visible.end;
        let cells = grid.cells_in(rows.clone());
        self.layout.blocks.count_seen_cells(cells.len());
        let placed = cells
            .iter()
            .filter_map(|cell| split.cell(cell.place.row.checked_sub(first)?, cell.id));
        for cell in placed {
            let inside = level.inside(cell);
            for index in 0..inside.units.len() {
                self.unit(inside, index, true);
            }
        }
        self.found.own.tables.push(PlacedRows {
            table,
            cells,
            rows,
            place: RowsPlace::Split {
                level,
                first,
                split,
            },
        });
    }
}

fn column_of(paper: &Paper, page: u32, index: u8, columns: u8) -> InColumn {
    InColumn {
        x: left_of(paper, page, index, columns),
        page,
        index,
        columns,
    }
}

pub(crate) fn left_of(paper: &Paper, page: u32, column: u8, columns: u8) -> f32 {
    paper.page_left(page) + offset_of(paper, column, columns)
}

fn offset_of(paper: &Paper, column: u8, columns: u8) -> f32 {
    f32::from(column) * paper.column_stride(columns)
}

fn y_of(paper: &Paper, cursor: Cursor) -> f64 {
    paper.text_top(cursor.row.page) + f64::from(cursor.row.top + cursor.y)
}

pub(crate) fn areas_on_paper(
    (paper, frames): (&Paper, &Frames),
    (start, end): (Cursor, Cursor),
    inset: f32,
    (left, width): (f32, f32),
) -> Vec<PlacedArea> {
    let frames = frames.with_inset(inset);
    let placed = |area: FlowArea| PlacedArea {
        x: left + left_of(paper, area.page, area.column, area.columns),
        top: paper.text_top(area.page) + f64::from(area.y),
        width,
        height: area.height,
    };
    let areas = areas_between(start, end, &frames).into_iter();
    areas.map(placed).collect()
}

impl DocumentLayout {
    fn top_level(&self) -> Option<Level<'_>> {
        let flow = self.blocks.flow()?;
        Some(Level {
            frames: flow.frames(),
            keys: flow.keys(),
            units: flow.units(),
            pages: 0,
            drop: 0.0,
            spare: 0.0,
            inset: 0.0,
        })
    }

    fn level_of_note(&self, note: Id) -> Option<Level<'_>> {
        let (note, frames) = self.blocks.flow()?.note(note)?;
        Some(Level {
            frames,
            keys: &note.keys,
            units: &note.units,
            pages: 0,
            drop: 0.0,
            spare: 0.0,
            inset: 0.0,
        })
    }

    fn hit_in_notes(&self, page: u32, x: f32, on_page: f32) -> Option<Position> {
        let notes = self.blocks.flow()?.notes_on(page..=page).into_iter();
        let mut found = None;
        for level in notes.filter_map(|note| self.level_of_note(note)) {
            let mut stretches = self.stretches(&level, 0..level.units.len());
            stretches.retain(|stretch| stretch.at.page == page);
            let Some(first) = stretches.first().map(|stretch| stretch.at) else {
                continue;
            };
            if found.is_some() && first.y > on_page {
                break;
            }
            found = Some((level, stretches, first));
        }
        let (level, stretches, first) = found?;
        let wanted = Spot {
            y: on_page,
            ..first
        };
        self.hit_among(&level, &stretches, wanted, x)
    }

    pub(crate) fn things_on_pages(&self, pages: RangeInclusive<u32>) -> PageThings<'_> {
        let found = PageThings {
            own: Things::default(),
            repeated: Things::default(),
        };
        let (Some(paper), Some(flow), Some(level)) =
            (self.sheet.paper(), self.blocks.flow(), self.top_level())
        else {
            return found;
        };
        let units = flow.units_on(*pages.start()).start..flow.units_on(*pages.end()).end;
        let mut walk = Walk {
            layout: self,
            paper,
            pages,
            found,
        };
        for index in units {
            walk.unit(level, index, false);
        }
        let notes = flow.notes_on(walk.pages.clone()).into_iter();
        for level in notes.filter_map(|note| self.level_of_note(note)) {
            for index in 0..level.units.len() {
                walk.unit(level, index, true);
            }
        }
        walk.found
    }

    fn box_areas_from(&self, level: &Level<'_>, start: usize) -> Option<Vec<PlacedArea>> {
        let id = level.keys[start].id;
        let part = Part::End;
        let inside = &level.keys[start..];
        let end = start + inside.iter().position(|key| *key == Key { id, part })?;
        let [from, to] = [start, end].map(|index| level.placed(level.units[index].at()));
        let sides = self.blocks.framing(id)?.sides();
        let paper = self.sheet.paper()?;
        Some(areas_on_paper(
            (paper, level.frames),
            (from, to),
            level.inset,
            sides,
        ))
    }

    pub(crate) fn paged_box_areas(&self, id: Id) -> Option<Vec<PlacedArea>> {
        match self.find(id)? {
            Found::Unit(level, index) => self.box_areas_from(&level, index),
            Found::Whole {
                table, rows_top, x, ..
            } => {
                let top = rows_top + self.blocks.top_within_rows(id, table)?;
                Some(vec![self.box_area_at(id, top, x)?])
            }
        }
    }

    pub(crate) fn start_on_paper(&self, id: Id) -> Option<PlacedArea> {
        let flow = self.blocks.flow()?;
        let at = flow.units().get(self.blocks.unit_index(id)?)?.at();
        let paper = self.sheet.paper()?;
        Some(PlacedArea {
            x: left_of(paper, at.row.page, at.column, at.row.columns),
            top: y_of(paper, at),
            width: paper.column_width(at.row.columns),
            height: 0.0,
        })
    }

    pub(crate) fn find(&self, id: Id) -> Option<Found<'_>> {
        let around: Vec<Id> = std::iter::once(id)
            .chain(self.blocks.ancestors(id))
            .collect();
        let note = self.blocks.note_at_foot(id);
        let (mut level, mut index) = if let Some(note) = note {
            let level = self.level_of_note(note)?;
            (level, self.index_in(&level, id, &around)?)
        } else {
            (self.top_level()?, self.blocks.unit_index(id)?)
        };
        loop {
            let unit = level.units.get(index)?;
            let Content::Rows(group) = &unit.content else {
                return Some(Found::Unit(level, index));
            };
            let depth = around.iter().position(|around| *around == group.table)?;
            let cell = *around.get(depth.checked_sub(2)?)?;
            let in_group = level.of_group(unit, group);
            let Some(split) = &group.split else {
                return self.whole(&level, unit, group);
            };
            if cell == id {
                return Some(Found::Unit(level, index));
            }
            let row = self.blocks.cell_frame(cell)?.cell.place.row;
            let cell = split.cell(row.checked_sub(group.rows.start)?, cell)?;
            level = in_group.inside(cell);
            index = self.index_in(&level, id, &around)?;
        }
    }

    fn index_in(&self, level: &Level<'_>, id: Id, around: &[Id]) -> Option<usize> {
        level.keys.iter().zip(level.units).position(|(key, unit)| {
            let holds = |group: &RowGroup| {
                let depth = around.iter().position(|around| *around == group.table);
                let cell = depth.and_then(|depth| around.get(depth.checked_sub(2)?));
                let frame = cell.and_then(|cell| self.blocks.cell_frame(*cell));
                frame.is_some_and(|frame| group.rows.contains(&frame.cell.place.row))
            };
            match &unit.content {
                Content::Rows(group) => holds(group),
                _ if key.part == Part::Turned => around.get(1) == Some(&key.id),
                _ => key.id == id,
            }
        })
    }

    fn whole<'a>(&self, level: &Level<'a>, unit: &Unit, group: &RowGroup) -> Option<Found<'a>> {
        let paper = self.sheet.paper()?;
        let place = level.placed(unit.at());
        let first = self.blocks.grid(group.table)?.row_edge(group.rows.start);
        Some(Found::Whole {
            table: group.table,
            rows_top: y_of(paper, place) - first,
            page: place.row.page,
            column: place.column,
            x: left_of(paper, place.row.page, place.column, place.row.columns),
        })
    }

    pub(crate) fn rows_holding(&self, cell: Id) -> Option<PlacedRows<'_>> {
        let place = self.blocks.cell_frame(cell)?.cell;
        let own_table = self.blocks.parent_of(self.blocks.parent_of(cell)?)?;
        let place_of_rows = match self.find(cell)? {
            Found::Unit(level, index) => {
                let unit = &level.units[index];
                let Content::Rows(group) = &unit.content else {
                    return None;
                };
                let split = group.split.as_ref()?;
                RowsPlace::Split {
                    level: level.of_group(unit, group),
                    first: group.rows.start,
                    split,
                }
            }
            Found::Whole {
                table, rows_top, x, ..
            } => {
                let above = if table == own_table {
                    0.0
                } else {
                    self.blocks.top_within_rows(own_table, table)?
                        + f64::from(self.blocks.above(own_table))
                };
                RowsPlace::Whole {
                    rows_top: rows_top + above,
                    x,
                }
            }
        };
        Some(PlacedRows {
            table: own_table,
            rows: place.place.row..place.end_row(),
            cells: vec![place],
            place: place_of_rows,
        })
    }

    pub(crate) fn line_on_page(&self, node: Id, line: usize) -> Option<LinePlace> {
        let paper = self.sheet.paper()?;
        match self.find(node)? {
            Found::Unit(level, index) => {
                let unit = &level.units[index];
                let leaf = unit.text()?;
                let fragment = leaf.fragment_of(line)?;
                let page = level.page(unit.page_of(fragment));
                let y = if leaf.id == node {
                    fragment.y + level.drop - leaf.lines.top(fragment.first_line)
                } else {
                    fragment.y + level.drop_of_turned(self, node)
                };
                Some(LinePlace {
                    x: left_of(paper, page, fragment.column, fragment.columns),
                    text_top: paper.text_top(page) + f64::from(y),
                    page: Some(page),
                    column: fragment.column,
                })
            }
            Found::Whole {
                table,
                rows_top,
                page,
                column,
                x,
            } => {
                let top = self.blocks.top_within_rows(node, table)?;
                let above = f64::from(self.blocks.above_text(node));
                Some(LinePlace {
                    x,
                    text_top: rows_top + top + above,
                    page: Some(page),
                    column,
                })
            }
        }
    }

    pub(crate) fn hit_on_ready_page(&self, page: u32, x: f32, y: f64) -> Option<Position> {
        let paper = self.sheet.paper()?;
        let x = x - paper.page_left(page);
        let on_page = (y - paper.text_top(page)) as f32;
        let level = self.top_level()?;
        let units = self.blocks.flow()?.units_on(page);
        let mut stretches = self.stretches(&level, units);
        stretches.retain(|stretch| stretch.at.page == page);
        let foot = self.blocks.flow()?.top_of_notes(page);
        let foot = foot.map(|top| top - NOTES_GAP / 2.0);
        if foot.is_some_and(|foot| on_page >= foot || stretches.is_empty()) {
            return self.hit_in_notes(page, x, on_page);
        }
        let row = stretches
            .iter()
            .rfind(|stretch| stretch.at.row_top <= on_page)
            .or(stretches.first())?;
        let (row_top, columns) = (row.at.row_top, row.columns);
        let column = ((x + paper.column_gap / 2.0) / paper.column_stride(columns)).floor();
        let wanted = Spot {
            page,
            row_top,
            column: column.clamp(0.0, f32::from(columns - 1)) as u8,
            y: on_page,
        };
        stretches.retain(|stretch| stretch.at.row_top == row_top);
        self.hit_among(&level, &stretches, wanted, x)
    }

    fn stretches(&self, level: &Level<'_>, units: Range<usize>) -> Vec<Stretch> {
        let mut stretches = Vec::new();
        for index in units {
            let unit = &level.units[index];
            match &unit.content {
                Content::Text(leaf) => {
                    for (number, fragment) in leaf.fragments.iter().enumerate() {
                        stretches.push(Stretch {
                            unit: index,
                            fragment: number,
                            at: Spot {
                                page: level.page(unit.page_of(fragment)),
                                row_top: fragment.row_top,
                                column: fragment.column,
                                y: fragment.y + level.drop,
                            },
                            columns: fragment.columns,
                        });
                    }
                }
                Content::Rows(group) => {
                    stretches.extend(self.stretches_of_rows(level, index, group))
                }
                Content::Start(_) | Content::End(_) => {}
            }
        }
        stretches
    }

    fn stretches_of_rows(&self, level: &Level<'_>, index: usize, group: &RowGroup) -> Vec<Stretch> {
        let unit = &level.units[index];
        let inset = level.of_group(unit, group).inset;
        let [from, to] = [unit.at(), unit.exit()].map(|cursor| level.placed(cursor));
        let frames = level.frames.with_inset(inset);
        let stretch = |area: FlowArea| Stretch {
            unit: index,
            fragment: 0,
            at: Spot::of_area(&area),
            columns: area.columns,
        };
        let areas = areas_between(from, to, &frames).into_iter();
        areas.map(stretch).collect()
    }

    fn hit_among(
        &self,
        level: &Level<'_>,
        stretches: &[Stretch],
        wanted: Spot,
        x: f32,
    ) -> Option<Position> {
        let reached = stretches.iter().rfind(|stretch| stretch.at <= wanted);
        let stretch = reached.or(stretches.first())?;
        let y = if stretch.at.is_in_same_column_as(&wanted) {
            wanted.y
        } else if stretch.at <= wanted {
            f32::INFINITY
        } else {
            f32::NEG_INFINITY
        };
        let unit = &level.units[stretch.unit];
        match &unit.content {
            Content::Text(leaf) => {
                let fragment = &leaf.fragments[stretch.fragment];
                let offset = offset_of(self.sheet.paper()?, fragment.column, fragment.columns);
                if level.keys[stretch.unit].part == Part::Turned {
                    let (_, id) = self.blocks.turned_at(leaf.id, x - offset)?;
                    let top = fragment.y + level.drop_of_turned(self, id);
                    return self.hit_turned(id, x - offset, y - top);
                }
                let shift = fragment.y + level.drop - leaf.lines.top(fragment.first_line);
                let lines = leaf.lines_of(stretch.fragment);
                let is_reached = |line: &usize| shift + leaf.lines.top(*line) <= y;
                let line = lines.clone().rev().find(is_reached).unwrap_or(lines.start);
                self.hit_line_of(leaf.id, line, x - offset)
            }
            Content::Rows(group) => {
                let offset = offset_of(self.sheet.paper()?, stretch.at.column, stretch.columns);
                let spot = Spot { y, ..stretch.at };
                self.hit_in_rows(level, unit, group, spot, x - offset)
            }
            Content::Start(_) | Content::End(_) => None,
        }
    }

    fn hit_in_rows(
        &self,
        level: &Level<'_>,
        unit: &Unit,
        group: &RowGroup,
        spot: Spot,
        x: f32,
    ) -> Option<Position> {
        let outer = level;
        let level = level.of_group(unit, group);
        let grid = self.blocks.grid(group.table)?;
        let Some(split) = &group.split else {
            let top = Spot::of(outer.placed(unit.at())).y;
            let rows = grid.row_edge(group.rows.start)..grid.row_edge(group.rows.end);
            let inside = f64::from(spot.y - top) + rows.start;
            let y = inside.clamp(rows.start, rows.end - f64::from(f32::EPSILON));
            let leaf = self.blocks.leaf_in_rows(group.table, x, y)?;
            let text_top = leaf.top + f64::from(self.blocks.above_text(leaf.id));
            if self.blocks.turned_text(leaf.id).is_some() {
                return self.hit_turned(leaf.id, x, (y - text_top) as f32);
            }
            let lines = self.blocks.lines_of(leaf.id)?;
            let count = self.blocks.line_count(leaf.id);
            let is_reached = |line: &usize| text_top + f64::from(lines.top(*line)) <= y;
            let line = (0..count).rev().find(is_reached).unwrap_or(0);
            return self.hit_line_of(leaf.id, line, x);
        };
        let starts = |row: &PlacedRow| Spot::of(level.placed(row.top)) <= spot;
        let row = split.rows.partition_point(starts).saturating_sub(1);
        let area = self.blocks.area_of(group.table)?;
        let first = group.rows.start;
        let cell = grid.cell_at(first + row, x, area)?;
        let cell = split.cell(cell.place.row.checked_sub(first)?, cell.id)?;
        let inside = level.inside(cell);
        let stretches = self.stretches(&inside, 0..inside.units.len());
        let offset = offset_of(
            self.sheet.paper()?,
            spot.column,
            self.columns_of(group.table),
        );
        self.hit_among(&inside, &stretches, spot, x + offset)
    }

    fn columns_of(&self, table: Id) -> u8 {
        self.blocks.area_of(table).map_or(1, |area| area.columns)
    }

    pub(crate) fn hit_turned(&self, node: Id, x: f32, y: f32) -> Option<Position> {
        let written = self.blocks.written(node)?;
        let length = written.turned()?.length();
        let inside = written.locate(Point {
            x: x - self.blocks.left_of(node),
            y: y.clamp(0.0, length),
        });
        let shown = written.layout().hit_test(inside);
        Some(Position {
            node,
            offset: written.document_offset(shown),
        })
    }

    fn hit_line_of(&self, node: Id, line: usize, x: f32) -> Option<Position> {
        let written = self.blocks.written(node)?;
        let shown = written
            .layout()
            .hit_test_line(line, x - self.text_left(node));
        Some(Position {
            node,
            offset: written.document_offset(shown),
        })
    }
}
