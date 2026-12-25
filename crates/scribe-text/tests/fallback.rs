#![allow(clippy::unwrap_used)]

mod support;

use scribe_text::{
    BUNDLED_FIXED_WIDTH, BUNDLED_SERIF, FontSources, Fonts, LayoutStyle, LineSpacing,
    LineSpacingMode, ParagraphLayout, SpanStyle, StyledSpan, Typesetter,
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

fn is_drawn_in_the_math_font(paragraph: &ParagraphLayout, offset: u32) -> bool {
    let sum = written(&mut Typesetter::with_bundled_fonts(), "∑", &[]);
    run_at(paragraph, offset).font.key == run_at(&sum, 0).font.key
}

#[test]
fn mathematical_signs_and_arrows_have_a_font_and_keep_the_height_of_lines() {
    let ranges = [
        '\u{2190}'..='\u{22FF}',
        '\u{27C0}'..='\u{27FF}',
        '\u{2900}'..='\u{2AFF}',
    ];
    let signs: String = ranges.into_iter().flatten().collect();
    let mut typesetter = Typesetter::with_bundled_fonts();
    for family in [BUNDLED_SERIF, BUNDLED_FIXED_WIDTH] {
        for mode in [LineSpacingMode::Proportional, LineSpacingMode::Leading] {
            let style = LayoutStyle {
                family: family.into(),
                line_spacing: LineSpacing { mode, value: 1.0 },
                ..LayoutStyle::default()
            };
            let mut lay_out = |text: &str| typesetter.lay_out(text, &style, &[], None);
            let plain = lay_out("word");
            let shown = lay_out(&signs);
            assert!(!has_a_box(&shown), "{family}");
            for (offset, sign) in (0..).zip(signs.chars()) {
                let run = run_at(&shown, offset);
                let place = offset - run.start.0;
                let drawn = run.clusters.iter().filter(|cluster| **cluster == place);
                assert_eq!(drawn.count(), 1, "{family}: {sign}");
            }
            assert_eq!(shown.height(), plain.height(), "{family} {mode:?}");
            assert_eq!(shown.lines()[0].baseline, plain.lines()[0].baseline);
        }
    }
}

#[test]
fn signs_beside_a_text_font_come_from_the_math_font_and_not_from_the_fixed_width_one() {
    const SIGNS: &str = "→⇒≤≠∑∞∈⟨⟩";
    let mut typesetter = Typesetter::with_bundled_fonts();
    let paragraph = written(&mut typesetter, SIGNS, &[]);
    for offset in 0..paragraph.len().0 {
        assert!(is_drawn_in_the_math_font(&paragraph, offset), "{offset}");
    }
    let fixed = LayoutStyle {
        family: BUNDLED_FIXED_WIDTH.into(),
        ..LayoutStyle::default()
    };
    let paragraph = typesetter.lay_out("→x≤", &fixed, &[], None);
    let key = |offset| run_at(&paragraph, offset).font.key;
    assert_eq!((key(0), key(2)), (key(1), key(1)));
}

#[test]
fn letters_and_digits_never_come_from_the_math_font() {
    let ranges = [
        '0'..='z',
        'À'..='ž',
        'Α'..='ώ',
        'А'..='я',
        'א'..='ת',
        'ء'..='ي',
    ];
    let mut typesetter = Typesetter::with_bundled_fonts();
    for family in [
        BUNDLED_SERIF,
        BUNDLED_FIXED_WIDTH,
        "Noto Naskh Arabic",
        "None such",
    ] {
        let style = LayoutStyle {
            family: family.into(),
            ..LayoutStyle::default()
        };
        for letters in ranges.clone() {
            for character in letters.filter(|character| character.is_alphanumeric()) {
                let text = format!("∑{character}∞");
                let paragraph = typesetter.lay_out(&text, &style, &[], None);
                assert!(
                    !is_drawn_in_the_math_font(&paragraph, 1),
                    "{family}: {text}"
                );
            }
        }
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
