use crate::reader::Reader;
use crate::support::{finished, frame_of, page, readable_document, runs};
use proptest::collection::vec;
use proptest::prelude::*;
use scribe_scene::{GlyphRun, PlacedGlyph, Turn};
use std::sync::Arc;

const TEXTS: [&str; 5] = [
    "Office a\u{301} 1",
    "😀🚀",
    "שָׁלוֹם",
    "ورحمة",
    "x\u{200B}\u{AD}y",
];

fn with_font(mut run: GlyphRun, bytes: Vec<u8>) -> GlyphRun {
    run.font.key = !run.font.key;
    run.font.bytes = Arc::new(bytes);
    run
}

fn export(run: GlyphRun) {
    let frame = frame_of(vec![run]);
    let mut document = readable_document();
    if document.add_page(&page(&frame)).is_err() {
        return;
    }
    if let Ok(finished) = document.finish() {
        Reader::new(&finished.bytes);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    #[test]
    fn damaged_fonts_give_a_file_or_an_error(
        text in 0..TEXTS.len(),
        head in vec((0..700_usize, any::<u8>()), 0..12),
        anywhere in vec((any::<prop::sample::Index>(), any::<u8>()), 0..400),
    ) {
        for run in runs(TEXTS[text]) {
            let mut bytes = run.font.bytes.as_ref().as_ref().to_vec();
            for &(at, byte) in &head {
                bytes[at] = byte;
            }
            for (at, byte) in &anywhere {
                let at = at.index(bytes.len());
                bytes[at] = *byte;
            }
            export(with_font(run, bytes));
        }
    }

    #[test]
    fn cut_off_fonts_give_a_file_or_an_error(
        text in 0..TEXTS.len(),
        end in any::<prop::sample::Index>(),
    ) {
        for run in runs(TEXTS[text]) {
            let bytes = run.font.bytes.as_ref().as_ref();
            let bytes = bytes[..end.index(bytes.len())].to_vec();
            export(with_font(run, bytes));
        }
    }

    #[test]
    fn any_glyphs_and_clusters_make_a_readable_file(
        text in ".{0,12}",
        clusters in vec(0..20_u32, 0..12),
        glyphs in vec((prop_oneof![0..5_000_u32, any::<u32>()], any::<f32>(), -1e6..1e6_f32), 0..12),
        size in prop_oneof![0.1..200.0_f32, any::<f32>()],
        slant in any::<f32>(),
        turn in prop_oneof![Just(Turn::None), Just(Turn::Up), Just(Turn::Down)],
    ) {
        let mut run = runs("a").remove(0);
        run.text = Arc::from(text);
        run.clusters = clusters.into();
        run.glyphs = glyphs
            .into_iter()
            .map(|(glyph, x, y)| PlacedGlyph { glyph, x, y })
            .collect();
        run.size = size;
        run.font.slant_degrees = slant;
        run.turn = turn;
        let pdf = Reader::new(&finished(&page(&frame_of(vec![run]))).bytes);
        for part in pdf.shown(0) {
            prop_assert!(part.matrix.iter().all(|number| number.is_finite()));
        }
    }
}
