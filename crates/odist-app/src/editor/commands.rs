use super::boxes::BoxCommand;
use super::changes::ChangeCommand;
use super::comments::CommentCommand;
use super::contents::ContentsCommand;
use super::footnotes::FootnoteCommand;
use super::images::ImageCommand;
use super::links::LinkCommand;
use super::lists::ListCommand;
use super::pasting::PasteWish;
use super::tables::TableCommand;
use odist_core::edit::Side;
use odist_core::{Alignment, CharacterStyleRef, Look, NamedColor, ParagraphBreak, StyleRef};
use odist_interchange::PasteLook;
use odist_layout::Movement;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditorCommand {
    RemoveExtensionBlock,
    Move(Step),
    Select(Step),
    SelectAll,
    TakeTag,
    BreakParagraph,
    BreakLine,
    InsertTab,
    MoveParagraphs(Side),
    DeleteBackward,
    DeleteForward,
    DeleteWordBackward,
    DeleteWordForward,
    Undo,
    Redo,
    Toggle(Look),
    ApplyStyle(StyleRef),
    CharacterStyle(Option<CharacterStyleRef>),
    StepTextSize(i8),
    ClearFormatting,
    Color(Option<NamedColor>),
    Highlight(Option<NamedColor>),
    Align(Alignment),
    Indent(i8),
    ClearParagraphFormat,
    KeepWithNext,
    Columns(Option<u8>),
    GoToColumn(i32),
    Break(ParagraphBreak),
    HorizontalLine,
    Contents(ContentsCommand),
    RemoveBreaks,
    Box(BoxCommand),
    Change(ChangeCommand),
    Comment(CommentCommand),
    Image(ImageCommand),
    Footnote(FootnoteCommand),
    Link(LinkCommand),
    List(ListCommand),
    Table(TableCommand),
    Copy,
    Cut,
    Paste(PasteWish),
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

const EDITS: [(&str, EditorCommand); 75] = [
    (
        "editor.paragraph.moveUp",
        EditorCommand::MoveParagraphs(Side::Before),
    ),
    (
        "editor.paragraph.moveDown",
        EditorCommand::MoveParagraphs(Side::After),
    ),
    (
        "editor.character.apply.emphasis",
        EditorCommand::CharacterStyle(Some(CharacterStyleRef::Emphasis)),
    ),
    (
        "editor.character.apply.strong",
        EditorCommand::CharacterStyle(Some(CharacterStyleRef::Strong)),
    ),
    (
        "editor.character.apply.code",
        EditorCommand::CharacterStyle(Some(CharacterStyleRef::Code)),
    ),
    ("editor.character.none", EditorCommand::CharacterStyle(None)),
    ("editor.selectAll", EditorCommand::SelectAll),
    ("editor.break.paragraph", EditorCommand::BreakParagraph),
    ("editor.tag.take", EditorCommand::TakeTag),
    ("editor.lineBreak", EditorCommand::BreakLine),
    ("editor.tab", EditorCommand::InsertTab),
    ("editor.tab.type", EditorCommand::InsertTab),
    (
        "editor.break.page",
        EditorCommand::Break(ParagraphBreak::Page),
    ),
    (
        "editor.break.section",
        EditorCommand::Break(ParagraphBreak::PageSection),
    ),
    (
        "editor.break.continuous",
        EditorCommand::Break(ParagraphBreak::Section),
    ),
    (
        "editor.horizontalLine.insert",
        EditorCommand::HorizontalLine,
    ),
    (
        "editor.contents.insert",
        EditorCommand::Contents(ContentsCommand::Insert),
    ),
    (
        "editor.contents.project",
        EditorCommand::Contents(ContentsCommand::Project),
    ),
    (
        "editor.contents.chapterTitles",
        EditorCommand::Contents(ContentsCommand::ChapterTitles),
    ),
    (
        "editor.contents.pageNumbers",
        EditorCommand::Contents(ContentsCommand::PageNumbers),
    ),
    (
        "editor.contents.moreLevels",
        EditorCommand::Contents(ContentsCommand::MoreLevels),
    ),
    (
        "editor.contents.fewerLevels",
        EditorCommand::Contents(ContentsCommand::FewerLevels),
    ),
    (
        "editor.contents.open",
        EditorCommand::Contents(ContentsCommand::Open),
    ),
    ("editor.break.remove", EditorCommand::RemoveBreaks),
    (
        "editor.extensionBlock.remove",
        EditorCommand::RemoveExtensionBlock,
    ),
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
    ("editor.paste", EditorCommand::Paste(PasteWish::Usual)),
    (
        "editor.pasteOriginal",
        EditorCommand::Paste(PasteWish::Look(PasteLook::Original)),
    ),
    (
        "editor.pastePlain",
        EditorCommand::Paste(PasteWish::Look(PasteLook::Plain)),
    ),
    ("editor.format.bold", EditorCommand::Toggle(Look::BOLD)),
    ("editor.format.italic", EditorCommand::Toggle(Look::ITALIC)),
    (
        "editor.format.underline",
        EditorCommand::Toggle(Look::UNDERLINE),
    ),
    (
        "editor.format.allCaps",
        EditorCommand::Toggle(Look::ALL_CAPS),
    ),
    (
        "editor.format.smallCaps",
        EditorCommand::Toggle(Look::SMALL_CAPS),
    ),
    (
        "editor.format.strikethrough",
        EditorCommand::Toggle(Look::STRIKETHROUGH),
    ),
    (
        "editor.format.superscript",
        EditorCommand::Toggle(Look::SUPERSCRIPT),
    ),
    (
        "editor.format.subscript",
        EditorCommand::Toggle(Look::SUBSCRIPT),
    ),
    ("editor.format.larger", EditorCommand::StepTextSize(1)),
    ("editor.format.smaller", EditorCommand::StepTextSize(-1)),
    ("editor.format.clear", EditorCommand::ClearFormatting),
    ("editor.format.color.none", EditorCommand::Color(None)),
    (
        "editor.format.highlight.none",
        EditorCommand::Highlight(None),
    ),
    ("editor.align.start", EditorCommand::Align(Alignment::Start)),
    (
        "editor.align.center",
        EditorCommand::Align(Alignment::Center),
    ),
    ("editor.align.end", EditorCommand::Align(Alignment::End)),
    (
        "editor.align.justify",
        EditorCommand::Align(Alignment::Justify),
    ),
    ("editor.paragraph.indent", EditorCommand::Indent(1)),
    ("editor.paragraph.outdent", EditorCommand::Indent(-1)),
    (
        "editor.paragraph.clear",
        EditorCommand::ClearParagraphFormat,
    ),
    ("editor.paragraph.keepWithNext", EditorCommand::KeepWithNext),
    ("editor.column.next", EditorCommand::GoToColumn(1)),
    ("editor.column.previous", EditorCommand::GoToColumn(-1)),
    ("editor.columns.0", EditorCommand::Columns(None)),
    ("editor.columns.1", EditorCommand::Columns(Some(1))),
    ("editor.columns.2", EditorCommand::Columns(Some(2))),
    ("editor.columns.3", EditorCommand::Columns(Some(3))),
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

type Colored = fn(Option<NamedColor>) -> EditorCommand;

const COLORS: [(&str, Colored); 2] = [
    ("editor.format.color.", EditorCommand::Color),
    ("editor.format.highlight.", EditorCommand::Highlight),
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
        for (prefix, colored) in COLORS {
            let color = id.strip_prefix(prefix).and_then(NamedColor::from_name);
            if color.is_some() {
                return Some(colored(color));
            }
        }
        let edit = EDITS.iter().find(|(known, _)| *known == id);
        edit.map(|(_, command)| *command)
            .or_else(|| BoxCommand::called(id).map(Self::Box))
            .or_else(|| ChangeCommand::called(id).map(Self::Change))
            .or_else(|| CommentCommand::called(id).map(Self::Comment))
            .or_else(|| ImageCommand::called(id).map(Self::Image))
            .or_else(|| LinkCommand::called(id).map(Self::Link))
            .or_else(|| FootnoteCommand::called(id).map(Self::Footnote))
            .or_else(|| ListCommand::called(id).map(Self::List))
            .or_else(|| TableCommand::called(id).map(Self::Table))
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
    use odist_commands::{Command, LocalCommand, Place};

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
        let colors = COLORS.iter().flat_map(|(prefix, _)| {
            NamedColor::ALL.map(|color| format!("{prefix}{}", color.name()))
        });
        for id in movements.chain(edits).chain(colors) {
            assert!(
                Command::find(&id).is_some() || LocalCommand::find(&id).is_some(),
                "{id}"
            );
            assert!(EditorCommand::called(&id).is_some(), "{id}");
        }
    }
}
