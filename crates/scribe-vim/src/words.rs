#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WordKind {
    Word,
    BigWord,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CharacterClass {
    Blank,
    Punctuation,
    Word,
}

pub fn class_of(character: char, kind: WordKind) -> CharacterClass {
    if is_blank(character) {
        CharacterClass::Blank
    } else if kind == WordKind::Word && is_punctuation(character) {
        CharacterClass::Punctuation
    } else {
        CharacterClass::Word
    }
}

fn is_blank(character: char) -> bool {
    matches!(
        character,
        ' ' | '\t' | '\n' | '\u{A0}' | '\u{2000}'..='\u{200A}' | '\u{3000}'
    )
}

fn is_punctuation(character: char) -> bool {
    if character.is_ascii() {
        return !character.is_ascii_alphanumeric() && character != '_';
    }
    matches!(
        character,
        '\u{2010}'..='\u{205E}'
            | '\u{3001}'..='\u{303F}'
            | '\u{FF01}'..='\u{FF0F}'
            | '¡'
            | '¿'
            | '«'
            | '»'
    )
}

#[cfg(test)]
mod tests {
    use super::{CharacterClass, WordKind, class_of};

    #[test]
    fn characters_fall_into_three_classes() {
        let class = |character| class_of(character, WordKind::Word);
        for blank in [' ', '\t', '\n', '\u{A0}', '\u{2003}', '\u{3000}'] {
            assert_eq!(class(blank), CharacterClass::Blank);
        }
        for sign in ['.', '-', '—', '“', '«', '。', '！'] {
            assert_eq!(class(sign), CharacterClass::Punctuation);
        }
        for letter in ['a', '_', '7', 'é', 'ж', '我'] {
            assert_eq!(class(letter), CharacterClass::Word);
        }
    }

    #[test]
    fn big_words_end_only_at_blanks() {
        assert_eq!(class_of('.', WordKind::BigWord), CharacterClass::Word);
        assert_eq!(class_of(' ', WordKind::BigWord), CharacterClass::Blank);
    }
}
