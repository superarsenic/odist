use crate::builder::SPACES_THAT_MAY_HANG;
use crate::faces::{FaceMetrics, Faces, MISSING_GLYPH};
use crate::graphemes::as_u32;
use crate::layout::{LayoutLine, PlacedObject, Stroke, TextRun};
use crate::segments::{Segment, SegmentStyle, StyledText};
use crate::style::{LayoutStyle, LineSpacingMode, TextAlignment};
use odist_core::{CharOffset, LINE_BREAK, Look};
use odist_scene::{FontData, PlacedGlyph, Rectangle};
use parley::{BreakReason, Line, Run};
use std::ops::Range;

const NO_BREAK_SPACE: char = '\u{A0}';
const TAB: char = '\t';
const THINNEST_STROKE: f32 = 1.0;

struct Piece {
    start: u32,
    end: u32,
    advance: f32,
    segment: usize,
    font: usize,
    right_to_left: bool,
    glyphs: Range<usize>,
}

#[derive(Clone, Copy)]
struct ShapedGlyph {
    id: u32,
    x: f32,
    y: f32,
    character: u32,
}

#[derive(Default)]
struct ShapedLine {
    pieces: Vec<Piece>,
    glyphs: Vec<ShapedGlyph>,
    fonts: Vec<FontData>,
}

#[derive(Clone, Copy, Default)]
struct Extent {
    ascent: f32,
    descent: f32,
}

impl Extent {
    fn include(&mut self, ascent: f32, descent: f32) {
        self.ascent = self.ascent.max(ascent);
        self.descent = self.descent.max(descent);
    }

    fn height(self) -> f32 {
        self.ascent + self.descent
    }
}

struct LineContent {
    start: u32,
    characters: Vec<char>,
    advances: Vec<f32>,
}

impl LineContent {
    fn end(&self) -> u32 {
        self.start + as_u32(self.characters.len())
    }

    fn width_until(&self, count: usize) -> f32 {
        self.advances[..count].iter().sum()
    }

    fn without_hanging_spaces(&self) -> usize {
        let mut end = self.characters.len();
        let mut hanging = 0;
        while end > 0 && hanging < SPACES_THAT_MAY_HANG && self.characters[end - 1].is_whitespace()
        {
            hanging += usize::from(self.characters[end - 1] != LINE_BREAK);
            end -= 1;
        }
        end
    }

    fn inner_text(&self) -> Range<usize> {
        let is_text = |character: &char| !character.is_whitespace();
        let start = self.characters.iter().position(is_text);
        let end = self.characters.iter().rposition(is_text);
        match start.zip(end) {
            Some((start, end)) => start..end + 1,
            None => 0..0,
        }
    }

    fn stretch_to(&mut self, width: f32) {
        let inner = self.inner_text();
        let after_tabs = self.characters[inner.clone()]
            .iter()
            .rposition(|character| *character == TAB)
            .map_or(inner.start, |tab| inner.start + tab + 1);
        let missing = width - self.width_until(inner.end);
        let stretchable: Vec<usize> = (after_tabs..inner.end)
            .filter(|&index| matches!(self.characters[index], ' ' | NO_BREAK_SPACE))
            .collect();
        if missing > 0.0 {
            let share = missing / stretchable.len().max(1) as f32;
            for index in stretchable {
                self.advances[index] += share;
            }
        }
    }
}

pub(crate) struct LineComposer<'a> {
    styled: &'a StyledText,
    style: &'a LayoutStyle,
    max_width: Option<f32>,
    right_to_left: bool,
    faces: &'a mut Faces,
    top: f32,
    lines: Vec<LayoutLine>,
    pub(crate) tabs: Vec<(u32, f32)>,
}

impl<'a> LineComposer<'a> {
    pub(crate) fn new(
        styled: &'a StyledText,
        style: &'a LayoutStyle,
        max_width: Option<f32>,
        right_to_left: bool,
        faces: &'a mut Faces,
    ) -> Self {
        Self {
            styled,
            style,
            max_width,
            right_to_left,
            faces,
            top: 0.0,
            lines: Vec::new(),
            tabs: Vec::new(),
        }
    }

    pub(crate) fn finish(mut self) -> Vec<LayoutLine> {
        if self.lines.is_empty() {
            let content = self.content_of(0..0);
            self.place(&content, &ShapedLine::default(), Extent::default());
        }
        self.lines
    }

    pub(crate) fn add(&mut self, line: &Line<'_, ()>) {
        let mut shaped = ShapedLine::default();
        let mut fallback = Extent::default();
        for run in line.runs() {
            shaped.fonts.push(self.faces.font_data(&run));
            let first = shaped.pieces.len();
            self.collect_pieces(&run, &mut shaped);
            if self.style.line_spacing.mode == LineSpacingMode::AtLeast {
                self.include_fallback(&run, &shaped.pieces[first..], &mut fallback);
            }
        }
        let mut content = self.content_of(line.text_range());
        for piece in &shaped.pieces {
            content.advances[(piece.start - content.start) as usize] = piece.advance;
        }
        let wrapped = matches!(
            line.break_reason(),
            BreakReason::Regular | BreakReason::Emergency
        );
        if wrapped && self.style.alignment == TextAlignment::Justify {
            self.justify(&mut content, &mut shaped.pieces);
        }
        self.place(&content, &shaped, fallback);
    }

    fn content_of(&self, bytes: Range<usize>) -> LineContent {
        let start = self.styled.chars.char_at(bytes.start);
        let characters: Vec<char> = self.styled.text[bytes].chars().collect();
        LineContent {
            start,
            advances: vec![0.0; characters.len()],
            characters,
        }
    }

    fn collect_pieces(&mut self, run: &Run<'_, ()>, shaped: &mut ShapedLine) {
        let mut unfinished_ligature = None;
        for cluster in run.visual_clusters() {
            let bytes = cluster.text_range();
            let start = self.styled.chars.char_at(bytes.start);
            let segment = self.styled.segment_at(start);
            let here = shaped.pieces.len();
            let first_glyph = shaped.glyphs.len();
            shaped.pieces.push(Piece {
                start,
                end: self.styled.chars.char_at(bytes.end),
                advance: self.tab_at(start).unwrap_or_else(|| cluster.advance()),
                segment,
                font: shaped.fonts.len() - 1,
                right_to_left: cluster.is_rtl(),
                glyphs: first_glyph..first_glyph,
            });
            if cluster.is_rtl() && cluster.is_ligature_continuation() {
                unfinished_ligature.get_or_insert(here);
                continue;
            }
            let shift = self.styled.segments[segment].style.baseline_shift();
            let is_tab = self.tab_at(start).is_some();
            let mut pen = 0.0;
            for glyph in cluster.glyphs() {
                let id = if is_tab && glyph.id == MISSING_GLYPH {
                    let face = &self.styled.segments[segment].style.face;
                    self.faces.space_glyph(face)
                } else {
                    glyph.id
                };
                shaped.glyphs.push(ShapedGlyph {
                    id,
                    x: pen + glyph.x,
                    y: shift + glyph.y,
                    character: start,
                });
                pen += glyph.advance;
            }
            let leftmost = unfinished_ligature.take().unwrap_or(here);
            shaped.pieces[leftmost].glyphs = first_glyph..shaped.glyphs.len();
        }
    }

    fn tab_at(&self, offset: u32) -> Option<f32> {
        let index = self.tabs.binary_search_by_key(&offset, |(tab, _)| *tab);
        index.ok().map(|index| self.tabs[index].1)
    }

    fn include_fallback(&self, run: &Run<'_, ()>, pieces: &[Piece], extent: &mut Extent) {
        let metrics = run.font_metrics();
        for piece in pieces {
            let style = &self.styled.segments[piece.segment].style;
            if style.object.is_none() {
                let scale = style.size / run.font_size();
                extent.include(metrics.ascent * scale, metrics.descent * scale);
            }
        }
    }

    fn justify(&self, content: &mut LineContent, pieces: &mut [Piece]) {
        if let Some(width) = self.width_of_line(content.start) {
            content.stretch_to(width);
            for piece in pieces {
                piece.advance = content.advances[(piece.start - content.start) as usize];
            }
        }
    }

    fn indent_of_line(&self, start: u32) -> f32 {
        if start == 0 {
            self.style.first_line_indent
        } else {
            0.0
        }
    }

    fn width_of_line(&self, start: u32) -> Option<f32> {
        self.max_width
            .map(|width| width - self.indent_of_line(start))
    }

    fn start_x(&self, content: &LineContent, line_width: f32) -> f32 {
        let visible = content.width_until(content.without_hanging_spaces());
        let room = self
            .width_of_line(content.start)
            .map_or(0.0, |available| available - visible);
        let (edge, hanging_on_the_left) = if self.right_to_left {
            (0.0, line_width - visible)
        } else {
            (self.indent_of_line(content.start), 0.0)
        };
        let to_the_right = (self.style.alignment == TextAlignment::End) != self.right_to_left;
        let offset = if self.style.alignment == TextAlignment::Center {
            room / 2.0
        } else if to_the_right {
            room.max(0.0)
        } else {
            0.0
        };
        edge + offset - hanging_on_the_left
    }

    fn text_extent(&mut self, segments: &[Segment]) -> Extent {
        let paragraph = &self.styled.paragraph;
        let own = self.faces.metrics(&paragraph.face);
        let largest = segments
            .iter()
            .map(|segment| segment.style.size)
            .reduce(f32::max)
            .unwrap_or(paragraph.size);
        let mut extent = Extent::default();
        extent.include(own.ascent * largest, own.descent * largest);
        for style in segments.iter().map(|segment| &segment.style) {
            if style.object.is_none() && !style.face.emoji {
                let metrics = self.faces.metrics(&style.face);
                extent.include(metrics.ascent * style.size, metrics.descent * style.size);
            }
        }
        extent
    }

    fn place(&mut self, content: &LineContent, shaped: &ShapedLine, fallback: Extent) {
        let styled = self.styled;
        let segments = styled.segments_in(content.start, content.end());
        let mut text = self.text_extent(segments);
        text.include(fallback.ascent, fallback.descent);
        let mut objects = Extent::default();
        for object in segments.iter().filter_map(|segment| segment.style.object) {
            objects.include(object.ascent, object.descent);
        }

        let spacing = self.style.line_spacing;
        let own_height = spacing.line_height(text.height());
        let leading = (own_height - text.height()) / 2.0;
        let grows = spacing.mode != LineSpacingMode::Exactly;
        let beyond = |object: f32, text: f32| {
            if grows {
                (object - text - leading).max(0.0)
            } else {
                0.0
            }
        };
        let above = beyond(objects.ascent, text.ascent);
        let below = beyond(objects.descent, text.descent);
        let baseline = self.top + above + leading + text.ascent;

        let width = shaped.pieces.iter().map(|piece| piece.advance).sum();
        let left = self.start_x(content, width);
        let line = LayoutLine {
            start: CharOffset(content.start),
            end: CharOffset(content.end()),
            top: self.top,
            height: own_height + above + below,
            baseline,
            width,
            runs: self.runs(shaped, left),
            objects: self.placed_objects(&shaped.pieces, left, baseline),
        };
        self.top = line.bottom();
        self.lines.push(line);
    }

    fn placed_objects(&self, pieces: &[Piece], left: f32, baseline: f32) -> Vec<PlacedObject> {
        let mut x = left;
        let mut placed = Vec::new();
        for piece in pieces {
            if let Some(object) = self.styled.segments[piece.segment].style.object {
                let top = baseline - object.ascent;
                placed.push(PlacedObject {
                    offset: CharOffset(piece.start),
                    area: Rectangle::new(x, top, object.width, object.height()),
                });
            }
            x += piece.advance;
        }
        placed
    }

    fn runs(&mut self, shaped: &ShapedLine, left: f32) -> Vec<TextRun> {
        let mut runs = Vec::new();
        let mut x = left;
        let same_run = |first: &Piece, second: &Piece| {
            let follows = if first.right_to_left {
                second.end == first.start
            } else {
                first.end == second.start
            };
            follows
                && first.segment == second.segment
                && first.right_to_left == second.right_to_left
                && (first.font == second.font
                    || shaped.fonts[first.font] == shaped.fonts[second.font])
        };
        for pieces in shaped.pieces.chunk_by(same_run) {
            let run = self.run(shaped, pieces, x);
            x += run.width;
            runs.push(run);
        }
        runs
    }

    fn run(&mut self, shaped: &ShapedLine, pieces: &[Piece], x: f32) -> TextRun {
        let segment = &self.styled.segments[pieces[0].segment];
        let start = pieces.iter().map(|piece| piece.start).min().unwrap_or(0);
        let end = pieces.iter().map(|piece| piece.end).max().unwrap_or(start);
        let mut advances = vec![0.0; (end - start) as usize];
        let mut glyphs = Vec::with_capacity(pieces.len());
        let mut clusters = Vec::with_capacity(pieces.len());
        let mut pen = 0.0;
        for piece in pieces {
            advances[(piece.start - start) as usize] = piece.advance;
            for glyph in &shaped.glyphs[piece.glyphs.clone()] {
                glyphs.push(PlacedGlyph {
                    glyph: glyph.id,
                    x: pen + glyph.x,
                    y: glyph.y,
                });
                clusters.push(glyph.character.saturating_sub(start));
            }
            pen += piece.advance;
        }
        let metrics = self.faces.metrics(&segment.style.face);
        TextRun {
            start: CharOffset(start),
            end: CharOffset(end),
            x,
            width: pen,
            right_to_left: pieces[0].right_to_left,
            font: shaped.fonts[pieces[0].font].clone(),
            size: segment.drawn_size(),
            paint: segment.style.paint,
            underline: underline_of(&segment.style, &metrics),
            strikethrough: strikethrough_of(&segment.style, &metrics),
            glyphs: glyphs.into(),
            clusters: clusters.into(),
            text: self.styled.readable_text(start, end),
            edges: running_sums(&advances),
        }
    }
}

fn running_sums(advances: &[f32]) -> Vec<f32> {
    let mut sum = 0.0;
    let sums = advances.iter().map(|advance| {
        sum += advance;
        sum
    });
    std::iter::once(0.0).chain(sums).collect()
}

fn underline_of(style: &SegmentStyle, metrics: &FaceMetrics) -> Option<Stroke> {
    let drawn = style.look.contains(Look::UNDERLINE) && style.object.is_none();
    drawn.then(|| Stroke {
        offset: metrics.underline_offset * style.size,
        thickness: (metrics.underline_thickness * style.size).max(THINNEST_STROKE),
    })
}

fn strikethrough_of(style: &SegmentStyle, metrics: &FaceMetrics) -> Option<Stroke> {
    let drawn = style.look.contains(Look::STRIKETHROUGH) && style.object.is_none();
    let size = style.size * style.raised_scale();
    drawn.then(|| Stroke {
        offset: style.baseline_shift() + metrics.strike_offset * size,
        thickness: (metrics.strike_thickness * size).max(THINNEST_STROKE),
    })
}
