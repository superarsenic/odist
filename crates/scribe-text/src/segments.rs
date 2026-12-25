use crate::faces::{FaceRequest, Faces};
use crate::fallback::WantedFont;
use crate::graphemes::{CharMap, Graphemes, as_u32};
use crate::style::{LayoutStyle, ObjectBox, StyledSpan};
use icu_properties::CodePointSetData;
use icu_properties::props::EmojiPresentation;
use scribe_core::{Look, OBJECT_CHARACTER};
use std::sync::Arc;

const SMALL_CAPITAL_SCALE: f32 = 0.78;
const RAISED_TEXT_SCALE: f32 = 0.65;
const SUPERSCRIPT_RISE: f32 = 0.35;
const SUBSCRIPT_DROP: f32 = 0.15;
const SMALLEST_SIZE: f32 = 0.01;
const EMOJI_VARIATION: char = '\u{FE0F}';
const FIRST_POSSIBLE_EMOJI: char = '\u{200D}';

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SegmentStyle {
    pub(crate) face: FaceRequest,
    pub(crate) look: Look,
    pub(crate) paint: u32,
    pub(crate) size: f32,
    pub(crate) letter_spacing: f32,
    pub(crate) object: Option<ObjectBox>,
}

impl SegmentStyle {
    fn of_paragraph(style: &LayoutStyle) -> Self {
        Self {
            face: FaceRequest {
                family: style.family.clone(),
                bold: style.look.contains(Look::BOLD),
                italic: style.look.contains(Look::ITALIC),
                emoji: false,
                fallback: None,
            },
            look: style.look,
            paint: 0,
            size: style.size.max(SMALLEST_SIZE),
            letter_spacing: style.letter_spacing,
            object: None,
        }
    }

    fn of_span(span: &StyledSpan, paragraph: &LayoutStyle) -> Self {
        let look = paragraph.look | span.style.look;
        Self {
            face: FaceRequest {
                family: span
                    .style
                    .family
                    .clone()
                    .unwrap_or_else(|| paragraph.family.clone()),
                bold: look.contains(Look::BOLD),
                italic: look.contains(Look::ITALIC),
                emoji: false,
                fallback: None,
            },
            look,
            paint: span.style.paint,
            size: span.style.size.unwrap_or(paragraph.size).max(SMALLEST_SIZE),
            letter_spacing: span
                .style
                .letter_spacing
                .unwrap_or(paragraph.letter_spacing),
            object: span.style.object,
        }
    }

    pub(crate) fn raised_scale(&self) -> f32 {
        if self.look.contains(Look::SUPERSCRIPT) || self.look.contains(Look::SUBSCRIPT) {
            RAISED_TEXT_SCALE
        } else {
            1.0
        }
    }

    pub(crate) fn baseline_shift(&self) -> f32 {
        if self.look.contains(Look::SUPERSCRIPT) {
            -SUPERSCRIPT_RISE * self.size
        } else if self.look.contains(Look::SUBSCRIPT) {
            SUBSCRIPT_DROP * self.size
        } else {
            0.0
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Segment {
    pub(crate) start: u32,
    pub(crate) end: u32,
    pub(crate) style: SegmentStyle,
    pub(crate) reduced: bool,
}

impl Segment {
    pub(crate) fn drawn_size(&self) -> f32 {
        let reduction = if self.reduced {
            SMALL_CAPITAL_SCALE
        } else {
            1.0
        };
        self.style.size * self.style.raised_scale() * reduction
    }
}

pub(crate) struct StyledText {
    pub(crate) text: String,
    readable: Vec<char>,
    pub(crate) chars: CharMap,
    pub(crate) graphemes: Graphemes,
    pub(crate) segments: Vec<Segment>,
    pub(crate) paragraph: SegmentStyle,
}

#[derive(Clone, PartialEq, Eq)]
struct CharacterChoice {
    style: usize,
    emoji: bool,
    reduced: bool,
    is_object: bool,
    fallback: Option<Arc<str>>,
}

impl StyledText {
    pub(crate) fn new(
        source: &str,
        paragraph: &LayoutStyle,
        spans: &[StyledSpan],
        faces: &mut Faces,
    ) -> Self {
        let source_chars = CharMap::of(source);
        let graphemes = Graphemes::of(source, &source_chars);
        let own = SegmentStyle::of_paragraph(paragraph);
        let styles: Vec<SegmentStyle> = std::iter::once(own.clone())
            .chain(
                spans
                    .iter()
                    .map(|span| SegmentStyle::of_span(span, paragraph)),
            )
            .collect();
        let style_of = style_of_each_character(spans, source_chars.len());
        let emoji = emoji_characters(source, &graphemes, faces);

        let mut text = String::with_capacity(source.len());
        let mut readable = Vec::with_capacity(source_chars.len() as usize);
        let mut is_reduced = Vec::with_capacity(source_chars.len() as usize);
        for (index, character) in source.chars().enumerate() {
            let style = style_of.get(index).copied().unwrap_or(0);
            let (shown, reduced) = shown_character(character, &styles[style], faces);
            text.push(shown);
            readable.push(if reduced { character } else { shown });
            is_reduced.push(reduced);
        }
        let mut fallbacks = fallback_fonts(&text, &graphemes, faces, |index| {
            let style = style_of.get(index).copied().unwrap_or(0);
            let in_colour = emoji.get(index).copied().unwrap_or(false);
            (!in_colour).then(|| WantedFont {
                family: &styles[style].face.family,
                language: style
                    .checked_sub(1)
                    .and_then(|span| spans[span].style.language.as_deref()),
            })
        });

        let mut segments: Vec<Segment> = Vec::new();
        let mut previous = None;
        for ((index, character), reduced) in source.chars().enumerate().zip(is_reduced) {
            let style = style_of.get(index).copied().unwrap_or(0);
            let choice = CharacterChoice {
                style,
                emoji: emoji.get(index).copied().unwrap_or(false),
                reduced,
                is_object: character == OBJECT_CHARACTER && styles[style].object.is_some(),
                fallback: fallbacks.get_mut(index).and_then(Option::take),
            };
            let position = as_u32(index);
            match segments.last_mut() {
                Some(segment) if previous.as_ref() == Some(&choice) => segment.end = position + 1,
                _ => segments.push(segment_of(position, &choice, &styles[style])),
            }
            previous = Some(choice);
        }
        let is_read_as_shown = text.chars().eq(readable.iter().copied());
        Self {
            chars: CharMap::of(&text),
            readable: if is_read_as_shown {
                Vec::new()
            } else {
                readable
            },
            text,
            graphemes,
            segments,
            paragraph: own,
        }
    }

    pub(crate) fn readable_text(&self, start: u32, end: u32) -> Arc<str> {
        let readable = self.readable.get(start as usize..end as usize);
        readable.map_or_else(
            || self.text[self.chars.byte_at(start)..self.chars.byte_at(end)].into(),
            |characters| characters.iter().collect::<String>().into(),
        )
    }

    pub(crate) fn segment_at(&self, offset: u32) -> usize {
        self.segments
            .partition_point(|segment| segment.end <= offset)
            .min(self.segments.len().saturating_sub(1))
    }

    pub(crate) fn segments_in(&self, start: u32, end: u32) -> &[Segment] {
        let first = self
            .segments
            .partition_point(|segment| segment.end <= start);
        let last = self.segments.partition_point(|segment| segment.start < end);
        &self.segments[first..last.max(first)]
    }
}

fn segment_of(position: u32, choice: &CharacterChoice, style: &SegmentStyle) -> Segment {
    let mut style = style.clone();
    style.face.emoji = choice.emoji;
    style.face.fallback.clone_from(&choice.fallback);
    if !choice.is_object {
        style.object = None;
    }
    Segment {
        start: position,
        end: position + 1,
        style,
        reduced: choice.reduced,
    }
}

fn fallback_fonts<'a>(
    text: &str,
    graphemes: &Graphemes,
    faces: &mut Faces,
    wanted: impl Fn(usize) -> Option<WantedFont<'a>>,
) -> Vec<Option<Arc<str>>> {
    faces
        .fallbacks
        .of_each_character(&mut faces.fonts, text, graphemes, wanted)
}

fn style_of_each_character(spans: &[StyledSpan], length: u32) -> Vec<usize> {
    if spans.is_empty() {
        return Vec::new();
    }
    let mut style_of = vec![0; length as usize];
    for (index, span) in spans.iter().enumerate() {
        let end = span.end.0.min(length) as usize;
        let start = (span.start.0 as usize).min(end);
        style_of[start..end].fill(index + 1);
    }
    style_of
}

fn emoji_characters(source: &str, graphemes: &Graphemes, faces: &mut Faces) -> Vec<bool> {
    if source
        .chars()
        .all(|character| character < FIRST_POSSIBLE_EMOJI)
    {
        return Vec::new();
    }
    let presentation = CodePointSetData::new::<EmojiPresentation>();
    let characters: Vec<char> = source.chars().collect();
    let mut emoji = vec![false; characters.len()];
    let mut start = 0;
    while start < characters.len() {
        let end = graphemes.next(as_u32(start)) as usize;
        let grapheme = &characters[start..end];
        let is_wanted = presentation.contains(grapheme[0]) || grapheme.contains(&EMOJI_VARIATION);
        let in_colour = is_wanted && faces.fallbacks.has_emoji(&mut faces.fonts, grapheme[0]);
        emoji[start..end].fill(in_colour);
        start = end;
    }
    emoji
}

fn shown_character(character: char, style: &SegmentStyle, faces: &mut Faces) -> (char, bool) {
    let all_caps = style.look.contains(Look::ALL_CAPS);
    let small_caps = style.look.contains(Look::SMALL_CAPS);
    if !(all_caps || small_caps) || !character.is_lowercase() {
        return (character, false);
    }
    let Some(capital) = single_capital(character) else {
        return (character, false);
    };
    if all_caps {
        return (capital, false);
    }
    if faces.draws_small_capital(&style.face, character) {
        (character, false)
    } else {
        (capital, true)
    }
}

fn single_capital(character: char) -> Option<char> {
    let mut capitals = character.to_uppercase();
    let capital = capitals.next()?;
    (capitals.next().is_none() && capital != character).then_some(capital)
}
