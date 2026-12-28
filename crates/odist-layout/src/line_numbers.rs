use crate::blocks::Blocks;
use crate::document_layout::DocumentLayout;
use crate::frame::{FrameRequest, PixelGrid};
use crate::places::{InColumn, Piece, Shown};
use crate::sheet::{Paper, Sheet};
use crate::stack::Count;
use odist_core::{Id, MAX_TEXT_COLUMNS, Position};
use odist_scene::{Color, Fill, Frame, GlyphRun, Layer, PlacedGlyph, Point, Rectangle};
use odist_text::{LayoutStyle, Paint, Typesetter};
use std::collections::HashMap;

const NUMBER_SIZE: f32 = 13.0;
const LANE_WIDTH: f32 = 48.0;
const GAP_BESIDE_SHEET: f32 = 20.0;
const BAR_WIDTH: f32 = 2.0;
const BAR_PADDING: f32 = 8.0;
const BAR_GAP: f32 = 2.0;
const BAR_OPACITY: f32 = 0.45;
const ROOM_WITHOUT_NUMBERS: f32 = 28.0;
const MARGIN_WITHOUT_PAGES: f32 = 32.0;
const LEFT_LANES_FOR_MOST_COLUMNS: f32 = 2.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LineNumbers {
    pub caret: Position,
    pub counts_from_caret: bool,
    pub paragraph_bars: bool,
    pub color: Color,
    pub current: Color,
    pub zoom: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoomBeside {
    pub left: f32,
    pub right: f32,
}

#[derive(Debug, Default)]
pub(crate) struct Digits(Vec<Digit>);

#[derive(Debug)]
struct Digit {
    run: GlyphRun,
    width: f32,
}

impl Digits {
    pub(crate) fn prepare(&mut self, typesetter: &mut Typesetter) {
        if !self.0.is_empty() {
            return;
        }
        let style = LayoutStyle {
            size: NUMBER_SIZE,
            ..LayoutStyle::default()
        };
        let paint_of = |_| Paint {
            text: Color::BLACK,
            highlight: None,
        };
        self.0.extend((0..=9).filter_map(|digit| {
            let layout = typesetter.lay_out(&digit.to_string(), &style, &[], None);
            let runs = layout.glyph_runs(0, Point::default(), paint_of);
            Some(Digit {
                run: runs.into_iter().next()?,
                width: layout.lines().first()?.width,
            })
        }));
    }

    fn write(&self, number: usize, zoom: f32) -> Option<Digit> {
        let text = number.to_string();
        let digits = text.bytes().map(|digit| usize::from(digit - b'0'));
        let digits: Option<Vec<&Digit>> = digits.map(|digit| self.0.get(digit)).collect();
        let digits = digits?;
        let mut width = 0.0;
        let mut glyphs = Vec::with_capacity(digits.len());
        let mut clusters = Vec::with_capacity(digits.len());
        for (digit, place) in digits.iter().zip(0..) {
            for glyph in digit.run.glyphs.iter() {
                clusters.push(place);
                glyphs.push(PlacedGlyph {
                    x: (width + digit.run.origin.x + glyph.x) / zoom,
                    y: glyph.y / zoom,
                    ..*glyph
                });
            }
            width += digit.width;
        }
        Some(Digit {
            run: GlyphRun {
                size: NUMBER_SIZE / zoom,
                glyphs: glyphs.into(),
                clusters: clusters.into(),
                text: text.into(),
                ..digits.first()?.run.clone()
            },
            width: width / zoom,
        })
    }
}

#[derive(Clone, Copy)]
struct Lane {
    edge: f32,
    is_right: bool,
}

struct Mark<T> {
    drawn: T,
    merged_cell: Option<Id>,
    lane: Lane,
    top: f32,
    bottom: f32,
    is_current: bool,
}

impl<T> Mark<T> {
    fn touches(&self, other: &Self) -> bool {
        self.lane.is_right == other.lane.is_right
            && (self.lane.edge - other.lane.edge).abs() < 0.5
            && self.top < other.bottom
            && other.top < self.bottom
    }
}

struct Marks<T>(Vec<Mark<T>>);

impl<T> Marks<T> {
    fn without_overlaps(self) -> impl Iterator<Item = T> {
        let mut is_hidden = vec![false; self.0.len()];
        for (index, mark) in self.0.iter().enumerate() {
            if mark.merged_cell.is_none() {
                continue;
            }
            for (other_index, other) in self.0.iter().enumerate().skip(index + 1) {
                if other.merged_cell == mark.merged_cell || !mark.touches(other) {
                    continue;
                }
                let hidden = if mark.is_current { other_index } else { index };
                if let Some(is_hidden) = is_hidden.get_mut(hidden) {
                    *is_hidden = true;
                }
            }
        }
        let marks = self.0.into_iter().zip(is_hidden);
        marks.filter_map(|(mark, is_hidden)| (!is_hidden).then_some(mark.drawn))
    }
}

struct Counter<'a> {
    blocks: &'a Blocks,
    last_found: HashMap<Option<Id>, usize>,
}

impl<'a> Counter<'a> {
    fn new(blocks: &'a Blocks) -> Self {
        Self {
            blocks,
            last_found: HashMap::new(),
        }
    }

    fn above(&mut self, paragraph: Id) -> Option<Count> {
        let mut above = Count::default();
        let mut current = Some(paragraph);
        while let Some(id) = current {
            let parent = self.blocks.parent_of(id);
            let stack = self.blocks.stack(parent)?;
            let last = self.last_found.get(&parent).copied();
            let is_next = |last: &usize| stack.children().get(last + 1) == Some(&id);
            let likely = last.filter(is_next).map(|last| last + 1).or(last);
            let likely = self.blocks.row_index(id).or(likely);
            let index = stack.index_of(id, likely.unwrap_or(0))?;
            self.last_found.insert(parent, index);
            above = above + stack.count_above(index);
            current = parent;
        }
        Some(above)
    }
}

struct Shows<'a> {
    numbers: &'a LineNumbers,
    caret_in: Id,
    caret: Option<CaretPlace>,
}

struct CaretPlace {
    paragraph: usize,
    line: usize,
}

struct NumberedPiece {
    id: Id,
    shown: Shown,
    above: Count,
    lane: Lane,
}

impl DocumentLayout {
    pub fn room_beside_sheet(&self, shows_numbers: bool) -> RoomBeside {
        if self.sheet.paper().is_none() {
            let lane = if shows_numbers { LANE_WIDTH } else { 0.0 };
            let side = MARGIN_WITHOUT_PAGES + lane;
            return RoomBeside {
                left: side,
                right: side,
            };
        }
        let usual = self.settings.columns.usual;
        let columns = self.blocks.most_columns().max(usual);
        let lanes = |count: f32| count * LANE_WIDTH + GAP_BESIDE_SHEET;
        let is_facing = self.sheet.paper().is_some_and(Paper::has_facing_pages);
        if is_facing && shows_numbers {
            let side = lanes(f32::from(columns));
            return RoomBeside {
                left: side,
                right: side,
            };
        }
        let left = if columns >= MAX_TEXT_COLUMNS {
            LEFT_LANES_FOR_MOST_COLUMNS
        } else {
            1.0
        };
        RoomBeside {
            left: if shows_numbers {
                lanes(left)
            } else {
                ROOM_WITHOUT_NUMBERS
            },
            right: if shows_numbers && columns > 1 {
                lanes(1.0)
            } else {
                ROOM_WITHOUT_NUMBERS
            },
        }
    }

    pub fn draw_line_numbers(
        &self,
        frame: &mut Frame,
        request: &FrameRequest<'_>,
        numbers: &LineNumbers,
    ) {
        let grid = self.pixel_grid(request);
        let mut counter = Counter::new(&self.blocks);
        let caret_in = self.blocks.numbered(numbers.caret.node);
        let shows = Shows {
            numbers,
            caret_in,
            caret: self.place_of_caret(numbers.caret, caret_in, &mut counter),
        };
        let mut bars = Marks(Vec::new());
        let mut written = Marks(Vec::new());
        for piece in self.things_in_view().own.pieces {
            if self.blocks.numbered(piece.id) != piece.id {
                continue;
            }
            if numbers.paragraph_bars {
                bars.0.extend(self.bar_of(&grid, &shows, &piece));
            }
            let shown = self.shown(std::slice::from_ref(&piece)).pop();
            let Some((shown, above)) = shown.zip(counter.above(piece.id)) else {
                continue;
            };
            let numbered = NumberedPiece {
                id: piece.id,
                shown,
                above,
                lane: self.lane_of(piece.column, numbers.zoom),
            };
            self.write_numbers(&mut written, &grid, &shows, &numbered);
        }
        let fills = &mut frame.layer_mut(Layer::ParagraphBars).fills;
        fills.extend(bars.without_overlaps());
        let glyphs = &mut frame.layer_mut(Layer::LineNumbers).glyphs;
        glyphs.extend(written.without_overlaps());
    }

    fn place_of_caret(
        &self,
        caret: Position,
        numbered: Id,
        counter: &mut Counter<'_>,
    ) -> Option<CaretPlace> {
        let above = counter.above(numbered)?;
        let is_in_line = numbered == caret.node && self.blocks.turned_cell_of(numbered).is_none();
        let line = if is_in_line {
            self.line_of_caret(caret).unwrap_or(0)
        } else {
            0
        };
        Some(CaretPlace {
            paragraph: above.paragraphs,
            line: above.lines + line,
        })
    }

    fn lane_of(&self, column: InColumn, zoom: f32) -> Lane {
        let gap = GAP_BESIDE_SHEET / zoom;
        let Sheet::Pages(paper) = &self.sheet else {
            return Lane {
                edge: -gap,
                is_right: false,
            };
        };
        if paper.has_facing_pages() {
            let is_right = paper.is_on_the_right(column.page);
            let from_edge = if is_right {
                column.columns.saturating_sub(column.index + 1)
            } else {
                column.index
            };
            let away = gap + f32::from(from_edge) * LANE_WIDTH / zoom;
            let edge = if is_right {
                paper.row_width() - paper.margin_left + away
            } else {
                -paper.margin_left - away
            };
            return Lane { edge, is_right };
        }
        if column.is_last_of_several() {
            return Lane {
                edge: paper.width - paper.margin_left + gap,
                is_right: true,
            };
        }
        Lane {
            edge: -paper.margin_left - gap - f32::from(column.index) * LANE_WIDTH / zoom,
            is_right: false,
        }
    }

    fn write_numbers(
        &self,
        marks: &mut Marks<GlyphRun>,
        grid: &PixelGrid,
        shows: &Shows<'_>,
        piece: &NumberedPiece,
    ) {
        let merged_cell = self.blocks.merged_cell_of(piece.id);
        let written = &piece.shown.written;
        let lines = if written.turned().is_some() {
            0..1
        } else {
            piece.shown.lines.clone()
        };
        for line in lines {
            let from_caret = shows
                .caret
                .as_ref()
                .filter(|_| shows.numbers.counts_from_caret)
                .map(|caret| (caret, (piece.above.lines + line).abs_diff(caret.line)));
            let (number, is_current) = match from_caret {
                Some((caret, 0)) => (caret.paragraph + 1, true),
                Some((_, distance)) => (distance, false),
                None if line == 0 => (piece.above.paragraphs + 1, piece.id == shows.caret_in),
                None => continue,
            };
            let zoom = shows.numbers.zoom;
            let Some(mut number) = self.marginalia.digits.write(number, zoom) else {
                continue;
            };
            let beside = if shows.numbers.paragraph_bars {
                (BAR_WIDTH + BAR_PADDING) / zoom
            } else {
                0.0
            };
            let left = if piece.lane.is_right {
                piece.lane.edge + beside
            } else {
                piece.lane.edge - beside - number.width
            };
            let baseline = f64::from(written.layout().lines()[line].baseline);
            number.run.origin = Point {
                x: grid.x(left),
                y: grid.baseline(piece.shown.text_top + baseline),
            };
            number.run.color = shows.color(is_current);
            marks.0.push(Mark {
                merged_cell,
                lane: piece.lane,
                top: number.run.origin.y - number.run.size,
                bottom: number.run.origin.y,
                is_current,
                drawn: number.run,
            });
        }
    }

    fn bar_of(&self, grid: &PixelGrid, shows: &Shows<'_>, piece: &Piece) -> Option<Mark<Fill>> {
        let written = self.blocks.written(piece.id)?;
        let layout = written.layout();
        let lines = if written.turned().is_some() {
            0..1
        } else {
            piece.lines.clone()
        };
        let lines = layout.lines().get(lines).unwrap_or_default();
        let (first, last) = (lines.first()?, lines.last()?);
        let width = layout.max_width().unwrap_or(first.width);
        let height = last.bottom() - first.top;
        let area = written.place(Rectangle::new(0.0, first.top, width, height));
        let zoom = shows.numbers.zoom;
        let lane = self.lane_of(piece.column, zoom);
        let gap = BAR_GAP / zoom;
        let bar = Rectangle {
            x: if lane.is_right {
                lane.edge
            } else {
                lane.edge - BAR_WIDTH / zoom
            },
            y: area.y + gap,
            width: BAR_WIDTH / zoom,
            height: area.height - 2.0 * gap,
        };
        let area = grid.area(bar, piece.text_top);
        if area.height <= 0.0 || !grid.shows(area) {
            return None;
        }
        let is_current = piece.id == shows.caret_in;
        let color = if is_current {
            shows.numbers.current
        } else {
            shows.numbers.color.with_alpha(BAR_OPACITY)
        };
        Some(Mark {
            drawn: Fill { area, color },
            merged_cell: self.blocks.merged_cell_of(piece.id),
            lane,
            top: area.y,
            bottom: area.bottom(),
            is_current,
        })
    }
}

impl Shows<'_> {
    fn color(&self, is_current: bool) -> Color {
        if is_current {
            self.numbers.current
        } else {
            self.numbers.color
        }
    }
}

impl Blocks {
    fn merged_cell_of(&self, paragraph: Id) -> Option<Id> {
        self.ancestors(paragraph).find(|id| {
            let frame = self.cell_frame(*id);
            frame.is_some_and(|frame| frame.cell.row_span > 1)
        })
    }

    fn numbered(&self, paragraph: Id) -> Id {
        let turned = self.turned_cell_of(paragraph);
        let first = turned.and_then(|cell| self.first_leaf(cell));
        let mut numbered = first.unwrap_or(paragraph);
        for id in self.ancestors(paragraph) {
            if self.cell_frame(id).is_none() {
                continue;
            }
            let row = self.parent_of(id);
            let first = self.stack(row).and_then(|row| row.children().first());
            if first != Some(&id) {
                numbered = row.and_then(|row| self.first_leaf(row)).unwrap_or(numbered);
            }
        }
        numbered
    }
}
