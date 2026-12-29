use super::KeyPlaces;
use super::places::only_character;
use gpui::{InputPreference, Keystroke};
use odist_commands::{Key, KeyPress, Modifiers, Typed};

pub fn key_press(
    keystroke: &Keystroke,
    held: gpui::Modifiers,
    preference: InputPreference,
    places: &KeyPlaces,
) -> Option<KeyPress> {
    let pressed = keystroke.modifiers;
    let modifiers = Modifiers {
        control: pressed.control,
        alt: pressed.alt,
        shift: pressed.shift || held.shift,
        command: pressed.platform,
    };
    let typed = keystroke.key_char.as_deref().and_then(only_character);
    let written = typed.and_then(Key::from_character);
    let named = Key::from_name(&keystroke.key);
    let place_of = |key: Key| places.us_key(key, modifiers.shift);
    let key = written
        .filter(|key| place_of(*key).is_some())
        .or(named)
        .or(written)?;
    let types_first = preference == InputPreference::CharacterInput;
    let is_alt_graph = types_first && modifiers.control && modifiers.alt;
    let is_dead = types_first && !modifiers.control && !modifiers.alt && !modifiers.command;
    Some(KeyPress {
        modifiers,
        key,
        typed: match typed {
            Some(accent) if is_dead => Typed::Dead(accent),
            Some(character) => Typed::Char(character),
            None => Typed::Nothing,
        },
        us_key: place_of(key).or_else(|| latin_letter(named)),
        is_alt_graph,
    })
}

fn latin_letter(key: Option<Key>) -> Option<char> {
    match key {
        Some(Key::Char(letter)) if letter.is_ascii_alphabetic() => Some(letter),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::super::places::tests::finnish_windows;
    use super::*;
    use InputPreference::{CharacterInput, KeyBindings};
    use gpui::DummyKeyboardMapper;
    use odist_commands::{Focus, KeyInput, Keymap, Outcome};

    const SHIFT: gpui::Modifiers = gpui::Modifiers {
        control: false,
        alt: false,
        shift: true,
        platform: false,
        function: false,
    };
    const NONE: gpui::Modifiers = gpui::Modifiers {
        shift: false,
        ..SHIFT
    };

    fn linux(layout: &str) -> KeyPlaces {
        KeyPlaces::of(&DummyKeyboardMapper, layout)
    }

    fn read(
        keys: &'static str,
        held: gpui::Modifiers,
        preference: InputPreference,
        places: &KeyPlaces,
    ) -> KeyPress {
        let keystroke = Keystroke::parse(keys).unwrap();
        key_press(&keystroke, held, preference, places).unwrap()
    }

    fn commands(press: &KeyPress) -> Vec<String> {
        let keymap = Keymap::default();
        match KeyInput::default().press(&keymap, Focus::Document, press, None) {
            Outcome::Run(commands) => commands,
            Outcome::Unused => Vec::new(),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn shift_and_the_place_come_back_for_the_number_row() {
        for (keys, places, command) in [
            ("ctrl-/", finnish_windows(), "editor.list.number"),
            ("ctrl-(", finnish_windows(), "editor.list.bullet"),
            ("ctrl-/->/", linux("Finnish"), "editor.list.number"),
            ("ctrl-&->&", linux("English (US)"), "editor.list.number"),
            ("ctrl-7->7", linux("French"), "editor.list.number"),
        ] {
            let press = read(keys, SHIFT, KeyBindings, &places);
            assert_eq!(commands(&press), [command], "{keys}");
        }
        let without_shift = read("ctrl-7", NONE, KeyBindings, &finnish_windows());
        assert_eq!(commands(&without_shift), ["workspace.chapter7"]);
    }

    #[test]
    fn symbols_and_foreign_letters_run_what_their_place_says() {
        for (keys, held, places, command) in [
            ("ctrl-:", SHIFT, finnish_windows(), "editor.format.larger"),
            ("ctrl-;", SHIFT, finnish_windows(), "editor.format.smaller"),
            ("ctrl-b->и", NONE, linux("Russian"), "editor.format.bold"),
            (
                "ctrl-,->б",
                NONE,
                linux("Russian"),
                "editor.format.subscript",
            ),
            (
                "ctrl->->Б",
                SHIFT,
                linux("Russian"),
                "editor.format.smaller",
            ),
            (
                "alt-eacute->é",
                NONE,
                linux("French"),
                "editor.style.apply.heading2",
            ),
        ] {
            let press = read(keys, held, KeyBindings, &places);
            assert_eq!(commands(&press), [command], "{keys}");
        }
    }

    #[test]
    fn alt_graph_types_and_ctrl_with_alt_runs() {
        let letter = read("ctrl-alt-s->ś", NONE, CharacterInput, &finnish_windows());
        assert!(letter.is_alt_graph);
        assert!(commands(&letter).is_empty());
        let styles = read("ctrl-alt-s->s", NONE, KeyBindings, &linux("Finnish"));
        assert_eq!(commands(&styles), ["editor.styles.edit"]);
    }

    #[test]
    fn a_dead_key_is_marked() {
        let accent = read("´->´", NONE, CharacterInput, &finnish_windows());
        assert_eq!(accent.typed, Typed::Dead('´'));
    }

    #[test]
    fn keys_without_a_meaning_are_left_alone() {
        for name in ["shift", "control", "volumeup"] {
            let keystroke = Keystroke {
                key: name.into(),
                ..Keystroke::default()
            };
            let press = key_press(&keystroke, NONE, KeyBindings, &finnish_windows());
            assert_eq!(press, None);
        }
    }
}
