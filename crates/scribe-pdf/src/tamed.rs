use crate::tables::{Tables, long, short};
use scribe_scene::FontData;
use std::ops::Range;
use std::sync::Arc;

const PICTURES: [&[u8; 4]; 3] = [b"CBDT", b"EBDT", b"sbix"];
const PICTURE_START: &[u8; 16] = b"\x89PNG\r\n\x1a\n\0\0\0\x0DIHDR";
const MOST_PIXELS: usize = 1 << 22;
const VERSION_SIZE: usize = 2;

pub(crate) fn tamed(source: &FontData, directory: usize) -> Option<FontData> {
    let bytes = source.bytes.as_ref().as_ref();
    let dangers = dangers_in(bytes, directory);
    if dangers.is_empty() {
        return Some(source.clone());
    }
    let mut tamed = bytes.to_vec();
    for danger in dangers {
        tamed.get_mut(danger)?.fill(0);
    }
    dangers_in(&tamed, directory).is_empty().then(|| FontData {
        bytes: Arc::new(tamed),
        ..source.clone()
    })
}

fn dangers_in(font: &[u8], directory: usize) -> Vec<Range<usize>> {
    let tables = Tables::new(font, directory);
    let mut dangers: Vec<Range<usize>> = tables
        .iter()
        .filter_map(|table| match &table.tag {
            b"COLR" => {
                (short(font, table.place)? != 0).then(|| table.place..table.place + VERSION_SIZE)
            }
            b"VARC" => (long(font, table.length.start)? != 0).then(|| table.length.clone()),
            _ => None,
        })
        .collect();
    if tables.has_any(&PICTURES) {
        dangers.extend(huge_pictures(font));
    }
    dangers
}

fn huge_pictures(font: &[u8]) -> impl Iterator<Item = Range<usize>> {
    let starts = font.iter().enumerate().filter(|(_, byte)| **byte == 0x89);
    starts
        .map(|(start, _)| start)
        .filter(|&start| font[start..].starts_with(PICTURE_START))
        .map(|start| start..start + PICTURE_START.len())
        .filter(|start| {
            let size = long(font, start.end).zip(long(font, start.end + 4));
            size.is_some_and(|(width, height)| width.saturating_mul(height) > MOST_PIXELS)
        })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::{PICTURE_START, dangers_in, tamed};
    use scribe_scene::FontData;
    use std::sync::Arc;

    fn font(tag: &[u8; 4], places: &[u32], tables: &[u8]) -> FontData {
        let mut bytes = vec![0, 1, 0, 0, 0, places.len() as u8, 0, 0, 0, 0, 0, 0];
        for place in places {
            bytes.extend(tag);
            bytes.extend([0; 4]);
            bytes.extend(place.to_be_bytes());
            bytes.extend([0, 0, 0, 4]);
        }
        bytes.extend(tables);
        FontData {
            key: 1,
            index: 0,
            coordinates: [].into(),
            bytes: Arc::new(bytes),
            embolden: false,
            slant_degrees: 0.0,
        }
    }

    fn bytes_of(font: &FontData) -> Vec<u8> {
        font.bytes.as_ref().as_ref().to_vec()
    }

    fn bytes_when_tamed(font: &FontData) -> Option<Vec<u8>> {
        Some(bytes_of(&tamed(font, 0)?))
    }

    #[test]
    fn every_colour_table_becomes_the_simple_kind() {
        let painted = font(b"COLR", &[44, 46], &[0, 1, 0, 1]);
        assert_eq!(dangers_in(&bytes_of(&painted), 0), [44..46, 46..48]);
        let simple = bytes_when_tamed(&painted).unwrap();
        assert_eq!(simple[44..], [0; 4]);
        assert_eq!(simple[..44], bytes_of(&painted)[..44]);
    }

    #[test]
    fn a_simple_or_missing_colour_table_is_left_alone() {
        for unchanged in [
            font(b"COLR", &[28], &[0, 0, 0, 1]),
            font(b"COLR", &[9_000], &[]),
            font(b"COLR", &[], &[]),
        ] {
            assert_eq!(bytes_when_tamed(&unchanged), Some(bytes_of(&unchanged)));
        }
    }

    #[test]
    fn a_colour_table_that_points_to_another_one_when_changed_is_refused() {
        assert_eq!(bytes_when_tamed(&font(b"COLR", &[38, 44], &[0; 4])), None);
    }

    #[test]
    fn a_table_of_variable_components_becomes_empty() {
        let tamed = bytes_when_tamed(&font(b"VARC", &[28], &[0, 1, 0, 0])).unwrap();
        assert_eq!(tamed[20..], [0, 0, 0, 28, 0, 0, 0, 0, 0, 1, 0, 0]);
    }

    #[test]
    fn only_huge_pictures_are_taken_out() {
        let picture = |width: u32, height: u32| {
            let mut picture = PICTURE_START.to_vec();
            picture.extend(width.to_be_bytes());
            picture.extend(height.to_be_bytes());
            picture
        };
        let small = [picture(2048, 2048), vec![0x89], picture(136, 128)].concat();
        let font = |pictures: &[u8]| font(b"CBDT", &[28], pictures);
        assert_eq!(dangers_in(&bytes_of(&font(&small)), 0), []);
        let huge = [
            small.clone(),
            picture(2049, 2048),
            picture(u32::MAX, u32::MAX),
        ]
        .concat();
        let tamed = bytes_when_tamed(&font(&huge)).unwrap();
        assert_eq!(tamed[28..28 + small.len()], small);
        assert_eq!(tamed[28 + small.len()..][..16], [0; 16]);
        assert_eq!(dangers_in(&tamed, 0), []);
    }
}
