use crate::boxes::PlacedArea;
use crate::frame::PixelGrid;
use crate::palette::Palette;
use crate::tables::{ShownTable, Stretch};
use crate::units::layout_units;
use scribe_core::style::{BorderLine, LineStyle};
use scribe_core::{CellPlace, CellSide, Id, TableCell};
use scribe_scene::{Fill, Frame, Layer, LinePattern, PatternedLine, Rectangle};
use std::collections::BTreeSet;

const GUIDE_OPACITY: f32 = 0.5;
const LINES_IN_A_DOUBLE_ONE: f64 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Band {
    line: BorderLine,
    from: f64,
    to: f64,
    single: f64,
}

impl Band {
    fn along(line: BorderLine, edge: f64, pixels: &PixelGrid) -> Self {
        let single = pixels.whole(layout_units(line.width)).max(1.0);
        let thickness = if is_double(line) {
            single * LINES_IN_A_DOUBLE_ONE
        } else {
            single
        };
        let from = edge - ((thickness - 1.0) / 2.0).floor();
        Self {
            line,
            from,
            to: from + thickness,
            single,
        }
    }

    fn is_double(&self) -> bool {
        is_double(self.line)
    }

    fn thickness(&self) -> f64 {
        self.to - self.from
    }

    fn cross(self, start: f64, end: f64, is_horizontal: bool, pixels: &PixelGrid) -> Rectangle {
        let (length, thickness) = (end - start, self.thickness());
        if is_horizontal {
            pixels.placed(start, self.from, length, thickness)
        } else {
            pixels.placed(self.from, start, thickness, length)
        }
    }
}

fn is_double(line: BorderLine) -> bool {
    line.style == LineStyle::Double && line.is_drawn()
}

#[derive(Clone, Copy, Debug, Default)]
struct Joint {
    earlier: Option<Band>,
    later: Option<Band>,
    beyond: Option<BorderLine>,
}

impl Joint {
    fn crossing(&self) -> impl Iterator<Item = Band> {
        [self.earlier, self.later].into_iter().flatten()
    }

    fn doubles(&self) -> impl Iterator<Item = Band> {
        self.crossing().filter(Band::is_double)
    }

    fn stops_single_lines(&self) -> bool {
        let goes_on = self.beyond.is_some_and(|line| !is_double(line));
        match self.doubles().count() {
            0 => false,
            1 => !goes_on,
            _ => true,
        }
    }

    fn outside(&self, usual: Band) -> (f64, f64) {
        let crossing = || self.crossing();
        let from = crossing().map(|band| band.from).reduce(f64::min);
        let to = crossing().map(|band| band.to).reduce(f64::max);
        (from.unwrap_or(usual.from), to.unwrap_or(usual.to))
    }

    fn start_of_single(&self, usual: Band) -> f64 {
        let ends = self.doubles().map(|band| band.to);
        let ends = ends.filter(|_| self.stops_single_lines());
        ends.reduce(f64::max).unwrap_or(usual.from)
    }

    fn end_of_single(&self, usual: Band) -> f64 {
        let starts = self.doubles().map(|band| band.from);
        let starts = starts.filter(|_| self.stops_single_lines());
        starts.reduce(f64::min).unwrap_or(usual.to)
    }

    fn start_of_rail(&self, facing: Option<Band>, usual: Band) -> f64 {
        let facing = facing.filter(Band::is_double);
        facing.map_or(self.outside(usual).0, |band| band.to - band.single)
    }

    fn end_of_rail(&self, facing: Option<Band>, usual: Band) -> f64 {
        let facing = facing.filter(Band::is_double);
        facing.map_or(self.outside(usual).1, |band| band.from + band.single)
    }
}

#[derive(Default)]
struct RowEdges {
    tops: BTreeSet<(Id, i64, i64)>,
    bottoms: BTreeSet<(Id, i64, i64)>,
}

impl RowEdges {
    fn of(tables: &[ShownTable<'_>], pixels: &PixelGrid) -> Self {
        let mut edges = Self::default();
        for shown in tables {
            for cell in &shown.rows.cells {
                for area in shown.areas_of(cell) {
                    let left = shown.left_of_table(&area, cell.place.column);
                    let place = |y| (shown.rows.table, whole_x(left, pixels), whole_y(y, pixels));
                    edges.tops.insert(place(area.top));
                    let bottom = area.top + f64::from(area.height);
                    edges.bottoms.insert(place(bottom));
                }
            }
        }
        edges
    }
}

fn whole_x(x: f32, pixels: &PixelGrid) -> i64 {
    pixels.column(x) as i64
}

fn whole_y(y: f64, pixels: &PixelGrid) -> i64 {
    pixels.y(y) as i64
}

fn has_near(edges: &BTreeSet<(Id, i64, i64)>, (table, x, y): (Id, i64, i64)) -> bool {
    (x - 1..=x + 1).any(|x| {
        let mut near = edges.range((table, x, y - 1)..=(table, x, y + 1));
        near.next().is_some()
    })
}

struct Corner {
    row: usize,
    column: usize,
    x: f32,
    y: f64,
    left_of_table: f32,
}

struct Outline<'a> {
    shown: &'a ShownTable<'a>,
    edges: &'a RowEdges,
    pixels: &'a PixelGrid,
}

impl Outline<'_> {
    fn joint(&self, is_horizontal: bool, is_start: bool, corner: &Corner) -> Joint {
        let Corner { row, column, .. } = *corner;
        let key = (
            self.shown.rows.table,
            whole_x(corner.left_of_table, self.pixels),
            whole_y(corner.y, self.pixels),
        );
        let is_joined = !self.shown.is_on_paper();
        let above = row.checked_sub(1);
        let above = above.filter(|_| is_joined || has_near(&self.edges.bottoms, key));
        let above = above.and_then(|above| self.shown.line_beside(above, column));
        let below = is_joined || has_near(&self.edges.tops, key);
        let below = below.then(|| self.shown.line_beside(row, column)).flatten();
        let left = column.checked_sub(1);
        let left = left.and_then(|left| self.shown.line_above(row, left));
        let right = self.shown.line_above(row, column);
        let ([earlier, later], along, edge) = if is_horizontal {
            ([above, below], [left, right], self.pixels.column(corner.x))
        } else {
            ([left, right], [above, below], self.pixels.y(corner.y))
        };
        let band = |line| Band::along(line, edge, self.pixels);
        Joint {
            earlier: earlier.map(band),
            later: later.map(band),
            beyond: along[usize::from(!is_start)],
        }
    }

    fn joints(
        &self,
        (cell, side): (&TableCell, CellSide),
        piece: &Stretch,
        part: &PlacedArea,
    ) -> [Joint; 2] {
        let is_horizontal = side.is_horizontal();
        let first_column = if is_horizontal {
            piece.range.start
        } else {
            cell.place.column
        };
        let left_of_table = self.shown.left_of_table(part, first_column);
        let xs = [part.x, part.x + part.width];
        let ys = [part.top, part.top + f64::from(part.height)];
        [(piece.range.start, 0), (piece.range.end, 1)].map(|(along, end)| {
            let is_far = usize::from(matches!(side, CellSide::Bottom | CellSide::Right));
            let across = edge_of(cell, side);
            let (row, column, x, y) = if is_horizontal {
                (across, along, xs[end], ys[is_far])
            } else {
                (along, across, xs[is_far], ys[end])
            };
            let corner = Corner {
                row,
                column,
                x,
                y,
                left_of_table,
            };
            self.joint(is_horizontal, end == 0, &corner)
        })
    }
}

fn edge_of(cell: &TableCell, side: CellSide) -> usize {
    match side {
        CellSide::Top => cell.place.row,
        CellSide::Bottom => cell.end_row(),
        CellSide::Left => cell.place.column,
        CellSide::Right => cell.end_column(),
    }
}

struct Drawn {
    line: BorderLine,
    area: Rectangle,
}

fn lines_along(
    (part, side): (&PlacedArea, CellSide),
    line: BorderLine,
    [start, end]: [Joint; 2],
    pixels: &PixelGrid,
) -> Vec<Drawn> {
    let [left, right] = [part.x, part.x + part.width].map(|x| pixels.column(x));
    let [top, bottom] = [part.top, part.top + f64::from(part.height)].map(|y| pixels.y(y));
    let is_horizontal = side.is_horizontal();
    let (edge, ends) = match side {
        CellSide::Top => (top, [left, right]),
        CellSide::Bottom => (bottom, [left, right]),
        CellSide::Left => (left, [top, bottom]),
        CellSide::Right => (right, [top, bottom]),
    };
    let band = Band::along(line, edge, pixels);
    let [first, last] = ends.map(|end| Band::along(line, end, pixels));
    if !band.is_double() {
        let (from, to) = (start.start_of_single(first), end.end_of_single(last));
        let area = band.cross(from, to, is_horizontal, pixels);
        return vec![Drawn { line, area }];
    }
    let rail = |from: f64, facing: fn(&Joint) -> Option<Band>| {
        let rail = Band {
            from,
            to: from + band.single,
            ..band
        };
        let start = start.start_of_rail(facing(&start), first);
        let end = end.end_of_rail(facing(&end), last);
        let line = BorderLine {
            style: LineStyle::Solid,
            ..line
        };
        let area = rail.cross(start, end, is_horizontal, pixels);
        Drawn { line, area }
    };
    vec![
        rail(band.from, |joint| joint.earlier),
        rail(band.to - band.single, |joint| joint.later),
    ]
}

pub(crate) fn draw_borders(
    frame: &mut Frame,
    tables: &[ShownTable<'_>],
    pixels: &PixelGrid,
    palette: &Palette,
    shows_guides: bool,
) {
    let lines: Vec<_> = tables.iter().map(ShownTable::lines).collect();
    let mut all = lines.iter().flatten();
    let has_doubles = all.any(|(_, _, stretch)| is_double(stretch.line));
    let edges = has_doubles.then(|| RowEdges::of(tables, pixels));
    for (shown, lines) in tables.iter().zip(lines) {
        let outline = edges.as_ref().map(|edges| Outline {
            shown,
            edges,
            pixels,
        });
        for (cell, side, piece) in lines {
            for part in shown.parts_of(cell, side, &piece) {
                let joints = outline.as_ref().map_or_else(Default::default, |outline| {
                    outline.joints((cell, side), &piece, &part)
                });
                let drawn = lines_along((&part, side), piece.line, joints, pixels);
                for drawn in drawn.iter().filter(|drawn| pixels.shows(drawn.area)) {
                    draw_border(frame, drawn, palette, shows_guides);
                }
            }
        }
    }
}

impl ShownTable<'_> {
    fn lines(&self) -> Vec<(&TableCell, CellSide, Stretch)> {
        let mut lines = Vec::new();
        for cell in &self.rows.cells {
            for side in CellSide::ALL {
                for stretch in self.stretches(cell, side) {
                    let pieces = self.split_at_doubles(edge_of(cell, side), side, &stretch);
                    lines.extend(pieces.into_iter().map(|piece| (cell, side, piece)));
                }
            }
        }
        lines
    }

    fn split_at_doubles(&self, across: usize, side: CellSide, stretch: &Stretch) -> Vec<Stretch> {
        let before = across.checked_sub(1);
        let is_crossed = |along: &usize| {
            let line = |across: usize| {
                if side.is_horizontal() {
                    self.line_beside(across, *along)
                } else {
                    self.line_above(*along, across)
                }
            };
            let lines = [before.and_then(line), line(across)];
            lines.into_iter().flatten().any(is_double)
        };
        let between = stretch.range.start + 1..stretch.range.end;
        let mut start = stretch.range.start;
        let ends = between.filter(is_crossed).chain([stretch.range.end]);
        ends.map(|end| {
            let range = start..end;
            start = end;
            Stretch {
                line: stretch.line,
                range,
            }
        })
        .collect()
    }

    fn line_beside(&self, row: usize, column: usize) -> Option<BorderLine> {
        let before = column.checked_sub(1);
        self.line_between(
            before.map(|column| CellPlace { row, column }),
            CellPlace { row, column },
            [CellSide::Right, CellSide::Left],
        )
    }

    fn line_above(&self, row: usize, column: usize) -> Option<BorderLine> {
        let before = row.checked_sub(1);
        self.line_between(
            before.map(|row| CellPlace { row, column }),
            CellPlace { row, column },
            [CellSide::Bottom, CellSide::Top],
        )
    }
}

fn draw_border(frame: &mut Frame, drawn: &Drawn, palette: &Palette, shows_guides: bool) {
    let Drawn { line, area } = *drawn;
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
        LineStyle::Solid | LineStyle::Double => {
            let fills = &mut frame.layer_mut(Layer::Borders).fills;
            fills.push(Fill { area, color });
            return;
        }
        LineStyle::Dashed => LinePattern::Dashed,
        LineStyle::Dotted => LinePattern::Dotted,
    };
    let lines = &mut frame.layer_mut(Layer::Borders).lines;
    lines.push(PatternedLine {
        area,
        color,
        pattern,
    });
}
