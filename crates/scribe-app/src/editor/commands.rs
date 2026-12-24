use crate::commands::{Command, Shortcut};
use gpui::App;
use scribe_layout::Movement;

pub const EDITOR_CONTEXT: &str = "Editor";

const CATEGORY: &str = "Text";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditorCommand {
    Move(Movement),
    Select(Movement),
    SelectAll,
    BreakParagraph,
    BreakLine,
    DeleteBackward,
    DeleteForward,
    DeleteWordBackward,
    DeleteWordForward,
    Undo,
    Redo,
}

pub const COMMANDS: [(EditorCommand, Command); 33] = {
    use EditorCommand::{Move, Select};
    use Movement as To;
    [
        entry(Move(To::Left), "editor.move.left", "Move left"),
        entry(Move(To::Right), "editor.move.right", "Move right"),
        entry(
            Move(To::WordLeft),
            "editor.move.word.left",
            "Move a word left",
        ),
        entry(
            Move(To::WordRight),
            "editor.move.word.right",
            "Move a word right",
        ),
        entry(Move(To::Up), "editor.move.up", "Move up"),
        entry(Move(To::Down), "editor.move.down", "Move down"),
        entry(Move(To::PageUp), "editor.move.page.up", "Move a page up"),
        entry(
            Move(To::PageDown),
            "editor.move.page.down",
            "Move a page down",
        ),
        entry(
            Move(To::LineStart),
            "editor.move.line.start",
            "Move to the start of the line",
        ),
        entry(
            Move(To::LineEnd),
            "editor.move.line.end",
            "Move to the end of the line",
        ),
        entry(
            Move(To::DocumentStart),
            "editor.move.document.start",
            "Move to the start of the document",
        ),
        entry(
            Move(To::DocumentEnd),
            "editor.move.document.end",
            "Move to the end of the document",
        ),
        entry(Select(To::Left), "editor.select.left", "Select left"),
        entry(Select(To::Right), "editor.select.right", "Select right"),
        entry(
            Select(To::WordLeft),
            "editor.select.word.left",
            "Select a word left",
        ),
        entry(
            Select(To::WordRight),
            "editor.select.word.right",
            "Select a word right",
        ),
        entry(Select(To::Up), "editor.select.up", "Select up"),
        entry(Select(To::Down), "editor.select.down", "Select down"),
        entry(
            Select(To::PageUp),
            "editor.select.page.up",
            "Select a page up",
        ),
        entry(
            Select(To::PageDown),
            "editor.select.page.down",
            "Select a page down",
        ),
        entry(
            Select(To::LineStart),
            "editor.select.line.start",
            "Select to the start of the line",
        ),
        entry(
            Select(To::LineEnd),
            "editor.select.line.end",
            "Select to the end of the line",
        ),
        entry(
            Select(To::DocumentStart),
            "editor.select.document.start",
            "Select to the start of the document",
        ),
        entry(
            Select(To::DocumentEnd),
            "editor.select.document.end",
            "Select to the end of the document",
        ),
        entry(EditorCommand::SelectAll, "editor.select.all", "Select all"),
        entry(
            EditorCommand::BreakParagraph,
            "editor.break.paragraph",
            "New paragraph",
        ),
        entry(EditorCommand::BreakLine, "editor.break.line", "New line"),
        entry(
            EditorCommand::DeleteBackward,
            "editor.delete.backward",
            "Delete backward",
        ),
        entry(
            EditorCommand::DeleteForward,
            "editor.delete.forward",
            "Delete forward",
        ),
        entry(
            EditorCommand::DeleteWordBackward,
            "editor.delete.word.backward",
            "Delete a word backward",
        ),
        entry(
            EditorCommand::DeleteWordForward,
            "editor.delete.word.forward",
            "Delete a word forward",
        ),
        entry(EditorCommand::Undo, "editor.undo", "Undo"),
        entry(EditorCommand::Redo, "editor.redo", "Redo"),
    ]
};

const fn entry(
    command: EditorCommand,
    id: &'static str,
    title: &'static str,
) -> (EditorCommand, Command) {
    let category = CATEGORY;
    (
        command,
        Command {
            id,
            title,
            category,
        },
    )
}

const KEYS: [(&str, &str); 36] = [
    ("left", "editor.move.left"),
    ("right", "editor.move.right"),
    ("ctrl-left", "editor.move.word.left"),
    ("ctrl-right", "editor.move.word.right"),
    ("up", "editor.move.up"),
    ("down", "editor.move.down"),
    ("pageup", "editor.move.page.up"),
    ("pagedown", "editor.move.page.down"),
    ("home", "editor.move.line.start"),
    ("end", "editor.move.line.end"),
    ("ctrl-home", "editor.move.document.start"),
    ("ctrl-end", "editor.move.document.end"),
    ("shift-left", "editor.select.left"),
    ("shift-right", "editor.select.right"),
    ("ctrl-shift-left", "editor.select.word.left"),
    ("ctrl-shift-right", "editor.select.word.right"),
    ("shift-up", "editor.select.up"),
    ("shift-down", "editor.select.down"),
    ("shift-pageup", "editor.select.page.up"),
    ("shift-pagedown", "editor.select.page.down"),
    ("shift-home", "editor.select.line.start"),
    ("shift-end", "editor.select.line.end"),
    ("ctrl-shift-home", "editor.select.document.start"),
    ("ctrl-shift-end", "editor.select.document.end"),
    ("ctrl-a", "editor.select.all"),
    ("enter", "editor.break.paragraph"),
    ("shift-enter", "editor.break.line"),
    ("backspace", "editor.delete.backward"),
    ("shift-backspace", "editor.delete.backward"),
    ("delete", "editor.delete.forward"),
    ("ctrl-backspace", "editor.delete.word.backward"),
    ("ctrl-delete", "editor.delete.word.forward"),
    ("ctrl-z", "editor.undo"),
    ("ctrl-y", "editor.redo"),
    ("ctrl-shift-z", "editor.redo"),
    ("alt-backspace", "editor.undo"),
];

pub fn shortcuts() -> impl Iterator<Item = Shortcut> {
    KEYS.into_iter().map(|(keys, command)| Shortcut {
        keys,
        command,
        context: EDITOR_CONTEXT,
    })
}

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys(shortcuts().map(|shortcut| shortcut.binding()));
}

pub fn command_called(id: &str) -> Option<EditorCommand> {
    COMMANDS
        .iter()
        .find(|(_, command)| command.id == id)
        .map(|(command, _)| *command)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_command_has_a_key_and_every_key_a_command() {
        let commands: HashSet<_> = COMMANDS.iter().map(|(_, command)| command.id).collect();
        let with_keys: HashSet<_> = shortcuts().map(|shortcut| shortcut.command).collect();
        assert_eq!(commands.len(), COMMANDS.len());
        assert_eq!(commands, with_keys);
    }

    #[test]
    fn no_key_is_given_twice() {
        let keys: HashSet<_> = shortcuts().map(|shortcut| shortcut.keys).collect();
        assert_eq!(keys.len(), KEYS.len());
    }
}
