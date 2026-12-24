#![allow(clippy::unwrap_used)]

mod support;

use scribe_text::{
    FontSources, Fonts, LayoutStyle, ParagraphLayout, SpanStyle, StyledSpan, Typesetter,
};
use std::sync::Arc;
use support::tiny_font::text_font;
use support::{layout, run_at, runs_of, span};

const SENTENCE: &str = "河水笔直地穿过城市，守桥人的工钱是盐";
const IN_BOTH: &str = "河水笔直地穿城市，守人的工是。はがと";
const ONLY_CHINESE: &str = "过桥钱盐";
const HAN: [u8; 4] = *b"Hani";

fn japanese_font() -> Vec<u8> {
    text_font("Japanese", IN_BOTH)
}

fn chinese_font() -> Vec<u8> {
    text_font("Chinese", &format!("{IN_BOTH}{ONLY_CHINESE}"))
}

fn bundled() -> Fonts {
    Fonts::new(FontSources::Bundled)
}

fn han_fonts() -> Typesetter {
    Typesetter::new(
        bundled()
            .with_fallback_font(japanese_font(), HAN, "ja")
            .with_fallback_font(chinese_font(), HAN, "zh-TW"),
    )
}

fn written(typesetter: &mut Typesetter, text: &str, spans: &[StyledSpan]) -> ParagraphLayout {
    typesetter.lay_out(text, &LayoutStyle::default(), spans, None)
}

fn is_drawn_in(paragraph: &ParagraphLayout, offset: u32, font: &[u8]) -> bool {
    (*run_at(paragraph, offset).font.bytes).as_ref() == font
}

fn has_a_box(paragraph: &ParagraphLayout) -> bool {
    runs_of(paragraph)
        .iter()
        .any(|run| run.glyphs.iter().any(|glyph| glyph.glyph == 0))
}

fn in_language(start: u32, end: u32, language: &str) -> StyledSpan {
    let style = SpanStyle {
        language: Some(Arc::from(language)),
        ..SpanStyle::default()
    };
    span(start, end, style)
}

#[test]
fn a_text_that_one_font_lacks_much_of_is_drawn_in_the_next_one_as_a_whole() {
    let paragraph = written(&mut han_fonts(), SENTENCE, &[]);
    assert!(!has_a_box(&paragraph));
    for offset in 0..paragraph.len().0 {
        assert!(is_drawn_in(&paragraph, offset, &chinese_font()), "{offset}");
    }
}

#[test]
fn a_rare_character_alone_comes_from_another_font() {
    let text = format!("{}盐", "河水直地".repeat(5));
    let paragraph = written(&mut han_fonts(), &text, &[]);
    assert!(!has_a_box(&paragraph));
    assert!(is_drawn_in(&paragraph, 0, &japanese_font()));
    assert!(is_drawn_in(&paragraph, 19, &japanese_font()));
    assert!(is_drawn_in(&paragraph, 20, &chinese_font()));
}

#[test]
fn the_language_of_the_text_decides_which_font_comes_first() {
    let mut typesetter = han_fonts();
    let text = "河水直地";
    let paragraph = written(&mut typesetter, text, &[in_language(0, 2, "zh-TW")]);
    assert!(is_drawn_in(&paragraph, 0, &chinese_font()));
    assert!(is_drawn_in(&paragraph, 2, &japanese_font()));
}

#[test]
fn kana_beside_it_makes_han_text_japanese() {
    let fonts = bundled()
        .with_fallback_font(chinese_font(), HAN, "zh-CN")
        .with_fallback_font(japanese_font(), HAN, "ja");
    let mut typesetter = Typesetter::new(fonts);
    let chinese = written(&mut typesetter, "河水", &[]);
    assert!(is_drawn_in(&chinese, 0, &chinese_font()));
    let japanese = written(&mut typesetter, "河と水", &[]);
    assert!(is_drawn_in(&japanese, 0, &japanese_font()));
}

#[test]
fn any_installed_font_is_better_than_a_box() {
    let consonant = text_font("A Consonant", "กค");
    let whole = text_font("Whole", "กค\u{E49}☥");
    let fonts = bundled()
        .with_font(consonant.clone())
        .with_font(whole.clone());
    let mut typesetter = Typesetter::new(fonts);
    let text = "word ค ก\u{E49} ☥";
    let paragraph = written(&mut typesetter, text, &[]);
    assert!(!has_a_box(&paragraph));
    assert!(is_drawn_in(&paragraph, 5, &consonant));
    assert!(is_drawn_in(&paragraph, 7, &whole));
    assert!(is_drawn_in(&paragraph, 8, &whole));
    assert!(is_drawn_in(&paragraph, 10, &whole));
}

#[test]
fn symbols_look_the_same_on_every_system() {
    const SYMBOLS: &str = "•◦▪✓★☃♔⚀";
    let of_the_system = text_font("Segoe UI Symbol", SYMBOLS);
    let mut typesetter = Typesetter::new(bundled().with_font(of_the_system.clone()));
    let paragraph = written(&mut typesetter, SYMBOLS, &[]);
    assert!(!has_a_box(&paragraph));
    for offset in 0..paragraph.len().0 {
        assert!(!is_drawn_in(&paragraph, offset, &of_the_system), "{offset}");
    }
}

#[test]
fn symbols_that_are_emoji_by_default_keep_the_emoji_font() {
    let emoji = written(&mut Typesetter::with_bundled_fonts(), "👍⌚⚽⏰★", &[]);
    let key = |offset| run_at(&emoji, offset).font.key;
    assert!((1..4).all(|offset| key(offset) == key(0)));
    assert_ne!(key(4), key(0));
}

#[test]
fn a_box_stands_for_what_no_font_has() {
    let paragraph = written(&mut han_fonts(), "河龘", &[]);
    assert!(has_a_box(&paragraph));
    assert!(is_drawn_in(&paragraph, 0, &japanese_font()));
}

#[test]
fn fallback_fonts_change_nothing_about_other_text_or_the_height_of_lines() {
    let text = "Plain words, другие слова, שלום and مرحبا — “quoted” text.";
    let with_more = han_fonts().lay_out(text, &LayoutStyle::default(), &[], Some(200.0));
    let usual = layout(text, 200.0);
    assert_eq!(with_more.lines().len(), usual.lines().len());
    for (one, other) in with_more.lines().iter().zip(usual.lines()) {
        assert_eq!((one.start, one.end), (other.start, other.end));
        assert_eq!(one.runs.len(), other.runs.len());
        assert_eq!(one.height, other.height);
    }
    let mut typesetter = han_fonts();
    let plain = written(&mut typesetter, "word", &[]);
    let mixed = written(&mut typesetter, "word 河", &[]);
    assert_eq!(mixed.height(), plain.height());
}
