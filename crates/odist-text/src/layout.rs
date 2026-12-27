use crate::graphemes::{CharMap, Graphemes, word_boundaries};
use crate::style::TextAlignment;
use odist_core::CharOffset;
use odist_scene::{FontData, PlacedGlyph, Point, Rectangle};
use std::ops::Range;
use std::sync::{Arc, OnceLock};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stroke {
    pub offset: f32,
    pub thickness: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextRun {
    pub start: CharOffset,
    pub end: CharOffset,
    pub x: f32,
    pub width: f32,
    pub right_to_left: bool,
    pub font: FontData,
    pub size: f32,
    pub paint: u32,
    pub underline: Option<Stroke>,
    pub strikethrough: Option<Stroke>,
    pub glyphs: Arc<[PlacedGlyph]>,
    pub clusters: Arc<[u32]>,
    pub text: Arc<str>,
    pub(crate) edges: Vec<f32>,
}

impl TextRun {
    pub fn right(&self) -> f32 {
        self.x + self.width
    }

    fn contains(&self, offset: u32) -> bool {
        (self.start.0..self.end.0).contains(&offset)
    }

    fn caret_x(&self, offset: u32) -> f32 {
        let index = offset.saturating_sub(self.start.0) as usize;
        let before = self.edges[index.min(self.edges.len() - 1)];
        if self.right_to_left {
            self.right() - before
        } else {
            self.x + before
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlacedObject {
    pub offset: CharOffset,
    pub area: Rectangle,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LayoutLine {
    pub start: CharOffset,
    pub end: CharOffset,
    pub top: f32,
    pub height: f32,
    pub baseline: f32,
    pub width: f32,
    pub runs: Vec<TextRun>,
    pub objects: Vec<PlacedObject>,
}

impl LayoutLine {
    pub fn bottom(&self) -> f32 {
        self.top + self.height
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CaretRect {
    pub x: f32,
    pub top: f32,
    pub height: f32,
}

#[derive(Clone, Debug)]
pub struct ParagraphLayout {
    pub(crate) text: Arc<str>,
    pub(crate) chars: CharMap,
    pub(crate) graphemes: Graphemes,
    pub(crate) lines: Vec<LayoutLine>,
    pub(crate) max_width: Option<f32>,
    pub(crate) right_to_left: bool,
    pub(crate) alignment: TextAlignment,
    pub(crate) first_line_indent: f32,
    pub(crate) words: OnceLock<Box<[u32]>>,
}

#[derive(Clone, Debug)]
pub struct StackedPart {
    pub layout: ParagraphLayout,
    pub left: f32,
    pub space_above: f32,
}

impl ParagraphLayout {
    pub fn stacked(parts: Vec<StackedPart>, width: f32) -> Option<Self> {
        let first = parts.first()?;
        let (right_to_left, alignment) = (first.layout.right_to_left, first.layout.alignment);
        let texts: Vec<&str> = parts.iter().map(|part| &*part.layout.text).collect();
        let text: Arc<str> = texts.join("\n").into();
        let last = parts.len() - 1;
        let mut lines = Vec::new();
        let (mut top, mut start) = (0.0, 0);
        for (index, part) in parts.into_iter().enumerate() {
            let length = part.layout.chars.len();
            let below = part.layout.height() + part.space_above;
            let count = part.layout.lines.len();
            for (number, mut line) in part.layout.lines.into_iter().enumerate() {
                line.start.0 += start;
                line.end.0 += start;
                line.top += top + part.space_above;
                line.baseline += top + part.space_above;
                if number == 0 {
                    line.top -= part.space_above;
                    line.height += part.space_above;
                }
                if number + 1 == count && index < last {
                    line.end.0 += 1;
                }
                for run in &mut line.runs {
                    run.start.0 += start;
                    run.end.0 += start;
                    run.x += part.left;
                }
                for object in &mut line.objects {
                    object.offset.0 += start;
                    object.area.x += part.left;
                }
                lines.push(line);
            }
            top += below;
            start += length + 1;
        }
        let chars = CharMap::of(&text);
        Some(Self {
            graphemes: Graphemes::of(&text, &chars),
            chars,
            text,
            lines,
            max_width: Some(width),
            right_to_left,
            alignment,
            first_line_indent: 0.0,
            words: OnceLock::new(),
        })
    }

    pub fn lines(&self) -> &[LayoutLine] {
        &self.lines
    }

    pub fn height(&self) -> f32 {
        self.lines.last().map_or(0.0, LayoutLine::bottom)
    }

    pub fn max_width(&self) -> Option<f32> {
        self.max_width
    }

    pub fn len(&self) -> CharOffset {
        CharOffset(self.chars.len())
    }

    pub fn is_empty(&self) -> bool {
        self.chars.len() == 0
    }

    pub fn shown_text(&self) -> &str {
        &self.text
    }

    pub fn is_right_to_left(&self) -> bool {
        self.right_to_left
    }

    pub fn line_at(&self, offset: CharOffset) -> usize {
        self.lines
            .partition_point(|line| line.end <= offset)
            .min(self.lines.len() - 1)
    }

    pub fn line_start(&self, line: usize) -> CharOffset {
        self.lines[line].start
    }

    pub fn line_end(&self, line: usize) -> CharOffset {
        let end = self.lines[line].end;
        if line + 1 == self.lines.len() {
            end
        } else {
            self.previous_grapheme(end)
        }
    }

    pub fn caret(&self, offset: CharOffset) -> CaretRect {
        let caret = self.unclamped_caret(offset);
        let Some(width) = self.max_width else {
            return caret;
        };
        let (left, right) = if self.right_to_left {
            (0.0, width.max(width - self.first_line_indent))
        } else {
            (self.first_line_indent.min(0.0), width.max(0.0))
        };
        CaretRect {
            x: caret.x.max(left).min(right),
            ..caret
        }
    }

    pub fn hit_test(&self, point: Point) -> CharOffset {
        let index = self
            .lines
            .partition_point(|line| line.bottom() <= point.y)
            .min(self.lines.len() - 1);
        self.hit_test_line(index, point.x)
    }

    pub fn hit_test_line(&self, index: usize, x: f32) -> CharOffset {
        let line = &self.lines[index];
        let found = self.nearest_offset(line, x);
        let belongs_to_next_line = index + 1 < self.lines.len() && found == line.end;
        if belongs_to_next_line && found > line.start {
            self.previous_grapheme(found)
        } else {
            found
        }
    }

    fn nearest_offset(&self, line: &LayoutLine, x: f32) -> CharOffset {
        let (Some(first), Some(last)) = (line.runs.first(), line.runs.last()) else {
            return line.start;
        };
        if x < first.x {
            return if first.right_to_left {
                first.end
            } else {
                first.start
            };
        }
        if x >= last.right() {
            return if last.right_to_left {
                last.start
            } else {
                last.end
            };
        }
        let run = line.runs.iter().find(|run| x < run.right()).unwrap_or(last);
        let mut nearest = (f32::INFINITY, run.start.0);
        for offset in self.stops(run.start.0, run.end.0) {
            let distance = (run.caret_x(offset) - x).abs();
            if distance < nearest.0 {
                nearest = (distance, offset);
            }
        }
        CharOffset(nearest.1)
    }

    fn stops(&self, start: u32, end: u32) -> impl Iterator<Item = u32> + '_ {
        (start..=end).filter(move |&offset| offset == start || self.graphemes.is_boundary(offset))
    }

    pub fn is_grapheme_boundary(&self, offset: CharOffset) -> bool {
        self.graphemes.is_boundary(offset.0)
    }

    pub fn next_grapheme(&self, offset: CharOffset) -> CharOffset {
        CharOffset(self.graphemes.next(offset.0))
    }

    pub fn previous_grapheme(&self, offset: CharOffset) -> CharOffset {
        CharOffset(self.graphemes.previous(offset.0))
    }

    fn word_boundaries(&self) -> &[u32] {
        self.words
            .get_or_init(|| word_boundaries(&self.text, &self.chars).collect())
    }

    pub fn next_word(&self, offset: CharOffset) -> CharOffset {
        let boundaries = self.word_boundaries();
        let next = boundaries.partition_point(|&boundary| boundary <= offset.0);
        boundaries
            .get(next)
            .map_or(self.len(), |&next| CharOffset(next))
    }

    pub fn previous_word(&self, offset: CharOffset) -> CharOffset {
        let boundaries = self.word_boundaries();
        let next = boundaries.partition_point(|&boundary| boundary < offset.0);
        let previous = next.checked_sub(1).and_then(|last| boundaries.get(last));
        CharOffset(previous.copied().unwrap_or(0))
    }

    pub fn word_starts(&self) -> impl Iterator<Item = CharOffset> + '_ {
        let starts_with_a_space = |boundary: u32| {
            let rest = self.text.get(self.chars.byte_at(boundary)..);
            rest.and_then(|rest| rest.chars().next())
                .is_none_or(char::is_whitespace)
        };
        let boundaries = self.word_boundaries().iter().copied();
        boundaries
            .filter(move |&boundary| !starts_with_a_space(boundary))
            .map(CharOffset)
    }

    pub fn has_only_left_to_right(&self, line: usize) -> bool {
        !self.right_to_left && self.lines[line].runs.iter().all(|run| !run.right_to_left)
    }

    pub fn offset_beside(&self, offset: CharOffset, right: bool) -> Option<CharOffset> {
        let offsets = self.offsets_in_screen_order(self.line_at(offset));
        let here = offsets.iter().position(|&candidate| candidate == offset)?;
        let beside = if right {
            here.checked_add(1)?
        } else {
            here.checked_sub(1)?
        };
        offsets.get(beside).copied()
    }

    pub fn outermost_offset(&self, line: usize, right: bool) -> CharOffset {
        let offsets = self.offsets_in_screen_order(line);
        let outermost = if right {
            offsets.last()
        } else {
            offsets.first()
        };
        outermost.copied().unwrap_or(self.lines[line].start)
    }

    fn offsets_in_screen_order(&self, index: usize) -> Vec<CharOffset> {
        let line = &self.lines[index];
        let is_last = index + 1 == self.lines.len();
        let mut stops: Vec<(f32, CharOffset)> = self
            .stops(line.start.0, line.end.0)
            .map(CharOffset)
            .filter(|&offset| is_last || offset < line.end)
            .map(|offset| (self.unclamped_caret(offset).x, offset))
            .collect();
        stops.sort_by(|left, right| left.0.total_cmp(&right.0).then(left.1.cmp(&right.1)));
        stops.into_iter().map(|(_, offset)| offset).collect()
    }

    pub fn selection_rectangles(
        &self,
        selected: Range<CharOffset>,
        continues: bool,
    ) -> Vec<Rectangle> {
        (0..self.lines.len())
            .flat_map(|line| self.selection_on_line(line, selected.clone(), continues))
            .collect()
    }

    pub fn selection_on_line(
        &self,
        index: usize,
        selected: Range<CharOffset>,
        continues: bool,
    ) -> Vec<Rectangle> {
        let line = &self.lines[index];
        let is_last = index + 1 == self.lines.len();
        let reaches_line = selected.end > line.start || (continues && line.start == line.end);
        let starts_before_end =
            selected.start < line.end || (is_last && selected.start <= line.end);
        if !reaches_line || !starts_before_end {
            return Vec::new();
        }
        let mut extents: Vec<(f32, f32)> = line
            .runs
            .iter()
            .filter_map(|run| selected_extent(run, &selected))
            .collect();
        let goes_on = if is_last {
            continues && selected.end >= line.end
        } else {
            selected.end >= line.end
        };
        if goes_on {
            extents.extend(self.extent_after_text(line));
        }
        joined(extents)
            .into_iter()
            .filter_map(|(left, right)| self.inside_column(left, right))
            .map(|(left, right)| Rectangle::new(left, line.top, right - left, line.height))
            .collect()
    }

    fn extent_after_text(&self, line: &LayoutLine) -> Option<(f32, f32)> {
        let width = self.max_width?;
        let text_end = if self.right_to_left {
            line.runs.first().map(|run| run.x)
        } else {
            line.runs.last().map(TextRun::right)
        };
        let from = text_end.unwrap_or_else(|| self.empty_line_x(line));
        Some(if self.right_to_left {
            (0.0, from)
        } else {
            (from, width)
        })
    }

    pub(crate) fn inside_column(&self, left: f32, right: f32) -> Option<(f32, f32)> {
        let (left, right) = match self.max_width {
            Some(width) => {
                let hanging_indent = self.first_line_indent.min(0.0);
                let (least, most) = if self.right_to_left {
                    (0.0, width - hanging_indent)
                } else {
                    (hanging_indent, width)
                };
                (left.max(least), right.min(most))
            }
            None => (left, right),
        };
        (right > left).then_some((left, right))
    }

    fn empty_line_x(&self, line: &LayoutLine) -> f32 {
        let width = self.max_width.unwrap_or(0.0);
        let indent = if line.start == CharOffset(0) {
            self.first_line_indent
        } else {
            0.0
        };
        let (left, right) = if self.right_to_left {
            (0.0, width - indent)
        } else {
            (indent, width)
        };
        match self.alignment {
            TextAlignment::Center => (left + right) / 2.0,
            TextAlignment::End if !self.right_to_left => right,
            TextAlignment::Start | TextAlignment::Justify if self.right_to_left => right,
            _ => left,
        }
    }

    fn unclamped_caret(&self, offset: CharOffset) -> CaretRect {
        let line = &self.lines[self.line_at(offset)];
        let run = line
            .runs
            .iter()
            .find(|run| run.contains(offset.0))
            .or_else(|| line.runs.iter().find(|run| run.end == offset));
        CaretRect {
            x: run.map_or_else(|| self.empty_line_x(line), |run| run.caret_x(offset.0)),
            top: line.top,
            height: line.height,
        }
    }
}

fn selected_extent(run: &TextRun, selected: &Range<CharOffset>) -> Option<(f32, f32)> {
    let start = selected.start.max(run.start);
    let end = selected.end.min(run.end);
    if start >= end {
        return None;
    }
    let (from, to) = (run.caret_x(start.0), run.caret_x(end.0));
    Some((from.min(to), from.max(to)))
}

fn joined(mut extents: Vec<(f32, f32)>) -> Vec<(f32, f32)> {
    const TOUCHING: f32 = 0.01;
    extents.sort_by(|left, right| left.0.total_cmp(&right.0));
    let mut result: Vec<(f32, f32)> = Vec::with_capacity(extents.len());
    for (left, right) in extents {
        match result.last_mut() {
            Some(last) if left <= last.1 + TOUCHING => last.1 = last.1.max(right),
            _ => result.push((left, right)),
        }
    }
    result
}
