use crate::page::Page;
use scribe_core::Position;

const END_OF_PARAGRAPH: char = '\n';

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Spot {
    block: usize,
    offset: usize,
}

struct Walker<'p> {
    page: &'p Page,
    kind: WordKind,
    spot: Spot,
    characters: Vec<char>,
}

impl<'p> Walker<'p> {
    fn new(page: &'p Page, from: Position, kind: WordKind) -> Self {
        let block = page.index_of(from.node);
        Self {
            page,
            kind,
            spot: Spot {
                block,
                offset: from.offset.0 as usize,
            },
            characters: page.characters(block),
        }
    }

    fn position(&self) -> Position {
        let offset = u32::try_from(self.spot.offset).unwrap_or(u32::MAX);
        self.page.at(self.spot.block, offset)
    }

    fn class(&self) -> CharacterClass {
        let character = self.characters.get(self.spot.offset);
        class_of(*character.unwrap_or(&END_OF_PARAGRAPH), self.kind)
    }

    fn is_on_blank(&self) -> bool {
        self.class() == CharacterClass::Blank
    }

    fn is_on_empty_line(&self) -> bool {
        self.characters.is_empty()
    }

    fn step_forward(&mut self) -> bool {
        if self.spot.offset < self.characters.len() {
            self.spot.offset += 1;
            return true;
        }
        if self.spot.block == self.page.last() {
            return false;
        }
        self.enter(self.spot.block + 1);
        self.spot.offset = 0;
        true
    }

    fn step_backward(&mut self) -> bool {
        if self.spot.offset > 0 {
            self.spot.offset -= 1;
            return true;
        }
        let Some(block) = self.spot.block.checked_sub(1) else {
            return false;
        };
        self.enter(block);
        self.spot.offset = self.characters.len();
        true
    }

    fn enter(&mut self, block: usize) {
        self.spot.block = block;
        self.characters = self.page.characters(block);
    }

    fn go_to_last_of_class(&mut self, step: fn(&mut Self) -> bool) -> Position {
        let class = self.class();
        loop {
            let inside = self.position();
            if !step(self) || self.class() != class {
                return inside;
            }
        }
    }
}

pub fn next_word_start(page: &Page, from: Position, kind: WordKind) -> Position {
    let mut walker = Walker::new(page, from, kind);
    let start = walker.spot;
    let class = walker.class();
    while class != CharacterClass::Blank && walker.class() == class {
        if !walker.step_forward() {
            return walker.position();
        }
    }
    while walker.is_on_blank() {
        let is_on_other_empty_line = walker.is_on_empty_line() && walker.spot != start;
        if is_on_other_empty_line || !walker.step_forward() {
            break;
        }
    }
    walker.position()
}

pub fn next_word_end(page: &Page, from: Position, kind: WordKind) -> Position {
    let mut walker = Walker::new(page, from, kind);
    if !walker.step_forward() {
        return from;
    }
    while walker.is_on_blank() {
        if !walker.step_forward() {
            return walker.position();
        }
    }
    walker.go_to_last_of_class(Walker::step_forward)
}

pub fn previous_word_start(page: &Page, from: Position, kind: WordKind) -> Position {
    let mut walker = Walker::new(page, from, kind);
    if !walker.step_backward() {
        return from;
    }
    while walker.is_on_blank() {
        if walker.is_on_empty_line() || !walker.step_backward() {
            return walker.position();
        }
    }
    walker.go_to_last_of_class(Walker::step_backward)
}

pub fn previous_word_end(page: &Page, from: Position, kind: WordKind) -> Position {
    let mut walker = Walker::new(page, from, kind);
    let start = walker.spot;
    let class = walker.class();
    while class != CharacterClass::Blank && walker.class() == class {
        if !walker.step_backward() {
            return walker.position();
        }
    }
    while walker.is_on_blank() && (walker.spot == start || !walker.is_on_empty_line()) {
        if !walker.step_backward() {
            break;
        }
    }
    walker.position()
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
