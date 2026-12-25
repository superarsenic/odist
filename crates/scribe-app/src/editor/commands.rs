use scribe_core::{Look, StyleRef};
use scribe_layout::Movement;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditorCommand {
    Move(Step),
    Select(Step),
    SelectAll,
    BreakParagraph,
    BreakLine,
    DeleteBackward,
    DeleteForward,
    DeleteWordBackward,
    DeleteWordForward,
    Undo,
    Redo,
    Toggle(Look),
    ApplyStyle(StyleRef),
    Copy,
    Cut,
    Paste,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Layout(Movement),
    ParagraphUp,
    ParagraphDown,
}

const PARAGRAPH_STEPS: [(&str, Step); 2] = [
    ("paragraph.up", Step::ParagraphUp),
    ("paragraph.down", Step::ParagraphDown),
];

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

const EDITS: [(&str, EditorCommand); 28] = [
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
    ("editor.copy", EditorCommand::Copy),
    ("editor.cut", EditorCommand::Cut),
    ("editor.paste", EditorCommand::Paste),
    ("editor.pastePlain", EditorCommand::Paste),
    ("editor.format.bold", EditorCommand::Toggle(Look::BOLD)),
    ("editor.format.italic", EditorCommand::Toggle(Look::ITALIC)),
    (
        "editor.format.underline",
        EditorCommand::Toggle(Look::UNDERLINE),
    ),
    ("editor.style.apply.body", apply(StyleRef::Body)),
    ("editor.style.apply.title", apply(StyleRef::Title)),
    ("editor.style.apply.subtitle", apply(StyleRef::Subtitle)),
    ("editor.style.apply.caption", apply(StyleRef::Caption)),
    ("editor.style.apply.footnote", apply(StyleRef::Footnote)),
    ("editor.style.apply.quote", apply(StyleRef::Quote)),
    ("editor.style.apply.heading1", apply(StyleRef::Heading(1))),
    ("editor.style.apply.heading2", apply(StyleRef::Heading(2))),
    ("editor.style.apply.heading3", apply(StyleRef::Heading(3))),
    ("editor.style.apply.heading4", apply(StyleRef::Heading(4))),
    ("editor.style.apply.heading5", apply(StyleRef::Heading(5))),
    ("editor.style.apply.heading6", apply(StyleRef::Heading(6))),
];

const fn apply(style: StyleRef) -> EditorCommand {
    EditorCommand::ApplyStyle(style)
}

impl EditorCommand {
    pub fn called(id: &str) -> Option<Self> {
        if let Some(name) = id.strip_prefix("editor.move.") {
            return Step::called(name).map(Self::Move);
        }
        if let Some(name) = id.strip_prefix("editor.select.") {
            return Step::called(name).map(Self::Select);
        }
        EDITS
            .iter()
            .find(|(known, _)| *known == id)
            .map(|(_, command)| *command)
    }
}

impl Step {
    fn every() -> impl Iterator<Item = (&'static str, Self)> {
        let in_layout = MOVEMENTS.map(|(name, movement)| (name, Self::Layout(movement)));
        in_layout.into_iter().chain(PARAGRAPH_STEPS)
    }

    fn called(name: &str) -> Option<Self> {
        Self::every()
            .find(|(known, _)| *known == name)
            .map(|(_, step)| step)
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
        let movements = Step::every().flat_map(|(name, _)| {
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
