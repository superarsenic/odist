use super::{DELETE_WORD, Engine, ONE_COMMAND};
use crate::command::{Action, Command, Extent, Operator, Verb};
use crate::graphemes;
use crate::host::Host;
use crate::keys::{BACKSPACE, ENTER, ESCAPE};
use crate::mode::Mode;
use crate::view::View;
use crate::words::{WordKind, previous_word_start};
use odist_core::edit;
use odist_core::{
    LINE_BREAK, OBJECT_CHARACTER, Operation, Position, Selection, Transaction, UndoGrouping,
};
use std::sync::Arc;

#[derive(Clone, Debug)]
pub struct Change {
    command: Command,
    runs: Option<Arc<str>>,
    typed: Vec<char>,
}

#[derive(Clone, Debug)]
pub struct ReplaceStep {
    undoing: Vec<Operation>,
    before: Position,
    after: Position,
}

impl Change {
    fn by(command: Command) -> Self {
        Self {
            command,
            runs: None,
            typed: Vec::new(),
        }
    }

    fn typing_in(mode: Mode) -> Self {
        let action = if mode == Mode::Replace {
            Action::Replace
        } else {
            Action::Insert
        };
        Self::by(Command {
            register: None,
            count: None,
            verb: Verb::Act(action),
        })
    }

    fn has_an_effect(&self) -> bool {
        let only_types = matches!(
            self.command.verb,
            Verb::Act(Action::Insert | Action::Replace)
        );
        !only_types || !self.typed.is_empty()
    }
}

pub fn changes_the_text(verb: Verb) -> bool {
    match verb {
        Verb::Operate(Operator::Yank, Extent::Lines | Extent::Motion(_) | Extent::Object(_)) => {
            false
        }
        Verb::Operate(..)
        | Verb::OperateOnSelection(_)
        | Verb::RemoveSurrounding(_)
        | Verb::ChangeSurrounding(..) => true,
        Verb::Move(_) | Verb::Select(_) => false,
        Verb::Act(action) => !matches!(
            action,
            Action::YankLines
                | Action::Undo
                | Action::Redo
                | Action::Repeat
                | Action::Visual
                | Action::VisualLine
                | Action::VisualCells
                | Action::CommandLine
                | Action::Search(_)
                | Action::SetMark(_)
                | Action::Jump(_)
                | Action::RecordMacro(_)
                | Action::PlayMacro(_)
                | Action::CorrectWord
                | Action::LearnWord
                | Action::ScrollLineTo(_)
                | Action::OpenLink
                | Action::SelectAgain
        ),
    }
}

impl Engine {
    pub fn type_over(&mut self, host: &mut dyn Host, text: &str) {
        if self.mode == Mode::Replace
            && let Some(mut view) = View::of(host)
        {
            for character in graphemes::split(text) {
                self.write_over(&mut view, character);
            }
        }
    }

    pub(super) fn feed_typing(&mut self, view: &mut View<'_>, key: char) -> bool {
        if key == ONE_COMMAND {
            self.pause_typing();
            return true;
        }
        let is_replacing = self.mode == Mode::Replace;
        let is_used = match key {
            ESCAPE | DELETE_WORD => true,
            ENTER | BACKSPACE => is_replacing,
            _ => false,
        };
        if key != ESCAPE && (is_used || !is_replacing) {
            self.record(key);
        }
        match key {
            ESCAPE => self.leave_typing(view),
            DELETE_WORD if is_replacing => self.restore_word_before(view),
            DELETE_WORD => self.delete_word_before(view),
            ENTER if is_replacing => {
                let breaking = breaking_paragraph(view);
                self.take_replace_step(view, breaking);
            }
            BACKSPACE if is_replacing => self.restore_replaced(view),
            _ => {}
        }
        is_used
    }

    pub(super) fn remember_change(&mut self, command: Command) {
        if self.is_repeating || !changes_the_text(command.verb) {
            return;
        }
        let change = Change {
            runs: self.operator_command.clone(),
            ..Change::by(command)
        };
        if self.mode.is_typing() {
            self.recording = Some(change);
        } else {
            self.last_change = Some(change);
        }
    }

    pub(super) fn repeat_last_change(&mut self, view: &mut View<'_>, count: Option<u32>) {
        let Some(change) = self.last_change.clone() else {
            return;
        };
        let Change {
            mut command,
            runs,
            typed,
        } = change;
        self.operator_command = runs;
        command.count = count.or(command.count);
        self.is_repeating = true;
        self.register = command.register;
        self.execute(view, command);
        for key in typed {
            self.type_again(view, key);
        }
        if self.mode.is_typing() {
            self.leave_typing(view);
        }
        self.is_repeating = false;
    }

    pub(super) fn resume_typing(&mut self, view: &mut View<'_>) {
        let resumed = self.resumed.take();
        if let Some(mode) = resumed.filter(|_| !self.mode.is_typing()) {
            let position = view.cursor();
            self.enter(mode);
            view.place_cursor(position);
            self.recording = Some(Change::typing_in(mode));
        }
    }

    fn pause_typing(&mut self) {
        self.keep_recording();
        self.replaced.clear();
        self.resumed = Some(self.mode);
        self.enter(Mode::Normal);
    }

    pub(super) fn leave_typing(&mut self, view: &mut View<'_>) {
        self.keep_recording();
        self.replaced.clear();
        let position = view.before(view.cursor());
        self.enter(Mode::Normal);
        view.place_cursor(position);
    }

    fn keep_recording(&mut self) {
        if let Some(change) = self.recording.take().filter(Change::has_an_effect) {
            self.last_change = Some(change);
        }
    }

    fn record(&mut self, key: char) {
        if let Some(recording) = &mut self.recording {
            recording.typed.push(key);
        }
    }

    pub(super) fn type_again(&mut self, view: &mut View<'_>, key: char) {
        if self.mode == Mode::Replace {
            if key < ' ' {
                self.feed_typing(view, key);
            } else {
                self.write_over(view, key.encode_utf8(&mut [0; 4]));
            }
            return;
        }
        let at = view.host.selection();
        let document = view.page.document();
        let typing = match key {
            ENTER => breaking_paragraph(view),
            BACKSPACE => {
                let length = at.caret.offset.0 - view.before(at.caret).offset.0;
                edit::delete_backward(document, at, length.max(1))
            }
            DELETE_WORD => {
                self.delete_word_before(view);
                return;
            }
            _ if key < ' ' => return,
            _ => {
                self.write_again(view, key.encode_utf8(&mut [0; 4]));
                return;
            }
        };
        self.commit(view, typing);
    }

    fn write_again(&mut self, view: &mut View<'_>, text: &str) {
        self.replaced.clear();
        let written = view.host.write(text);
        let formatted = view.host.follow_typed(text);
        for applied in [written, formatted].into_iter().flatten() {
            self.places().follow(&applied);
        }
        view.reload();
    }

    fn delete_word_before(&mut self, view: &mut View<'_>) {
        let at = view.host.selection();
        let document = view.page.document();
        let deletion = if !at.is_empty() {
            edit::delete_selection(document, at)
        } else if at.caret.offset.0 == 0 {
            edit::delete_backward(document, at, 1)
        } else {
            let word = Selection {
                anchor: word_start_before(view, at.caret),
                caret: at.caret,
            };
            edit::delete_selection(document, word)
        };
        self.commit(view, deletion);
    }

    fn write_over(&mut self, view: &mut View<'_>, text: &str) {
        if text.is_empty() {
            return;
        }
        for key in text.chars() {
            self.record(key);
        }
        let at = view.host.selection();
        let covered = Selection {
            anchor: at.caret,
            caret: view.after(at.caret),
        };
        let over = if at.is_empty() && covers_text(view, at.caret) {
            covered
        } else {
            at
        };
        let typed = Transaction {
            grouping: UndoGrouping::Typing,
            selection_before: Some(Selection::at(at.caret)),
            ..edit::insert_text(view.page.document(), over, text)
        };
        self.take_replace_step(view, typed);
    }

    fn take_replace_step(&mut self, view: &mut View<'_>, transaction: Transaction) {
        let before = view.cursor();
        if let Some(applied) = self.commit_step(view, transaction) {
            self.replaced.push(ReplaceStep {
                undoing: applied.inverted_operations().collect(),
                before,
                after: view.cursor(),
            });
        }
    }

    fn restore_replaced(&mut self, view: &mut View<'_>) {
        let at = view.cursor();
        let may_restore = view.host.selection().is_empty();
        let step = self
            .replaced
            .pop()
            .filter(|step| may_restore && step.after == at);
        let Some(step) = step else {
            self.replaced.clear();
            let position = view.before(at);
            view.place_cursor(position);
            return;
        };
        let restoring = Transaction {
            grouping: UndoGrouping::Backspace,
            selection_before: Some(Selection::at(at)),
            selection_after: Some(Selection::at(step.before)),
            ..Transaction::new(step.undoing)
        };
        self.commit_step(view, restoring);
    }

    fn restore_word_before(&mut self, view: &mut View<'_>) {
        let start = word_start_before(view, view.cursor());
        loop {
            self.restore_replaced(view);
            let at = view.cursor();
            if at.node != start.node || at.offset <= start.offset {
                return;
            }
        }
    }
}

fn breaking_paragraph(view: &View<'_>) -> Transaction {
    let breaking = if view.host.leaves_signs() {
        edit::end_paragraph
    } else {
        edit::break_paragraph
    };
    breaking(view.page.document(), view.host.selection(), &|style| {
        view.host.is_followed_by_body(style)
    })
}

fn covers_text(view: &View<'_>, at: Position) -> bool {
    let text = view.page.text(view.page.index_of(at.node));
    text.chars()
        .nth(at.offset.0 as usize)
        .is_some_and(|character| ![LINE_BREAK, OBJECT_CHARACTER].contains(&character))
}

fn word_start_before(view: &View<'_>, position: Position) -> Position {
    let start = previous_word_start(&view.page, position, WordKind::Word);
    if start.node == position.node {
        start
    } else {
        Position::new(position.node, 0)
    }
}
