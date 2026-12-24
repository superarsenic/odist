use scribe_core::CharOffset;
use std::ops::Range;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InputText {
    pub text: String,
    pub composed: Option<Range<CharOffset>>,
    pub selected: Range<CharOffset>,
    pub is_reversed: bool,
}

impl InputText {
    pub fn to_units(&self, range: &Range<CharOffset>) -> Range<usize> {
        units_before(&self.text, range.start)..units_before(&self.text, range.end)
    }

    pub fn to_characters(&self, units: &Range<usize>) -> Range<CharOffset> {
        let start = character_at(&self.text, units.start);
        start..character_at(&self.text, units.end).max(start)
    }

    pub fn slice(&self, range: &Range<CharOffset>) -> String {
        let length = range.end.0.saturating_sub(range.start.0) as usize;
        let characters = self.text.chars().skip(range.start.0 as usize);
        characters.take(length).collect()
    }
}

pub fn units_before(text: &str, offset: CharOffset) -> usize {
    text.chars()
        .take(offset.0 as usize)
        .map(char::len_utf16)
        .sum()
}

pub fn character_at(text: &str, unit: usize) -> CharOffset {
    let ends = text.chars().scan(0, |end, character| {
        *end += character.len_utf16();
        Some(*end)
    });
    CharOffset(ends.take_while(|end| *end <= unit).count() as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "a🐉ב👍🏽e\u{301}";

    #[test]
    fn units_and_characters_convert_both_ways() {
        let units = [0, 1, 3, 4, 6, 8, 9, 10];
        for (index, unit) in units.into_iter().enumerate() {
            let offset = CharOffset(index as u32);
            assert_eq!(units_before(TEXT, offset), unit);
            assert_eq!(character_at(TEXT, unit), offset);
        }
    }

    #[test]
    fn a_unit_inside_a_character_means_its_start() {
        assert_eq!(character_at(TEXT, 2), CharOffset(1));
        assert_eq!(character_at(TEXT, 5), CharOffset(3));
    }

    #[test]
    fn places_behind_the_text_mean_its_end() {
        assert_eq!(character_at(TEXT, 99), CharOffset(7));
        assert_eq!(units_before(TEXT, CharOffset(99)), 10);
    }
}
