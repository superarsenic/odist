use super::notice::Refusal;
use super::page::Page;
use super::view::EditorView;
use gpui::{Context, Window};
use scribe_commands::Condition;
use scribe_core::{
    CharOffset, Id, LINE_BREAK, Node, Picture, Position, Selection, Transaction, edit,
};

const LONGEST_SHOWN_NOTE: usize = 300;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FootnoteCommand {
    Insert,
    Follow,
}

impl FootnoteCommand {
    pub fn called(id: &str) -> Option<Self> {
        match id.strip_prefix("editor.footnote.")? {
            "insert" => Some(Self::Insert),
            "follow" => Some(Self::Follow),
            _ => None,
        }
    }
}

impl Page {
    fn holds_note(&self) -> Option<Id> {
        let document = self.document();
        document.footnote_holding(self.selection().caret.node)
    }

    fn mark_at_caret(&self) -> Option<Id> {
        let caret = self.selection().caret;
        let text = self.document().node(caret.node)?.text()?;
        let mark_at = |offset: u32| {
            let marks = text.marks_at(CharOffset(offset))?;
            marks.object.as_ref()?.footnote()
        };
        let before = || mark_at(caret.offset.0.checked_sub(1)?);
        mark_at(caret.offset.0).or_else(before)
    }

    pub(super) fn meets_on_footnote(&self, condition: Condition) -> bool {
        match condition {
            Condition::CanHoldFootnote => {
                let document = self.document();
                let (_, end) = document.ordered(self.selection());
                document.footnote_holding(end.node).is_none()
            }
            Condition::CanFollowFootnote => {
                self.holds_note().is_some() || self.mark_at_caret().is_some()
            }
            _ => false,
        }
    }

    pub(super) fn run_on_footnote(&mut self, command: FootnoteCommand) -> Result<(), Refusal> {
        match command {
            FootnoteCommand::Insert => self.insert_footnote(self.selection()),
            FootnoteCommand::Follow => {
                if let Some(note) = self.holds_note() {
                    self.leave_footnote(note);
                } else if let Some(note) = self.mark_at_caret() {
                    self.enter_footnote(note);
                }
                Ok(())
            }
        }
    }

    pub(super) fn insert_footnote_after_character(&mut self) -> Result<(), Refusal> {
        let selection = self.selection();
        let caret = selection.caret;
        if !selection.is_empty() {
            return self.insert_footnote(selection);
        }
        let after = self.layout_mut().paragraph(caret.node);
        let after = after.map_or(caret.offset, |written| {
            written.layout().next_grapheme(caret.offset)
        });
        self.insert_footnote(Selection::at(Position {
            offset: after,
            ..caret
        }))
    }

    fn insert_footnote(&mut self, place: Selection) -> Result<(), Refusal> {
        let marks = self.typing_marks();
        let edit = edit::insert_footnote(self.document(), place, &marks);
        self.commit(Transaction {
            selection_before: Some(self.selection()),
            ..edit
        })
    }

    pub(super) fn enter_footnote(&mut self, note: Id) {
        if let Some(first) = self.document().first_block_within(note) {
            let start = Position::new(first.id, 0);
            self.select(Selection::at(start));
        }
    }

    pub(super) fn leave_footnote(&mut self, note: Id) {
        if let Some(mark) = self.mark_of(note) {
            let after = Position::new(mark.node, mark.offset.0 + 1);
            self.select(Selection::at(after));
        }
    }

    pub(super) fn mark_of(&self, note: Id) -> Option<Position> {
        let mut marks = self.document().footnote_marks().into_iter();
        marks.find_map(|(marked, place)| (marked == note).then_some(place))
    }

    pub(super) fn text_of_note(&self, note: Id) -> String {
        let mut text = String::new();
        for block in self.document().blocks_within(note) {
            add_readable(block, &mut text);
            text.push('\n');
            if text.chars().count() > LONGEST_SHOWN_NOTE {
                break;
            }
        }
        let text = text.trim();
        match text.char_indices().nth(LONGEST_SHOWN_NOTE) {
            Some((end, _)) => format!("{}…", &text[..end]),
            None => text.to_owned(),
        }
    }
}

fn add_readable(block: &Node, readable: &mut String) {
    if let Some(picture) = Picture::of_block(block) {
        readable.push_str(&picture.description);
    }
    let Some(text) = block.text() else {
        return;
    };
    let mut characters = text.as_str().chars();
    for run in text.runs() {
        let shown = characters.by_ref().take(run.length as usize);
        if let Some(object) = &run.marks.object {
            shown.for_each(drop);
            let picture = Picture::of_object(object);
            readable.push_str(&picture.map_or_else(String::new, |picture| picture.description));
        } else {
            readable.extend(shown.map(|character| match character {
                LINE_BREAK => '\n',
                other => other,
            }));
        }
    }
}

impl EditorView {
    pub(super) fn insert_footnote(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is_on_character = !self.input_mode().takes_text();
        self.change(window, cx, |page| {
            if is_on_character {
                page.insert_footnote_after_character()
            } else {
                page.run_on_footnote(FootnoteCommand::Insert)
            }
        });
    }

    pub fn return_from_footnote(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let is_busy = self.page.composed_text().is_some() || !self.page.selection().is_empty();
        let Some(note) = self.page.holds_note().filter(|_| !is_busy) else {
            return false;
        };
        self.with_page(window, cx, |page| page.leave_footnote(note));
        true
    }
}
