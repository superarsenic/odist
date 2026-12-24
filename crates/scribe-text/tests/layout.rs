mod support;

use scribe_core::{CharOffset, Look};
use scribe_scene::Point;
use scribe_text::{
    BUNDLED_FIXED_WIDTH, BUNDLED_SERIF, FontSources, Fonts, LayoutStyle, LineSpacing,
    LineSpacingMode, ObjectBox, SpanStyle, StyledSpan, TextAlignment, Typesetter,
    mixed_script_sample,
};
use support::tiny_font::text_font;
use support::*;

#[test]
fn an_empty_paragraph_has_one_line_of_positive_height() {
    let paragraph = layout("", 400.0);
    assert_eq!(paragraph.lines().len(), 1);
    assert!(paragraph.height() > 0.0);
    assert_eq!(paragraph.height(), layout("a", 400.0).height());
    assert_eq!(paragraph.caret(CharOffset(0)).x, 0.0);
    assert_eq!(
        paragraph.hit_test(Point { x: 100.0, y: 5.0 }),
        CharOffset(0)
    );
}

#[test]
fn lines_cover_a_paragraph_contiguously_and_respect_the_width() {
    let text = single_paragraph(300);
    let width = 320.0;
    let paragraph = layout(&text, width);
    let lines = paragraph.lines();
    assert!(lines.len() > 5);
    assert_eq!(lines[0].start, CharOffset(0));
    assert_eq!(lines[lines.len() - 1].end.0, char_len(&text));
    for pair in lines.windows(2) {
        assert_eq!(pair[0].end, pair[1].start);
        assert_near(pair[0].bottom(), pair[1].top, 0.001);
    }
    for line in lines {
        let end = line.runs[line.runs.len() - 1].right();
        let hanging = paragraph.caret(trimmed_end(&text, line)).x;
        assert!(hanging <= width + TOLERANCE && end > 0.0);
    }
}

#[test]
fn caret_and_hit_test_round_trip_on_wrapped_prose() {
    require_round_trip(&layout(&single_paragraph(200), 300.0));
}

#[test]
fn caret_and_hit_test_round_trip_on_left_to_right_samples() {
    let samples = mixed_script_sample();
    for index in [0, 4, 5, 6] {
        require_round_trip(&layout(samples[index], 260.0));
    }
}

#[test]
fn a_right_to_left_paragraph_is_right_aligned_and_runs_right_to_left() {
    for text in [mixed_script_sample()[1], "שלום עולם, זהו טקסט לדוגמה."] {
        let paragraph = layout(text, 400.0);
        assert!(paragraph.is_right_to_left());
        let start = paragraph.caret(CharOffset(0)).x;
        assert_near(start, 400.0, TOLERANCE);
        assert!(paragraph.caret(paragraph.len()).x < start);
        require_round_trip(&paragraph);
    }
}

#[test]
fn a_mixed_direction_line_places_runs_in_visual_order() {
    for (text, start) in [
        ("the word سلام means peace", "س"),
        ("the word שלום means peace", "ש"),
    ] {
        let paragraph = layout(text, 1000.0);
        assert_eq!(paragraph.lines().len(), 1);
        let runs = &paragraph.lines()[0].runs;
        let turned = runs.iter().position(|run| run.right_to_left).unwrap();
        assert!(turned > 0 && turned + 1 < runs.len());
        let first = position_of(text, start);
        let second = CharOffset(first.0 + 1);
        assert!(paragraph.caret(second).x < paragraph.caret(first).x);
    }
}

#[test]
fn the_bundled_fonts_cover_every_sample_without_missing_glyphs() {
    for sample in mixed_script_sample() {
        assert!(!glyphs_of(&layout(sample, 600.0)).contains(&0), "{sample}");
    }
}

#[test]
fn emoji_use_the_colour_font_and_stay_one_grapheme() {
    let family = "👩‍👩‍👧‍👦";
    let paragraph = layout(family, 400.0);
    assert_eq!(paragraph.next_grapheme(CharOffset(0)), paragraph.len());
    assert_eq!(paragraph.previous_grapheme(paragraph.len()), CharOffset(0));
    assert_eq!(glyphs_of(&paragraph).len(), 1);
    let emoji = font_at(&paragraph, 0).key;
    for text in ["👍🏽", "🇫🇮", "1️⃣", "❤️"] {
        assert_eq!(font_at(&layout(text, 400.0), 0).key, emoji, "{text}");
    }
    for text in ["1", "a"] {
        assert_ne!(font_at(&layout(text, 400.0), 0).key, emoji, "{text}");
    }
}

#[test]
fn emoji_do_not_change_the_height_of_a_line() {
    let plain = layout("a b", 400.0);
    for text in ["a 👍🏽", "👩‍👩‍👧‍👦"] {
        let paragraph = layout(text, 400.0);
        assert_eq!(paragraph.height(), plain.height(), "{text}");
        let baseline = paragraph.lines()[0].baseline;
        assert_eq!(baseline, plain.lines()[0].baseline, "{text}");
    }
}

const EMOJI_NO_FONT_KNOWS: &str = "\u{E000}\u{FE0F}";

#[test]
fn an_unknown_emoji_is_a_visible_box_in_a_line_of_the_same_height() {
    const MISSING: u32 = 0;
    let paragraph = layout(EMOJI_NO_FONT_KNOWS, 400.0);
    assert_eq!(paragraph.height(), layout("a b", 400.0).height());
    assert_eq!(paragraph.next_grapheme(CharOffset(0)), paragraph.len());
    assert!(has_outline(&font_at(&paragraph, 0), MISSING));
    assert!(glyphs_of(&paragraph).contains(&MISSING));
    let width = paragraph.lines()[0].width / LayoutStyle::default().size;
    assert!((0.4..1.3).contains(&width), "{width}");
}

#[test]
fn only_emoji_the_bundled_font_lacks_come_from_the_font_of_the_system() {
    let of_the_system = text_font("System Emoji", &format!("👍{EMOJI_NO_FONT_KNOWS}"));
    let fonts = Fonts::new(FontSources::Bundled).with_emoji_font(of_the_system.clone());
    let mut typesetter = Typesetter::new(fonts);
    let mut is_of_the_system = |text: &str| {
        let paragraph = typesetter.lay_out(text, &LayoutStyle::default(), &[], None);
        (*font_at(&paragraph, 0).bytes).as_ref() == of_the_system
    };
    assert!(is_of_the_system(EMOJI_NO_FONT_KNOWS));
    assert!(!is_of_the_system("👍"));
}

#[test]
fn combining_marks_stay_with_their_base_character() {
    let paragraph = layout("e\u{301}x", 400.0);
    assert_eq!(paragraph.next_grapheme(CharOffset(0)), CharOffset(2));
    assert!(!paragraph.is_grapheme_boundary(CharOffset(1)));
}

#[test]
fn an_unbreakable_word_is_broken_at_grapheme_boundaries() {
    let text = "Supercalifragilisticexpialidociousandthensomemoretoforceanemergencybreak";
    let paragraph = layout(text, 150.0);
    assert!(paragraph.lines().len() > 2);
    for line in paragraph.lines() {
        assert!(line.end > line.start);
        assert!(line.width <= 150.0 + TOLERANCE);
    }
    require_round_trip(&paragraph);
}

#[test]
fn ligatures_get_one_caret_stop_per_character() {
    let paragraph = layout("office", 400.0);
    for offset in 0..6 {
        let here = paragraph.caret(CharOffset(offset)).x;
        assert!(here < paragraph.caret(CharOffset(offset + 1)).x);
    }
}

#[test]
fn word_navigation_stops_at_word_boundaries() {
    let paragraph = layout("hello brave world", 400.0);
    let end = paragraph.len();
    assert_eq!(paragraph.next_word(CharOffset(0)), CharOffset(5));
    assert_eq!(paragraph.previous_word(end), CharOffset(12));
    assert_eq!(paragraph.previous_word(CharOffset(0)), CharOffset(0));
    assert_eq!(paragraph.next_word(end), end);
}

#[test]
fn word_starts_are_the_stops_of_next_word_that_hold_text() {
    let samples = mixed_script_sample().map(|text| text.to_string());
    let others = ["", "   ", "  two  spaces ", "a\u{2028}b", "👍🏽 x👩‍👩‍👧y"].map(String::from);
    for text in samples.into_iter().chain(others) {
        let paragraph = layout(&text, 300.0);
        let letters: Vec<char> = text.chars().collect();
        let mut stops = vec![CharOffset(0)];
        while stops[stops.len() - 1] < paragraph.len() {
            stops.push(paragraph.next_word(stops[stops.len() - 1]));
        }
        for pair in stops.windows(2) {
            assert!(pair[0] < pair[1]);
            assert_eq!(paragraph.previous_word(pair[1]), pair[0]);
            for between in pair[0].0..pair[1].0 {
                assert_eq!(paragraph.next_word(CharOffset(between)), pair[1]);
                assert_eq!(paragraph.previous_word(CharOffset(between + 1)), pair[0]);
            }
        }
        let holds_text = |stop: &CharOffset| {
            letters
                .get(stop.0 as usize)
                .is_some_and(|letter| !letter.is_whitespace())
        };
        let expected: Vec<CharOffset> = stops.into_iter().filter(holds_text).collect();
        assert_eq!(paragraph.word_starts().collect::<Vec<_>>(), expected);
    }
}

#[test]
fn word_starts_skip_spaces() {
    let paragraph = layout(" hello  brave world ", 400.0);
    let starts: Vec<u32> = paragraph.word_starts().map(|start| start.0).collect();
    assert_eq!(starts, [1, 8, 14]);
}

#[test]
fn a_space_after_an_emoji_is_as_wide_as_any_other() {
    let paragraph = layout("👍 x", 400.0);
    let emoji = font_at(&paragraph, 0).key;
    assert_ne!(font_at(&paragraph, 1).key, emoji);
    let plain = layout("a x", 400.0);
    let width = |paragraph: &scribe_text::ParagraphLayout| {
        paragraph.caret(CharOffset(2)).x - paragraph.caret(CharOffset(1)).x
    };
    assert_near(width(&paragraph), width(&plain), 0.001);
}

#[test]
fn paragraphs_align_to_the_start_centre_or_end() {
    let width = 400.0;
    let left = |alignment| aligned("A short line", alignment, width).lines()[0].runs[0].x;
    let right = |alignment| aligned("A short line", alignment, width).lines()[0].runs[0].right();
    assert_near(left(TextAlignment::Start), 0.0, TOLERANCE);
    assert_near(right(TextAlignment::End), width, TOLERANCE);
    let centered = left(TextAlignment::Center);
    assert_near(centered, width - right(TextAlignment::Center), TOLERANCE);
    assert!(centered > 100.0);
    let paragraph = aligned("A short line", TextAlignment::Center, width);
    assert_eq!(paragraph.hit_test_line(0, centered + 1.0), CharOffset(0));
    assert_near(paragraph.caret(CharOffset(0)).x, centered, TOLERANCE);
}

#[test]
fn trailing_spaces_at_a_wrap_do_not_shift_aligned_lines() {
    let text = "The storm had been building since noon and the sea was grey";
    let end = aligned(text, TextAlignment::End, 260.0);
    assert!(end.lines().len() > 1);
    let before_space = CharOffset(end.lines()[0].end.0 - 1);
    assert_near(end.caret(before_space).x, 260.0, TOLERANCE);
    let center = aligned(text, TextAlignment::Center, 260.0);
    let line = &center.lines()[0];
    let right = center.caret(CharOffset(line.end.0 - 1)).x;
    assert_near(line.runs[0].x, 260.0 - right, TOLERANCE);
}

#[test]
fn justified_lines_fill_the_column_except_where_text_ends() {
    let width = 260.0;
    let text =
        single_paragraph(60) + " broken\u{2028}then more words follow until this line wraps again";
    let start = aligned(&text, TextAlignment::Start, width);
    let justified = aligned(&text, TextAlignment::Justify, width);
    assert_eq!(justified.lines().len(), start.lines().len());
    let mut stretched = 0;
    for (line, plain) in justified.lines().iter().zip(start.lines()) {
        assert_eq!((line.start, line.end), (plain.start, plain.end));
        assert_near(line.runs[0].x, 0.0, TOLERANCE);
        let before_end = CharOffset(line.end.0 - 1);
        let text_ends = line.end == justified.len() || char_at(&text, before_end) == '\u{2028}';
        let end = trimmed_end(&text, line);
        let has_spaces = (line.start.0..end.0).any(|at| char_at(&text, CharOffset(at)) == ' ');
        if text_ends {
            assert_near(line.width, plain.width, TOLERANCE);
        } else if has_spaces {
            stretched += 1;
            assert_near(justified.caret(end).x, width, TOLERANCE);
        }
    }
    assert!(stretched > 3);
}

#[test]
fn justified_glyphs_carets_and_clicks_agree() {
    let latin = "The storm had been building since noon and the sea was grey and loud";
    let arabic = "مرحبا بالعالم هذا نص تجريبي طويل يمتد على عدة أسطر حتى يلتف النص مرتين";
    let hebrew = "הסערה התחזקה מאז הצהריים והים היה אפור ורועש";
    for text in [latin, arabic, hebrew] {
        let justified = aligned(text, TextAlignment::Justify, 200.0);
        assert!(justified.lines().len() > 1);
        require_round_trip(&justified);
        for run in &justified.lines()[0].runs {
            assert_eq!(run.glyphs.len(), run.clusters.len());
            for (glyph, cluster) in run.glyphs.iter().zip(&*run.clusters) {
                if !run.right_to_left {
                    let caret = justified.caret(CharOffset(run.start.0 + cluster)).x;
                    assert_near(run.x + glyph.x, caret, 1.5);
                }
            }
        }
    }
}

#[test]
fn an_empty_aligned_paragraph_puts_the_caret_where_text_will_start() {
    let x = |alignment| aligned("", alignment, 300.0).caret(CharOffset(0)).x;
    assert_eq!(x(TextAlignment::Start), 0.0);
    assert_eq!(x(TextAlignment::Center), 150.0);
    assert_eq!(x(TextAlignment::End), 300.0);
}

#[test]
fn bold_and_italic_spans_use_the_matching_faces() {
    let paragraph = styled(
        "plain bold italic both",
        &[
            span(6, 10, looking(Look::BOLD)),
            span(11, 17, looking(Look::ITALIC)),
            span(18, 22, looking(Look::BOLD | Look::ITALIC)),
        ],
    );
    let faces: Vec<_> = [0, 7, 12, 19]
        .map(|offset| font_at(&paragraph, offset))
        .into();
    for (index, face) in faces.iter().enumerate() {
        assert!(!face.embolden && face.slant_degrees == 0.0);
        assert!(faces[..index].iter().all(|other| other.key != face.key));
    }
    let whole = LayoutStyle {
        look: Look::BOLD,
        ..LayoutStyle::default()
    };
    assert_eq!(font_at(&build("b", &whole, &[], None), 0), faces[1]);
}

#[test]
fn bold_text_in_a_variable_font_carries_its_coordinates() {
    let fixed = |look| {
        let style = LayoutStyle {
            family: BUNDLED_FIXED_WIDTH.into(),
            look,
            ..LayoutStyle::default()
        };
        font_at(&build("code", &style, &[], None), 0)
    };
    let (regular, bold) = (fixed(Look::default()), fixed(Look::BOLD));
    assert_eq!(regular.key, bold.key);
    assert_ne!(regular.coordinates, bold.coordinates);
    assert!(bold.coordinates[0] > 0);
}

#[test]
fn a_font_without_an_italic_is_slanted() {
    let paragraph = styled("مرحبا", &[span(0, 5, looking(Look::ITALIC))]);
    assert!(font_at(&paragraph, 0).slant_degrees > 0.0);
}

#[test]
fn all_caps_shows_capitals_without_changing_offsets() {
    let caps = styled("shout", &[span(0, 5, looking(Look::ALL_CAPS))]);
    assert_eq!(glyphs_of(&caps), glyphs_of(&styled("SHOUT", &[])));
    assert_eq!(caps.len(), CharOffset(5));
    let third = caps.caret(CharOffset(3)).x;
    assert_eq!(caps.hit_test_line(0, third + 0.5), CharOffset(3));
    let turkish = styled("aıb", &[span(0, 3, looking(Look::ALL_CAPS))]);
    assert_eq!(turkish.len(), CharOffset(3));
    assert_eq!(turkish.shown_text(), "AIB");
    require_round_trip(&turkish);
}

#[test]
fn small_caps_use_the_small_capitals_of_the_font() {
    let small = glyphs_of(&styled("Small", &[span(0, 5, looking(Look::SMALL_CAPS))]));
    let plain = glyphs_of(&styled("Small", &[]));
    let upper = glyphs_of(&styled("SMALL", &[]));
    assert_eq!(small.len(), 5);
    assert_eq!(small[0], upper[0]);
    assert_ne!(small[1], plain[1]);
    assert_ne!(small[1], upper[1]);
}

#[test]
fn small_caps_are_smaller_capitals_where_the_font_has_none() {
    let style = |look| LayoutStyle {
        family: BUNDLED_FIXED_WIDTH.into(),
        look,
        ..LayoutStyle::default()
    };
    let small = build("Sm", &style(Look::SMALL_CAPS), &[], None);
    let upper = build("SM", &style(Look::default()), &[], None);
    assert_eq!(glyphs_of(&small), glyphs_of(&upper));
    let runs = runs_of(&small);
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[0].size, 18.0);
    assert!(runs[1].size < 18.0);
}

#[test]
fn underlined_spans_report_a_visible_underline_below_the_baseline() {
    let paragraph = styled("under this", &[span(6, 10, looking(Look::UNDERLINE))]);
    let runs = runs_of(&paragraph);
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[0].underline, None);
    let underline = runs[1].underline.unwrap();
    assert!(underline.offset > 0.0);
    assert!(underline.thickness >= 1.0);
}

#[test]
fn an_unknown_family_falls_back_to_the_bundled_serif() {
    let style = LayoutStyle {
        family: "No Such Font Family".into(),
        ..LayoutStyle::default()
    };
    let paragraph = build("Ab", &style, &[], None);
    assert_eq!(font_at(&paragraph, 0), font_at(&styled("Ab", &[]), 0));
    assert_eq!(paragraph.height(), styled("Ab", &[]).height());
}

#[test]
fn part_of_a_paragraph_can_use_another_family() {
    let fixed = SpanStyle {
        family: Some(BUNDLED_FIXED_WIDTH.into()),
        ..SpanStyle::default()
    };
    let paragraph = styled("abcd 1234 efgh", &[span(5, 9, fixed)]);
    let serif = font_at(&paragraph, 0);
    for offset in [4, 9, 10] {
        assert_eq!(font_at(&paragraph, offset), serif);
    }
    for offset in [5, 8] {
        assert_ne!(font_at(&paragraph, offset), serif);
    }
    assert_eq!(LayoutStyle::default().family.as_ref(), BUNDLED_SERIF);
}

#[test]
fn letter_spacing_separates_graphemes_without_splitting_them() {
    let text = "office e\u{301}t";
    let spacing = 5.0;
    let style = LayoutStyle {
        letter_spacing: spacing,
        ..LayoutStyle::default()
    };
    let plain = styled(text, &[]);
    let spaced = build(text, &style, &[], None);
    let mut graphemes = 0;
    let mut offset = CharOffset(0);
    while offset < spaced.len() {
        let next = spaced.next_grapheme(offset);
        assert!(spaced.caret(next).x > spaced.caret(offset).x + spacing);
        graphemes += 1;
        offset = next;
    }
    assert_eq!(graphemes, 9);
    let added = spaced.lines()[0].width - plain.lines()[0].width;
    assert_near(added, spacing * 9.0, 3.0);
}

#[test]
fn letter_spacing_can_differ_within_a_paragraph() {
    let width = |letter_spacing| {
        let style = LayoutStyle {
            letter_spacing: 2.0,
            ..LayoutStyle::default()
        };
        let spans = [span(
            1,
            3,
            SpanStyle {
                letter_spacing,
                ..SpanStyle::default()
            },
        )];
        build("abcd", &style, &spans, None).lines()[0].width
    };
    assert_near(width(Some(7.0)) - width(None), 10.0, 1.0);
    assert_near(width(None) - width(Some(0.0)), 4.0, 1.0);
}

#[test]
fn exact_line_spacing_gives_every_line_the_same_height() {
    let style = LayoutStyle {
        line_spacing: LineSpacing {
            mode: LineSpacingMode::Exactly,
            value: 15.0,
        },
        ..LayoutStyle::default()
    };
    let paragraph = build(&single_paragraph(60), &style, &[], Some(300.0));
    assert!(paragraph.lines().len() > 2);
    assert!(paragraph.lines().iter().all(|line| line.height == 15.0));
    let lines = paragraph.lines().len() as f32;
    assert_near(paragraph.height(), 15.0 * lines, 0.01);
}

#[test]
fn fallback_fonts_change_the_line_height_only_with_at_least() {
    let with = |text: &str, mode, value| {
        let style = LayoutStyle {
            line_spacing: LineSpacing { mode, value },
            ..LayoutStyle::default()
        };
        build(text, &style, &[], None)
    };
    let mixed = "word مرحبا 👍";
    for (mode, value) in [
        (LineSpacingMode::Proportional, 1.0),
        (LineSpacingMode::Leading, 2.0),
        (LineSpacingMode::Exactly, 20.0),
    ] {
        let (plain, mixed) = (with("word", mode, value), with(mixed, mode, value));
        assert_eq!(plain.height(), mixed.height());
        assert_eq!(plain.lines()[0].baseline, mixed.lines()[0].baseline);
    }
    let plain = with("word", LineSpacingMode::AtLeast, 1.0);
    let grown = with(mixed, LineSpacingMode::AtLeast, 1.0);
    assert!(grown.height() > plain.height());
}

#[test]
fn a_line_separator_ends_the_line_without_drawing_anything() {
    let paragraph = layout("one\u{2028}two", 1000.0);
    let lines = paragraph.lines();
    assert_eq!(lines.len(), 2);
    assert_eq!((lines[0].start, lines[0].end.0), (CharOffset(0), 4));
    assert_eq!((lines[1].start.0, lines[1].end.0), (4, 7));
    assert_eq!(glyphs_of(&paragraph).len(), 6);
    assert_near(lines[0].width, layout("one", 1000.0).lines()[0].width, 0.01);
    assert_eq!(paragraph.line_end(0), CharOffset(3));
    assert_eq!(paragraph.line_start(1), CharOffset(4));
    assert_eq!(paragraph.line_end(1), CharOffset(7));
    require_round_trip(&paragraph);
}

#[test]
fn a_line_separator_at_the_end_opens_an_empty_last_line() {
    let paragraph = layout("verse\u{2028}", 1000.0);
    let lines = paragraph.lines();
    assert_eq!(lines.len(), 2);
    assert_eq!((lines[1].start.0, lines[1].end.0), (6, 6));
    assert!(lines[1].top > lines[0].top);
    assert_eq!(paragraph.caret(CharOffset(6)).top, lines[1].top);
}

#[test]
fn typing_spaces_at_the_end_of_a_line_visibly_moves_something_after_two() {
    let width = 120.0;
    for alignment in [
        TextAlignment::Start,
        TextAlignment::Center,
        TextAlignment::End,
    ] {
        let state = |text: &str| {
            let paragraph = aligned(text, alignment, width);
            let caret = paragraph.caret(paragraph.len());
            (caret.x, caret.top, paragraph.caret(CharOffset(0)).x)
        };
        let mut text = String::from("word");
        let mut previous = state(&text);
        let mut stuck = 0;
        for typed in 0..200 {
            text.push(' ');
            let lines = aligned(&text, alignment, width).lines().len();
            if alignment != TextAlignment::Start && lines > 1 {
                break;
            }
            let current = state(&text);
            stuck = if current == previous { stuck + 1 } else { 0 };
            assert!(stuck <= 2, "{alignment:?} after {} spaces", typed + 1);
            previous = current;
        }
        let least = if alignment == TextAlignment::Start {
            4
        } else {
            1
        };
        assert!(aligned(&text, alignment, width).lines().len() > least);
    }
}

#[test]
fn centred_text_moves_by_half_a_space_for_each_trailing_space_after_two() {
    let start = |spaces: usize| {
        let text = format!("word{}", " ".repeat(spaces));
        let paragraph = aligned(&text, TextAlignment::Center, 200.0);
        assert_eq!(paragraph.lines().len(), 1);
        paragraph.caret(CharOffset(0)).x
    };
    let half_a_space = (layout("a b", 200.0).caret(CharOffset(2)).x
        - layout("a b", 200.0).caret(CharOffset(1)).x)
        / 2.0;
    assert_near(start(2), start(0), 0.01);
    for spaces in 3..20 {
        assert_near(start(spaces - 1) - start(spaces), half_a_space, 0.01);
    }
}

#[test]
fn the_last_two_spaces_of_a_line_hang_and_no_line_ends_earlier() {
    let space = layout("  ", 200.0).lines()[0].width / 2.0;
    let mut wrapped_inside_a_gap = 0;
    for spaces in 1..90 {
        for ending in ["", "end", "\u{2028}", "\u{2028}end"] {
            for (alignment, first_line_indent) in [
                (TextAlignment::Start, 0.0),
                (TextAlignment::Center, 20.0),
                (TextAlignment::Justify, 0.0),
            ] {
                let style = LayoutStyle {
                    alignment,
                    first_line_indent,
                    ..LayoutStyle::default()
                };
                let text = format!("some words{}{ending}", " ".repeat(spaces));
                let gap = 10..10 + u32::try_from(spaces).unwrap();
                let natural = layout("some words", 1000.0).lines()[0].width;
                let paragraph = build(&text, &style, &[], Some(130.0));
                let lines = paragraph.lines();
                assert!(lines.windows(2).all(|pair| pair[0].end == pair[1].start));
                for line in lines.iter().filter(|line| gap.contains(&line.end.0)) {
                    let (words, room) = if line.start.0 == 0 {
                        (natural, 130.0 - first_line_indent)
                    } else {
                        (0.0, 130.0)
                    };
                    let gap_start = line.start.0.max(gap.start);
                    let visible = words + (line.end.0 - gap_start) as f32 * space - 2.0 * space;
                    assert!(visible <= room + 0.01, "{text:?}");
                    assert!(visible + space > room - 0.01, "{text:?}");
                    wrapped_inside_a_gap += 1;
                }
                let last = lines[lines.len() - 1].end;
                assert_eq!(last, paragraph.len());
                if ending == "\u{2028}" {
                    assert_eq!(lines[lines.len() - 1].start, last);
                    assert_ne!(lines[lines.len() - 2].start.0 + 1, last.0);
                }
            }
        }
    }
    assert!(wrapped_inside_a_gap > 100);
}

#[test]
fn one_or_two_spaces_at_a_wrap_never_indent_the_next_line() {
    for gap in [" ", "  "] {
        let mut text = String::new();
        for word in 0..40 {
            text.push_str(if word % 3 == 0 { "sentence." } else { "word" });
            text.push_str(gap);
        }
        text.push_str("end");
        for width in 80..200 {
            for line in layout(&text, width as f32).lines() {
                assert_ne!(char_at(&text, line.start), ' ', "width {width}");
            }
        }
    }
}

#[test]
fn the_caret_stays_inside_the_column_around_a_long_run_of_spaces() {
    let text = format!("one two three four five six seven{}end", " ".repeat(80));
    let paragraph = layout(&text, 120.0);
    for offset in 0..=paragraph.len().0 {
        assert!(paragraph.caret(CharOffset(offset)).x <= 120.0);
    }
}

#[test]
fn part_of_a_line_can_have_its_own_size() {
    let sized = |size| SpanStyle {
        size: Some(size),
        ..SpanStyle::default()
    };
    let plain = styled("small big small", &[]);
    let mixed = styled("small big small", &[span(6, 9, sized(36.0))]);
    let runs = runs_of(&mixed);
    let sizes: Vec<f32> = runs.iter().map(|run| run.size).collect();
    assert_eq!(sizes, [18.0, 36.0, 18.0]);
    let middle = plain.caret(CharOffset(9)).x - plain.caret(CharOffset(6)).x;
    assert_near(runs[1].width, 2.0 * middle, 0.5);
    assert_near(mixed.height(), 2.0 * plain.height(), 1.0);
    let small = styled("small", &[span(0, 5, sized(9.0))]);
    assert_near(small.height(), plain.height() / 2.0, 1.0);
}

#[test]
fn raised_and_lowered_text_is_small_and_keeps_the_line_height() {
    let plain = styled("a2b2", &[]);
    let paragraph = styled(
        "a2b2",
        &[
            span(1, 2, looking(Look::SUPERSCRIPT)),
            span(3, 4, looking(Look::SUBSCRIPT)),
        ],
    );
    let runs = runs_of(&paragraph);
    assert_eq!(runs.len(), 4);
    assert!(runs[1].size < runs[0].size * 0.8);
    assert!(runs[1].glyphs[0].y < runs[0].glyphs[0].y);
    assert_eq!(runs[3].size, runs[1].size);
    assert!(runs[3].glyphs[0].y > runs[2].glyphs[0].y);
    assert_eq!(paragraph.height(), plain.height());
    assert_eq!(paragraph.lines()[0].baseline, plain.lines()[0].baseline);
    assert!(paragraph.lines()[0].width < plain.lines()[0].width);
}

#[test]
fn struck_text_has_a_line_above_the_baseline_that_follows_raised_text() {
    let paragraph = styled(
        "ab",
        &[
            span(0, 1, looking(Look::STRIKETHROUGH)),
            span(1, 2, looking(Look::STRIKETHROUGH | Look::SUPERSCRIPT)),
        ],
    );
    let strokes: Vec<_> = runs_of(&paragraph)
        .iter()
        .map(|run| run.strikethrough.unwrap())
        .collect();
    assert_eq!(strokes.len(), 2);
    assert!(strokes[0].offset < 0.0 && strokes[0].offset > -9.0);
    assert!(strokes[0].thickness >= 1.0);
    assert!(strokes[1].offset < strokes[0].offset);
}

fn with_objects(
    text: &str,
    object: ObjectBox,
    width: f32,
    style: &LayoutStyle,
) -> scribe_text::ParagraphLayout {
    let spans: Vec<StyledSpan> = (0..)
        .zip(text.chars())
        .filter(|(_, character)| *character == '\u{FFFC}')
        .map(|(offset, _)| {
            let style = SpanStyle {
                object: Some(object),
                ..SpanStyle::default()
            };
            span(offset, offset + 1, style)
        })
        .collect();
    build(text, style, &spans, Some(width))
}

fn object(width: f32, ascent: f32, descent: f32) -> ObjectBox {
    ObjectBox {
        width,
        ascent,
        descent,
    }
}

#[test]
fn an_object_takes_its_width_in_the_line_and_can_be_walked_and_clicked() {
    let style = LayoutStyle::default();
    let text = "ab\u{FFFC}\u{FFFC}cd";
    let paragraph = with_objects(text, object(40.0, 12.0, 0.0), 500.0, &style);
    let line = &paragraph.lines()[0];
    assert_eq!(line.objects.len(), 2);
    let (first, second) = (line.objects[0].area, line.objects[1].area);
    assert_near(first.x, paragraph.caret(CharOffset(2)).x, 0.01);
    assert_near(second.x, first.x + 40.0, 0.01);
    assert_near(paragraph.caret(CharOffset(4)).x, second.x + 40.0, 0.01);
    assert_near(first.bottom(), line.baseline, 0.01);
    assert_eq!(glyphs_of(&paragraph).len(), 4);
    require_round_trip(&paragraph);
}

#[test]
fn only_an_object_taller_than_the_line_makes_it_grow() {
    let style = LayoutStyle::default();
    let text = "a\u{FFFC}b";
    let plain = layout("ab", 500.0);
    let small = with_objects(text, object(10.0, 10.0, 0.0), 500.0, &style);
    assert_near(small.height(), plain.height(), 0.01);
    let tall = with_objects(text, object(10.0, 100.0, 0.0), 500.0, &style);
    let line = &tall.lines()[0];
    assert_near(line.objects[0].area.y, line.top, 0.01);
    assert!(line.height > 100.0 && line.height < 100.0 + plain.height());
    let centred = with_objects(text, object(10.0, 56.0, 44.0), 500.0, &style);
    let line = &centred.lines()[0];
    assert!(line.objects[0].area.bottom() <= line.bottom() + 0.01);
    assert!(line.objects[0].area.y >= line.top - 0.01);
    let exact = LayoutStyle {
        line_spacing: LineSpacing {
            mode: LineSpacingMode::Exactly,
            value: 30.0,
        },
        ..style
    };
    let fixed = with_objects(text, object(10.0, 100.0, 0.0), 500.0, &exact);
    assert_near(fixed.height(), 30.0, 0.01);
}

#[test]
fn objects_wrap_like_words_and_are_placed_from_the_right_in_right_to_left_text() {
    let style = LayoutStyle::default();
    let wrapped = with_objects("word \u{FFFC} word", object(80.0, 12.0, 0.0), 100.0, &style);
    assert_eq!(wrapped.lines().len(), 3);
    assert_eq!(wrapped.lines()[1].objects.len(), 1);
    assert_near(wrapped.lines()[1].objects[0].area.x, 0.0, 0.01);
    for text in ["سلام \u{FFFC} سلام", "שלום \u{FFFC} שלום"] {
        let paragraph = with_objects(text, object(40.0, 12.0, 0.0), 400.0, &style);
        assert!(paragraph.is_right_to_left());
        let area = paragraph.lines()[0].objects[0].area;
        assert_near(area.right(), paragraph.caret(CharOffset(5)).x, 0.01);
        assert_near(area.x, paragraph.caret(CharOffset(6)).x, 0.01);
    }
}

#[test]
fn an_object_style_on_ordinary_text_is_ignored() {
    let style = SpanStyle {
        object: Some(object(40.0, 12.0, 0.0)),
        ..SpanStyle::default()
    };
    let paragraph = styled("ab", &[span(0, 2, style)]);
    assert_eq!(
        paragraph.lines()[0].width,
        styled("ab", &[]).lines()[0].width
    );
    assert!(paragraph.lines()[0].objects.is_empty());
}

#[test]
fn only_the_first_line_of_a_paragraph_takes_its_indent() {
    let width = 300.0;
    let text = single_paragraph(60);
    let indented = |text: &str, first_line_indent, alignment| {
        let style = LayoutStyle {
            alignment,
            first_line_indent,
            ..LayoutStyle::default()
        };
        build(text, &style, &[], Some(width))
    };
    for indent in [40.0, -40.0] {
        let paragraph = indented(&text, indent, TextAlignment::Start);
        assert!(paragraph.lines().len() > 3);
        assert_near(paragraph.lines()[0].runs[0].x, indent, 0.01);
        assert_near(paragraph.lines()[1].runs[0].x, 0.0, 0.01);
        assert_near(paragraph.caret(CharOffset(0)).x, indent, 0.01);
        assert_eq!(paragraph.hit_test_line(0, indent), CharOffset(0));
        let justified = indented(&text, indent, TextAlignment::Justify);
        let first = &justified.lines()[0];
        assert_near(first.runs[0].x, indent, 0.01);
        assert_near(justified.caret(trimmed_end(&text, first)).x, width, 0.1);
    }
    let end = |indent| indented(&text, indent, TextAlignment::Start).lines()[0].end;
    assert!(end(40.0) < end(-40.0));
    let empty = |alignment| indented("", 40.0, alignment).caret(CharOffset(0)).x;
    assert_near(empty(TextAlignment::Start), 40.0, 0.01);
    assert_near(empty(TextAlignment::End), width, 0.01);
    for text in ["سلام", "שלום"] {
        let paragraph = indented(text, 40.0, TextAlignment::Start);
        let right = runs_of(&paragraph).last().unwrap().right();
        assert_near(right, width - 40.0, 0.01);
    }
}

#[test]
fn caret_stops_in_screen_order_cover_a_line_once_from_left_to_right() {
    for text in [
        "plain text",
        "سلام",
        "abc سلام def",
        "سل abc ام",
        "سل 123 ام",
        "שלום abc",
        "שלום",
        "abc שלום def",
        "של abc ום",
        "של 123 ום",
    ] {
        let paragraph = layout(text, 800.0);
        assert_eq!(paragraph.lines().len(), 1);
        let mut visited = vec![paragraph.outermost_offset(0, false)];
        while let Some(next) = paragraph.offset_beside(visited[visited.len() - 1], true) {
            let here = visited[visited.len() - 1];
            assert!(paragraph.caret(next).x >= paragraph.caret(here).x - 0.01);
            assert_eq!(paragraph.offset_beside(next, false), Some(here));
            visited.push(next);
            assert!(visited.len() <= text.chars().count() + 1);
        }
        assert_eq!(visited.last(), Some(&paragraph.outermost_offset(0, true)));
        visited.sort();
        let all: Vec<CharOffset> = (0..=char_len(text)).map(CharOffset).collect();
        assert_eq!(visited, all, "{text}");
    }
}

#[test]
fn hebrew_uses_the_bundled_hebrew_font_in_regular_and_bold() {
    let regular = styled("aשלוֹם", &[]);
    let bold = styled("aשלוֹם", &[span(0, 6, looking(Look::BOLD))]);
    for paragraph in [&regular, &bold] {
        assert!(!glyphs_of(paragraph).contains(&0));
        assert_ne!(font_at(paragraph, 0).key, font_at(paragraph, 1).key);
        assert!(!font_at(paragraph, 1).embolden);
    }
    assert_ne!(font_at(&regular, 1).key, font_at(&bold, 1).key);
}

#[test]
fn only_lines_without_right_to_left_text_count_as_left_to_right() {
    assert!(layout("abc", 400.0).has_only_left_to_right(0));
    assert!(!layout("abc سلام", 400.0).has_only_left_to_right(0));
}

#[test]
fn each_character_finds_the_first_font_that_has_it() {
    let paragraph = layout("aم█م👍a", 400.0);
    assert!(!glyphs_of(&paragraph).contains(&0));
    let keys: Vec<u64> = (0..6)
        .map(|offset| font_at(&paragraph, offset).key)
        .collect();
    let fixed = LayoutStyle {
        family: BUNDLED_FIXED_WIDTH.into(),
        ..LayoutStyle::default()
    };
    assert_eq!(keys[2], font_at(&build("a", &fixed, &[], None), 0).key);
    assert_eq!((keys[0], keys[1]), (keys[5], keys[3]));
    for (index, key) in keys[..5].iter().enumerate() {
        let earlier = keys[..index].iter().filter(|&other| other == key).count();
        assert_eq!(earlier, usize::from(index == 3));
    }
}

fn line_starts(text: &str, width: f32) -> Vec<String> {
    let characters: Vec<char> = text.chars().collect();
    layout(text, width)
        .lines()
        .iter()
        .map(|line| characters[line.start.0 as usize..].iter().collect())
        .collect()
}

#[test]
fn thai_breaks_between_words() {
    let words = [
        "ภาษา",
        "ไทย",
        "เป็น",
        "ภาษา",
        "ที่",
        "มี",
        "ระดับ",
        "เสียง",
        "ของ",
        "คำ",
    ];
    let text = words.concat();
    let mut broken_at = std::collections::BTreeSet::new();
    for width in (90..300).step_by(7) {
        for start in line_starts(&text, width as f32) {
            let is_word_start = (0..words.len()).any(|first| words[first..].concat() == start);
            assert!(is_word_start, "width {width}: {start}");
            broken_at.insert(start);
        }
    }
    assert!(broken_at.len() > 4);
}

#[test]
fn chinese_and_japanese_break_between_characters_but_not_before_punctuation() {
    for text in [
        "我们在办公室里写小说，今天天气很好。明天再见！",
        "私は事務所で「小説」を書いています。今日は、とても良い天気ですね。",
    ] {
        let mut broken_at = std::collections::BTreeSet::new();
        for width in 60..300 {
            for start in line_starts(text, width as f32) {
                assert!(
                    !start.starts_with(['，', '。', '！', '、', '」']),
                    "{start}"
                );
                broken_at.insert(start);
            }
            for line in layout(text, width as f32).lines() {
                assert_ne!(char_at(text, CharOffset(line.end.0 - 1)), '「');
            }
        }
        assert!(broken_at.len() > text.chars().count() / 2);
    }
}

#[test]
fn the_name_monospace_means_the_bundled_fixed_width_font() {
    let font_of = |family: &str| {
        let style = LayoutStyle {
            family: family.into(),
            ..LayoutStyle::default()
        };
        font_at(&build("code", &style, &[], None), 0).key
    };
    assert_eq!(font_of("monospace"), font_of(BUNDLED_FIXED_WIDTH));
    assert_ne!(font_of("monospace"), font_of(BUNDLED_SERIF));
}
