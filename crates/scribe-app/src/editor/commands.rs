use scribe_layout::Movement;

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

const MOVEMENTS: [(&str, Movement); 12] = [
    ("left", Movement::Left),
    ("right", Movement::Right),
    ("word.left", Movement::WordLeft),
    ("word.right", Movement::WordRight),
    ("up", Movement::Up),
    ("down", Movement::Down),
    ("page.up", Movement::PageUp),
    ("page.down", Movement::PageDown),
    ("line.start", Movement::LineStart),
    ("line.end", Movement::LineEnd),
    ("document.start", Movement::DocumentStart),
    ("document.end", Movement::DocumentEnd),
];

const EDITS: [(&str, EditorCommand); 9] = [
    ("editor.selectAll", EditorCommand::SelectAll),
    ("editor.break.paragraph", EditorCommand::BreakParagraph),
    ("editor.lineBreak", EditorCommand::BreakLine),
    ("editor.delete.backward", EditorCommand::DeleteBackward),
    ("editor.delete.forward", EditorCommand::DeleteForward),
    (
        "editor.delete.word.backward",
        EditorCommand::DeleteWordBackward,
    ),
    (
        "editor.delete.word.forward",
        EditorCommand::DeleteWordForward,
    ),
    ("editor.undo", EditorCommand::Undo),
    ("editor.redo", EditorCommand::Redo),
];

impl EditorCommand {
    pub fn called(id: &str) -> Option<Self> {
        let movement = |name: &str| {
            let mut movements = MOVEMENTS.iter();
            movements
                .find(|(known, _)| *known == name)
                .map(|(_, movement)| *movement)
        };
        if let Some(name) = id.strip_prefix("editor.move.") {
            return movement(name).map(Self::Move);
        }
        if let Some(name) = id.strip_prefix("editor.select.") {
            return movement(name).map(Self::Select);
        }
        EDITS
            .iter()
            .find(|(known, _)| *known == id)
            .map(|(_, command)| *command)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scribe_commands::{Command, LocalCommand, Place};

    #[test]
    fn every_command_of_the_text_can_run() {
        for command in LocalCommand::in_place(Place::Text) {
            assert!(
                EditorCommand::called(command.id).is_some(),
                "{}",
                command.id
            );
        }
    }

    #[test]
    fn everything_that_can_run_is_in_the_list_of_commands() {
        let movements = MOVEMENTS.iter().flat_map(|(name, _)| {
            [
                format!("editor.move.{name}"),
                format!("editor.select.{name}"),
            ]
        });
        let edits = EDITS.iter().map(|(id, _)| (*id).to_owned());
        for id in movements.chain(edits) {
            assert!(
                Command::find(&id).is_some() || LocalCommand::find(&id).is_some(),
                "{id}"
            );
            assert!(EditorCommand::called(&id).is_some(), "{id}");
        }
    }
}
