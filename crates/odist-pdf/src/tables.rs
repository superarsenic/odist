use std::ops::Range;

const COUNT_OF_TABLES: usize = 4;
const RECORDS: usize = 12;
const RECORD_SIZE: usize = 16;
const PLACE_IN_RECORD: usize = 8;
const LENGTH_IN_RECORD: usize = 12;
const LOCATION_FORMAT: usize = 50;
const OUTLINES: [&[u8; 4]; 3] = [b"glyf", b"CFF ", b"CFF2"];
const BASE_GLYPH_SIZE: usize = 6;
const LAYER_SIZE: usize = 4;
const MOST_FONT_DICTS: u16 = 256;
const FONT_DICTS: u8 = 36;

pub(crate) struct Table {
    pub(crate) tag: [u8; 4],
    pub(crate) place: usize,
    pub(crate) length: Range<usize>,
}

pub(crate) struct Tables<'a> {
    font: &'a [u8],
    all: Vec<Table>,
}

impl<'a> Tables<'a> {
    pub(crate) fn new(font: &'a [u8], directory: usize) -> Self {
        let count = short(font, directory.saturating_add(COUNT_OF_TABLES)).unwrap_or(0);
        let all = (0..usize::from(count)).map_while(|index| {
            let record = directory + RECORDS + index * RECORD_SIZE;
            Some(Table {
                tag: *font.get(record..)?.first_chunk()?,
                place: long(font, record + PLACE_IN_RECORD)?,
                length: record + LENGTH_IN_RECORD..record + RECORD_SIZE,
            })
        });
        let all = all.collect();
        Self { font, all }
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = &Table> {
        self.all.iter()
    }

    pub(crate) fn has_any(&self, tags: &[&[u8; 4]]) -> bool {
        self.iter().any(|table| tags.contains(&&table.tag))
    }

    pub(crate) fn has_outlines(&self) -> bool {
        self.has_any(&OUTLINES)
    }

    fn places_of(&self, tag: [u8; 4]) -> impl Iterator<Item = usize> {
        self.iter()
            .filter(move |table| table.tag == tag)
            .map(|table| table.place)
    }

    pub(crate) fn can_be_cut(&self) -> bool {
        let is_known = |head: usize| {
            let format = head.checked_add(LOCATION_FORMAT);
            matches!(format.and_then(|at| short(self.font, at)), Some(0 | 1))
        };
        let has_few_dicts = |place: usize| {
            let compact = self.font.get(place..).unwrap_or_default();
            has_few_font_dicts(compact) == Some(true)
        };
        self.all.is_sorted_by(|one, next| one.tag < next.tag)
            && self.places_of(*b"head").all(is_known)
            && self.places_of(*b"CFF ").all(has_few_dicts)
    }

    pub(crate) fn layers_of(&self, glyph: u32) -> Vec<u16> {
        self.places_of(*b"COLR")
            .filter_map(|place| self.font.get(place..))
            .flat_map(|colors| layers_in(colors, glyph))
            .collect()
    }
}

fn layers_in(colors: &[u8], glyph: u32) -> impl Iterator<Item = u16> {
    let bases = usize::from(short(colors, 2).unwrap_or(0));
    let first_base = long(colors, 4).unwrap_or(usize::MAX);
    let first_layer = long(colors, 8).unwrap_or(usize::MAX);
    let bases = (0..bases).map_while(move |index| {
        let base = first_base.checked_add(index * BASE_GLYPH_SIZE)?;
        let start = usize::from(short(colors, base + 2)?);
        let count = usize::from(short(colors, base + 4)?);
        Some((short(colors, base)?, start..start + count))
    });
    bases
        .filter(move |(base, _)| u32::from(*base) == glyph)
        .flat_map(|(_, layers)| layers)
        .map_while(move |layer| short(colors, first_layer.checked_add(layer * LAYER_SIZE)?))
}

fn has_few_font_dicts(compact: &[u8]) -> Option<bool> {
    let header = usize::from(*compact.get(2)?);
    let (_, names_end) = first_of_index(compact, header)?;
    let (dict, _) = first_of_index(compact, names_end)?;
    let mut rest = compact.get(dict)?.iter().copied();
    let mut last = None;
    while let Some(byte) = rest.next() {
        let mut following = |count: usize| {
            let bytes: Vec<u8> = rest.by_ref().take(count).collect();
            (bytes.len() == count).then_some(bytes)
        };
        last = match byte {
            12 => {
                if following(1)? == [FONT_DICTS] && short(compact, last?)? > MOST_FONT_DICTS {
                    return Some(false);
                }
                None
            }
            0..=21 => None,
            28 => short(&following(2)?, 0).map(usize::from),
            29 => long(&following(4)?, 0),
            30 => {
                rest.by_ref()
                    .find(|byte| byte & 0x0F == 0x0F || byte >> 4 == 0x0F)?;
                None
            }
            32..=246 => usize::from(byte).checked_sub(139),
            247..=250 => {
                let high = usize::from(byte - 247) * 256;
                Some(high + usize::from(following(1)?[0]) + 108)
            }
            251..=254 => {
                following(1)?;
                None
            }
            _ => return None,
        };
    }
    Some(true)
}

fn first_of_index(compact: &[u8], start: usize) -> Option<(Range<usize>, usize)> {
    let count = usize::from(short(compact, start)?);
    if count == 0 {
        return Some((start..start, start + 2));
    }
    let size = usize::from(*compact.get(start + 2)?);
    let offset = |index: usize| {
        let at = start + 3 + index * size;
        let bytes = compact.get(at..at + size)?;
        Some(
            bytes
                .iter()
                .fold(0, |sum, &byte| sum << 8 | usize::from(byte)),
        )
    };
    let before_data = start + 2 + (count + 1) * size;
    let first = before_data + offset(0)?..before_data + offset(1)?;
    (1..=4)
        .contains(&size)
        .then_some((first, before_data + offset(count)?))
}

pub(crate) fn short(bytes: &[u8], at: usize) -> Option<u16> {
    let bytes = bytes.get(at..)?.first_chunk()?;
    Some(u16::from_be_bytes(*bytes))
}

pub(crate) fn long(bytes: &[u8], at: usize) -> Option<usize> {
    let bytes = bytes.get(at..)?.first_chunk()?;
    Some(u32::from_be_bytes(*bytes) as usize)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::{Tables, has_few_font_dicts};

    fn font(tables: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
        let mut bytes = vec![0, 1, 0, 0, 0, tables.len() as u8, 0, 0, 0, 0, 0, 0];
        let mut place = 12 + 16 * tables.len();
        for (tag, table) in tables {
            bytes.extend(*tag);
            bytes.extend([0; 4]);
            bytes.extend((place as u32).to_be_bytes());
            bytes.extend((table.len() as u32).to_be_bytes());
            place += table.len();
        }
        bytes.extend(tables.iter().flat_map(|(_, table)| *table));
        bytes
    }

    fn head(format: u8) -> [u8; 54] {
        let mut head = [0; 54];
        head[51] = format;
        head
    }

    fn compact(count: u16) -> Vec<u8> {
        let mut compact = vec![1, 0, 4, 1, 0, 1, 1, 1, 2, b'A', 0, 1, 1, 1, 6];
        compact.extend([28, 0, 20, 12, 36]);
        compact.extend(count.to_be_bytes());
        compact
    }

    #[test]
    fn fonts_that_programs_read_differently_are_not_cut() {
        let can_be_cut = |tables: &[(&[u8; 4], &[u8])]| {
            let font = font(tables);
            Tables::new(&font, 0).can_be_cut()
        };
        assert!(can_be_cut(&[(b"glyf", &[]), (b"head", &head(1))]));
        assert!(!can_be_cut(&[(b"glyf", &[]), (b"head", &head(2))]));
        assert!(!can_be_cut(&[(b"head", &head(1)), (b"glyf", &[])]));
        assert!(!can_be_cut(&[(b"glyf", &[]), (b"glyf", &[])]));
        assert!(can_be_cut(&[(b"CFF ", &compact(256))]));
        assert!(!can_be_cut(&[(b"CFF ", &compact(257))]));
        assert!(!can_be_cut(&[(b"CFF ", &[])]));
    }

    #[test]
    fn the_font_dicts_are_found_behind_every_kind_of_number() {
        let mut before = vec![
            28, 1, 0, 29, 0, 0, 0, 1, 30, 0x1A, 0x5F, 139, 247, 0, 251, 0, 5,
        ];
        before.extend([12, 7]);
        let mut compact = compact(300);
        let dict = compact.len() - 7;
        compact[dict - 1] += before.len() as u8;
        compact[dict + 2] += before.len() as u8;
        compact.splice(dict..dict, before);
        assert_eq!(has_few_font_dicts(&compact), Some(false));
        let end = compact.len();
        compact[end - 2..].copy_from_slice(&[0, 3]);
        assert_eq!(has_few_font_dicts(&compact), Some(true));
    }

    #[test]
    fn all_layers_of_a_glyph_are_found() {
        let mut colors = vec![0, 0, 0, 2, 0, 0, 0, 14, 0, 0, 0, 26, 0, 3];
        colors.extend([0, 5, 0, 0, 0, 1, 0, 7, 0, 1, 0, 2]);
        colors.extend([0, 20, 0, 0, 0, 21, 0, 0, 0, 22, 0, 0]);
        let font = font(&[(b"COLR", &colors)]);
        let tables = Tables::new(&font, 0);
        assert_eq!(tables.layers_of(5), [20]);
        assert_eq!(tables.layers_of(7), [21, 22]);
        assert_eq!(tables.layers_of(6), [0; 0]);
    }
}
