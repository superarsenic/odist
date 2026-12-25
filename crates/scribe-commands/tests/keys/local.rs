use scribe_commands::{
    COMMANDS, KeyPress, LOCAL_COMMANDS, LocalCommand, Place, Shortcut, Stroke, Typed,
};
use std::collections::BTreeSet;

fn press(text: &str) -> KeyPress {
    let Stroke { modifiers, key } = text.parse().unwrap();
    KeyPress::new(modifiers, key)
}

fn pressed(place: Place, press: &KeyPress) -> Option<&'static str> {
    LocalCommand::pressed(place, press).map(|command| command.id)
}

#[test]
fn local_commands_have_ids_and_titles_that_no_other_command_has() {
    let all: Vec<_> = COMMANDS
        .iter()
        .chain(LOCAL_COMMANDS.iter().map(|local| &local.command))
        .collect();
    let ids: BTreeSet<_> = all.iter().map(|command| command.id).collect();
    assert_eq!(ids.len(), all.len());
    let titles: BTreeSet<_> = LOCAL_COMMANDS
        .iter()
        .map(|local| local.command.title)
        .collect();
    assert_eq!(titles.len(), LOCAL_COMMANDS.len());
}

#[test]
fn local_keys_are_single_keys_and_mean_one_command_in_their_place() {
    let mut used = Vec::new();
    for local in LOCAL_COMMANDS {
        for text in local.command.shortcuts {
            let shortcut: Shortcut = text.parse().unwrap();
            assert_eq!(shortcut.strokes().len(), 1, "{text}");
            let key = (local.place, shortcut);
            assert!(!used.contains(&key), "{key:?}");
            used.push(key);
        }
    }
}

#[test]
fn the_keys_of_the_text_never_hide_or_repeat_a_shortcut() {
    let shortcuts: BTreeSet<Shortcut> = COMMANDS
        .iter()
        .flat_map(|command| command.shortcuts)
        .map(|text| text.parse().unwrap())
        .collect();
    for command in LocalCommand::in_place(Place::Text) {
        assert!(!command.shortcuts.is_empty(), "{}", command.id);
        for text in command.shortcuts {
            assert!(!shortcuts.contains(&text.parse().unwrap()), "{text}");
        }
    }
}

#[test]
fn a_key_runs_the_command_of_the_place_that_has_the_focus() {
    let erase = press("Backspace");
    assert_eq!(pressed(Place::Text, &erase), Some("editor.delete.backward"));
    assert_eq!(
        pressed(Place::BorderEdges, &erase),
        Some("editor.table.borders.line.none")
    );
    assert_eq!(pressed(Place::BorderLine, &erase), None);
    assert_eq!(
        pressed(Place::Text, &press("Ctrl+Shift+Left")),
        Some("editor.select.word.left")
    );
    assert_eq!(pressed(Place::Text, &press("a").typing('a')), None);
}

#[test]
fn a_key_that_types_with_alt_graph_runs_nothing() {
    let typing = KeyPress {
        is_alt_graph: true,
        typed: Typed::Char('ą'),
        ..press("A")
    };
    assert_eq!(pressed(Place::BorderEdges, &typing), None);
}
