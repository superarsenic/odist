use crate::boxes::{Area, PlacedArea};
use crate::document_layout::DocumentLayout;
use crate::frame::PixelGrid;
use crate::grid::Grid;
use crate::paged::{Level, areas_on_paper};
use crate::palette::Palette;
use crate::places::Things;
use crate::row_group::Split;
use crate::sheet::Paper;
use crate::units::layout_units;
use scribe_core::style::{BorderLine, LineStyle};
use scribe_core::{
    CellArea, CellPlace, CellSide, ColorChoice, Id, Position, Selection, TableCell, TableLook,
};
use scribe_scene::{Fill, Frame, Layer, LinePattern, PatternedLine, Point, Rectangle};
use std::ops::Range;

const GUIDE_OPACITY: f32 = 0.5;
const LINES_IN_A_DOUBLE_ONE: f64 = 3.0;
const BORDER_GRIP: f32 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableBorder {
    AfterColumn { table: Id, column: usize },
    BelowRow { table: Id, row: usize },
}

pub(crate) enum RowsPlace<'a> {
    Whole {
        rows_top: f64,
        x: f32,
    },
    Split {
        level: Level<'a>,
        first: usize,
        split: &'a Split,
    },
}

pub(crate) struct PlacedRows<'a> {
    pub(crate) table: Id,
    pub(crate) cells: Vec<TableCell>,
    pub(crate) rows: Range<usize>,
    pub(crate) place: RowsPlace<'a>,
}

pub(crate) struct ShownTable<'a> {
    look: TableLook<'a>,
    grid: &'a Grid,
    area: &'a Area,
    paper: Option<&'a Paper>,
    rows: &'a PlacedRows<'a>,
}

struct Stretch {
    line: BorderLine,
    range: Range<usize>,
}

impl ShownTable<'_> {
    fn part(&self, rows: Range<usize>, columns: Range<usize>) -> Vec<PlacedArea> {
        let left = self.grid.column_edge(columns.start, self.area);
        let width = self.grid.column_edge(columns.end, self.area) - left;
        match &self.rows.place {
            RowsPlace::Whole { rows_top, x } => vec![PlacedArea {
                x: x + left,
                top: rows_top + self.grid.row_edge(rows.start),
                width,
                height: self.grid.height_of(rows) as f32,
            }],
            RowsPlace::Split {
                level,
                first,
                split,
            } => {
                let row_at = |row: usize| split.rows.get(row.checked_sub(*first)?);
                let ends = row_at(rows.start).zip(row_at(rows.end - 1));
                let areas = self.paper.zip(ends).map(|(paper, (start, end))| {
                    let ends = (level.placed(start.top), level.placed(end.bottom));
                    areas_on_paper((paper, level.frames), ends, split.inset(), (left, width))
                });
                areas.unwrap_or_default()
            }
        }
    }

    fn areas_of(&self, cell: &TableCell) -> Vec<PlacedArea> {
        self.part(
            cell.place.row..cell.end_row(),
            cell.place.column..cell.end_column(),
        )
    }

    fn stretches(&self, cell: &TableCell, side: CellSide) -> Vec<Stretch> {
        let (row, column) = match side {
            CellSide::Top | CellSide::Left => (cell.place.row, cell.place.column),
            CellSide::Bottom | CellSide::Right => (cell.end_row() - 1, cell.end_column() - 1),
        };
        let along = if side.is_horizontal() {
            cell.place.column..cell.end_column()
        } else {
            let rows = &self.rows.rows;
            let first = cell.place.row.max(rows.start.saturating_sub(1));
            first..cell.end_row().min(rows.end + 1)
        };
        let mut stretches: Vec<Stretch> = Vec::new();
        for index in along {
            let place = if side.is_horizontal() {
                CellPlace { row, column: index }
            } else {
                CellPlace { row: index, column }
            };
            let line = self.look.border_at(place, side);
            match stretches.last_mut() {
                Some(stretch) if stretch.line == line => stretch.range.end = index + 1,
                _ => stretches.push(Stretch {
                    line,
                    range: index..index + 1,
                }),
            }
        }
        if !side.is_horizontal()
            && let Some(stretch) = stretches.first_mut()
            && matches!(
                stretch.line.style,
                LineStyle::None | LineStyle::Dashed | LineStyle::Dotted
            )
        {
            let is_continued = |row: usize| {
                let place = CellPlace { row, column };
                self.look.border_at(place, side) == stretch.line
            };
            let above = (cell.place.row..stretch.range.start).rev();
            stretch.range.start -= above.take_while(|&row| is_continued(row)).count();
        }
        stretches
    }

    fn lines_around(&self, cell: &TableCell, pixels: &PixelGrid) -> Vec<(BorderLine, Rectangle)> {
        let mut lines = Vec::new();
        for side in CellSide::ALL {
            for stretch in self.stretches(cell, side) {
                let parts = if side.is_horizontal() {
                    self.part(cell.place.row..cell.end_row(), stretch.range)
                } else {
                    self.part(stretch.range, cell.place.column..cell.end_column())
                };
                lines.extend(parts.into_iter().map(|part| {
                    let area = line_along(part, side, stretch.line, pixels);
                    (stretch.line, area)
                }));
            }
        }
        lines
    }
}

fn line_along(area: PlacedArea, side: CellSide, line: BorderLine, pixels: &PixelGrid) -> Rectangle {
    let single = pixels.whole(layout_units(line.width)).max(1.0);
    let thickness = if line.style == LineStyle::Double {
        single * LINES_IN_A_DOUBLE_ONE
    } else {
        single
    };
    let before = ((thickness - 1.0) / 2.0).floor();
    let [left, right] = [area.x, area.x + area.width].map(|x| pixels.column(x));
    let [top, bottom] = [area.top, area.top + f64::from(area.height)].map(|y| pixels.y(y));
    let (x, y) = match side {
        CellSide::Top | CellSide::Left => (left, top),
        CellSide::Right => (right, top),
        CellSide::Bottom => (left, bottom),
    };
    let (width, height) = if side.is_horizontal() {
        (right - left + thickness, thickness)
    } else {
        (thickness, bottom - top + thickness)
    };
    pixels.placed(x - before, y - before, width, height)
}

impl DocumentLayout {
    pub(crate) fn shown_table<'a>(&'a self, rows: &'a PlacedRows<'a>) -> Option<ShownTable<'a>> {
        let grid = self.blocks.grid(rows.table)?;
        let table = grid.table.as_deref()?;
        Some(ShownTable {
            look: self
                .document
                .table_look(table, self.settings.styles.tables()),
            grid,
            area: self.blocks.area_of(rows.table)?,
            paper: self.sheet.paper(),
            rows,
        })
    }

    pub(crate) fn shading_of(&self, cell: Id) -> Option<ColorChoice> {
        let place = self.blocks.cell_frame(cell)?.cell;
        let table = self.blocks.parent_of(self.blocks.parent_of(cell)?)?;
        let table = self.blocks.grid(table)?.table.as_deref()?;
        let look = self
            .document
            .table_look(table, self.settings.styles.tables());
        look.shading_of(&place)
    }

    pub fn cell_areas(&self, cell: Id) -> Vec<Rectangle> {
        let rows = self.rows_around(cell);
        let shown = rows.as_ref().and_then(|rows| self.shown_table(rows));
        let areas = shown.map_or_else(Vec::new, |shown| {
            let cells = shown.rows.cells.iter();
            cells.flat_map(|cell| shown.areas_of(cell)).collect()
        });
        areas.iter().map(|area| area.seen_from(self.top)).collect()
    }

    fn rows_around(&self, cell: Id) -> Option<PlacedRows<'_>> {
        if self.sheet.paper().is_some() {
            return self.rows_holding(cell);
        }
        let place = self.blocks.cell_frame(cell)?.cell;
        let table = self.blocks.parent_of(self.blocks.parent_of(cell)?)?;
        let above = self.blocks.top_of(table)? + f64::from(self.blocks.above(table));
        Some(PlacedRows {
            table,
            rows: place.place.row..place.end_row(),
            cells: vec![place],
            place: RowsPlace::Whole {
                rows_top: self.sheet.top_margin() + above,
                x: 0.0,
            },
        })
    }

    pub fn table_border_at(&self, point: Point) -> Option<TableBorder> {
        let is_near = |one: f32, other: f32| (one - other).abs() <= BORDER_GRIP;
        let mut below = None;
        let mut after = None;
        let things = self.things_in_view().own;
        for shown in things
            .tables
            .iter()
            .filter_map(|rows| self.shown_table(rows))
        {
            let table = shown.rows.table;
            for cell in &shown.rows.cells {
                let areas = shown.areas_of(cell);
                for (index, area) in areas.iter().enumerate() {
                    let area = area.seen_from(self.top);
                    let is_beside = (area.y..=area.bottom()).contains(&point.y);
                    if is_beside && is_near(point.x, area.right()) {
                        let column = cell.end_column() - 1;
                        after = Some(TableBorder::AfterColumn { table, column });
                    }
                    let is_above = (area.x..=area.right()).contains(&point.x);
                    let is_last = index + 1 == areas.len();
                    if is_last && is_above && is_near(point.y, area.bottom()) {
                        let row = cell.end_row() - 1;
                        below = Some(TableBorder::BelowRow { table, row });
                    }
                }
            }
        }
        after.or(below)
    }

    fn selected_table_area(&self, selection: Selection) -> Option<(Id, CellArea)> {
        if selection.anchor.node == selection.caret.node {
            return None;
        }
        let table = self.document.table_around(selection)?;
        let cell_of = |position: Position| {
            let cell = self.document.cell_holding(&table, position.node);
            cell.map(|cell| cell.id)
        };
        if cell_of(selection.anchor)? == cell_of(selection.caret)? {
            return None;
        }
        Some((table.id(), self.document.selected_area(&table, selection)))
    }

    pub(crate) fn selected_cell_areas(
        &self,
        things: &Things<'_>,
        selection: Selection,
    ) -> Option<Vec<PlacedArea>> {
        if !self.document.holds_selection(selection) {
            return None;
        }
        let (table, area) = self.selected_table_area(selection)?;
        let is_selected = |cell: &&TableCell| {
            (area.top..=area.bottom).contains(&cell.place.row)
                && (area.left..=area.right).contains(&cell.place.column)
        };
        let mut areas = Vec::new();
        for shown in things
            .tables
            .iter()
            .filter(|rows| rows.table == table)
            .filter_map(|rows| self.shown_table(rows))
        {
            let chosen = shown.rows.cells.iter().filter(is_selected);
            areas.extend(chosen.flat_map(|cell| shown.areas_of(cell)));
        }
        Some(areas)
    }

    pub(crate) fn cell_fills(
        &self,
        tables: &[ShownTable<'_>],
        pixels: &PixelGrid,
        palette: &Palette,
    ) -> Vec<(u32, Fill)> {
        let mut fills = Vec::new();
        for shown in tables {
            let depth = self.blocks.depth_of(shown.rows.table);
            for cell in &shown.rows.cells {
                if let Some(shading) = shown.look.shading_of(cell) {
                    let color = palette.shading(shading);
                    let areas = shown.areas_of(cell).into_iter();
                    let areas = areas.map(|area| pixels.area(area.seen_from(self.top), self.top));
                    let visible = areas.filter(|area| pixels.shows(*area));
                    fills.extend(visible.map(|area| (depth, Fill { area, color })));
                }
            }
        }
        fills
    }
}

pub(crate) fn draw_borders(
    frame: &mut Frame,
    tables: &[ShownTable<'_>],
    pixels: &PixelGrid,
    palette: &Palette,
    shows_guides: bool,
) {
    for shown in tables {
        for cell in &shown.rows.cells {
            for (line, area) in shown.lines_around(cell, pixels) {
                if pixels.shows(area) {
                    draw_border(frame, line, area, palette, shows_guides);
                }
            }
        }
    }
}

fn draw_border(
    frame: &mut Frame,
    line: BorderLine,
    area: Rectangle,
    palette: &Palette,
    shows_guides: bool,
) {
    let color = palette.border(line.color);
    let pattern = match line.style {
        LineStyle::None => {
            if shows_guides {
                let guides = &mut frame.layer_mut(Layer::HiddenBorders).lines;
                guides.push(PatternedLine {
                    area,
                    color: palette.border(None).with_alpha(GUIDE_OPACITY),
                    pattern: LinePattern::Dotted,
                });
            }
            return;
        }
        LineStyle::Solid => {
            let fills = &mut frame.layer_mut(Layer::Borders).fills;
            fills.push(Fill { area, color });
            return;
        }
        LineStyle::Dashed => LinePattern::Dashed,
        LineStyle::Dotted => LinePattern::Dotted,
        LineStyle::Double => LinePattern::Double,
    };
    let lines = &mut frame.layer_mut(Layer::Borders).lines;
    lines.push(PatternedLine {
        area,
        color,
        pattern,
    });
}
