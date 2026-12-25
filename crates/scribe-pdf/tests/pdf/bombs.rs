use crate::fonts::{exported_beside_good_text, with_changed_font};
use crate::hostile::export;
use crate::support::{runs, table_place, with_table};
use proptest::collection::vec;
use proptest::prelude::*;
use scribe_pdf::{DrawnFont, WhyDrawn};
use scribe_scene::GlyphRun;

const LEVELS: u16 = 4;
const PARTS: usize = 64;
const CALLS: usize = 100;
const PUSH_ZEROTH: u8 = 139 - 107;
const CALL_SHARED: u8 = 29;
const END: u8 = 14;
const RETURN: u8 = 11;

fn letter() -> (GlyphRun, u16) {
    let letter = runs("A").remove(0);
    let glyph = letter.glyphs[0].glyph as u16;
    (letter, glyph)
}

fn check_is_left_out(letter: GlyphRun) {
    let (text, drawn) = exported_beside_good_text(letter);
    assert_eq!(text, "kept ");
    assert_eq!(drawn.len(), 1);
    assert_eq!(drawn[0].why, WhyDrawn::Unreadable);
}

fn check_is_drawn(letter: GlyphRun) {
    let (text, drawn) = exported_beside_good_text(letter);
    assert_eq!(text, "kept ");
    let drawn: Vec<WhyDrawn> = drawn.into_iter().map(|DrawnFont { why, .. }| why).collect();
    assert_eq!(drawn, [WhyDrawn::CannotBeEmbedded]);
}

fn record_of(font: &[u8], tag: &[u8; 4]) -> usize {
    let mut records = (12..).step_by(16);
    records.find(|&at| &font[at..at + 4] == tag).unwrap()
}

fn replace_table(font: &mut Vec<u8>, tag: &[u8; 4], table: &[u8]) {
    let record = record_of(font, tag);
    let place = font.len() as u32;
    font[record + 8..record + 12].copy_from_slice(&place.to_be_bytes());
    font[record + 12..record + 16].copy_from_slice(&(table.len() as u32).to_be_bytes());
    font.extend(table);
}

fn check_of_chunk(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(u32::MAX, |sum, &byte| {
        (0..8).fold(sum ^ u32::from(byte), |sum, _| {
            sum >> 1 ^ (0xEDB8_8320 * (sum & 1))
        })
    })
}

#[test]
fn a_small_file_with_a_picture_of_terabytes_does_not_end_the_program() {
    const START: &[u8] = b"\x89PNG\r\n\x1a\n";
    const SIDE: u32 = 4_000_000;
    let emoji = with_changed_font(runs("😀").remove(0), |font| {
        let starts = 0..font.len() - START.len();
        let starts: Vec<usize> = starts
            .filter(|&at| font[at] == START[0] && font[at..].starts_with(START))
            .collect();
        assert!(!starts.is_empty());
        for start in starts {
            font[start + 16..start + 20].copy_from_slice(&SIDE.to_be_bytes());
            font[start + 20..start + 24].copy_from_slice(&SIDE.to_be_bytes());
            let check = check_of_chunk(&font[start + 12..start + 29]);
            font[start + 29..start + 33].copy_from_slice(&check.to_be_bytes());
        }
    });
    let (text, _) = exported_beside_good_text(emoji);
    assert!(text.starts_with("kept "), "{text}");
}

#[test]
fn a_glyph_made_of_billions_of_points_is_left_out() {
    let (letter, glyph) = letter();
    check_is_left_out(with_changed_font(letter, |font| {
        let (head, _) = table_place(font, b"head");
        font[head + 50..head + 52].copy_from_slice(&[0, 1]);
        let mut outlines = Vec::new();
        for level in 1..=LEVELS {
            outlines.extend([0xFF, 0xFF, 0, 0, 0, 0, 0, 0, 0, 0]);
            for part in 0..PARTS {
                let has_more = u8::from(part + 1 < PARTS) << 5;
                outlines.extend([0, has_more | 2]);
                outlines.extend(level.to_be_bytes());
                outlines.extend([0, 0]);
            }
        }
        let composite = outlines.len() / usize::from(LEVELS);
        outlines.extend([0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0xEA, 0x60, 0, 0]);
        outlines.extend([0; 100]);
        let whole = outlines.len();
        let mut places = vec![whole; usize::from(glyph)];
        places[0] = 0;
        for level in 0..=usize::from(LEVELS) {
            places[level + 1] = level * composite;
        }
        places.extend([0, composite]);
        let places: Vec<u8> = places
            .iter()
            .flat_map(|&place| (place as u32).to_be_bytes())
            .collect();
        replace_table(font, b"glyf", &outlines);
        replace_table(font, b"loca", &places);
    }));
}

fn index(items: &[Vec<u8>]) -> Vec<u8> {
    let mut index = (items.len() as u16).to_be_bytes().to_vec();
    if items.is_empty() {
        return index;
    }
    index.push(4);
    let mut place = 1_u32;
    index.extend(place.to_be_bytes());
    for item in items {
        place += item.len() as u32;
        index.extend(place.to_be_bytes());
    }
    index.extend(items.concat());
    index
}

fn number(value: usize) -> Vec<u8> {
    let mut number = vec![29];
    number.extend((value as u32).to_be_bytes());
    number
}

fn compact_font(shared: &[Vec<u8>], glyphs: &[Vec<u8>], font_dicts: usize) -> Vec<u8> {
    const REGISTRY: [u8; 5] = [140, 140, 139, 12, 30];
    const DICT_SIZE: usize = 5 + 5 * 3 + 5;
    let mut start = vec![1, 0, 4, 4];
    start.extend(index(&[b"A".to_vec()]));
    let mut middle = index(&[]);
    middle.extend(index(shared));
    let empty_dict = index(&[vec![0; DICT_SIZE]]).len();
    let glyphs_place = start.len() + empty_dict + middle.len();
    let charstrings = index(glyphs);
    let choice_place = glyphs_place + charstrings.len();
    let mut choice = vec![0];
    choice.resize(1 + glyphs.len(), 0);
    let dicts_place = choice_place + choice.len();
    let mut dict = REGISTRY.to_vec();
    dict.extend(number(glyphs_place));
    dict.push(17);
    dict.extend(number(dicts_place));
    dict.extend([12, 36]);
    dict.extend(number(choice_place));
    dict.extend([12, 37]);
    let dict_index = index(&[dict]);
    assert_eq!(dict_index.len(), empty_dict);
    let private = [139, 139, 18].to_vec();
    [
        start,
        dict_index,
        middle,
        charstrings,
        choice,
        index(&vec![private; font_dicts]),
    ]
    .concat()
}

fn with_compact_outlines(letter: GlyphRun, compact: &[u8]) -> GlyphRun {
    with_changed_font(letter, |font| {
        let record = record_of(font, b"glyf");
        font[record + 3] = b'g';
        *font = with_table(font, b"CFF ", compact);
    })
}

fn triangle() -> Vec<u8> {
    vec![239, 239, 21, 239, 139, 139, 239, 5, END]
}

#[test]
fn a_letter_that_calls_its_parts_a_hundred_million_times_is_left_out() {
    let (letter, glyph) = letter();
    let calling = |part: u8| [PUSH_ZEROTH + part, CALL_SHARED].repeat(CALLS);
    let mut shared: Vec<Vec<u8>> = (1..LEVELS as u8).map(calling).collect();
    shared.push(vec![RETURN]);
    let mut glyphs = vec![vec![END]; usize::from(glyph)];
    glyphs.push([calling(0), triangle()].concat());
    let compact = compact_font(&shared, &glyphs, 1);
    check_is_left_out(with_compact_outlines(letter, &compact));
}

#[test]
fn compact_fonts_are_embedded_unless_they_have_too_many_parts() {
    let (letter, glyph) = letter();
    let mut glyphs = vec![vec![END]; usize::from(glyph)];
    glyphs.push(triangle());
    let with_dicts = |count: usize| {
        let compact = compact_font(&[], &glyphs, count);
        with_compact_outlines(letter.clone(), &compact)
    };
    let (text, drawn) = exported_beside_good_text(with_dicts(2));
    assert_eq!((text.as_str(), drawn), ("kept A", Vec::new()));
    check_is_drawn(with_dicts(300));
}

#[test]
fn a_letter_painted_in_tens_of_thousands_of_layers_is_left_out() {
    let (letter, glyph) = letter();
    let mut colors = vec![0, 0, 0, 1, 0, 0, 0, 14, 0, 0, 0, 20, 0xFF, 0xFF];
    colors.extend(glyph.to_be_bytes());
    colors.extend([0, 0, 0xFF, 0xFF]);
    let layer = [glyph.to_be_bytes(), [0xFF, 0xFF]].concat();
    colors.extend(layer.repeat(usize::from(u16::MAX)));
    check_is_left_out(with_changed_font(letter, |font| {
        *font = with_table(font, b"COLR", &colors);
    }));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    #[test]
    fn damaged_compact_fonts_give_a_file_or_an_error(
        damage in vec((any::<prop::sample::Index>(), any::<u8>()), 1..6),
    ) {
        let (letter, glyph) = letter();
        let calling = |part: u8| vec![PUSH_ZEROTH + part, CALL_SHARED];
        let shared = [calling(1), calling(2), triangle()];
        let mut glyphs = vec![triangle(); usize::from(glyph)];
        glyphs.push(calling(0));
        let mut compact = compact_font(&shared, &glyphs, 2);
        for (at, byte) in damage {
            let at = at.index(compact.len());
            compact[at] = byte;
        }
        export(with_compact_outlines(letter, &compact));
    }
}
