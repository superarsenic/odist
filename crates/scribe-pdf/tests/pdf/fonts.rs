use crate::reader::{Reader, reference_after};
use crate::support::{finished, frame_of, lay_out, page, read_runs, runs, runs_of, style};
use scribe_pdf::{DrawnFont, WhyDrawn};
use scribe_scene::{FontData, GlyphRun};
use scribe_text::LayoutStyle;
use std::sync::Arc;

fn table_place(font: &[u8], wanted: &[u8; 4]) -> (usize, usize) {
    let long = |at: usize| u32::from_be_bytes(font[at..at + 4].try_into().unwrap()) as usize;
    let count = u16::from_be_bytes([font[4], font[5]]);
    let entries = (0..usize::from(count)).map(|index| 12 + 16 * index);
    let mut entries = entries.filter(|&at| &font[at..at + 4] == wanted);
    let entry = entries.next().unwrap();
    (long(entry + 8), long(entry + 12))
}

fn with_changed_font(mut run: GlyphRun, change: impl Fn(&mut Vec<u8>)) -> GlyphRun {
    let mut bytes = run.font.bytes.as_ref().as_ref().to_vec();
    change(&mut bytes);
    run.font = FontData {
        key: run.font.key + 1,
        bytes: Arc::new(bytes),
        ..run.font
    };
    run
}

fn with_permissions(run: GlyphRun, permissions: u16) -> GlyphRun {
    with_changed_font(run, |font| {
        let (place, _) = table_place(font, b"OS/2");
        font[place + 8..place + 10].copy_from_slice(&permissions.to_be_bytes());
    })
}

#[test]
fn only_the_used_part_of_a_font_is_embedded() {
    let runs = runs("Ab");
    let whole = runs[0].font.bytes.as_ref().as_ref().len();
    let finished = finished(&page(&frame_of(runs)));
    assert!(finished.bytes.len() < whole / 10);
    assert_eq!(finished.drawn_fonts, []);
    let pdf = Reader::new(&finished.bytes);
    assert_eq!(pdf.with("/FontFile2 ").len(), 1);
    assert!(pdf.shown(0)[0].font.ends_with("+NotoSerif-Regular"));
}

#[test]
fn one_font_is_embedded_once_for_all_pages_and_looks() {
    let mut runs = runs("Ab");
    let mut leaning = runs[0].clone();
    leaning.font.slant_degrees = 14.0;
    leaning.font.embolden = true;
    runs.push(leaning);
    let frame = frame_of(runs);
    let mut document = crate::support::readable_document();
    document.add_page(&page(&frame)).unwrap();
    document.add_page(&page(&frame)).unwrap();
    let pdf = Reader::new(&document.finish().unwrap().bytes);
    assert_eq!(pdf.with("/FontFile2 ").len(), 1);
}

#[test]
fn a_variable_font_is_embedded_at_the_weight_shown() {
    let bold = LayoutStyle {
        family: Arc::from("JetBrains Mono"),
        look: scribe_core::Look::BOLD,
        ..style()
    };
    let run = runs_of(&lay_out("I", &bold, &[], None)).remove(0);
    assert_ne!(run.font.coordinates[..], [0]);
    let embedded = |run: GlyphRun| {
        let pdf = read_runs(vec![run]);
        let descriptor = pdf.with("/FontFile2 ").pop().unwrap();
        pdf.stream(reference_after(&descriptor, "/FontFile2 ").unwrap())
    };
    let mut regular = run.clone();
    regular.font.coordinates = [0].into();
    assert_eq!(embedded(run.clone()), embedded(run.clone()));
    assert_ne!(embedded(run), embedded(regular));
}

#[test]
fn text_in_a_font_that_must_not_be_embedded_is_drawn_and_named() {
    for permissions in [0x0002, 0x0100, 0x0200] {
        let run = with_permissions(runs("Ab").remove(0), permissions);
        let finished = finished(&page(&frame_of(vec![run])));
        assert_eq!(
            finished.drawn_fonts,
            [DrawnFont {
                name: "Noto Serif Regular".to_owned(),
                why: WhyDrawn::EmbeddingForbidden,
            }]
        );
        let pdf = Reader::new(&finished.bytes);
        assert!(pdf.with("/FontFile2 ").is_empty());
        assert_eq!(pdf.shown(0), []);
        assert!(pdf.operators(0).matches(" c ").count() > 4);
    }
}

#[test]
fn fonts_that_allow_previews_or_editing_are_embedded() {
    for permissions in [0x0004, 0x0008, 0x0006] {
        let run = with_permissions(runs("Ab").remove(0), permissions);
        assert_eq!(read_runs(vec![run]).text(0), "Ab");
    }
}

#[test]
fn a_font_that_cannot_be_embedded_is_named_and_does_not_stop_the_export() {
    let broken = with_changed_font(runs("Ab").remove(0), |font| {
        let (place, length) = table_place(font, b"glyf");
        font[place..place + length].fill(0xFF);
    });
    let mut all = runs("fine");
    all.push(broken);
    let finished = finished(&page(&frame_of(all)));
    assert_eq!(finished.drawn_fonts[0].why, WhyDrawn::CannotBeEmbedded);
    assert_eq!(Reader::new(&finished.bytes).text(0), "fine");
}

#[test]
fn an_unreadable_font_leaves_the_rest_of_the_page() {
    let mut unreadable = runs("lost").remove(0);
    unreadable.font.key += 1;
    unreadable.font.bytes = Arc::new([7_u8; 30]);
    let mut all = vec![unreadable];
    all.extend(runs("kept"));
    let finished = finished(&page(&frame_of(all)));
    assert_eq!(Reader::new(&finished.bytes).text(0), "kept");
    assert_eq!(finished.drawn_fonts[0].why, WhyDrawn::Unreadable);
}

#[test]
fn glyphs_outside_the_font_and_impossible_places_are_left_out() {
    let mut run = runs("Ab").remove(0);
    let mut glyphs = run.glyphs.to_vec();
    glyphs[0].glyph = 70_000;
    run.glyphs = glyphs.into();
    assert_eq!(read_runs(vec![run.clone()]).text(0), "b");
    let mut lost = run.clone();
    lost.origin.x = f32::NAN;
    let mut huge = run.clone();
    huge.size = f32::INFINITY;
    let mut scattered = run;
    let mut glyphs = scattered.glyphs.to_vec();
    glyphs[1].y = f32::NAN;
    scattered.glyphs = glyphs.into();
    assert_eq!(read_runs(vec![lost, huge, scattered]).text(0), "");
}
