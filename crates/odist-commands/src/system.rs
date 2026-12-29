use crate::command::Command;
use crate::keymap::Keymap;
use crate::list::COMMANDS;
use crate::shortcut::Shortcut;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum System {
    Mac,
    Other,
}

impl System {
    pub const CURRENT: Self = if cfg!(target_os = "macos") {
        Self::Mac
    } else {
        Self::Other
    };
}

const FOLLOWING_LINKS: [&str; 2] = ["Hold Ctrl", "Hold Cmd"];

const ON_MAC: &[(&str, &[&str])] = &[
    ("app.preferences", &["Mod+,"]),
    ("editor.undo", &["Mod+Z", "Undo"]),
    ("editor.redo", &["Mod+Shift+Z", "Mod+Y", "Redo"]),
    ("editor.copy", &["Mod+C", "Copy"]),
    ("editor.cut", &["Mod+X", "Cut"]),
    ("editor.paste", &["Mod+V", "Paste"]),
    ("editor.replace", &["Ctrl+H"]),
    ("editor.findNext", &["Mod+G", "F3"]),
    ("editor.findPrevious", &["Mod+Shift+G", "Shift+F3"]),
    ("editor.place.forward", &["Ctrl+Mod+Right"]),
    ("editor.place.back", &["Ctrl+Mod+Left"]),
    ("view.distractionFree.toggle", &["Ctrl+Mod+F", "F11"]),
    ("editor.style.apply.body", &["Mod+Alt+0"]),
    ("editor.style.apply.title", &["Ctrl+Mod+T"]),
    ("editor.style.apply.subtitle", &["Ctrl+Mod+Shift+T"]),
    ("editor.style.apply.quote", &["Ctrl+Mod+U"]),
    ("editor.style.apply.heading1", &["Mod+Alt+1"]),
    ("editor.style.apply.heading2", &["Mod+Alt+2"]),
    ("editor.style.apply.heading3", &["Mod+Alt+3"]),
    ("editor.style.apply.heading4", &["Mod+Alt+4"]),
    ("editor.style.apply.heading5", &["Mod+Alt+5"]),
    ("editor.style.apply.heading6", &["Mod+Alt+6"]),
    ("editor.format.superscript", &["Ctrl+."]),
    ("editor.format.subscript", &["Ctrl+,"]),
    ("editor.paragraph.indent", &["Ctrl+M"]),
    ("editor.paragraph.outdent", &["Ctrl+Shift+M"]),
    ("editor.table.moveRowUp", &["Ctrl+Mod+Shift+Up"]),
    ("editor.table.moveRowDown", &["Ctrl+Mod+Shift+Down"]),
    ("editor.table.moveColumnLeft", &["Ctrl+Mod+Shift+Left"]),
    ("editor.table.moveColumnRight", &["Ctrl+Mod+Shift+Right"]),
    ("editor.paragraph.moveUp", &["Ctrl+Mod+Shift+Up"]),
    ("editor.paragraph.moveDown", &["Ctrl+Mod+Shift+Down"]),
    ("editor.section.moveUp", &["Ctrl+Mod+Shift+Up"]),
    ("editor.section.moveDown", &["Ctrl+Mod+Shift+Down"]),
    ("workspace.deleteChapter", &["Mod+Shift+Backspace"]),
    ("workspace.nextChapter", &["Ctrl+Tab", "Mod+PgDown"]),
    ("workspace.previousChapter", &["Ctrl+Shift+Tab", "Mod+PgUp"]),
    ("editor.find.matchCase", &["Mod+Alt+C"]),
    ("editor.find.wholeWord", &["Mod+Alt+W"]),
    ("editor.find.expression", &["Mod+Alt+R"]),
    ("editor.find.replaceAll", &["Mod+Alt+A"]),
    ("editor.move.word.left", &["Alt+Left"]),
    ("editor.move.word.right", &["Alt+Right"]),
    ("editor.move.paragraph.up", &["Alt+Up"]),
    ("editor.move.paragraph.down", &["Alt+Down"]),
    ("editor.move.line.start", &["Mod+Left", "Home"]),
    ("editor.move.line.end", &["Mod+Right", "End"]),
    ("editor.move.document.start", &["Mod+Up", "Mod+Home"]),
    ("editor.move.document.end", &["Mod+Down", "Mod+End"]),
    ("editor.select.word.left", &["Alt+Shift+Left"]),
    ("editor.select.word.right", &["Alt+Shift+Right"]),
    ("editor.select.paragraph.up", &["Alt+Shift+Up"]),
    ("editor.select.paragraph.down", &["Alt+Shift+Down"]),
    (
        "editor.select.line.start",
        &["Mod+Shift+Left", "Shift+Home"],
    ),
    ("editor.select.line.end", &["Mod+Shift+Right", "Shift+End"]),
    (
        "editor.select.document.start",
        &["Mod+Shift+Up", "Mod+Shift+Home"],
    ),
    (
        "editor.select.document.end",
        &["Mod+Shift+Down", "Mod+Shift+End"],
    ),
    ("editor.delete.word.backward", &["Alt+Backspace"]),
    ("editor.delete.word.forward", &["Alt+Del"]),
];

pub fn key_for(system: System, written: &str) -> String {
    let same = || written.to_owned();
    let Ok(shortcut) = Shortcut::read(written, System::Other) else {
        return same();
    };
    let user = COMMANDS.iter().find(|command| {
        let shortcuts = command.default_shortcuts_on(System::Other);
        shortcuts.contains(&shortcut)
    });
    let here = user.map(|command| command.default_shortcuts_on(system));
    let here = here.as_ref().and_then(|shortcuts| shortcuts.first());
    match system {
        System::Mac => here.map_or_else(same, |shortcut| shortcut.written_on(system)),
        System::Other => same(),
    }
}

pub fn advice_for(system: System, text: &str) -> String {
    let [elsewhere, on_mac] = FOLLOWING_LINKS;
    match system {
        System::Mac => text.replace(elsewhere, on_mac),
        System::Other => text.to_owned(),
    }
}

impl Command {
    pub fn keys(&self) -> &'static [&'static str] {
        self.keys_on(System::CURRENT)
    }

    pub fn keys_on(&self, system: System) -> &'static [&'static str] {
        let own = ON_MAC.iter().find(|(id, _)| *id == self.id);
        match (system, own) {
            (System::Mac, Some((_, keys))) => keys,
            _ => self.shortcuts,
        }
    }

    pub fn default_shortcuts_on(&self, system: System) -> Vec<Shortcut> {
        let keys = self.keys_on(system).iter();
        keys.filter_map(|text| Shortcut::read(text, system).ok())
            .collect()
    }
}

impl Keymap {
    pub fn of_system(system: System) -> Self {
        Self::with_shortcuts(|command| command.default_shortcuts_on(system))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::key::{Key, Named};
    use crate::local::{LOCAL_COMMANDS, Place};
    use crate::shortcut::{Modifiers, Stroke};
    use std::collections::HashMap;

    const KEPT_BY_MACOS: [&str; 7] = [
        "Mod+H",
        "Mod+Alt+H",
        "Mod+M",
        "Mod+Tab",
        "Mod+Space",
        "Mod+Alt+Esc",
        "Mod+Shift+Q",
    ];
    const SHARED_BY_PLACE: [&str; 4] = [
        "editor.paragraph.moveUp",
        "editor.paragraph.moveDown",
        "editor.section.moveUp",
        "editor.section.moveDown",
    ];

    fn everywhere() -> impl Iterator<Item = Command> {
        let local = LOCAL_COMMANDS.iter().map(|local| local.command);
        COMMANDS.iter().copied().chain(local)
    }

    fn mac(text: &str) -> Shortcut {
        Shortcut::read(text, System::Mac).unwrap()
    }

    #[test]
    fn every_mac_shortcut_belongs_to_a_command_and_can_be_read() {
        for (id, keys) in ON_MAC {
            assert!(everywhere().any(|command| command.id == *id), "{id}");
            for text in *keys {
                assert!(Shortcut::read(text, System::Mac).is_ok(), "{text}");
            }
        }
    }

    #[test]
    fn mod_is_the_command_key_on_a_mac_only() {
        let held = |system| Stroke::read("Mod+B", system).unwrap().modifiers;
        assert_eq!(held(System::Other), Modifiers::CONTROL);
        assert!(held(System::Mac).command && !held(System::Mac).control);
        assert!(mac("Ctrl+B").strokes()[0].modifiers.control);
    }

    #[test]
    fn option_with_a_character_types_on_a_mac() {
        for command in everywhere() {
            for shortcut in command.default_shortcuts_on(System::Mac) {
                for stroke in shortcut.strokes() {
                    let held = stroke.modifiers;
                    let is_typed = held.alt && !held.command && !held.control;
                    let types = matches!(stroke.key, Key::Char(_) | Key::Named(Named::Space));
                    assert!(!(is_typed && types), "{}: {shortcut}", command.id);
                }
            }
        }
    }

    #[test]
    fn keys_of_macos_itself_are_left_alone() {
        let kept = KEPT_BY_MACOS.map(mac);
        for command in everywhere() {
            for shortcut in command.default_shortcuts_on(System::Mac) {
                assert!(!kept.contains(&shortcut), "{}: {shortcut}", command.id);
            }
        }
    }

    #[test]
    fn no_two_commands_share_a_key_unless_they_do_elsewhere() {
        let mut users: HashMap<Shortcut, &str> = HashMap::new();
        for place in [None, Some(Place::Window), Some(Place::Text)] {
            let commands: Vec<Command> = match place {
                None => COMMANDS.to_vec(),
                Some(place) => LOCAL_COMMANDS
                    .iter()
                    .filter(|local| local.place == place)
                    .map(|local| local.command)
                    .collect(),
            };
            for command in commands {
                for shortcut in command.default_shortcuts_on(System::Mac) {
                    let is_shared = SHARED_BY_PLACE.contains(&command.id)
                        || ["Alt+Enter", "Tab", "Shift+Tab"]
                            .map(mac)
                            .contains(&shortcut);
                    let before = users.insert(shortcut.clone(), command.id);
                    assert!(
                        before.is_none() || is_shared,
                        "{shortcut}: {before:?} and {}",
                        command.id
                    );
                }
            }
        }
    }

    #[test]
    fn a_key_written_for_other_systems_becomes_the_one_of_a_mac() {
        for (written, on_mac) in [
            ("Ctrl+B", "Cmd+B"),
            ("Alt+0", "Cmd+Option+0"),
            ("Ctrl+H", "Ctrl+H"),
            ("Shift+F3", "Cmd+Shift+G"),
            ("Alt+Enter", "Option+Enter"),
            ("Tab", "Tab"),
            ("Space f b", "Space f b"),
        ] {
            assert_eq!(key_for(System::Mac, written), on_mac);
            assert_eq!(key_for(System::Other, written), written);
        }
    }

    #[test]
    fn no_command_loses_its_keys_on_a_mac() {
        for command in everywhere() {
            let has_keys = !command.keys_on(System::Mac).is_empty();
            assert_eq!(has_keys, !command.shortcuts.is_empty(), "{}", command.id);
        }
        assert_eq!(
            Keymap::of_system(System::Mac).shortcuts("app.quit"),
            [mac("Mod+Q")]
        );
    }
}
