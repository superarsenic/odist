use std::fmt;

const MAX_FUNCTION_KEY: u8 = 35;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Named {
    Escape,
    Tab,
    Backspace,
    Enter,
    Insert,
    Delete,
    Home,
    End,
    PageUp,
    PageDown,
    Left,
    Up,
    Right,
    Down,
    Space,
    Menu,
    Pause,
    Print,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    Save,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Key {
    Char(char),
    Function(u8),
    Named(Named),
}

const NAMES: [(Named, &str, &[&str]); 24] = [
    (Named::Escape, "Esc", &["escape"]),
    (Named::Tab, "Tab", &["backtab"]),
    (Named::Backspace, "Backspace", &[]),
    (Named::Enter, "Enter", &["return"]),
    (Named::Insert, "Ins", &["insert"]),
    (Named::Delete, "Del", &["delete"]),
    (Named::Home, "Home", &[]),
    (Named::End, "End", &[]),
    (Named::PageUp, "PgUp", &["pageup"]),
    (Named::PageDown, "PgDown", &["pagedown"]),
    (Named::Left, "Left", &[]),
    (Named::Up, "Up", &[]),
    (Named::Right, "Right", &[]),
    (Named::Down, "Down", &[]),
    (Named::Space, "Space", &[]),
    (Named::Menu, "Menu", &[]),
    (Named::Pause, "Pause", &[]),
    (Named::Print, "Print", &[]),
    (Named::Undo, "Undo", &[]),
    (Named::Redo, "Redo", &[]),
    (Named::Cut, "Cut", &[]),
    (Named::Copy, "Copy", &[]),
    (Named::Paste, "Paste", &[]),
    (Named::Save, "Save", &[]),
];

impl Key {
    pub fn from_name(name: &str) -> Option<Self> {
        let mut characters = name.chars();
        if let (Some(only), None) = (characters.next(), characters.next()) {
            return Self::from_character(only);
        }
        let name = name.to_ascii_lowercase();
        if let Some(number) = name.strip_prefix('f')
            && number.bytes().all(|digit| digit.is_ascii_digit())
        {
            let number = number.parse().ok()?;
            return (1..=MAX_FUNCTION_KEY)
                .contains(&number)
                .then_some(Self::Function(number));
        }
        NAMES
            .iter()
            .find(|(_, short, others)| {
                short.eq_ignore_ascii_case(&name) || others.contains(&name.as_str())
            })
            .map(|(key, ..)| Self::Named(*key))
    }

    pub fn from_character(character: char) -> Option<Self> {
        if character == ' ' {
            return Some(Self::Named(Named::Space));
        }
        if character.is_control() || character.is_whitespace() {
            return None;
        }
        Some(Self::Char(lower_case(character)))
    }

    pub fn types_text(self) -> bool {
        matches!(self, Self::Char(_) | Self::Named(Named::Space))
    }
}

impl fmt::Display for Key {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Char(character) => match upper_case(*character) {
                Some(upper) => write!(formatter, "{upper}"),
                None => write!(formatter, "{character}"),
            },
            Self::Function(number) => write!(formatter, "F{number}"),
            Self::Named(named) => NAMES
                .iter()
                .find(|(key, ..)| key == named)
                .map_or(Ok(()), |(_, name, _)| formatter.write_str(name)),
        }
    }
}

fn lower_case(character: char) -> char {
    let mut lower = character.to_lowercase();
    match (lower.next(), lower.next()) {
        (Some(only), None) => only,
        _ => character,
    }
}

fn upper_case(character: char) -> Option<char> {
    let mut upper = character.to_uppercase();
    match (upper.next(), upper.next()) {
        (Some(only), None) if lower_case(only) == character => Some(only),
        _ => None,
    }
}
