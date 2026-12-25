mod support;

use scribe_core::{CharOffset, Look};
use scribe_scene::{Color, Point, Rectangle};
use scribe_text::{
    BUNDLED_FIXED_WIDTH, BUNDLED_SERIF, LayoutStyle, Paint, SpanStyle, TextAlignment,
};
use support::*;

const ORIGIN: Point = Point { x: 100.0, y: 50.0 };

#[test]
fn a_line_becomes_glyph_runs_at_the_place_it_is_put() {
    let paragraph = layout(&single_paragraph(40), 300.0);
    let line = &paragraph.lines()[2];
    let runs = paragraph.glyph_runs(2, ORIGIN, black);
    assert_eq!(runs.len(), line.runs.len());
    assert_near(runs[0].origin.x, ORIGIN.x, 0.01);
    let baseline = line.baseline - line.top;
    assert_near(runs[0].origin.y, ORIGIN.y + baseline, 0.001);
    assert!(baseline > 0.0 && baseline < line.height);
    let first = paragraph.glyph_runs(0, ORIGIN, black);
    assert_eq!(first[0].origin.y, runs[0].origin.y);
}

#[test]
fn a_glyph_run_carries_font_bytes_text_and_clusters() {
    let paragraph = styled("né office 👍!", &[span(1, 2, looking(Look::BOLD))]);
    let runs = paragraph.glyph_runs(0, ORIGIN, black);
    let text: String = runs.iter().map(|run| &*run.text).collect();
    assert_eq!(text, "né office 👍!");
    for run in &runs {
        assert!((*run.font.bytes).as_ref().len() > 1000);
        assert_eq!(run.glyphs.len(), run.clusters.len());
        let characters = char_len(&run.text);
        assert!(run.clusters.iter().all(|&cluster| cluster < characters));
    }
}

#[test]
fn small_capitals_carry_the_typed_letters_and_all_capitals_those_on_the_page() {
    for (family, look) in [
        (BUNDLED_SERIF, Look::SMALL_CAPS),
        (BUNDLED_FIXED_WIDTH, Look::SMALL_CAPS),
        ("Noto Naskh Arabic", Look::SMALL_CAPS),
        (BUNDLED_FIXED_WIDTH, Look::ALL_CAPS),
        (BUNDLED_SERIF, Look::ALL_CAPS),
        (BUNDLED_SERIF, Look::ALL_CAPS | Look::SMALL_CAPS),
    ] {
        let style = LayoutStyle {
            family: family.into(),
            look,
            ..LayoutStyle::default()
        };
        for (typed, capitals) in [("Small ı ß words", "SMALL I ß WORDS"), ("Ünï ⱥb", "ÜNÏ ȺB")]
        {
            let paragraph = build(typed, &style, &[], None);
            let runs = paragraph.glyph_runs(0, Point::default(), colours);
            let text: String = runs.iter().map(|run| &*run.text).collect();
            let all_capitals = look.contains(Look::ALL_CAPS);
            let expected = if all_capitals { capitals } else { typed };
            assert_eq!(text, expected, "{family} {look:?}");
            for (run, laid_out) in runs.iter().zip(&paragraph.lines()[0].runs) {
                let length = laid_out.end.0 - laid_out.start.0;
                assert_eq!(run.text.chars().count(), length as usize);
                assert!(run.clusters.iter().all(|cluster| *cluster < length));
            }
        }
    }
}

#[test]
fn clusters_of_right_to_left_text_fall_from_left_to_right() {
    let paragraph = layout("مرحبا", 400.0);
    let runs = paragraph.glyph_runs(0, ORIGIN, black);
    assert_eq!(runs.len(), 1);
    assert_eq!(&*runs[0].text, "مرحبا");
    assert!(runs[0].clusters.is_sorted_by(|left, right| left >= right));
    for character in 0..5 {
        let right = paragraph.caret(CharOffset(character)).x;
        let left = paragraph.caret(CharOffset(character + 1)).x;
        let is_inside = |x: f32| x >= left - 1.0 && x <= right + 1.0;
        let drawn = runs[0].glyphs.iter().zip(&*runs[0].clusters);
        assert!(
            drawn
                .filter(|(_, cluster)| **cluster == character)
                .any(|(glyph, _)| is_inside(runs[0].origin.x - ORIGIN.x + glyph.x))
        );
    }
}

fn painted(paint: u32, look: Look) -> SpanStyle {
    SpanStyle {
        look,
        paint,
        ..SpanStyle::default()
    }
}

fn colours(paint: u32) -> Paint {
    let red = Color::rgb(200, 0, 0);
    let yellow = Color::rgb(255, 255, 0);
    Paint {
        text: if paint == 1 { red } else { Color::BLACK },
        highlight: (paint == 2).then_some(yellow),
    }
}

#[test]
fn paint_numbers_become_colours_when_a_line_is_drawn() {
    let paragraph = styled("ab", &[span(1, 2, painted(1, Look::default()))]);
    let runs = paragraph.glyph_runs(0, ORIGIN, colours);
    assert_eq!(runs[0].color, Color::BLACK);
    assert_eq!(runs[1].color, Color::rgb(200, 0, 0));
}

#[test]
fn underlines_continue_across_a_change_of_font() {
    let paragraph = styled(
        "one two three",
        &[
            span(0, 4, looking(Look::UNDERLINE)),
            span(4, 7, looking(Look::UNDERLINE | Look::ITALIC)),
        ],
    );
    let strokes = paragraph.decorations(0, ORIGIN, black).strokes;
    assert_eq!(strokes.len(), 1);
    assert_near(strokes[0].area.x, ORIGIN.x, 0.01);
    let end = ORIGIN.x + paragraph.caret(CharOffset(7)).x;
    assert_near(strokes[0].area.right(), end, 0.01);
    let baseline = ORIGIN.y + paragraph.lines()[0].baseline;
    assert!(strokes[0].area.y > baseline);
}

#[test]
fn highlights_fill_the_line_height_and_stay_in_the_column() {
    let text = "highlighted text that wraps  onto more lines";
    let end = char_len(text);
    let style = scribe_text::LayoutStyle::default();
    let spans = [span(0, end, painted(2, Look::default()))];
    let paragraph = build(text, &style, &spans, Some(120.0));
    assert!(paragraph.lines().len() > 2);
    for (index, line) in paragraph.lines().iter().enumerate() {
        let highlights = paragraph.decorations(index, ORIGIN, colours).highlights;
        assert_eq!(highlights.len(), 1);
        let area = highlights[0].area;
        assert_eq!((area.y, area.height), (ORIGIN.y, line.height));
        assert!(area.right() <= ORIGIN.x + 120.0 + 0.01);
    }
}

fn selection(text: &str, from: u32, to: u32, continues: bool) -> Vec<Rectangle> {
    aligned(text, TextAlignment::Start, 200.0)
        .selection_rectangles(CharOffset(from)..CharOffset(to), continues)
}

#[test]
fn a_selection_inside_a_line_spans_from_caret_to_caret() {
    let paragraph = layout("some words", 200.0);
    let areas = selection("some words", 2, 7, false);
    assert_eq!(areas.len(), 1);
    assert_near(areas[0].x, paragraph.caret(CharOffset(2)).x, 0.01);
    assert_near(areas[0].right(), paragraph.caret(CharOffset(7)).x, 0.01);
    assert_eq!(areas[0].height, paragraph.height());
    assert!(selection("some words", 3, 3, false).is_empty());
}

#[test]
fn a_selection_that_goes_on_reaches_the_edge_of_the_column() {
    let areas = selection("one\u{2028}two", 1, 5, false);
    assert_eq!(areas.len(), 2);
    assert_near(areas[0].right(), 200.0, 0.01);
    assert!(areas[1].right() < 100.0);
    let whole = selection("one", 0, 3, true);
    assert_near(whole[0].right(), 200.0, 0.01);
    assert!(selection("one", 0, 3, false)[0].right() < 100.0);
    assert_near(selection("", 0, 0, true)[0].width, 200.0, 0.01);
}

#[test]
fn a_selection_across_directions_covers_only_what_is_selected() {
    let text = "abc سلام def";
    let paragraph = layout(text, 400.0);
    let selected = CharOffset(1)..CharOffset(6);
    let areas = paragraph.selection_rectangles(selected, false);
    assert_eq!(areas.len(), 2);
    let arabic = run_at(&paragraph, 5);
    let covered: f32 = areas.iter().map(|area| area.width).sum();
    let latin = paragraph.caret(CharOffset(3)).x - paragraph.caret(CharOffset(1)).x;
    assert!(covered > latin && covered < latin + arabic.width + 10.0);
    assert!(areas[1].x > arabic.x + 0.01);
}
