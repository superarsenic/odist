use image::{ImageFormat, Rgba, RgbaImage};
use scribe_scene::FontData;
use std::io::Cursor;
use std::sync::Arc;

pub const SPACE: u32 = 1;
pub const BLOCK: u32 = 2;
pub const EMOJI: u32 = 3;
pub const PAINTED: u32 = 0;
pub const NOT_IN_FONT: u32 = 40;

const GLYPH_COUNT: u16 = 5;
const LAST_LAYER: u16 = 4;
const UNITS_PER_EM: u16 = 1000;
const TEXT_COLOR: u16 = 0xffff;
const STRIKE_SIZE: u16 = 20;

type Table = (&'static [u8; 4], Vec<u8>);

pub fn outline_font() -> FontData {
    let mut tables = common_tables();
    tables.push((b"COLR", color_layers()));
    tables.push((b"CPAL", red_palette()));
    font_data(1, assemble(tables))
}

pub fn bitmap_font() -> FontData {
    let mut tables = common_tables();
    tables.push((b"sbix", picture_strike()));
    font_data(2, assemble(tables))
}

pub fn painted_font() -> FontData {
    let mut tables = common_tables();
    tables.push((b"COLR", paint_of_an_empty_glyph()));
    font_data(4, assemble(tables))
}

pub fn unreadable_font() -> FontData {
    font_data(3, vec![7; 30])
}

fn font_data(key: u64, bytes: Vec<u8>) -> FontData {
    FontData {
        key,
        bytes: Arc::new(bytes),
        index: 0,
        coordinates: [].into(),
        embolden: false,
        slant_degrees: 0.0,
    }
}

fn words(values: &[u16]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| value.to_be_bytes())
        .collect()
}

fn longs(values: &[u32]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| value.to_be_bytes())
        .collect()
}

fn common_tables() -> Vec<Table> {
    let outlines = [
        Vec::new(),
        Vec::new(),
        rectangle(100, 0, 500, 800),
        rectangle(0, 0, 1000, 1000),
        rectangle(100, 500, 400, 900),
    ];
    let mut glyphs = Vec::new();
    let mut offsets = vec![0];
    let left_edges = [0, 0, 100, 0, 100];
    let metrics: Vec<u16> = left_edges
        .iter()
        .flat_map(|left| [UNITS_PER_EM, *left])
        .collect();
    for outline in outlines {
        glyphs.extend(outline);
        offsets.push(glyphs.len() as u32);
    }
    vec![
        (b"head", head()),
        (b"hhea", hhea()),
        (b"maxp", maxp()),
        (b"hmtx", words(&metrics)),
        (b"loca", longs(&offsets)),
        (b"glyf", glyphs),
    ]
}

fn head() -> Vec<u8> {
    [
        longs(&[0x0001_0000, 0, 0, 0x5f0f_3cf5]),
        words(&[0, UNITS_PER_EM]),
        longs(&[0; 4]),
        words(&[0, 0, 1000, 1000, 0, 8, 2, 1, 0]),
    ]
    .concat()
}

fn hhea() -> Vec<u8> {
    let mut table = words(&[1, 0, 800, 0, 0, 1000]);
    table.extend([0; 22]);
    table.extend(words(&[GLYPH_COUNT]));
    table
}

fn maxp() -> Vec<u8> {
    words(&[1, 0, GLYPH_COUNT, 4, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0])
}

fn rectangle(left: i16, bottom: i16, right: i16, top: i16) -> Vec<u8> {
    const ON_CURVE: u8 = 1;
    let signed = |values: &[i16]| -> Vec<u8> {
        values
            .iter()
            .flat_map(|value| value.to_be_bytes())
            .collect()
    };
    let mut glyph = signed(&[1, left, bottom, right, top, 3, 0]);
    glyph.extend([ON_CURVE; 4]);
    glyph.extend(signed(&[left, 0, right - left, 0]));
    glyph.extend(signed(&[bottom, top - bottom, 0, bottom - top]));
    glyph
}

fn color_layers() -> Vec<u8> {
    const BASE_RECORDS_AT: u32 = 14;
    const LAYERS_AT: u32 = 20;
    [
        words(&[0, 1]),
        longs(&[BASE_RECORDS_AT, LAYERS_AT]),
        words(&[2]),
        words(&[EMOJI as u16, 0, 2]),
        words(&[EMOJI as u16, 0, LAST_LAYER, TEXT_COLOR]),
    ]
    .concat()
}

fn paint_of_an_empty_glyph() -> Vec<u8> {
    const LIST_AT: u32 = 34;
    const PAINT_AT: u32 = 10;
    const SOLID: u8 = 2;
    [
        words(&[1, 0]),
        longs(&[0, 0]),
        words(&[0]),
        longs(&[LIST_AT, 0, 0, 0, 0]),
        longs(&[1]),
        words(&[PAINTED as u16]),
        longs(&[PAINT_AT]),
        vec![SOLID, 0, 0, 0x40, 0],
    ]
    .concat()
}

fn red_palette() -> Vec<u8> {
    const COLORS_AT: u32 = 14;
    [
        words(&[0, 1, 1, 1]),
        longs(&[COLORS_AT]),
        words(&[0]),
        vec![0, 0, 255, 255],
    ]
    .concat()
}

fn picture_strike() -> Vec<u8> {
    const STRIKE_AT: u32 = 12;
    let picture = [words(&[0, 0]), b"png ".to_vec(), half_green_picture()].concat();
    let first = 4 + 4 * (u32::from(GLYPH_COUNT) + 1);
    let end = first + picture.len() as u32;
    let offsets: Vec<u32> = (0..=u32::from(GLYPH_COUNT))
        .map(|glyph| if glyph <= EMOJI { first } else { end })
        .collect();
    [
        words(&[1, 1]),
        longs(&[1, STRIKE_AT]),
        words(&[STRIKE_SIZE, 72]),
        longs(&offsets),
        picture,
    ]
    .concat()
}

fn half_green_picture() -> Vec<u8> {
    let size = u32::from(STRIKE_SIZE);
    let picture = RgbaImage::from_fn(size, size, |_, y| {
        if y < size / 2 {
            Rgba([0, 255, 0, 255])
        } else {
            Rgba([0, 0, 255, 0])
        }
    });
    let mut bytes = Cursor::new(Vec::new());
    picture.write_to(&mut bytes, ImageFormat::Png).unwrap();
    bytes.into_inner()
}

fn assemble(mut tables: Vec<Table>) -> Vec<u8> {
    tables.sort_by_key(|(tag, _)| **tag);
    let mut directory = longs(&[0x0001_0000]);
    directory.extend(words(&[tables.len() as u16, 0, 0, 0]));
    let mut content = Vec::new();
    let content_at = 12 + 16 * tables.len();
    for (tag, table) in &tables {
        directory.extend(*tag);
        directory.extend(longs(&[
            0,
            (content_at + content.len()) as u32,
            table.len() as u32,
        ]));
        content.extend(table);
        content.resize(content.len().next_multiple_of(4), 0);
    }
    [directory, content].concat()
}
