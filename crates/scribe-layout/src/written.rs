use crate::looks::{Looks, ParagraphLook};
use scribe_core::{Alignment, CharOffset, ColorChoice, Look, Marks, Node};
use scribe_text::{LayoutStyle, ParagraphLayout, SpanStyle, StyledSpan, TextAlignment, Typesetter};
use std::sync::Arc;

const PIXELS_PER_POINT: f32 = 96.0 / 72.0;
const TENTHS: f32 = 10.0;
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
        looks: &Looks,
        node: &Node,
        available: f32,
        insertion: Option<Insertion>,
    ) -> Self {
        let look = looks.paragraph(node.style);
        let column = Column::of(look, available);
        let mut paints = Vec::new();
        let spans = styled_spans(looks, look, node, insertion.as_ref(), &mut paints);
        let layout = typesetter.lay_out(
            &shown_text(node, insertion.as_ref()),
            &layout_style(look, node, &column),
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
            space_before: look.space_before,
            space_after: look.space_after,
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

pub(crate) fn estimated_height(looks: &Looks, node: &Node, available: f32) -> f32 {
    let look = looks.paragraph(node.style);
    let written = node.text_length() as f32 * look.size * AVERAGE_ADVANCE;
    let lines = (written / Column::of(look, available).width)
        .ceil()
        .max(1.0);
    let line = look.line_spacing.line_height(look.size * NATURAL_LINE);
    look.space_before + lines * line + look.space_after
}

struct Column {
    start: f32,
    end: f32,
    width: f32,
}

impl Column {
    fn of(look: &ParagraphLook, available: f32) -> Self {
        let wanted = look.indent_start + look.indent_end;
        let room = available * LARGEST_INDENT_SHARE;
        let share = if wanted > room { room / wanted } else { 1.0 };
        let (start, end) = (look.indent_start * share, look.indent_end * share);
        Self {
            start,
            end,
            width: (available - start - end).max(NARROWEST_TEXT),
        }
    }
}

fn layout_style(look: &ParagraphLook, node: &Node, column: &Column) -> LayoutStyle {
    let widest = (column.width * LARGEST_INDENT_SHARE).max(-column.start);
    LayoutStyle {
        size: look.size,
        line_spacing: look.line_spacing,
        look: look.look,
        letter_spacing: look.letter_spacing,
        family: look.family.clone(),
        alignment: match node.alignment() {
            Alignment::Start => look.alignment,
            Alignment::ExplicitStart => TextAlignment::Start,
            Alignment::Center => TextAlignment::Center,
            Alignment::End => TextAlignment::End,
            Alignment::Justify => TextAlignment::Justify,
        },
        first_line_indent: look.first_line_indent.clamp(-column.start, widest),
    }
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
    looks: &Looks,
    look: &ParagraphLook,
    node: &Node,
    insertion: Option<&Insertion>,
    paints: &mut Vec<PaintChoice>,
) -> Vec<StyledSpan> {
    let mut spans = Vec::new();
    let mut start = 0;
    for run in node.text().map_or(&[][..], |text| text.runs()) {
        let end = start + run.length;
        if run.marks != Marks::default() {
            let style = span_style(looks, look, &run.marks, paints);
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

fn span_style(
    looks: &Looks,
    paragraph: &ParagraphLook,
    marks: &Marks,
    paints: &mut Vec<PaintChoice>,
) -> SpanStyle {
    let named = looks.character(marks.style).cloned().unwrap_or_default();
    let link = marks.link.is_some();
    let paint = PaintChoice {
        color: marks.color,
        highlight: marks.highlight,
        link,
    };
    let look = marks.look | named.look;
    SpanStyle {
        look: if link { look | Look::UNDERLINE } else { look },
        paint: paint_number(paints, paint),
        family: marks.font.clone().or(named.family),
        size: marks
            .size_tenths
            .map(|tenths| f32::from(tenths) / TENTHS * PIXELS_PER_POINT)
            .or(named.size)
            .filter(|&size| size != paragraph.size),
        letter_spacing: named.letter_spacing,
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
