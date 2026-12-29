use crate::borders::draw_borders;
use crate::boxes::ShownBox;
use crate::document_layout::DocumentLayout;
use crate::horizontal_line::{draw_line, whole_line};
use crate::markers::{Marker, Sign};
use crate::palette::{Backdrop, Palette};
use crate::places::{Shown, Things};
use crate::turned::TurnedText;
use crate::view::CARET_WIDTH;
use crate::written::PaintChoice;
use odist_core::{CharOffset, Id, Position, Selection};
use odist_scene::{
    Bitmap, Color, Fill, Frame, GlyphRun, Layer, LinePattern, PatternedLine, Point, Rectangle, Turn,
};
use odist_text::{Paint, ParagraphLayout};
use std::cmp::Ordering;
use std::ops::Range;
use std::sync::Arc;

const BLOCK_CARET_OPACITY: f32 = 0.45;
const EMPTY_BLOCK_CARET: f32 = 0.5;
const COMPOSITION_LINE_OFFSET: f32 = 2.0;
const COMPOSITION_LINE_THICKNESS: f32 = 1.5;
const WAVE_OFFSET: f32 = 2.0;
const WAVE_HEIGHT: f32 = 3.0;
const SHADOW_OFFSET: f32 = 3.0;
const SHADOW_SPREAD: f32 = 1.0;
const SHADOW_OPACITY: f32 = 70.0 / 255.0;
const LABEL_GAP: f32 = 10.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CaretShape {
    #[default]
    Bar,
    Block,
    Underline,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Caret {
    pub position: Position,
    pub shape: CaretShape,
    pub thickness: f32,
}

#[derive(Clone, Debug, Default)]
pub enum PictureState {
    #[default]
    Loading,
    Missing,
    Ready(Arc<Bitmap>),
}

pub type PictureOf<'a> = &'a dyn Fn(&str) -> PictureState;

pub type MatchesIn<'a> = &'a dyn Fn(Id) -> Vec<Range<CharOffset>>;

const DIMMED_STRENGTH: f32 = 0.32;
const WRITTEN_LAYERS: [Layer; 5] = [
    Layer::Text,
    Layer::RepeatedRows,
    Layer::Highlights,
    Layer::Underlines,
    Layer::Borders,
];

#[derive(Clone, Copy, Default)]
pub struct Overlays<'a> {
    pub selection: Option<Selection>,
    pub whole_cells: bool,
    pub caret: Option<Caret>,
    pub matches: Option<MatchesIn<'a>>,
    pub unknown_words: Option<MatchesIn<'a>>,
    pub table_guides: bool,
    pub in_full_color: Option<Selection>,
}

#[derive(Clone, Copy)]
pub struct FrameRequest<'a> {
    pub origin: Point,
    pub scale: f32,
    pub palette: &'a Palette,
    pub overlays: Overlays<'a>,
}

struct Written([(Layer, usize, usize); WRITTEN_LAYERS.len()]);

impl Written {
    fn of(frame: &Frame) -> Self {
        Self(WRITTEN_LAYERS.map(|layer| {
            let content = frame.layer(layer);
            (layer, content.glyphs.len(), content.fills.len())
        }))
    }

    fn dim_what_came_after(self, frame: &mut Frame) {
        let dimmed = |color: Color| color.with_alpha(color.alpha * DIMMED_STRENGTH);
        for (layer, glyphs, fills) in self.0 {
            let content = frame.layer_mut(layer);
            for run in content.glyphs.iter_mut().skip(glyphs) {
                run.color = dimmed(run.color);
            }
            for fill in content.fills.iter_mut().skip(fills) {
                fill.color = dimmed(fill.color);
            }
        }
    }
}

pub(crate) struct PixelGrid {
    scale: f64,
    left: f64,
    top: f64,
    view_top: f64,
    view_height: f64,
}

impl PixelGrid {
    pub(crate) fn shows(&self, area: Rectangle) -> bool {
        let [top, bottom] = [area.y, area.bottom()].map(|y| f64::from(y) * self.scale);
        bottom >= self.top && top <= self.top + self.view_height
    }

    pub(crate) fn y(&self, y: f64) -> f64 {
        (y * self.scale).round() - self.view_top + self.top
    }

    pub(crate) fn baseline(&self, y: f64) -> f32 {
        (self.y(y) / self.scale) as f32
    }

    fn turned_baseline(&self, x: f32) -> f32 {
        (self.column(x) / self.scale) as f32
    }

    fn unrounded(&self, y: f64) -> f32 {
        ((y * self.scale - self.view_top + self.top) / self.scale) as f32
    }

    pub(crate) fn stroke(&self, shown: &Shown, stroke: Rectangle) -> Rectangle {
        let placed = shown.place(stroke);
        if shown.written.turned().is_none() {
            return self.line(placed, shown.text_top);
        }
        let thickness = self.whole(placed.width).max(1.0);
        let along = self.area(placed, shown.text_top);
        Rectangle {
            width: (thickness / self.scale) as f32,
            ..along
        }
    }

    pub(crate) fn x(&self, x: f32) -> f32 {
        (self.left / self.scale) as f32 + x
    }

    pub(crate) fn column(&self, x: f32) -> f64 {
        self.left + (f64::from(x) * self.scale).round()
    }

    pub(crate) fn whole(&self, length: f32) -> f64 {
        (f64::from(length) * self.scale).round()
    }

    pub(crate) fn thickness(&self, length: f32) -> f32 {
        (self.whole(length).max(1.0) / self.scale) as f32
    }

    pub(crate) fn area(&self, area: Rectangle, text_top: f64) -> Rectangle {
        let (left, right) = (self.column(area.x), self.column(area.right()));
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

    pub(crate) fn placed(&self, x: f64, y: f64, width: f64, height: f64) -> Rectangle {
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
        self.frame_with_pictures(request, &|_| PictureState::Loading)
    }

    pub(crate) fn pixel_grid(&self, request: &FrameRequest<'_>) -> PixelGrid {
        let scale = f64::from(request.scale);
        PixelGrid {
            scale,
            left: (f64::from(request.origin.x) * scale).round(),
            top: (f64::from(request.origin.y) * scale).round(),
            view_top: (self.top * scale).round(),
            view_height: self.view_height * scale,
        }
    }

    pub fn frame_with_pictures(
        &self,
        request: &FrameRequest<'_>,
        picture_of: PictureOf<'_>,
    ) -> Frame {
        let pictures = (request.palette, picture_of);
        let mut frame = Frame::new(request.scale);
        let grid = self.pixel_grid(request);
        self.draw_pages(&mut frame, &grid, request.palette);
        self.draw_breaks(&mut frame, &grid, request.palette);
        self.draw_notes_rules(&mut frame, &grid, request.palette);
        let things = self.things_in_view();
        let mut shading = Vec::new();
        for (things, layer) in [
            (&things.own, Layer::Text),
            (&things.repeated, Layer::RepeatedRows),
        ] {
            let tables = things.tables.iter();
            let tables: Vec<_> = tables.filter_map(|rows| self.shown_table(rows)).collect();
            shading.extend(self.cell_fills(&tables, &grid, request.palette));
            let boxes = if layer == Layer::Text {
                self.visible_boxes(things)
            } else {
                self.boxes_in(things)
            };
            shading.extend(self.draw_boxes(&mut frame, &grid, request.palette, (&boxes, layer)));
            let guides = request.overlays.table_guides;
            draw_borders(&mut frame, &tables, &grid, request.palette, guides);
        }
        shading.sort_by_key(|(depth, _)| *depth);
        let fills = shading.into_iter().map(|(_, fill)| fill);
        frame.layer_mut(Layer::Shading).fills.extend(fills);
        for shown in &self.shown(&things.repeated.pieces) {
            let backdrop = self.backdrop_of(shown.node, request.palette);
            let look = (request.palette, &backdrop);
            let written_before = Written::of(&frame);
            let color = backdrop.plain().text;
            let place = (Layer::RepeatedRows, shown);
            write_markers(&mut frame, &grid, color, place, shown.leading_markers());
            write_text(&mut frame, &grid, look, Layer::RepeatedRows, shown);
            write_markers(&mut frame, &grid, color, place, shown.page_numbers());
            self.draw_pictures(&mut frame, &grid, pictures, (Layer::RepeatedRows, shown));
            write_block_label(
                &mut frame,
                &grid,
                request.palette,
                Layer::RepeatedRows,
                shown,
            );
            draw_line(&mut frame, &grid, Layer::RepeatedRows, shown, &backdrop);
            if self.is_dimmed(shown.node, request.overlays.in_full_color) {
                written_before.dim_what_came_after(&mut frame);
            }
        }
        let visible = self.shown(&things.own.pieces);
        for shown in &visible {
            let backdrop = self.backdrop_of(shown.node, request.palette);
            let look = (request.palette, &backdrop);
            let written_before = Written::of(&frame);
            let color = backdrop.plain().text;
            let place = (Layer::Text, shown);
            write_markers(&mut frame, &grid, color, place, shown.leading_markers());
            write_text(&mut frame, &grid, look, Layer::Text, shown);
            write_markers(&mut frame, &grid, color, place, shown.page_numbers());
            self.draw_pictures(&mut frame, &grid, pictures, (Layer::Text, shown));
            write_block_label(&mut frame, &grid, request.palette, Layer::Text, shown);
            draw_line(&mut frame, &grid, Layer::Text, shown, &backdrop);
            if self.is_dimmed(shown.node, request.overlays.in_full_color) {
                written_before.dim_what_came_after(&mut frame);
            }
        }
        if self.composition.is_none() {
            self.mark_matches(&mut frame, &grid, request, &visible);
            self.mark_selection(&mut frame, &grid, request, (&things.own, &visible));
        }
        self.mark_unknown_words(&mut frame, &grid, request, &visible);
        self.mark_pictures(&mut frame, &grid, request, (&things.own, &visible));
        self.mark_lines(&mut frame, &grid, request, &visible);
        self.mark_composition(&mut frame, &grid, request.palette, &visible);
        self.draw_caret(&mut frame, &grid, request, &visible);
        frame
    }

    fn is_dimmed(&self, node: Id, in_full_color: Option<Selection>) -> bool {
        let shown = in_full_color.filter(|shown| self.document.holds_selection(*shown));
        shown.is_some_and(|shown| {
            let (start, end) = self.document.ordered(shown);
            self.document.compare_nodes(node, start.node) == Some(Ordering::Less)
                || self.document.compare_nodes(node, end.node) == Some(Ordering::Greater)
        })
    }

    fn draw_pages(&self, frame: &mut Frame, grid: &PixelGrid, palette: &Palette) {
        for page in self.visible_pages() {
            let Some(area) = self.page_area(page) else {
                continue;
            };
            let shadow = Rectangle::new(
                area.x - SHADOW_SPREAD,
                area.y + SHADOW_OFFSET - SHADOW_SPREAD,
                area.width + 2.0 * SHADOW_SPREAD,
                area.height + 2.0 * SHADOW_SPREAD,
            );
            let sheets = &mut frame.layer_mut(Layer::Sheets).fills;
            sheets.push(Fill {
                area: grid.area(shadow, self.top),
                color: Color::BLACK.with_alpha(SHADOW_OPACITY),
            });
            sheets.push(Fill {
                area: grid.area(area, self.top),
                color: palette.page,
            });
            for line in self.marginalia.running_lines(page) {
                let Some(area) = self.running_line_area(page, line) else {
                    continue;
                };
                let origin = (area.x, self.top + f64::from(area.y));
                write_label(
                    frame,
                    grid,
                    Layer::PageNumbers,
                    &line.text,
                    origin,
                    palette.text,
                );
            }
        }
    }

    fn draw_breaks(&self, frame: &mut Frame, grid: &PixelGrid, palette: &Palette) {
        let color = palette.line_numbers;
        for mark in self.visible_breaks() {
            let gap = mark.label.as_ref().map(|label| {
                let width = label.lines().first().map_or(0.0, |line| line.width);
                let left = (mark.left + mark.right - width) / 2.0;
                let top = mark.middle - f64::from(label.height()) / 2.0;
                write_label(frame, grid, Layer::LineNumbers, label, (left, top), color);
                (left - LABEL_GAP, left + width + LABEL_GAP)
            });
            let rules = match gap {
                Some((start, end)) => [(mark.left, start), (end, mark.right)],
                None => [(mark.left, mark.right), (mark.right, mark.right)],
            };
            for (from, to) in rules.into_iter().filter(|(from, to)| to > from) {
                let rule = Rectangle::new(from, 0.0, to - from, 1.0);
                let line = PatternedLine {
                    area: grid.line(rule, mark.middle),
                    color,
                    pattern: LinePattern::Dashed,
                };
                frame.layer_mut(Layer::HiddenBorders).lines.push(line);
            }
        }
    }

    fn draw_notes_rules(&self, frame: &mut Frame, grid: &PixelGrid, palette: &Palette) {
        let color = palette.line_numbers;
        for rule in self.notes_rules() {
            let line = Rectangle::new(rule.left, 0.0, rule.width, 1.0);
            let area = grid.line(line, rule.top);
            if grid.shows(area) {
                frame
                    .layer_mut(Layer::Borders)
                    .fills
                    .push(Fill { area, color });
            }
        }
    }

    pub(crate) fn backdrop_of(&self, node: Id, palette: &Palette) -> Backdrop {
        let own = self.blocks.area_of(node);
        let own = own.and_then(|area| area.room.text.color);
        for id in self.blocks.ancestors(node) {
            if let Some(framing) = self.blocks.framing(id) {
                if framing.style.look.background.is_some() {
                    return palette.backdrop(Some(framing), own);
                }
            } else if let Some(shading) = self.shading_of(id) {
                return palette.cell_backdrop(shading, own);
            }
        }
        palette.backdrop(None, own)
    }

    fn draw_boxes(
        &self,
        frame: &mut Frame,
        grid: &PixelGrid,
        palette: &Palette,
        (boxes, layer): (&[ShownBox<'_>], Layer),
    ) -> Vec<(u32, Fill)> {
        let mut shading = Vec::new();
        for shown in boxes {
            let framing = shown.framing;
            if let Some(color) = palette.box_fill(framing) {
                let depth = self.blocks.depth_of(shown.id);
                shading.extend(shown.areas.iter().map(|area| {
                    let area = grid.area(area.seen_from(self.top), self.top);
                    (depth, Fill { area, color })
                }));
            }
            let first = self.blocks.first_leaf(shown.id);
            let written = first.and_then(|id| self.blocks.written(id));
            let right_to_left = written.is_some_and(|text| text.layout().is_right_to_left());
            let color = palette.box_line(framing);
            let lines = shown.lines(right_to_left, 1.0 / grid.scale as f32);
            let lines = lines.into_iter().map(|line| Fill {
                area: grid.area(line.seen_from(self.top), self.top),
                color,
            });
            frame.layer_mut(Layer::Borders).fills.extend(lines);
            if let Some((label, area)) = shown.label() {
                let width = label.lines().first().map_or(0.0, |line| line.width);
                let is_moved_right =
                    right_to_left && !label.is_right_to_left() && label.lines().len() == 1;
                let left = if is_moved_right {
                    area.x + area.width - width
                } else {
                    area.x
                };
                let around = self.blocks.ancestors(shown.id);
                let filled = std::iter::once(framing)
                    .chain(around.filter_map(|id| self.blocks.framing(id)))
                    .find(|framing| framing.style.look.background.is_some());
                let ink = palette.backdrop(filled, framing.style.look.label_color);
                write_label(frame, grid, layer, label, (left, area.top), ink.text);
            }
        }
        shading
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
            .filter(|shown| order(shown.node, end.node) != Some(Ordering::Greater))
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
        (things, visible): (&Things<'_>, &[Shown]),
    ) {
        let Some(selection) = request.overlays.selection else {
            return;
        };
        let whole_cells = request.overlays.whole_cells;
        if let Some(cells) = self.selected_cell_areas(things, selection, whole_cells) {
            let fills = cells.iter().map(|area| Fill {
                area: grid.area(area.seen_from(self.top), self.top),
                color: request.palette.selection,
            });
            let shown = fills.filter(|fill| grid.shows(fill.area));
            frame.layer_mut(Layer::Selection).fills.extend(shown);
            return;
        }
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

    fn mark_unknown_words(
        &self,
        frame: &mut Frame,
        grid: &PixelGrid,
        request: &FrameRequest<'_>,
        visible: &[Shown],
    ) {
        let Some(unknown_in) = request.overlays.unknown_words else {
            return;
        };
        for shown in visible {
            if shown.written.insertion().is_some()
                || self.is_dimmed(shown.node, request.overlays.in_full_color)
            {
                continue;
            }
            let layout = shown.written.layout();
            for range in unknown_in(shown.node) {
                for index in shown.lines.clone() {
                    let baseline = layout.lines()[index].baseline;
                    for area in layout.selection_on_line(index, range.clone(), false) {
                        let wave =
                            Rectangle::new(area.x, baseline + WAVE_OFFSET, area.width, WAVE_HEIGHT);
                        frame.layer_mut(Layer::Input).lines.push(PatternedLine {
                            area: grid.stroke(shown, wave),
                            color: request.palette.unknown_words,
                            pattern: LinePattern::Wavy,
                        });
                    }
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
                        area.x,
                        baseline + COMPOSITION_LINE_OFFSET,
                        area.width,
                        COMPOSITION_LINE_THICKNESS,
                    );
                    frame.layer_mut(Layer::Input).fills.push(Fill {
                        area: grid.stroke(shown, underline),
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
        let line = self.line_of_caret(caret.position);
        let shown = visible.iter().find(|shown| {
            shown.node == caret.position.node
                && line.is_some_and(|line| shown.lines.contains(&line))
        });
        let (Some(shown), Some(place)) = (shown, self.caret_in_text(caret.position)) else {
            return;
        };
        if shown.written.is_picture() || shown.written.is_line() {
            return;
        }
        let x = place.x;
        let color = request.palette.caret;
        let thickness = caret.thickness.max(1.0 / request.scale);
        let fill = match caret.shape {
            CaretShape::Bar => {
                let around = Rectangle::new(x, place.top, thickness, place.height);
                let mut area = grid.area(shown.place(around), shown.text_top);
                match shown.written.turned().map(TurnedText::turn) {
                    Some(Turn::Up) => area.y += grid.half_in_whole_pixels(area.height),
                    Some(_) => area.y -= grid.half_in_whole_pixels(area.height),
                    None => area.x -= grid.half_in_whole_pixels(area.width),
                }
                Fill { area, color }
            }
            CaretShape::Block | CaretShape::Underline => {
                let end = character_end(shown, caret.position.offset).unwrap_or(x);
                let covers_character = (end - x).abs() > CARET_WIDTH;
                let (left, right) = if covers_character {
                    (x.min(end), x.max(end))
                } else {
                    (x, x + place.height * EMPTY_BLOCK_CARET)
                };
                let (height, color) = if caret.shape == CaretShape::Block {
                    (place.height, color.with_alpha(BLOCK_CARET_OPACITY))
                } else {
                    (thickness, color)
                };
                let top = place.top + place.height - height;
                let area = Rectangle::new(left, top, right - left, height);
                Fill {
                    area: grid.area(shown.place(area), shown.text_top),
                    color,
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
    Some(end)
}

fn fill_ranges(
    frame: &mut Frame,
    grid: &PixelGrid,
    shown: &Shown,
    range: Range<CharOffset>,
    continues: bool,
    color: Color,
) {
    let areas =
        whole_line(shown).map_or_else(|| shown.rectangles(range, continues), |line| vec![line]);
    let fills = areas.into_iter().map(|area| Fill {
        area: grid.area(area, shown.text_top),
        color,
    });
    frame.layer_mut(Layer::Selection).fills.extend(fills);
}

fn write_text(
    frame: &mut Frame,
    grid: &PixelGrid,
    (palette, backdrop): (&Palette, &Backdrop),
    layer: Layer,
    shown: &Shown,
) {
    let paints: Vec<_> = std::iter::once(backdrop.plain())
        .chain(
            shown
                .written
                .paints()
                .iter()
                .map(|choice: &PaintChoice| palette.paint(choice, backdrop)),
        )
        .collect();
    let paint_of = |paint: u32| {
        paints
            .get(paint as usize)
            .copied()
            .unwrap_or_else(|| backdrop.plain())
    };
    let layout = shown.written.layout();
    for index in shown.lines.clone() {
        let line = &layout.lines()[index];
        let in_paragraph = Point {
            x: 0.0,
            y: line.top,
        };
        let decorations = layout.decorations(index, in_paragraph, paint_of);
        let highlights = decorations.highlights.into_iter().map(|fill| Fill {
            area: grid.area(shown.place(fill.area), shown.text_top),
            ..fill
        });
        frame.layer_mut(Layer::Highlights).fills.extend(highlights);
        let strokes = decorations.strokes.into_iter().map(|fill| Fill {
            area: grid.stroke(shown, fill.area),
            ..fill
        });
        frame.layer_mut(Layer::Underlines).fills.extend(strokes);
        let from_text_top = Point {
            x: 0.0,
            y: line.top,
        };
        let mut runs = layout.glyph_runs(index, from_text_top, paint_of);
        for run in &mut runs {
            place_run(grid, shown, run);
        }
        frame.layer_mut(layer).glyphs.extend(runs);
    }
}

fn place_run(grid: &PixelGrid, shown: &Shown, run: &mut GlyphRun) {
    let origin = Rectangle::new(run.origin.x, run.origin.y, 0.0, 0.0);
    let origin = shown.place(origin);
    let y = shown.text_top + f64::from(origin.y);
    run.origin = match shown.written.turned() {
        None => Point {
            x: grid.x(origin.x),
            y: grid.baseline(y),
        },
        Some(turned) => {
            run.turn = turned.turn();
            Point {
                x: grid.turned_baseline(origin.x),
                y: grid.unrounded(y),
            }
        }
    };
}

pub(crate) fn write_in_text(
    frame: &mut Frame,
    grid: &PixelGrid,
    (layer, shown): (Layer, &Shown),
    (label, area): (&ParagraphLayout, Rectangle),
    color: Color,
) {
    let paint_of = |_| Paint {
        text: color,
        highlight: None,
    };
    let origin = Point {
        x: area.x,
        y: area.y,
    };
    let mut runs = label.glyph_runs(0, origin, paint_of);
    for run in &mut runs {
        place_run(grid, shown, run);
    }
    frame.layer_mut(layer).glyphs.extend(runs);
}

fn write_markers<'a>(
    frame: &mut Frame,
    grid: &PixelGrid,
    color: Color,
    (layer, shown): (Layer, &Shown),
    markers: impl Iterator<Item = (&'a Marker, Rectangle)>,
) {
    let write = |frame: &mut Frame, layout: &ParagraphLayout, x: f32, y: f32| {
        let top = shown.text_top + f64::from(y);
        write_label(frame, grid, layer, layout, (x, top), color);
    };
    for (marker, area) in markers {
        match &marker.sign {
            Sign::Label(label) => write(frame, label, area.x, area.y),
            Sign::TaskBox { line, tick } => {
                let outline = grid.area(area, shown.text_top);
                let line = grid.thickness(*line);
                let edges = outline_of(outline, line);
                let fills = edges.map(|area| Fill { area, color });
                frame.layer_mut(Layer::Borders).fills.extend(fills);
                if let Some(tick) = tick {
                    let inside = shown.place(Rectangle::new(tick.place.x, tick.place.y, 0.0, 0.0));
                    write(frame, &tick.layout, inside.x, inside.y);
                }
            }
        }
    }
}

fn write_block_label(
    frame: &mut Frame,
    grid: &PixelGrid,
    palette: &Palette,
    layer: Layer,
    shown: &Shown,
) {
    if let Some(label) = shown.written.label() {
        let start = shown.place(Rectangle::default());
        let at = (start.x, shown.text_top + f64::from(start.y));
        write_label(frame, grid, layer, label, at, palette.line_numbers);
    }
}

pub(crate) fn outline_of(area: Rectangle, line: f32) -> [Rectangle; 4] {
    let between = area.height - 2.0 * line;
    [
        Rectangle::new(area.x, area.y, area.width, line),
        Rectangle::new(area.x, area.bottom() - line, area.width, line),
        Rectangle::new(area.x, area.y + line, line, between),
        Rectangle::new(area.right() - line, area.y + line, line, between),
    ]
}

pub(crate) fn write_label(
    frame: &mut Frame,
    grid: &PixelGrid,
    layer: Layer,
    label: &ParagraphLayout,
    (left, top): (f32, f64),
    color: Color,
) {
    let paint_of = |_| Paint {
        text: color,
        highlight: None,
    };
    for (index, line) in label.lines().iter().enumerate() {
        let origin = Point {
            x: grid.x(left),
            y: grid.baseline(top + f64::from(line.baseline)),
        };
        let mut runs = label.glyph_runs(index, origin, paint_of);
        for run in &mut runs {
            run.origin.y = origin.y;
        }
        frame.layer_mut(layer).glyphs.extend(runs);
    }
}
