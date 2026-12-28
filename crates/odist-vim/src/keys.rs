use odist_commands::{Key, KeyPress, Modifiers, Named, Typed};

pub const ESCAPE: char = '\u{1B}';
pub const ENTER: char = '\r';
pub const BACKSPACE: char = '\u{8}';
pub const COMMAND: char = '\u{1C}';
pub const OPERATOR: char = '\u{1D}';

const NAMED_KEYS: [(&str, char); 7] = [
    ("<Esc>", ESCAPE),
    ("<CR>", ENTER),
    ("<BS>", BACKSPACE),
    ("<Cmd>", COMMAND),
    ("<Op>", OPERATOR),
    ("<lt>", '<'),
    ("<Space>", ' '),
];
const CONTROL_PREFIX: &str = "<C-";
const CONTROL_BITS: u8 = 0x1F;
const LOWER_CASE_BITS: u8 = 0x60;

pub const fn control(letter: char) -> char {
    (letter as u8 & CONTROL_BITS) as char
}

pub fn key_of(press: &KeyPress, expects_text: bool) -> Option<char> {
    let held = press.modifiers.without_shift();
    match press.key {
        Key::Named(Named::Escape) => return Some(ESCAPE),
        Key::Named(Named::Enter) => return (press.modifiers == Modifiers::NONE).then_some(ENTER),
        Key::Named(Named::Backspace) => return (held == Modifiers::NONE).then_some(BACKSPACE),
        _ => {}
    }
    if held == Modifiers::CONTROL {
        return press
            .strokes()
            .iter()
            .find_map(|stroke| control_of(stroke.key))
            .filter(|key| !press.modifiers.shift || *key == ESCAPE);
    }
    if held != Modifiers::NONE && !press.is_alt_graph {
        return None;
    }
    let key = match press.typed {
        Typed::Char(typed) if expects_text => Some(typed),
        Typed::Dead(_) if expects_text => None,
        _ => press.latin_character(),
    };
    key.filter(|key| !key.is_control())
}

fn control_of(key: Key) -> Option<char> {
    match key {
        Key::Char('[') => Some(ESCAPE),
        Key::Char(letter) if letter.is_ascii_lowercase() => Some(control(letter)),
        _ => None,
    }
}

pub fn written_keys(keys: &[char]) -> String {
    let mut text = String::new();
    for key in keys {
        let name = NAMED_KEYS.iter().find(|(_, named)| named == key);
        match name.filter(|_| *key != ' ') {
            Some((name, _)) => text.push_str(name),
            None if *key < ' ' => {
                let letter = char::from(*key as u8 | LOWER_CASE_BITS);
                text.extend([CONTROL_PREFIX, letter.encode_utf8(&mut [0; 4]), ">"]);
            }
            None => text.push(*key),
        }
    }
    text
}

pub fn parse_keys(notation: &str) -> Vec<char> {
    let mut keys = Vec::new();
    let mut rest = notation;
    while let Some((key, following)) = named_key(rest)
        .or_else(|| control_key(rest))
        .or_else(|| first_character(rest))
    {
        keys.push(key);
        rest = following;
    }
    keys
}

fn named_key(notation: &str) -> Option<(char, &str)> {
    NAMED_KEYS
        .iter()
        .find_map(|(name, key)| Some((*key, notation.strip_prefix(name)?)))
}

fn control_key(notation: &str) -> Option<(char, &str)> {
    let (letter, rest) = first_character(notation.strip_prefix(CONTROL_PREFIX)?)?;
    let following = rest.strip_prefix('>')?;
    letter.is_ascii().then(|| (control(letter), following))
}

fn first_character(notation: &str) -> Option<(char, &str)> {
    let mut rest = notation.chars();
    Some((rest.next()?, rest.as_str()))
}

#[cfg(test)]
mod tests {
    use super::{BACKSPACE, COMMAND, ENTER, ESCAPE, control, parse_keys, written_keys};

    #[test]
    fn key_notation() {
        assert_eq!(
            parse_keys("d<Esc>x<CR><BS><C-r><lt><Space>"),
            ['d', ESCAPE, 'x', ENTER, BACKSPACE, control('r'), '<', ' ']
        );
    }

    #[test]
    fn written_keys_are_read_as_the_same_keys() {
        let all: Vec<char> = (1..0x20)
            .filter_map(char::from_u32)
            .chain("a <C-x> é".chars())
            .collect();
        assert_eq!(parse_keys(&written_keys(&all)), all);
        let keys = [COMMAND, 'x', ENTER, control('w'), '<'];
        assert_eq!(written_keys(&keys), "<Cmd>x<CR><C-w><lt>");
    }

    #[test]
    fn unfinished_notation_is_typed_as_it_stands() {
        assert_eq!(parse_keys("<C-"), ['<', 'C', '-']);
        assert_eq!(parse_keys("<C-é>")[..3], ['<', 'C', '-']);
    }

    #[test]
    fn control_keys_are_the_same_in_both_cases() {
        assert_eq!(control('v'), '\u{16}');
        assert_eq!(control('V'), '\u{16}');
    }
}
