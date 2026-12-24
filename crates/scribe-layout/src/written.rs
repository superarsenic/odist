use crate::units::layout_units;
use scribe_core::style::{LineSpacingRule, ParagraphLook};
use scribe_core::{Alignment, CharOffset, ColorChoice, Look, Marks, Node, ResolvedStyles};
use scribe_text::{
    LayoutStyle, LineSpacing, LineSpacingMode, ParagraphLayout, SpanStyle, StyledSpan,
    TextAlignment, Typesetter,
};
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

#[derive(Debug)]
pub struct WrittenParagraph {
    layout: ParagraphLayout,
    left: f32,
    space_before: f32,
    space_after: f32,
    insertion: Option<Insertion>,
    paints: Vec<PaintChoice>,
}

impl WrittenParagraph {
    pub(crate) fn new(
        typesetter: &mut Typesetter,
        styles: &ResolvedStyles,
        node: &Node,
        available: f32,
        insertion: Option<Insertion>,
    ) -> Self {
        let look = &*styles.paragraph_of(node);
        let column = Column::of(look, available);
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
            space_before: layout_units(look.space_before),
            space_after: layout_units(look.space_after),
            insertion,
            paints,
        }
    }

    pub fn layout(&self) -> &ParagraphLayout {
        &self.layout
    }

    pub fn left(&self) -> f32 {
        self.left
    }

    pub fn space_before(&self) -> f32 {
        self.space_before
    }

    pub fn space_after(&self) -> f32 {
        self.space_after
    }

    pub fn height(&self) -> f32 {
        self.space_before + self.layout.height() + self.space_after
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
    pub(crate) own_columns: Option<u8>,
    pub(crate) starts_page: bool,
    pub(crate) keeps_with_next: bool,
    pub(crate) width: f32,
    pub(crate) space_before: f32,
    pub(crate) space_after: f32,
    pub(crate) lines: usize,
    pub(crate) line_height: f32,
}

impl Shape {
    pub(crate) fn of(
        styles: &ResolvedStyles,
        node: &Node,
        width_of: impl Fn(Option<u8>) -> f32,
    ) -> Self {
        if node.is_container() {
            let own_columns = node.columns();
            return Self {
                own_columns,
                width: width_of(own_columns),
                ..Self::default()
            };
        }
        let look = &*styles.paragraph_of(node);
        let own_columns = Some(look.columns).filter(|&columns| columns > 0);
        let width = width_of(own_columns);
        let size = layout_units(look.font_size);
        let written = node.text_length() as f32 * size * AVERAGE_ADVANCE;
        Self {
            own_columns,
            starts_page: look.starts_page,
            keeps_with_next: look.keep_with_next,
            width,
            space_before: layout_units(look.space_before),
            space_after: layout_units(look.space_after),
            lines: (written / Column::of(look, width).width).ceil().max(1.0) as usize,
            line_height: line_spacing(look).line_height(size * NATURAL_LINE),
        }
    }

    pub(crate) fn estimated_height(&self) -> f32 {
        self.space_before + self.lines as f32 * self.line_height + self.space_after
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
