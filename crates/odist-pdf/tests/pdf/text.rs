use crate::reader::Shown;
use crate::support::{INK, lay_out, looking, read, read_runs, runs, runs_of, style};
use odist_core::Look;
use odist_scene::Turn;
use odist_text::{LayoutStyle, synthetic_novel};
use std::sync::Arc;

fn logical(shown: &[Shown]) -> String {
    shown.iter().rev().map(|part| part.text.as_str()).collect()
}

fn named(shown: &[Shown]) -> Vec<&str> {
    let named = shown.iter().filter(|part| part.is_named);
    named.map(|part| part.text.as_str()).collect()
}

#[test]
fn text_can_be_read_back_with_its_ligatures() {
    let text = "An office waffle, first (and) \\ last.";
    let pdf = read(text);
    assert_eq!(pdf.text(0), text);
    let shown = pdf.shown(0);
    assert!(shown.iter().any(|part| part.text == "ffi"));
    assert_eq!(named(&shown), [""; 0]);
}

#[test]
fn a_tab_is_read_as_a_space() {
    let pdf = read("2016\tHelsinki");
    assert_eq!(pdf.text(0), "2016 Helsinki");
    assert_eq!(named(&pdf.shown(0)), [""; 0]);
}

#[test]
fn text_lands_on_the_page_at_its_size_and_place_in_points() {
    let shown = read("A").shown(0);
    assert_eq!(shown[0].size, 15.0);
    assert_eq!(shown[0].matrix[..4], [1.0, 0.0, 0.0, -1.0]);
    assert_eq!(shown[0].matrix[4], 15.0);
    let baseline = lay_out("A", &style(), &[], None).lines()[0].baseline;
    assert!((shown[0].matrix[5] - (30.0 + baseline) * 0.75).abs() < 0.001);
}

#[test]
fn every_glyph_stands_where_the_screen_has_it() {
    let run = runs("AVAVA To").remove(0);
    let shown = read_runs(vec![run.clone()]);
    let operators = shown.operators(0);
    let adjustments = operators.split("Tm ").nth(1).unwrap();
    assert!(adjustments.contains("() "), "{adjustments}");
    let apart: Vec<_> = run
        .glyphs
        .iter()
        .enumerate()
        .map(|(index, glyph)| odist_scene::PlacedGlyph {
            x: glyph.x + 30.0 * index as f32,
            ..*glyph
        })
        .collect();
    let mut stretched = run;
    stretched.glyphs = apart.into();
    let operators = read_runs(vec![stretched]).operators(0);
    let adjustments: Vec<f32> = operators
        .split("Tm ")
        .nth(1)
        .unwrap()
        .split(' ')
        .filter_map(|word| word.parse().ok())
        .collect();
    assert_eq!(adjustments.len(), 7);
    assert!(
        adjustments
            .iter()
            .all(|&step| (-1700.0..-1300.0).contains(&step))
    );
}

#[test]
fn a_glyph_that_stands_for_different_text_says_so_where_it_is_used() {
    let shown = read("\u{E9} e\u{301} e").shown(0);
    let texts: String = shown.iter().map(|part| part.text.as_str()).collect();
    assert_eq!(texts, "\u{E9} e\u{301} e");
    assert_eq!(named(&shown), ["e\u{301}"]);
}

#[test]
fn letters_keep_their_own_meaning_after_a_letter_with_a_mark() {
    let shown = read("q\u{307} q a\u{304}\u{301} a").shown(0);
    let texts: Vec<&str> = shown.iter().map(|part| part.text.as_str()).collect();
    assert_eq!(
        texts,
        ["q\u{307}", " ", "q", " ", "a\u{304}\u{301}", " ", "a"]
    );
    assert_eq!(named(&shown).len(), 2);
}

#[test]
fn right_to_left_text_is_read_in_its_own_order() {
    for text in ["שלום", "שָׁלוֹם", "السلام", "وَرَحْمَة", "بخوانم"]
    {
        let shown = read(text).shown(0);
        assert_eq!(logical(&shown), text);
    }
}

#[test]
fn a_cluster_begins_with_its_letter_and_ends_where_the_letter_ends() {
    let run = runs("ש\u{5C1}ל").remove(0);
    assert_eq!(run.clusters[..], [2, 0, 0]);
    let letter = run.glyphs[2].x;
    let pdf = read_runs(vec![run.clone()]);
    let words: Vec<f32> = pdf
        .operators(0)
        .split("BDC")
        .nth(1)
        .unwrap()
        .split(' ')
        .filter_map(|word| word.parse().ok())
        .collect();
    let left = words[words.iter().position(|&word| word == -1.0).unwrap() + 1];
    assert!((left - (20.0 + letter) * 0.75).abs() < 0.01, "{words:?}");
}

#[test]
fn joined_signs_of_programs_are_read_as_they_were_typed() {
    let text = "a!=b->c => d == e !== f";
    let style = LayoutStyle {
        family: Arc::from("JetBrains Mono"),
        ..style()
    };
    let pdf = read_runs(runs_of(&lay_out(text, &style, &[], None)));
    let shown = pdf.shown(0);
    let texts: Vec<String> = shown.iter().map(|part| part.text.clone()).collect();
    let typed: Vec<String> = text.chars().map(String::from).collect();
    assert_eq!(texts, typed);
    assert_eq!(named(&shown), ["="; 0]);
    let places: Vec<f32> = shown.iter().map(|part| part.matrix[4]).collect();
    assert!(places.is_sorted());
    let states = pdf.with("/ExtGState");
    let hidden = states.iter().filter(|state| state.contains("/ca 0"));
    assert_eq!(hidden.count(), 1);
}

#[test]
fn capitals_are_read_as_shown_and_small_capitals_as_they_were_typed() {
    for look in [Look::ALL_CAPS, Look::ALL_CAPS | Look::SMALL_CAPS] {
        let shown = read_runs(looking("ab", look));
        assert_eq!(shown.text(0), "AB");
    }
    let small = read_runs(looking("Ab", Look::SMALL_CAPS));
    assert_eq!(small.text(0), "Ab");
}

#[test]
fn words_split_at_a_line_end_are_read_without_added_characters() {
    let layout = lay_out("extraordinary\u{AD}words", &style(), &[], Some(80.0));
    assert!(layout.lines().len() > 1);
    let pdf = read_runs(runs_of(&layout));
    assert_eq!(pdf.text(0), "extraordinarywords");
}

#[test]
fn emoji_are_pictures_that_still_read_as_text() {
    let text = "😀 👩\u{200D}🚀 ❤\u{FE0F} 🇫🇮";
    let pdf = read(text);
    assert_eq!(pdf.text(0), text);
    let shown = pdf.shown(0);
    assert!(shown[0].font.contains("Emoji"), "{:?}", shown[0]);
    assert_eq!(pdf.with("/Subtype/Type3").len(), 1);
    assert_eq!(pdf.with("/Subtype/Image").len(), 8);
}

#[test]
fn turned_text_runs_up_or_down_the_page() {
    for (turn, wanted) in [(Turn::Up, "0 1 1 0"), (Turn::Down, "0 -1 -1 0")] {
        let mut runs = runs("A");
        runs[0].turn = turn;
        let pdf = read_runs(runs);
        assert!(
            pdf.operators(0).contains(&format!("{wanted} 15 ")),
            "{}",
            pdf.operators(0)
        );
        assert_eq!(pdf.text(0), "A");
    }
}

#[test]
fn made_up_bold_is_thickened_and_made_up_italic_leans() {
    let plain = read("A").operators(0);
    assert!(plain.contains(" 0 Tr "));
    let mut runs = runs("A");
    runs[0].font.embolden = true;
    runs[0].font.slant_degrees = 14.0;
    let shown = read_runs(runs.clone()).operators(0);
    assert!(shown.contains(" 2 Tr "), "{shown}");
    assert!(shown.contains("0.625 w"), "{shown}");
    assert!(shown.contains("1 0 -0.2493"), "{shown}");
    runs[0].turn = Turn::Up;
    let turned = read_runs(runs).operators(0);
    assert!(turned.contains("0 1 1 -0.2493"), "{turned}");
}

#[test]
fn text_keeps_its_colour_and_opacity() {
    let shown = read("A").operators(0);
    assert!(shown.contains("0.2 0.4 0.6 rg"), "{shown}");
    let mut runs = runs("A");
    runs[0].color = INK.with_alpha(0.2);
    let states = read_runs(runs).with("/ExtGState");
    assert!(states.iter().any(|state| state.contains("/ca 0.2")));
}

#[test]
fn text_outside_the_sheet_is_not_written() {
    let mut runs = runs("A B C");
    runs.extend(runs.clone());
    runs[0].origin.y = 700.0;
    assert_eq!(read_runs(runs).text(0), "A B C");
}

#[test]
fn a_whole_page_of_text_is_read_back() {
    let text = synthetic_novel(250, 5).join(" ");
    let layout = lay_out(&text, &style(), &[], Some(360.0));
    let runs: Vec<_> = runs_of(&layout)
        .into_iter()
        .map(|mut run| {
            run.origin.y = 60.0 + (run.origin.y - 80.0) / 3.0;
            run
        })
        .collect();
    assert_eq!(read_runs(runs).text(0), text);
}

#[test]
fn emoji_in_bold_italic_text_are_neither_thickened_nor_slanted() {
    let mut runs = runs("😀");
    let plain = read_runs(runs.clone()).operators(0);
    runs[0].font.embolden = true;
    runs[0].font.slant_degrees = 14.0;
    assert_eq!(read_runs(runs).operators(0), plain);
}
