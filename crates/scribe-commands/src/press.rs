use crate::key::Key;
use crate::shortcut::{Modifiers, Stroke};

const SHIFTED_ON_US_KEYBOARD: &str = "`~1!2@3#4$5%6^7&8*9(0)-_=+[{]}\\|;:'\",<.>/?";
const FIRST_LETTER_AFTER_LATIN: char = '\u{250}';
const LATIN_ADDITIONS: std::ops::RangeInclusive<char> = '\u{1E00}'..='\u{1EFF}';

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Typed {
    #[default]
    Nothing,
    Char(char),
    Dead(char),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyPress {
    pub modifiers: Modifiers,
    pub key: Key,
    pub typed: Typed,
    pub us_key: Option<char>,
    pub is_alt_graph: bool,
}

impl KeyPress {
    pub fn new(modifiers: Modifiers, key: Key) -> Self {
        Self {
            modifiers,
            key,
            typed: Typed::Nothing,
            us_key: None,
            is_alt_graph: false,
        }
    }

    pub fn typing(self, typed: char) -> Self {
        Self {
            typed: Typed::Char(typed),
            ..self
        }
    }

    pub fn at_us_key(self, us_key: char) -> Self {
        Self {
            us_key: Some(us_key),
            ..self
        }
    }

    pub fn strokes(&self) -> Vec<Stroke> {
        if self.is_alt_graph && self.typed != Typed::Nothing {
            return Vec::new();
        }
        let mut strokes = vec![Stroke {
            modifiers: self.modifiers,
            key: self.key,
        }];
        let Key::Char(character) = self.key else {
            return strokes;
        };
        let us_key = self.us_key.filter(|us_key| self.stands_for(*us_key));
        strokes.extend(us_key.and_then(Key::from_character).map(|key| Stroke {
            modifiers: self.modifiers,
            key,
        }));
        if self.modifiers.shift && !character.is_alphanumeric() {
            strokes.push(Stroke {
                modifiers: self.modifiers.without_shift(),
                key: self.key,
            });
        }
        strokes
    }

    pub fn latin_character(&self) -> Option<char> {
        let (Typed::Char(typed) | Typed::Dead(typed)) = self.typed else {
            return None;
        };
        if is_latin(typed) {
            return Some(typed);
        }
        Some(self.us_key.map_or(typed, |us_key| {
            if self.modifiers.shift {
                shifted(us_key)
            } else {
                us_key
            }
        }))
    }

    fn stands_for(&self, us_key: char) -> bool {
        let Key::Char(character) = self.key else {
            return false;
        };
        us_key.is_ascii_digit() && !character.is_ascii_digit()
            || !character.is_ascii()
            || self.modifiers.shift && !character.is_alphanumeric()
    }
}

fn is_latin(character: char) -> bool {
    character < FIRST_LETTER_AFTER_LATIN || LATIN_ADDITIONS.contains(&character)
}

fn shifted(us_key: char) -> char {
    let mut keys = SHIFTED_ON_US_KEYBOARD.chars();
    while let (Some(plain), Some(shifted)) = (keys.next(), keys.next()) {
        if plain == us_key {
            return shifted;
        }
    }
    us_key.to_ascii_uppercase()
}
