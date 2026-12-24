pub const FAMILY_NAME: &str = "Emoji for Tests";
const ADVANCE: u16 = 1245;

const CHARACTERS: [char; 12] = [
    '1',
    '\u{200D}',
    '\u{20E3}',
    '❤',
    '\u{FE0F}',
    '🇫',
    '🇮',
    '\u{1F3FD}',
    '👍',
    '👦',
    '👧',
    '👩',
];
const LIGATURES: [&str; 5] = ["1️⃣", "❤️", "🇫🇮", "👍🏽", "👩‍👩‍👧‍👦"];
const GLYPH_COUNT: usize = 1 + CHARACTERS.len() + LIGATURES.len();
const UNITS_PER_EM: u16 = 1000;
const TALL: [i16; 2] = [3000, -2000];

type Table = (&'static [u8; 4], Vec<u8>);

pub fn emoji_font() -> Vec<u8> {
    let mut tables = tables(FAMILY_NAME, &CHARACTERS, GLYPH_COUNT, TALL);
    tables.insert(0, (b"GSUB", ligature_substitution()));
    assemble(&tables)
}

pub fn text_font(name: &str, characters: &str) -> Vec<u8> {
    let mut characters: Vec<char> = characters.chars().collect();
    characters.sort_unstable();
    characters.dedup();
    assemble(&tables(name, &characters, 1 + characters.len(), TALL))
}

fn tables(name: &str, characters: &[char], glyphs: usize, height: [i16; 2]) -> Vec<Table> {
    let outline = square();
    let offsets: Vec<u32> = (0..=glyphs)
        .map(|glyph| long(glyph * outline.len()))
        .collect();
    vec![
        (b"OS/2", weight_and_width()),
        (b"cmap", character_map(characters)),
        (b"glyf", outline.repeat(glyphs)),
        (b"head", head()),
        (b"hhea", hhea(glyphs, height)),
        (b"hmtx", words(&[ADVANCE, 0]).repeat(glyphs)),
        (b"loca", longs(&offsets)),
        (b"maxp", maxp(glyphs)),
        (b"name", names(name)),
        (b"post", [longs(&[0x0003_0000]), vec![0; 28]].concat()),
    ]
}

fn word(value: usize) -> u16 {
    u16::try_from(value).unwrap()
}

fn long(value: usize) -> u32 {
    u32::try_from(value).unwrap()
}

fn words(values: &[u16]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| value.to_be_bytes())
        .collect()
}

fn signed(values: &[i16]) -> Vec<u8> {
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

fn glyph_of(character: char) -> u16 {
    let index = CHARACTERS.iter().position(|&known| known == character);
    word(index.unwrap() + 1)
}

fn square() -> Vec<u8> {
    const ON_CURVE: u8 = 1;
    let mut glyph = signed(&[1, 0, 0, 1000, 1000, 3, 0]);
    glyph.extend([ON_CURVE; 4]);
    glyph.extend(signed(&[0, 0, 1000, 0, 0, 1000, 0, -1000]));
    glyph
}

fn character_map(characters: &[char]) -> Vec<u8> {
    const SUBTABLE_AT: u32 = 12;
    let groups: Vec<u32> = (1..)
        .zip(characters)
        .flat_map(|(glyph, &character)| {
            let code = u32::from(character);
            [code, code, glyph]
        })
        .collect();
    [
        words(&[0, 1, 3, 10]),
        longs(&[SUBTABLE_AT]),
        words(&[12, 0]),
        longs(&[long(16 + 4 * groups.len()), 0, long(characters.len())]),
        longs(&groups),
    ]
    .concat()
}

fn ligature_substitution() -> Vec<u8> {
    let scripts = [
        words(&[1]),
        b"DFLT".to_vec(),
        words(&[8, 4, 0, 0, 0xFFFF, 1, 0]),
    ]
    .concat();
    let features = [words(&[1]), b"ccmp".to_vec(), words(&[8, 0, 1, 0])].concat();
    let lookups = [words(&[1, 4, 4, 0, 1, 8]), ligatures()].concat();
    let features_at = 10 + scripts.len();
    let lookups_at = features_at + features.len();
    [
        words(&[1, 0, 10, word(features_at), word(lookups_at)]),
        scripts,
        features,
        lookups,
    ]
    .concat()
}

fn ligatures() -> Vec<u8> {
    let mut sets = Vec::new();
    let mut offsets = Vec::new();
    let mut coverage = vec![1, word(LIGATURES.len())];
    let sets_at = 6 + 2 * LIGATURES.len();
    for (index, sequence) in LIGATURES.iter().enumerate() {
        let parts: Vec<u16> = sequence.chars().map(glyph_of).collect();
        let result = word(1 + CHARACTERS.len() + index);
        offsets.push(word(sets_at + sets.len()));
        coverage.push(parts[0]);
        sets.extend(words(&[1, 4, result, word(parts.len())]));
        sets.extend(words(&parts[1..]));
    }
    [
        words(&[1, word(sets_at + sets.len()), word(LIGATURES.len())]),
        words(&offsets),
        sets,
        words(&coverage),
    ]
    .concat()
}

fn head() -> Vec<u8> {
    [
        longs(&[0x0001_0000, 0, 0, 0x5F0F_3CF5]),
        words(&[0, UNITS_PER_EM]),
        longs(&[0; 4]),
        words(&[0, 0, 1000, 1000, 0, 8, 2, 1, 0]),
    ]
    .concat()
}

fn hhea(glyphs: usize, height: [i16; 2]) -> Vec<u8> {
    [
        words(&[1, 0]),
        signed(&height),
        words(&[0, ADVANCE]),
        vec![0; 22],
        words(&[word(glyphs)]),
    ]
    .concat()
}

fn maxp(glyphs: usize) -> Vec<u8> {
    let mut table = words(&[1, 0, word(glyphs), 4, 1, 0, 0, 1]);
    table.resize(32, 0);
    table
}

fn weight_and_width() -> Vec<u8> {
    let mut table = words(&[4, ADVANCE, 400, 5]);
    table.resize(96, 0);
    table
}

fn names(name: &str) -> Vec<u8> {
    const FAMILY: u16 = 1;
    const STRINGS_AT: u16 = 18;
    const ENGLISH: u16 = 0x0409;
    let family: Vec<u16> = name.encode_utf16().collect();
    [
        words(&[0, 1, STRINGS_AT, 3, 1, ENGLISH, FAMILY]),
        words(&[word(2 * family.len()), 0]),
        words(&family),
    ]
    .concat()
}

fn assemble(tables: &[Table]) -> Vec<u8> {
    let content_at = 12 + 16 * tables.len();
    let mut directory = longs(&[0x0001_0000]);
    directory.extend(words(&[word(tables.len()), 0, 0, 0]));
    let mut content = Vec::new();
    for (tag, table) in tables {
        directory.extend(*tag);
        directory.extend(longs(&[
            0,
            long(content_at + content.len()),
            long(table.len()),
        ]));
        content.extend(table);
        content.resize(content.len().next_multiple_of(4), 0);
    }
    [directory, content].concat()
}
