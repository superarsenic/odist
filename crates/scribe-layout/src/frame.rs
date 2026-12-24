use crate::document_layout::DocumentLayout;
use crate::palette::Palette;
use crate::view::CARET_WIDTH;
use crate::written::{PaintChoice, WrittenParagraph};
use scribe_core::{CharOffset, Id, Position, Selection};
use scribe_scene::{Color, Fill, Frame, Layer, Point, Rectangle};
use std::cmp::Ordering;
use std::ops::Range;
use std::sync::Arc;

const BLOCK_CARET_OPACITY: f32 = 0.45;
const EMPTY_BLOCK_CARET: f32 = 0.5;
const COMPOSITION_LINE_OFFSET: f32 = 2.0;
const COMPOSITION_LINE_THICKNESS: f32 = 1.5;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CaretShape {
    #[default]
    Bar,
    Block,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Caret {
    pub position: Position,
    pub shape: CaretShape,
}

pub type MatchesIn<'a> = &'a dyn Fn(Id) -> Vec<Range<CharOffset>>;

#[derive(Clone, Copy, Default)]
pub struct Overlays<'a> {
    pub selection: Option<Selection>,
    pub caret: Option<Caret>,
    pub matches: Option<MatchesIn<'a>>,
}

#[derive(Clone, Copy)]
pub struct FrameRequest<'a> {
    pub origin: Point,
    pub scale: f32,
    pub palette: &'a Palette,
    pub overlays: Overlays<'a>,
}

pub(crate) struct Shown {
    node: Id,
    written: Arc<WrittenParagraph>,
    pub(crate) text_top: f64,
    lines: Range<usize>,
}

impl Shown {
    pub(crate) fn rectangles(&self, range: Range<CharOffset>, continues: bool) -> Vec<Rectangle> {
        let shown = self.written.shown_offset(range.start)..self.written.shown_offset(range.end);
        self.lines
            .clone()
            .flat_map(|line| {
                self.written
                    .layout()
                    .selection_on_line(line, shown.clone(), continues)
            })
            .map(|area| Rectangle {
                x: area.x + self.written.left(),
                ..area
            })
            .collect()
    }
}

struct PixelGrid {
    scale: f64,
    left: f64,
    top: f64,
    view_top: f64,
}

impl PixelGrid {
    fn y(&self, y: f64) -> f64 {
        (y * self.scale).round() - self.view_top + self.top
    }

    fn baseline(&self, y: f64) -> f32 {
        (self.y(y) / self.scale) as f32
    }

    fn x(&self, x: f32) -> f32 {
        (self.left / self.scale) as f32 + x
    }

    fn area(&self, area: Rectangle, text_top: f64) -> Rectangle {
        let snapped = |x: f32| self.left + (f64::from(x) * self.scale).round();
        let (left, right) = (snapped(area.x), snapped(area.right()));
        let top = self.y(text_top + f64::from(area.y));
        let bottom = self.y(text_top + f64::from(area.bottom()));
        self.placed(left, top, right - left, bottom - top)
    }

    fn line(&self, area: Rectangle, text_top: f64) -> Rectangle {
        let thickness = (f64::from(area.height) * self.scale).round().max(1.0);
        let left = self.left + f64::from(area.x) * self.scale;
        let top = self.y(text_top + f64::from(area.y));
        self.placed(left, top, f64::from(area.width) * self.scale, thickness)
    }

    fn half_in_whole_pixels(&self, width: f32) -> f32 {
        ((f64::from(width) * self.scale).round() / 2.0).floor() as f32 / self.scale as f32
    }

    fn placed(&self, x: f64, y: f64, width: f64, height: f64) -> Rectangle {
        let in_layout_units = |pixels: f64| (pixels / self.scale) as f32;
        Rectangle::new(
            in_layout_units(x),
            in_layout_units(y),
            in_layout_units(width),
            in_layout_units(height),
        )
    }
}

impl DocumentLayout {
    pub fn frame(&self, request: &FrameRequest<'_>) -> Frame {
        let mut frame = Frame::new(request.scale);
        let scale = f64::from(request.scale);
        let grid = PixelGrid {
            scale,
            left: (f64::from(request.origin.x) * scale).round(),
            top: (f64::from(request.origin.y) * scale).round(),
            view_top: (self.top * scale).round(),
        };
        let visible = self.visible();
        for shown in &visible {
            write_text(&mut frame, &grid, request.palette, shown);
        }
        if self.composition.is_none() {
            self.mark_matches(&mut frame, &grid, request, &visible);
            self.mark_selection(&mut frame, &grid, request, &visible);
        }
        self.mark_composition(&mut frame, &grid, request.palette, &visible);
        self.draw_caret(&mut frame, &grid, request, &visible);
        frame
    }

    pub(crate) fn visible(&self) -> Vec<Shown> {
        let margin = self.sheet.top_margin();
        let bottom = self.top + self.view_height;
        let first = self.blocks.path_at(self.top - margin);
        std::iter::successors(first, |path| self.blocks.following(path.clone()))
            .take_while(|path| margin + self.blocks.top_at(path) < bottom)
            .filter_map(|path| {
                let node = self.blocks.leaf(&path)?;
                let written = self.blocks.written(node)?.clone();
                let text_top =
                    margin + self.blocks.top_at(&path) + f64::from(written.space_before());
                let lines = written.layout().lines();
                let is_above = |y: f32, edge: f64| text_top + f64::from(y) <= edge;
                let start = lines.partition_point(|line| is_above(line.bottom(), self.top));
                let end = lines.partition_point(|line| text_top + f64::from(line.top) < bottom);
                Some(Shown {
                    node,
                    lines: start..end.max(start),
                    written,
                    text_top,
                })
            })
            .collect()
    }

    pub(crate) fn selected_in<'a>(
        &self,
        visible: &'a [Shown],
        selection: Selection,
    ) -> Vec<(&'a Shown, Range<CharOffset>, bool)> {
        if selection.is_empty() || !self.document.holds_selection(selection) {
            return Vec::new();
        }
        let (start, end) = self.document.ordered(selection);
        let order = |one: Id, other: Id| self.document.compare_nodes(one, other);
        visible
            .iter()
            .filter(|shown| order(shown.node, start.node) != Some(Ordering::Less))
            .take_while(|shown| order(shown.node, end.node) != Some(Ordering::Greater))
            .map(|shown| {
                let from = if shown.node == start.node {
                    start.offset
                } else {
                    CharOffset(0)
                };
                let continues = shown.node != end.node;
                let to = if continues {
                    shown.written.document_offset(shown.written.layout().len())
                } else {
                    end.offset
                };
                (shown, from..to, continues)
            })
            .collect()
    }

    fn mark_selection(
        &self,
        frame: &mut Frame,
        grid: &PixelGrid,
        request: &FrameRequest<'_>,
        visible: &[Shown],
    ) {
        let Some(selection) = request.overlays.selection else {
            return;
        };
        for (shown, range, continues) in self.selected_in(visible, selection) {
            let color = request.palette.selection;
            fill_ranges(frame, grid, shown, range, continues, color);
        }
    }

    fn mark_matches(
        &self,
        frame: &mut Frame,
        grid: &PixelGrid,
        request: &FrameRequest<'_>,
        visible: &[Shown],
    ) {
        let Some(matches_in) = request.overlays.matches else {
            return;
        };
        let selected = request
            .overlays
            .selection
            .map(|selection| self.document.ordered(selection));
        for shown in visible {
            let is_selected = |range: &Range<CharOffset>| {
                let at = |offset| Position {
                    node: shown.node,
                    offset,
                };
                selected == Some((at(range.start), at(range.end)))
            };
            for range in matches_in(shown.node) {
                if range.start < range.end && !is_selected(&range) {
                    fill_ranges(frame, grid, shown, range, false, request.palette.matches);
                }
            }
        }
    }

    fn mark_composition(
        &self,
        frame: &mut Frame,
        grid: &PixelGrid,
        palette: &Palette,
        visible: &[Shown],
    ) {
        for shown in visible {
            let Some(insertion) = shown.written.insertion() else {
                continue;
            };
            let layout = shown.written.layout();
            for index in shown.lines.clone() {
                let baseline = layout.lines()[index].baseline;
                let range = insertion.offset..insertion.end();
                for area in layout.selection_on_line(index, range, false) {
                    let underline = Rectangle::new(
                        area.x + shown.written.left(),
                        baseline + COMPOSITION_LINE_OFFSET,
                        area.width,
                        COMPOSITION_LINE_THICKNESS,
                    );
                    frame.layer_mut(Layer::Input).fills.push(Fill {
                        area: grid.line(underline, shown.text_top),
                        color: palette.text,
                    });
                }
            }
        }
    }

    fn draw_caret(
        &self,
        frame: &mut Frame,
        grid: &PixelGrid,
        request: &FrameRequest<'_>,
        visible: &[Shown],
    ) {
        let Some(caret) = request.overlays.caret else {
            return;
        };
        let shown = visible
            .iter()
            .find(|shown| shown.node == caret.position.node);
        let (Some(shown), Some(place)) = (shown, self.caret_in_text(caret.position)) else {
            return;
        };
        let x = shown.written.left() + place.x;
        let color = request.palette.caret;
        let fill = match caret.shape {
            CaretShape::Bar => {
                let around = Rectangle::new(x, place.top, CARET_WIDTH, place.height);
                let mut area = grid.area(around, shown.text_top);
                area.x -= grid.half_in_whole_pixels(area.width);
                Fill { area, color }
            }
            CaretShape::Block => {
                let end = character_end(shown, caret.position.offset).unwrap_or(x);
                let covers_character = (end - x).abs() > CARET_WIDTH;
                let (left, right) = if covers_character {
                    (x.min(end), x.max(end))
                } else {
                    (x, x + place.height * EMPTY_BLOCK_CARET)
                };
                let area = Rectangle::new(left, place.top, right - left, place.height);
                Fill {
                    area: grid.area(area, shown.text_top),
                    color: color.with_alpha(BLOCK_CARET_OPACITY),
                }
            }
        };
        frame.layer_mut(Layer::Input).fills.push(fill);
    }
}

fn character_end(shown: &Shown, offset: CharOffset) -> Option<f32> {
    let layout = shown.written.layout();
    let from = shown.written.shown_offset(offset);
    let line = layout.line_at(from);
    let area = layout
        .selection_on_line(line, from..layout.next_grapheme(from), false)
        .into_iter()
        .next()?;
    let caret = layout.caret(from).x;
    let end = if (area.x - caret).abs() < (area.right() - caret).abs() {
        area.right()
    } else {
        area.x
    };
    Some(shown.written.left() + end)
}

fn fill_ranges(
    frame: &mut Frame,
    grid: &PixelGrid,
    shown: &Shown,
    range: Range<CharOffset>,
    continues: bool,
    color: Color,
) {
    let fills = shown
        .rectangles(range, continues)
        .into_iter()
        .map(|area| Fill {
            area: grid.area(area, shown.text_top),
            color,
        });
    frame.layer_mut(Layer::Selection).fills.extend(fills);
}

fn write_text(frame: &mut Frame, grid: &PixelGrid, palette: &Palette, shown: &Shown) {
    let paints: Vec<_> = std::iter::once(palette.plain())
        .chain(
            shown
                .written
                .paints()
                .iter()
                .map(|choice: &PaintChoice| palette.paint(choice)),
        )
        .collect();
    let paint_of = |paint: u32| {
        paints
            .get(paint as usize)
            .copied()
            .unwrap_or_else(|| palette.plain())
    };
    let layout = shown.written.layout();
    for index in shown.lines.clone() {
        let line = &layout.lines()[index];
        let in_paragraph = Point {
            x: shown.written.left(),
            y: line.top,
        };
        let decorations = layout.decorations(index, in_paragraph, paint_of);
        let highlights = decorations.highlights.into_iter().map(|fill| Fill {
            area: grid.area(fill.area, shown.text_top),
            ..fill
        });
        frame.layer_mut(Layer::Highlights).fills.extend(highlights);
        let strokes = decorations.strokes.into_iter().map(|fill| Fill {
            area: grid.line(fill.area, shown.text_top),
            ..fill
        });
        frame.layer_mut(Layer::Underlines).fills.extend(strokes);
        let on_screen = Point {
            x: grid.x(shown.written.left()),
            y: 0.0,
        };
        let baseline = grid.baseline(shown.text_top + f64::from(line.baseline));
        let mut runs = layout.glyph_runs(index, on_screen, paint_of);
        for run in &mut runs {
            run.origin.y = baseline;
        }
        frame.layer_mut(Layer::Text).glyphs.extend(runs);
    }
}
