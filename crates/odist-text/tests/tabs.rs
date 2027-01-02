mod support;

use odist_core::{CharOffset, Look};
use odist_text::{LayoutStyle, ParagraphLayout, TabAlignment, TabPlace, Tabs, TextAlignment};
use support::*;

const WIDTH: f32 = 400.0;

fn tabbed(places: &[(f32, TabAlignment)]) -> LayoutStyle {
    let places = places
        .iter()
        .map(|&(at, alignment)| TabPlace { at, alignment });
    LayoutStyle {
        tabs: Tabs {
            places: places.collect(),
            distance: 50.0,
            before_text: 0.0,
        },
        ..LayoutStyle::default()
    }
}

fn written(text: &str, style: &LayoutStyle) -> ParagraphLayout {
    build(text, style, &[], Some(WIDTH))
}

fn x_of(paragraph: &ParagraphLayout, text: &str, part: &str) -> f32 {
    paragraph.caret(position_of(text, part)).x
}

fn end_x(paragraph: &ParagraphLayout) -> f32 {
    paragraph.caret(paragraph.len()).x
}

#[test]
fn text_after_a_tab_stands_at_the_next_stop() {
    let text = "a\tb\tc\td";
    let style = tabbed(&[(70.0, TabAlignment::Start), (210.0, TabAlignment::Start)]);
    let paragraph = written(text, &style);
    assert_eq!(paragraph.lines().len(), 1);
    assert_near(x_of(&paragraph, text, "b"), 70.0, TOLERANCE);
    assert_near(x_of(&paragraph, text, "c"), 210.0, TOLERANCE);
    assert_near(x_of(&paragraph, text, "d"), 250.0, TOLERANCE);
    require_round_trip(&paragraph);
}

#[test]
fn text_can_be_centred_on_a_stop_or_end_at_it_or_have_its_decimal_there() {
    let text = "a\tmiddle";
    let paragraph = written(text, &tabbed(&[(200.0, TabAlignment::Center)]));
    let middle = f32::midpoint(x_of(&paragraph, text, "middle"), end_x(&paragraph));
    assert_near(middle, 200.0, TOLERANCE);
    let text = "Work\t2019 to 2024";
    for at in [300.0, WIDTH, 900.0] {
        let paragraph = written(text, &tabbed(&[(at, TabAlignment::End)]));
        assert_eq!(paragraph.lines().len(), 1, "{at}");
        assert_near(end_x(&paragraph), at.min(WIDTH), TOLERANCE);
    }
    for text in ["a\t3.5", "a\t1200.25 kg"] {
        let paragraph = written(text, &tabbed(&[(200.0, TabAlignment::Decimal)]));
        assert_near(x_of(&paragraph, text, "."), 200.0, TOLERANCE);
    }
}

#[test]
fn a_tab_without_room_begins_the_next_line() {
    let text = "\t\t\t\t\t\t\t\t\t\tend";
    let paragraph = written(text, &tabbed(&[]));
    assert_eq!(paragraph.lines().len(), 2);
    assert_eq!(paragraph.lines()[1].start, CharOffset(8));
    assert_near(x_of(&paragraph, text, "end"), 100.0, TOLERANCE);
    let words = "word ".repeat(40);
    let text = format!("{words}\tlast {words}\tlast {words}");
    let paragraph = written(&text, &tabbed(&[(150.0, TabAlignment::Start)]));
    for line in paragraph.lines() {
        let end = paragraph.caret(trimmed_end(&text, line)).x;
        assert!(end <= WIDTH + TOLERANCE);
    }
    require_round_trip(&paragraph);
}

#[test]
fn long_text_at_a_stop_wraps_at_the_width() {
    let text = format!("Name\t{}", "word ".repeat(30));
    for alignment in [
        TabAlignment::Start,
        TabAlignment::Center,
        TabAlignment::End,
        TabAlignment::Decimal,
    ] {
        let paragraph = written(&text, &tabbed(&[(250.0, alignment)]));
        assert!(paragraph.lines().len() > 2);
        for line in paragraph.lines() {
            let end = paragraph.caret(trimmed_end(&text, line)).x;
            assert!(end <= WIDTH + TOLERANCE, "{alignment:?}");
        }
    }
}

#[test]
fn a_hanging_indent_is_a_stop_of_its_own_and_stops_count_from_the_edge_of_the_text() {
    let text = "1.\tThe first of several";
    let mut style = tabbed(&[(200.0, TabAlignment::Start)]);
    style.first_line_indent = -30.0;
    style.tabs.before_text = 30.0;
    let paragraph = written(text, &style);
    assert_near(x_of(&paragraph, text, "1."), -30.0, TOLERANCE);
    assert_near(x_of(&paragraph, text, "The"), 0.0, TOLERANCE);
    style.first_line_indent = 0.0;
    let paragraph = written(text, &style);
    assert_near(x_of(&paragraph, text, "The"), 170.0, TOLERANCE);
}

#[test]
fn a_line_break_begins_again_at_the_first_stop() {
    let text = "a\tb\u{2028}c\td";
    let text = text.replace('\u{2028}', &odist_core::LINE_BREAK.to_string());
    let paragraph = written(&text, &tabbed(&[(120.0, TabAlignment::Start)]));
    assert_eq!(paragraph.lines().len(), 2);
    for part in ["b", "d"] {
        assert_near(x_of(&paragraph, &text, part), 120.0, TOLERANCE);
    }
}

#[test]
fn a_right_to_left_paragraph_counts_its_stops_from_the_right() {
    let text = "שלום\tעולם";
    let paragraph = written(text, &tabbed(&[(150.0, TabAlignment::Start)]));
    assert_near(x_of(&paragraph, text, "עולם"), WIDTH - 150.0, TOLERANCE);
}

#[test]
fn only_the_words_after_the_last_tab_are_spread_in_justified_text() {
    let text = format!("one two\t{}", "several words ".repeat(20));
    let mut style = tabbed(&[(150.0, TabAlignment::Start)]);
    let plain = written(&text, &style);
    style.alignment = TextAlignment::Justify;
    let justified = written(&text, &style);
    for part in ["two", "several"] {
        let (one, other) = (x_of(&plain, &text, part), x_of(&justified, &text, part));
        assert_near(one, other, TOLERANCE);
    }
    let end = justified.caret(trimmed_end(&text, &justified.lines()[0])).x;
    assert_near(end, WIDTH, TOLERANCE);
}

#[test]
fn a_tab_shows_nothing_and_an_underline_goes_on_below_it() {
    let paragraph = written("a\tb", &tabbed(&[]));
    let space = glyphs_of(&written(" ", &tabbed(&[])))[0];
    assert_eq!(glyphs_of(&paragraph)[1], space);
    let mut style = tabbed(&[(90.0, TabAlignment::Start)]);
    style.look = Look::UNDERLINE;
    let paragraph = written("a\tb", &style);
    assert_eq!(runs_of(&paragraph).len(), 1);
    let run = run_at(&paragraph, 1);
    assert!(run.underline.is_some() && run.width > 90.0);
}
