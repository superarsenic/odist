use crate::boxes::{Area, PlacedArea};
use crate::document_layout::DocumentLayout;
use crate::frame::PixelGrid;
use crate::grid::Grid;
use crate::palette::Palette;
use crate::units::layout_units;
use scribe_core::style::{BorderLine, LineStyle};
use scribe_core::{CellPlace, CellSide, ColorChoice, Id, Selection, TableCell, TableLook};
use scribe_scene::{Fill, Frame, Layer, LinePattern, PatternedLine, Point, Rectangle};
use std::collections::HashSet;
use std::ops::Range;

const GUIDE_OPACITY: f32 = 0.5;
const LINES_IN_A_DOUBLE_ONE: f64 = 3.0;
const BORDER_GRIP: f32 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableBorder {
    AfterColumn { table: Id, column: usize },
    BelowRow { table: Id, row: usize },
}

pub(crate) struct ShownTable<'a> {
    pub(crate) id: Id,
    pub(crate) look: TableLook<'a>,
    pub(crate) cells: Vec<TableCell>,
    grid: &'a Grid,
    area: &'a Area,
    rows_top: f64,
}

struct Stretch {
    line: BorderLine,
    range: Range<usize>,
}

impl ShownTable<'_> {
    fn part(&self, rows: Range<usize>, columns: Range<usize>) -> PlacedArea {
        let left = self.grid.column_edge(columns.start, self.area);
        let right = self.grid.column_edge(columns.end, self.area);
        PlacedArea {
            x: left,
            top: self.rows_top + self.grid.row_edge(rows.start),
            width: right - left,
            height: self.grid.height_of(rows) as f32,
        }
    }

    pub(crate) fn area_of(&self, cell: &TableCell) -> PlacedArea {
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
            cell.place.row..cell.end_row()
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
        stretches
    }

    fn lines_around(&self, cell: &TableCell, pixels: &PixelGrid) -> Vec<(BorderLine, Rectangle)> {
        let mut lines = Vec::new();
        for side in CellSide::ALL {
            for stretch in self.stretches(cell, side) {
                let part = if side.is_horizontal() {
                    self.part(cell.place.row..cell.end_row(), stretch.range)
                } else {
                    self.part(stretch.range, cell.place.column..cell.end_column())
                };
                lines.push((stretch.line, line_along(part, side, stretch.line, pixels)));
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
    pub(crate) fn visible_tables(&self) -> Vec<ShownTable<'_>> {
        if self.sheet.paper().is_some() {
            return Vec::new();
        }
        let margin = self.sheet.top_margin();
        let top = self.top - margin;
        let seen = self.blocks.seen_between(top, top + self.view_height);
        seen.tables
            .into_iter()
            .filter_map(|table| {
                let shown = self.shown_table(table.id, margin + table.rows_top)?;
                Some(ShownTable {
                    cells: table.cells,
                    ..shown
                })
            })
            .collect()
    }

    fn shown_table(&self, id: Id, rows_top: f64) -> Option<ShownTable<'_>> {
        let grid = self.blocks.grid(id)?;
        let table = grid.table.as_deref()?;
        Some(ShownTable {
            id,
            look: self
                .document
                .table_look(table, self.settings.styles.tables()),
            cells: Vec::new(),
            grid,
            area: self.blocks.area_of(id)?,
            rows_top,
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
        self.areas_of_cell(cell).unwrap_or_default()
    }

    fn areas_of_cell(&self, cell: Id) -> Option<Vec<Rectangle>> {
        if self.sheet.paper().is_some() {
            return None;
        }
        let place = self.blocks.cell_frame(cell)?.cell;
        let table = self.blocks.parent_of(self.blocks.parent_of(cell)?)?;
        let above = self.blocks.top_of(table)? + f64::from(self.blocks.above(table));
        let shown = self.shown_table(table, self.sheet.top_margin() + above)?;
        Some(vec![shown.area_of(&place).seen_from(self.top)])
    }

    pub fn table_border_at(&self, point: Point) -> Option<TableBorder> {
        let is_near = |one: f32, other: f32| (one - other).abs() <= BORDER_GRIP;
        let mut below = None;
        let mut after = None;
        for shown in self.visible_tables() {
            let table = shown.id;
            for cell in &shown.cells {
                let area = shown.area_of(cell).seen_from(self.top);
                let is_beside = (area.y..=area.bottom()).contains(&point.y);
                if is_beside && is_near(point.x, area.right()) {
                    let column = cell.end_column() - 1;
                    after = Some(TableBorder::AfterColumn { table, column });
                }
                let is_above = (area.x..=area.right()).contains(&point.x);
                if is_above && is_near(point.y, area.bottom()) {
                    let row = cell.end_row() - 1;
                    below = Some(TableBorder::BelowRow { table, row });
                }
            }
        }
        after.or(below)
    }

    pub(crate) fn selected_cell_areas(&self, selection: Selection) -> Option<Vec<PlacedArea>> {
        if self.sheet.paper().is_some() || !self.document.holds_selection(selection) {
            return None;
        }
        let selected = self.document.selected_cells(selection);
        if selected.is_empty() {
            return None;
        }
        let ids: HashSet<Id> = selected.iter().map(|cell| cell.id).collect();
        let mut areas = Vec::new();
        for shown in self.visible_tables() {
            let cells = shown.cells.iter().filter(|cell| ids.contains(&cell.id));
            areas.extend(cells.map(|cell| shown.area_of(cell)));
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
            let depth = self.blocks.depth_of(shown.id);
            for cell in &shown.cells {
                if let Some(shading) = shown.look.shading_of(cell) {
                    let area = shown.area_of(cell).seen_from(self.top);
                    let area = pixels.area(area, self.top);
                    let color = palette.shading(shading);
                    fills.push((depth, Fill { area, color }));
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
        for cell in &shown.cells {
            for (line, area) in shown.lines_around(cell, pixels) {
                draw_border(frame, line, area, palette, shows_guides);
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
