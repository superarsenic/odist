use crate::turned::{TurnedText, Turning};
use crate::units::layout_units;
use scribe_core::style::{LineSpacingRule, ParagraphLook};
use scribe_core::{
    Alignment, CharOffset, ColorChoice, Look, Marks, Node, ResolvedStyles, StyleRef,
};
use scribe_scene::{Point, Rectangle};
use scribe_text::{
    LayoutStyle, LineSpacing, LineSpacingMode, ParagraphLayout, SpanStyle, StyledSpan,
    TextAlignment, Typesetter,
};
use std::borrow::Cow;
use std::sync::Arc;

const TENTHS_OF_A_POINT: f64 = 10.0;
const NARROWEST_TEXT: f32 = 8.0;
const LARGEST_INDENT_SHARE: f32 = 0.6;
const AVERAGE_ADVANCE: f32 = 0.5;
const NATURAL_LINE: f32 = 1.36;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PaintChoice {
    pub(crate) color: Option<ColorChoice>,
    pub(crate) highlight: Option<ColorChoice>,
    pub(crate) link: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Insertion {
    pub(crate) offset: CharOffset,
    pub(crate) text: Arc<str>,
}

impl Insertion {
    fn length(&self) -> u32 {
        u32::try_from(self.text.chars().count()).unwrap_or(u32::MAX)
    }

    pub(crate) fn end(&self) -> CharOffset {
        CharOffset(self.offset.0 + self.length())
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Room {
    pub(crate) width: f32,
    pub(crate) text: Arc<Marks>,
    pub(crate) turned: Option<Turning>,
}

impl Room {
    pub(crate) fn lays_out_like(&self, other: &Self) -> bool {
        let shape = |marks: &Marks| (marks.look, marks.size_tenths);
        self.width == other.width
            && self.turned == other.turned
            && (Arc::ptr_eq(&self.text, &other.text)
                || (shape(&self.text) == shape(&other.text) && self.text.font == other.text.font))
    }
}

pub(crate) fn text_look<'a>(
    styles: &ResolvedStyles,
    mut look: Cow<'a, ParagraphLook>,
    around: &Marks,
) -> Cow<'a, ParagraphLook> {
    let flags = [Look::BOLD, Look::ITALIC].map(|flag| around.look.contains(flag));
    if flags == [false; 2] && around.font.is_none() && around.size_tenths.is_none() {
        return look;
    }
    let changed = look.to_mut();
    changed.bold |= flags[0];
    changed.italic |= flags[1];
    if let Some(font) = &around.font {
        changed.font_family = font.clone();
    }
    if let Some(tenths) = around.size_tenths {
        let body = styles.paragraph(StyleRef::Body).font_size;
        changed.font_size *= f64::from(tenths) / TENTHS_OF_A_POINT / body;
    }
    look
}

#[derive(Debug)]
pub struct WrittenParagraph {
    layout: ParagraphLayout,
    left: f32,
    indents: f32,
    turned: Option<TurnedText>,
    insertion: Option<Insertion>,
    paints: Vec<PaintChoice>,
}

impl WrittenParagraph {
    pub(crate) fn new(
        typesetter: &mut Typesetter,
        styles: &ResolvedStyles,
        node: &Node,
        room: &Room,
        insertion: Option<Insertion>,
    ) -> Self {
        let look = &*text_look(styles, styles.paragraph_of(node), &room.text);
        let column = Column::of(look, room.width);
        let mut paints = Vec::new();
        let spans = styled_spans(styles, node, insertion.as_ref(), &mut paints);
        let layout = typesetter.lay_out(
            &shown_text(node, insertion.as_ref()),
            &layout_style(look, &column),
            &spans,
            Some(column.width),
        );
        let left = if layout.is_right_to_left() {
            column.end
        } else {
            column.start
        };
        Self {
            layout,
            left,
            indents: column.start + column.end,
            turned: None,
            insertion,
            paints,
        }
    }

    pub fn layout(&self) -> &ParagraphLayout {
        &self.layout
    }

    pub(crate) fn left(&self) -> f32 {
        self.left
    }

    pub(crate) fn turned(&self) -> Option<&TurnedText> {
        self.turned.as_ref()
    }

    pub(crate) fn turn(&mut self, turned: TurnedText) {
        self.turned = Some(turned);
    }

    pub(crate) fn unwrapped_width(&self) -> f32 {
        let widths = self.layout.lines().iter().map(|line| line.width);
        widths.fold(0.0, f32::max) + self.indents
    }

    pub(crate) fn place(&self, area: Rectangle) -> Rectangle {
        let inside = Rectangle {
            x: area.x + self.left,
            ..area
        };
        match &self.turned {
            Some(turned) => turned.place(inside),
            None => inside,
        }
    }

    pub(crate) fn locate(&self, point: Point) -> Point {
        let inside = match &self.turned {
            Some(turned) => turned.locate(point),
            None => point,
        };
        Point {
            x: inside.x - self.left,
            ..inside
        }
    }

    pub fn shown_offset(&self, offset: CharOffset) -> CharOffset {
        match &self.insertion {
            Some(insertion) if offset >= insertion.offset => {
                CharOffset(offset.0 + insertion.length())
            }
            _ => offset,
        }
    }

    pub fn document_offset(&self, shown: CharOffset) -> CharOffset {
        match &self.insertion {
            Some(insertion) if shown >= insertion.end() => CharOffset(shown.0 - insertion.length()),
            Some(insertion) => shown.min(insertion.offset),
            None => shown,
        }
    }

    pub(crate) fn insertion(&self) -> Option<&Insertion> {
        self.insertion.as_ref()
    }

    pub(crate) fn paints(&self) -> &[PaintChoice] {
        &self.paints
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Shape {
    pub(crate) starts_page: bool,
    pub(crate) keeps_with_next: bool,
    pub(crate) is_caption: bool,
    pub(crate) space_before: f32,
    pub(crate) space_after: f32,
    pub(crate) lines: usize,
    pub(crate) line_height: f32,
    pub(crate) turned_length: Option<f32>,
}

impl Shape {
    pub(crate) fn of(
        styles: &ResolvedStyles,
        look: &ParagraphLook,
        node: &Node,
        room: &Room,
    ) -> Self {
        let look = &*text_look(styles, Cow::Borrowed(look), &room.text);
        let size = layout_units(look.font_size);
        let written = node.text_length() as f32 * size * AVERAGE_ADVANCE;
        if let Some(turning) = &room.turned {
            return Self {
                lines: 1,
                line_height: line_spacing(look).line_height(size * NATURAL_LINE),
                turned_length: Some(turning.estimated_length(written, size)),
                ..Self::default()
            };
        }
        Self {
            starts_page: look.starts_page,
            keeps_with_next: look.keep_with_next,
            is_caption: styles.built_in_base(styles.displayed(node.style)) == StyleRef::Caption,
            space_before: layout_units(look.space_before),
            space_after: layout_units(look.space_after),
            lines: (written / Column::of(look, room.width).width)
                .ceil()
                .max(1.0) as usize,
            line_height: line_spacing(look).line_height(size * NATURAL_LINE),
            turned_length: None,
        }
    }

    pub(crate) fn estimated_height(&self) -> f32 {
        self.height_with(self.lines as f32 * self.line_height)
    }

    pub(crate) fn height_with(&self, text: f32) -> f32 {
        self.space_before + text + self.space_after
    }
}

struct Column {
    start: f32,
    end: f32,
    width: f32,
}

impl Column {
    fn of(look: &ParagraphLook, available: f32) -> Self {
        let indents = [look.indent_start, look.indent_end].map(layout_units);
        let wanted: f32 = indents.iter().sum();
        let room = available * LARGEST_INDENT_SHARE;
        let share = if wanted > room { room / wanted } else { 1.0 };
        let [start, end] = indents.map(|indent| indent * share);
        Self {
            start,
            end,
            width: (available - start - end).max(NARROWEST_TEXT),
        }
    }
}

fn layout_style(look: &ParagraphLook, column: &Column) -> LayoutStyle {
    let widest = (column.width * LARGEST_INDENT_SHARE).max(-column.start);
    LayoutStyle {
        size: layout_units(look.font_size),
        line_spacing: line_spacing(look),
        look: flags(look),
        letter_spacing: layout_units(look.letter_spacing),
        family: look.font_family.clone(),
        alignment: match look.alignment {
            Alignment::Start | Alignment::ExplicitStart => TextAlignment::Start,
            Alignment::Center => TextAlignment::Center,
            Alignment::End => TextAlignment::End,
            Alignment::Justify => TextAlignment::Justify,
        },
        first_line_indent: layout_units(look.first_line_indent).clamp(-column.start, widest),
    }
}

fn flags(look: &ParagraphLook) -> Look {
    [
        (look.bold, Look::BOLD),
        (look.italic, Look::ITALIC),
        (look.underline, Look::UNDERLINE),
        (look.all_caps, Look::ALL_CAPS),
        (look.small_caps, Look::SMALL_CAPS),
    ]
    .into_iter()
    .filter(|(is_set, _)| *is_set)
    .fold(Look::default(), |all, (_, flag)| all | flag)
}

fn line_spacing(look: &ParagraphLook) -> LineSpacing {
    let spacing = look.line_spacing;
    let length = layout_units(spacing.value);
    let (mode, value) = match spacing.rule {
        LineSpacingRule::Proportional => (LineSpacingMode::Proportional, spacing.value as f32),
        LineSpacingRule::AtLeast => (LineSpacingMode::AtLeast, length),
        LineSpacingRule::Exactly => (LineSpacingMode::Exactly, length),
        LineSpacingRule::Leading => (LineSpacingMode::Leading, length),
    };
    LineSpacing { mode, value }
}

fn shown_text(node: &Node, insertion: Option<&Insertion>) -> String {
    let text = node.text().map_or("", |text| text.as_str());
    let byte = insertion
        .and_then(|insertion| node.text()?.byte_offset(insertion.offset))
        .map_or(0, |byte| byte.0);
    let inserted = insertion.map_or("", |insertion| &insertion.text);
    [&text[..byte], inserted, &text[byte..]].concat()
}

fn styled_spans(
    styles: &ResolvedStyles,
    node: &Node,
    insertion: Option<&Insertion>,
    paints: &mut Vec<PaintChoice>,
) -> Vec<StyledSpan> {
    let mut spans = Vec::new();
    let mut start = 0;
    for run in node.text().map_or(&[][..], |text| text.runs()) {
        let end = start + run.length;
        if run.marks != Marks::default() {
            let style = span_style(styles, &run.marks, paints);
            for (start, end) in around(start, end, insertion) {
                spans.push(StyledSpan {
                    start: CharOffset(start),
                    end: CharOffset(end),
                    style: style.clone(),
                });
            }
        }
        start = end;
    }
    spans
}

fn around(start: u32, end: u32, insertion: Option<&Insertion>) -> Vec<(u32, u32)> {
    let Some(insertion) = insertion else {
        return vec![(start, end)];
    };
    let (at, length) = (insertion.offset.0, insertion.length());
    if end <= at {
        vec![(start, end)]
    } else if start >= at {
        vec![(start + length, end + length)]
    } else {
        vec![(start, at), (at + length, end + length)]
    }
}

fn span_style(styles: &ResolvedStyles, own: &Marks, paints: &mut Vec<PaintChoice>) -> SpanStyle {
    let marks = styles.shown(own);
    let link = marks.link.is_some();
    let paint = PaintChoice {
        color: marks.color,
        highlight: marks.highlight,
        link,
    };
    let spacing = own
        .style
        .and_then(|style| styles.character(style))
        .map_or(0.0, |look| look.letter_spacing);
    SpanStyle {
        look: if link {
            marks.look | Look::UNDERLINE
        } else {
            marks.look
        },
        paint: paint_number(paints, paint),
        family: marks.font.clone(),
        size: marks
            .size_tenths
            .map(|tenths| layout_units(f64::from(tenths) / TENTHS_OF_A_POINT)),
        letter_spacing: (spacing != 0.0).then(|| layout_units(spacing)),
        object: None,
        language: marks.language.clone(),
    }
}

fn paint_number(paints: &mut Vec<PaintChoice>, choice: PaintChoice) -> u32 {
    if choice == PaintChoice::default() {
        return 0;
    }
    let index = paints
        .iter()
        .position(|known| *known == choice)
        .unwrap_or_else(|| {
            paints.push(choice);
            paints.len() - 1
        });
    u32::try_from(index + 1).unwrap_or(0)
}
