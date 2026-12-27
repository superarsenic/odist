use crate::command::{Category, Command};
use crate::hints::Hint;
use crate::key::{Key, Named};
use crate::keymap::Keymap;
use crate::press::KeyPress;
use crate::shortcut::{Modifiers, Stroke};

const COMMANDS_OF_FIND_BAR: [&str; 4] = [
    "editor.find",
    "editor.replace",
    "editor.findNext",
    "editor.findPrevious",
];

const KEYS_OF_TEXT_FIELDS: [&str; 24] = [
    "Mod+A",
    "Mod+C",
    "Mod+X",
    "Mod+V",
    "Mod+Z",
    "Mod+Y",
    "Mod+Shift+Z",
    "Undo",
    "Redo",
    "Alt+Backspace",
    "Alt+Shift+Backspace",
    "Mod+Ins",
    "Shift+Ins",
    "Shift+Del",
    "Mod+Backspace",
    "Mod+Del",
    "Mod+Left",
    "Mod+Right",
    "Mod+Shift+Left",
    "Mod+Shift+Right",
    "Mod+Home",
    "Mod+End",
    "Mod+Shift+Home",
    "Mod+Shift+End",
];

const CATEGORIES_BESIDE_A_COMMENT: [Category; 7] = [
    Category::Application,
    Category::Document,
    Category::Navigation,
    Category::Window,
    Category::View,
    Category::Chapters,
    Category::Projects,
];

fn leaves_the_text_alone(id: &str) -> bool {
    Command::find(id).is_some_and(|command| CATEGORIES_BESIDE_A_COMMENT.contains(&command.category))
}

fn edits_a_field(press: &KeyPress) -> bool {
    let strokes = press.strokes();
    KEYS_OF_TEXT_FIELDS
        .iter()
        .filter_map(|text| text.parse::<Stroke>().ok())
        .any(|stroke| strokes.contains(&stroke))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    Document,
    Panel,
    TextField,
    Comment,
    FindBar,
    Dialog,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Unused,
    Taken,
    Waiting,
    Run(Vec<String>),
    RunAndPressAgain(Vec<String>),
}

pub type VimKeys<'a> = &'a mut dyn FnMut(&KeyPress) -> bool;

#[derive(Clone, Debug, Default)]
pub struct KeyInput {
    pressed: Vec<Vec<Stroke>>,
}

impl KeyInput {
    pub fn press(
        &mut self,
        keymap: &Keymap,
        focus: Focus,
        press: &KeyPress,
        vim: Option<VimKeys<'_>>,
    ) -> Outcome {
        if focus == Focus::Dialog {
            self.pressed.clear();
            return Outcome::Unused;
        }
        if self.is_waiting() {
            return self.continue_with(keymap, press);
        }
        if focus == Focus::Document && vim.is_some_and(|takes| takes(press)) {
            return Outcome::Taken;
        }
        if matches!(focus, Focus::TextField | Focus::Comment) && edits_a_field(press) {
            return Outcome::Unused;
        }
        self.pressed.push(press.strokes());
        let mut found = keymap.find(&self.pressed);
        if focus == Focus::FindBar {
            found.continues = false;
            found
                .commands
                .retain(|command| COMMANDS_OF_FIND_BAR.contains(&command.as_str()));
        }
        if focus == Focus::Comment {
            found
                .commands
                .retain(|command| leaves_the_text_alone(command));
        }
        if found.continues {
            return Outcome::Waiting;
        }
        self.pressed.clear();
        if found.commands.is_empty() {
            Outcome::Unused
        } else {
            Outcome::Run(found.commands)
        }
    }

    pub fn is_waiting(&self) -> bool {
        !self.pressed.is_empty()
    }

    pub fn time_is_up(&mut self, keymap: &Keymap) -> Outcome {
        let commands = keymap.find(&std::mem::take(&mut self.pressed)).commands;
        if commands.is_empty() {
            Outcome::Taken
        } else {
            Outcome::Run(commands)
        }
    }

    pub fn cancel(&mut self) {
        self.pressed.clear();
    }

    pub fn hints(&self, keymap: &Keymap) -> Vec<Hint> {
        if self.is_waiting() {
            keymap.hints(&self.pressed)
        } else {
            Vec::new()
        }
    }

    pub fn pending_keys(&self) -> String {
        let keys: Vec<String> = self
            .pressed
            .iter()
            .filter_map(|meanings| meanings.first())
            .map(ToString::to_string)
            .collect();
        keys.join(" ")
    }

    fn continue_with(&mut self, keymap: &Keymap, press: &KeyPress) -> Outcome {
        if press.key == Key::Named(Named::Escape) && press.modifiers == Modifiers::NONE {
            self.cancel();
            return Outcome::Taken;
        }
        let before = keymap.find(&self.pressed).commands;
        self.pressed.push(press.strokes());
        let found = keymap.find(&self.pressed);
        if found.continues {
            return Outcome::Waiting;
        }
        self.cancel();
        if !found.commands.is_empty() {
            Outcome::Run(found.commands)
        } else if before.is_empty() {
            Outcome::Taken
        } else {
            Outcome::RunAndPressAgain(before)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_of_text_fields_can_be_read() {
        for text in KEYS_OF_TEXT_FIELDS {
            assert!(text.parse::<Stroke>().is_ok(), "{text}");
        }
    }
}
