#![allow(dead_code, clippy::unwrap_used)]

pub mod emoji_font;

use emoji_font::emoji_font;
use scribe_core::{CharOffset, Look};
use scribe_scene::{Color, FontData, Point};
use scribe_text::{
    FontSources, Fonts, LayoutLine, LayoutStyle, Paint, ParagraphLayout, SpanStyle, StyledSpan,
    TextAlignment, TextRun, Typesetter, synthetic_novel,
};
use std::cell::RefCell;

pub const TOLERANCE: f32 = 0.05;

thread_local! {
    static TYPESETTER: RefCell<Typesetter> = RefCell::new(Typesetter::new(fonts_with_emoji()));
}

pub fn fonts_with_emoji() -> Fonts {
    Fonts::new(FontSources::Bundled).with_emoji_font(emoji_font())
}

pub fn build(
    text: &str,
    style: &LayoutStyle,
    spans: &[StyledSpan],
    width: Option<f32>,
) -> ParagraphLayout {
    TYPESETTER.with_borrow_mut(|typesetter| typesetter.lay_out(text, style, spans, width))
}

pub fn layout(text: &str, width: f32) -> ParagraphLayout {
    build(text, &LayoutStyle::default(), &[], Some(width))
}

pub fn aligned(text: &str, alignment: TextAlignment, width: f32) -> ParagraphLayout {
    let style = LayoutStyle {
        alignment,
        ..LayoutStyle::default()
    };
    build(text, &style, &[], Some(width))
}

pub fn styled(text: &str, spans: &[StyledSpan]) -> ParagraphLayout {
    build(text, &LayoutStyle::default(), spans, None)
}

pub fn span(start: u32, end: u32, style: SpanStyle) -> StyledSpan {
    StyledSpan {
        start: CharOffset(start),
        end: CharOffset(end),
        style,
    }
}

pub fn looking(look: Look) -> SpanStyle {
    SpanStyle {
        look,
        ..SpanStyle::default()
    }
}

pub fn single_paragraph(words: usize) -> String {
    synthetic_novel(words, 7).join(" ")
}

pub fn char_len(text: &str) -> u32 {
    u32::try_from(text.chars().count()).unwrap()
}

pub fn position_of(text: &str, part: &str) -> CharOffset {
    CharOffset(char_len(&text[..text.find(part).unwrap()]))
}

pub fn char_at(text: &str, offset: CharOffset) -> char {
    text.chars().nth(offset.0 as usize).unwrap()
}

pub fn trimmed_end(text: &str, line: &LayoutLine) -> CharOffset {
    let characters: Vec<char> = text.chars().collect();
    let mut end = line.end.0;
    while end > line.start.0 && characters[end as usize - 1].is_whitespace() {
        end -= 1;
    }
    CharOffset(end)
}

pub fn runs_of(paragraph: &ParagraphLayout) -> Vec<&TextRun> {
    paragraph
        .lines()
        .iter()
        .flat_map(|line| &line.runs)
        .collect()
}

pub fn glyphs_of(paragraph: &ParagraphLayout) -> Vec<u32> {
    runs_of(paragraph)
        .iter()
        .flat_map(|run| run.glyphs.iter().map(|glyph| glyph.glyph))
        .collect()
}

pub fn font_at(paragraph: &ParagraphLayout, offset: u32) -> FontData {
    run_at(paragraph, offset).font.clone()
}

pub fn run_at(paragraph: &ParagraphLayout, offset: u32) -> &TextRun {
    runs_of(paragraph)
        .into_iter()
        .find(|run| (run.start.0..run.end.0).contains(&offset))
        .unwrap()
}

pub fn require_round_trip(paragraph: &ParagraphLayout) {
    let mut offset = CharOffset(0);
    loop {
        let caret = paragraph.caret(offset);
        let middle = Point {
            x: caret.x,
            y: caret.top + caret.height / 2.0,
        };
        assert_eq!(paragraph.hit_test(middle), offset, "caret {caret:?}");
        if offset == paragraph.len() {
            break;
        }
        offset = paragraph.next_grapheme(offset);
    }
}

pub fn assert_near(actual: f32, expected: f32, tolerance: f32) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "{actual} is not within {tolerance} of {expected}"
    );
}

pub fn black(_: u32) -> Paint {
    Paint {
        text: Color::BLACK,
        highlight: None,
    }
}

fn table_of<'a>(font: &'a [u8], tag: &[u8; 4]) -> &'a [u8] {
    let (records, _) = font[12..].as_chunks::<16>();
    let record = records.iter().find(|record| &record[..4] == tag);
    let start = long_at(record.unwrap(), 8);
    &font[start..]
}

fn long_at(bytes: &[u8], index: usize) -> usize {
    u32::from_be_bytes(bytes[index..index + 4].try_into().unwrap()) as usize
}

fn word_at(bytes: &[u8], index: usize) -> usize {
    usize::from(u16::from_be_bytes([bytes[index], bytes[index + 1]]))
}

pub fn has_outline(font: &FontData, glyph: u32) -> bool {
    const LOCATION_FORMAT: usize = 50;
    let bytes = (*font.bytes).as_ref();
    let locations = table_of(bytes, b"loca");
    let has_long_locations = word_at(table_of(bytes, b"head"), LOCATION_FORMAT) == 1;
    let location = |glyph: usize| {
        if has_long_locations {
            long_at(locations, 4 * glyph)
        } else {
            2 * word_at(locations, 2 * glyph)
        }
    };
    location(glyph as usize + 1) > location(glyph as usize)
}
