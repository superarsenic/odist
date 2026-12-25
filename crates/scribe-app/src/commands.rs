use gpui::{
    Action, App, InvalidKeystrokeError, KeyBinding, KeyBindingContextPredicate, SharedString,
};
use scribe_commands::{Key, LocalCommand, Place, Shortcut, Stroke};
use std::rc::Rc;

#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = scribe, no_json)]
pub struct Run {
    pub command: SharedString,
}

impl Run {
    pub fn new(command: &'static str) -> Self {
        Self {
            command: command.into(),
        }
    }
}

pub fn bindings_in(
    place: Place,
    context: &str,
    cx: &App,
) -> Result<Vec<KeyBinding>, InvalidKeystrokeError> {
    let context = KeyBindingContextPredicate::parse(context).ok().map(Rc::new);
    LocalCommand::in_place(place)
        .flat_map(|command| {
            let shortcuts = command.shortcuts.iter();
            shortcuts.filter_map(move |text| Some((command.id, text.parse().ok()?)))
        })
        .map(|(id, shortcut)| {
            let run = Box::new(Run::new(id));
            KeyBinding::load(&written(&shortcut), run, context.clone(), false, None, cx)
        })
        .collect()
}

fn written(shortcut: &Shortcut) -> String {
    let strokes: Vec<String> = shortcut.strokes().iter().map(written_stroke).collect();
    strokes.join(" ")
}

fn written_stroke(stroke: &Stroke) -> String {
    let held = [
        (stroke.modifiers.control, "ctrl-"),
        (stroke.modifiers.alt, "alt-"),
        (stroke.modifiers.shift, "shift-"),
        (stroke.modifiers.command, "cmd-"),
    ];
    let key = match stroke.key {
        Key::Char(character) => character.to_string(),
        Key::Function(number) => format!("f{number}"),
        Key::Named(named) => format!("{named:?}").to_lowercase(),
    };
    let held = held.into_iter().filter(|(is_held, _)| *is_held);
    held.map(|(_, name)| name).chain([key.as_str()]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcuts_are_written_the_way_gpui_reads_them() {
        for (shortcut, expected) in [
            ("Shift+A", "shift-a"),
            ("Del", "delete"),
            ("Ctrl+Alt+PgUp", "ctrl-alt-pageup"),
            ("Ctrl+K F5", "ctrl-k f5"),
            ("Ctrl+-", "ctrl--"),
        ] {
            let written = written(&shortcut.parse().unwrap());
            assert_eq!(written, expected);
            for stroke in written.split(' ') {
                gpui::Keystroke::parse_with_os(stroke, gpui::OperatingSystem::Windows).unwrap();
            }
        }
    }

    #[gpui::test]
    fn the_keys_of_a_place_become_bindings(cx: &mut gpui::TestAppContext) {
        let keys = LocalCommand::in_place(Place::BorderEdges)
            .map(|command| command.shortcuts.len())
            .sum::<usize>();
        let bindings = cx.update(|cx| bindings_in(Place::BorderEdges, "Edges", cx));
        let bindings = bindings.unwrap();
        assert_eq!(bindings.len(), keys);
        assert!(bindings.iter().all(|binding| binding.predicate().is_some()));
    }
}
