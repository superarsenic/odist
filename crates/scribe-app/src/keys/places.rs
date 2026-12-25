use gpui::{Keystroke, Modifiers, PlatformKeyboardMapper};
use scribe_commands::Key;

const US_KEYS: &str = "`1234567890-=[]\\;',./";
const LINUX_LAYOUTS: &str = include_str!("../../assets/keyboard/linux-layouts.tsv");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Place {
    us_key: char,
    plain: Option<Key>,
    shifted: Option<Key>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeyPlaces(Vec<Place>);

impl KeyPlaces {
    pub fn of(mapper: &dyn PlatformKeyboardMapper, layout: &str) -> Self {
        Self::from_answers(|us_key, shift| mapped(mapper, us_key, shift))
            .unwrap_or_else(|| Self::from_name(layout))
    }

    pub fn us_key(&self, key: Key, shift: bool) -> Option<char> {
        self.0
            .iter()
            .find(|place| Some(key) == if shift { place.shifted } else { place.plain })
            .map(|place| place.us_key)
    }

    fn from_answers(key_at: impl Fn(char, bool) -> Option<Key>) -> Option<Self> {
        let places: Vec<Place> = US_KEYS
            .chars()
            .map(|us_key| Place {
                us_key,
                plain: key_at(us_key, false),
                shifted: key_at(us_key, true),
            })
            .collect();
        let is_known = places.iter().any(|place| place.shifted.is_some());
        is_known.then_some(Self(places))
    }

    fn from_name(layout: &str) -> Self {
        let family = layout.split(" (").next();
        let found = keys_of_layout(layout).or_else(|| keys_of_layout(family?));
        let Some((plain, shifted)) = found else {
            return Self::default();
        };
        let keys = US_KEYS.chars().zip(plain.chars()).zip(shifted.chars());
        Self(
            keys.map(|((us_key, plain), shifted)| Place {
                us_key,
                plain: written_key(plain),
                shifted: written_key(shifted),
            })
            .collect(),
        )
    }
}

fn mapped(mapper: &dyn PlatformKeyboardMapper, us_key: char, shift: bool) -> Option<Key> {
    let asked = Keystroke {
        modifiers: Modifiers {
            shift,
            ..Modifiers::default()
        },
        key: us_key.to_string(),
        key_char: None,
    };
    let answer = mapper.map_key_equivalent(asked, true);
    let inner = answer.inner();
    (!inner.modifiers.shift)
        .then(|| only_character(&inner.key))
        .flatten()
        .and_then(written_key)
}

fn keys_of_layout(layout: &str) -> Option<(&'static str, &'static str)> {
    LINUX_LAYOUTS.lines().find_map(|line| {
        let (name, keys) = line.split_once('\t')?;
        (name == layout).then(|| keys.split_once('\t')).flatten()
    })
}

fn written_key(character: char) -> Option<Key> {
    Key::from_character(character).filter(|key| matches!(key, Key::Char(_)))
}

pub(super) fn only_character(text: &str) -> Option<char> {
    let mut characters = text.chars();
    characters.next().filter(|_| characters.next().is_none())
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use gpui::DummyKeyboardMapper;

    const FINNISH: [&str; 2] = ["Ö1234567890+´¨§Å'ä,.-", "ö!\"#¤%&/()=?`^½åÄ*;:_"];

    pub fn finnish_windows() -> KeyPlaces {
        let answered = KeyPlaces::from_answers(|us_key, shift| {
            let index = US_KEYS.chars().position(|key| key == us_key)?;
            let row = FINNISH[usize::from(shift)];
            row.chars().nth(index).and_then(written_key)
        });
        answered.unwrap()
    }

    fn us_key(places: &KeyPlaces, key: char, shift: bool) -> Option<char> {
        places.us_key(Key::Char(key), shift)
    }

    #[test]
    fn a_mapper_that_knows_the_layout_gives_the_places() {
        let places = finnish_windows();
        assert_eq!(us_key(&places, '/', true), Some('7'));
        assert_eq!(us_key(&places, '7', false), Some('7'));
        assert_eq!(us_key(&places, '/', false), None);
        assert_eq!(us_key(&places, 'ö', false), Some('`'));
    }

    #[test]
    fn the_name_of_a_linux_layout_gives_the_places() {
        let of = |layout| KeyPlaces::of(&DummyKeyboardMapper, layout);
        for (layout, typed, shift, expected) in [
            ("Finnish", '/', true, '7'),
            ("Finnish", ':', true, '.'),
            ("German", '/', true, '7'),
            ("German (a variant of tomorrow)", '/', true, '7'),
            ("English (US)", '&', true, '7'),
            ("French", 'é', false, '2'),
            ("French", '7', true, '7'),
            ("Czech", 'š', false, '3'),
            ("Russian", 'б', false, ','),
        ] {
            assert_eq!(
                us_key(&of(layout), typed, shift),
                Some(expected),
                "{layout}"
            );
        }
        assert_eq!(of("no such layout"), KeyPlaces::default());
    }

    #[test]
    fn every_linux_layout_names_all_keys_once() {
        let mut names = std::collections::HashSet::new();
        for line in LINUX_LAYOUTS.lines() {
            let columns: Vec<&str> = line.split('\t').collect();
            let [name, plain, shifted] = columns[..] else {
                panic!("{line}");
            };
            assert!(names.insert(name), "{name}");
            for keys in [plain, shifted] {
                assert_eq!(keys.chars().count(), US_KEYS.len(), "{name}");
            }
        }
        assert!(names.len() > 100);
    }
}
