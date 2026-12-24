use crate::markers::Marker;
use crate::picture::{Picture, Size};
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
const INDENT_PER_LEVEL: f32 = 2.0;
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
    pub(crate) tallest_picture: Option<f32>,
}

impl Room {
    pub(crate) fn lays_out_like(&self, other: &Self) -> bool {
        let shape = |marks: &Marks| (marks.look, marks.size_tenths);
        self.width == other.width
            && self.turned == other.turned
            && self.tallest_picture == other.tallest_picture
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

#[derive(Clone)]
pub(crate) struct Source<'a> {
    pub(crate) node: &'a Node,
    pub(crate) number: Option<u32>,
    pub(crate) insertion: Option<Insertion>,
    pub(crate) with_other_number: Option<Arc<WrittenParagraph>>,
}

#[derive(Clone, Debug)]
pub(crate) struct PlacedPicture {
    pub(crate) asset: Arc<str>,
    pub(crate) area: Rectangle,
}

impl PlacedPicture {
    fn new(picture: Picture, size: Size, look: &ParagraphLook, layout: &ParagraphLayout) -> Self {
        let spare = (layout.max_width().unwrap_or(size.width) - size.width).max(0.0);
        let is_at_the_right = (look.alignment == Alignment::End) != layout.is_right_to_left();
        let left = match look.alignment {
            Alignment::Center => spare / 2.0,
            _ if is_at_the_right => spare,
            _ => 0.0,
        };
        Self {
            asset: picture.asset,
            area: Rectangle::new(left, 0.0, size.width, size.height),
        }
    }
}

#[derive(Debug)]
pub struct WrittenParagraph {
    layout: Arc<ParagraphLayout>,
    left: f32,
    marker: Option<Marker>,
    turned: Option<TurnedText>,
    insertion: Option<Insertion>,
    paints: Vec<PaintChoice>,
    picture: Option<PlacedPicture>,
}

impl WrittenParagraph {
    pub(crate) fn new(
        typesetter: &mut Typesetter,
        styles: &ResolvedStyles,
        source: Source<'_>,
        room: &Room,
    ) -> Self {
        let Source {
            node,
            number,
            insertion,
            with_other_number,
        } = source;
        let look = &*text_look(styles, styles.paragraph_of(node), &room.text);
        let column = Column::of(styles, look, node, room);
        let style = layout_style(look, &column);
        if let Some(picture) = Picture::of(node) {
            return Self::of_picture(typesetter, picture, (look, style), (&column, room));
        }
        let item = node.list().filter(|_| room.turned.is_none());
        let marker_beside = |layout: &ParagraphLayout, typesetter: &mut Typesetter| {
            item.and_then(|item| Marker::beside(layout, typesetter, &style, (item, number)))
        };
        if let Some(written) = with_other_number {
            return Self {
                layout: written.layout.clone(),
                left: written.left,
                marker: marker_beside(&written.layout, typesetter),
                turned: None,
                insertion: None,
                paints: written.paints.clone(),
                picture: None,
            };
        }
        let mut paints = Vec::new();
        let spans = styled_spans(styles, node, insertion.as_ref(), &mut paints);
        let layout = typesetter.lay_out(
            &shown_text(node, insertion.as_ref()),
            &style,
            &spans,
            Some(column.width),
        );
        let left = if layout.is_right_to_left() {
            column.end
        } else {
            column.start
        };
        let marker = marker_beside(&layout, typesetter);
        Self {
            layout: Arc::new(layout),
            left,
            marker,
            turned: None,
            insertion,
            paints,
            picture: None,
        }
    }

    fn of_picture(
        typesetter: &mut Typesetter,
        picture: Picture,
        (look, style): (&ParagraphLook, LayoutStyle),
        (column, room): (&Column, &Room),
    ) -> Self {
        let size = picture.size(column.width, room.tallest_picture);
        let style = LayoutStyle {
            line_spacing: LineSpacing {
                mode: LineSpacingMode::Exactly,
                value: size.height,
            },
            first_line_indent: 0.0,
            ..style
        };
        let layout = typesetter.lay_out("", &style, &[], Some(column.width));
        Self {
            picture: Some(PlacedPicture::new(picture, size, look, &layout)),
            left: column.start,
            layout: Arc::new(layout),
            marker: None,
            turned: None,
            insertion: None,
            paints: Vec::new(),
        }
    }

    pub(crate) fn picture(&self) -> Option<&PlacedPicture> {
        self.picture.as_ref()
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
        widths.fold(0.0, f32::max)
    }

    pub(crate) fn marker(&self) -> Option<&Marker> {
        self.marker.as_ref()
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
    pub(crate) has_caption: bool,
    pub(crate) is_below_picture: bool,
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
        let picture = Picture::of(node);
        let written = picture.as_ref().map_or_else(
            || node.text_length() as f32 * size * AVERAGE_ADVANCE,
            |picture| picture.pixels.width,
        );
        if let Some(turning) = &room.turned {
            return Self {
                lines: 1,
                line_height: estimated_line_height(look, size),
                turned_length: Some(turning.estimated_length(written, size)),
                ..Self::default()
            };
        }
        let width = Column::of(styles, look, node, room).width;
        let (lines, line_height) = match picture {
            Some(picture) => (1, picture.size(width, room.tallest_picture).height),
            None => (
                (written / width).ceil().max(1.0) as usize,
                estimated_line_height(look, size),
            ),
        };
        Self {
            starts_page: look.starts_page,
            keeps_with_next: look.keep_with_next,
            is_caption: is_caption(styles, node),
            space_before: layout_units(look.space_before),
            space_after: layout_units(look.space_after),
            lines,
            line_height,
            turned_length: None,
            ..Self::default()
        }
    }

    pub(crate) fn estimated_height(&self) -> f32 {
        self.height_with(self.lines as f32 * self.line_height)
    }

    pub(crate) fn height_with(&self, text: f32) -> f32 {
        self.space_before + text + self.space_after
    }
}

pub(crate) fn is_caption(styles: &ResolvedStyles, node: &Node) -> bool {
    styles.built_in_base(styles.displayed(node.style)) == StyleRef::Caption
}

pub(crate) fn estimated_line_height(look: &ParagraphLook, size: f32) -> f32 {
    line_spacing(look).line_height(size * NATURAL_LINE)
}

struct Column {
    start: f32,
    end: f32,
    width: f32,
    first_line: f32,
}

impl Column {
    fn of(styles: &ResolvedStyles, look: &ParagraphLook, node: &Node, room: &Room) -> Self {
        let available = room.width;
        if room.turned.is_some() {
            return Self {
                start: 0.0,
                end: 0.0,
                width: available.max(NARROWEST_TEXT),
                first_line: 0.0,
            };
        }
        let levels = node.list().map_or(0, |item| item.level + 1);
        let body = layout_units(styles.paragraph(StyleRef::Body).font_size);
        let mut indents = [look.indent_start, look.indent_end].map(layout_units);
        indents[0] += f32::from(levels) * INDENT_PER_LEVEL * body;
        let wanted: f32 = indents.iter().sum();
        let room = available * LARGEST_INDENT_SHARE;
        let share = if wanted > room { room / wanted } else { 1.0 };
        let [start, end] = indents.map(|indent| indent * share);
        let width = (available - start - end).max(NARROWEST_TEXT);
        let widest = (width * LARGEST_INDENT_SHARE).max(-start);
        let first_line = if levels > 0 {
            0.0
        } else {
            layout_units(look.first_line_indent).clamp(-start, widest)
        };
        Self {
            start,
            end,
            width,
            first_line,
        }
    }
}

fn layout_style(look: &ParagraphLook, column: &Column) -> LayoutStyle {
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
        first_line_indent: column.first_line,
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
