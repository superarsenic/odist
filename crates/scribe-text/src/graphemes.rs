use icu_segmenter::options::WordBreakInvariantOptions;
use icu_segmenter::{GraphemeClusterSegmenter, WordSegmenter};

const FIRST_COMBINING_CHARACTER: char = '\u{300}';

#[derive(Clone, Debug)]
pub(crate) struct Graphemes {
    length: u32,
    starts: Option<Vec<bool>>,
}

impl Graphemes {
    pub(crate) fn of(text: &str, chars: &CharMap) -> Self {
        let every_character_stands_alone = text
            .chars()
            .all(|character| character < FIRST_COMBINING_CHARACTER && character != '\r');
        let starts = (!every_character_stands_alone).then(|| {
            let mut starts = vec![false; chars.len() as usize + 1];
            for byte in GraphemeClusterSegmenter::new().segment_str(text) {
                starts[chars.char_at(byte) as usize] = true;
            }
            starts
        });
        Self {
            length: chars.len(),
            starts,
        }
    }

    pub(crate) fn is_boundary(&self, offset: u32) -> bool {
        offset <= self.length
            && self
                .starts
                .as_ref()
                .is_none_or(|starts| offset == 0 || starts[offset as usize])
    }

    pub(crate) fn next(&self, offset: u32) -> u32 {
        (offset.saturating_add(1)..self.length)
            .find(|&candidate| self.is_boundary(candidate))
            .unwrap_or(self.length)
    }

    pub(crate) fn previous(&self, offset: u32) -> u32 {
        (0..offset.min(self.length + 1))
            .rev()
            .find(|&candidate| self.is_boundary(candidate))
            .unwrap_or(0)
    }
}

#[derive(Clone, Debug)]
pub(crate) enum CharMap {
    SingleBytes(u32),
    Bytes(Vec<u32>),
}

impl CharMap {
    pub(crate) fn of(text: &str) -> Self {
        if text.is_ascii() {
            return Self::SingleBytes(as_u32(text.len()));
        }
        let ends = std::iter::once(text.len());
        Self::Bytes(
            text.char_indices()
                .map(|(byte, _)| byte)
                .chain(ends)
                .map(as_u32)
                .collect(),
        )
    }

    pub(crate) fn len(&self) -> u32 {
        match self {
            Self::SingleBytes(length) => *length,
            Self::Bytes(starts) => as_u32(starts.len() - 1),
        }
    }

    pub(crate) fn byte_at(&self, offset: u32) -> usize {
        match self {
            Self::SingleBytes(length) => offset.min(*length) as usize,
            Self::Bytes(starts) => starts[(offset as usize).min(starts.len() - 1)] as usize,
        }
    }

    pub(crate) fn char_at(&self, byte: usize) -> u32 {
        match self {
            Self::SingleBytes(length) => as_u32(byte).min(*length),
            Self::Bytes(starts) => {
                as_u32(starts.partition_point(|&start| (start as usize) < byte)).min(self.len())
            }
        }
    }
}

pub(crate) fn as_u32(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

pub(crate) fn word_boundaries<'a>(
    text: &'a str,
    chars: &'a CharMap,
) -> impl Iterator<Item = u32> + 'a {
    WordSegmenter::new_auto(WordBreakInvariantOptions::default())
        .segment_str(text)
        .map(|byte| chars.char_at(byte))
}
