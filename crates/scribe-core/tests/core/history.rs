use crate::sample::{at, block, document_of, paragraph};
use scribe_core::{
    ApplyError, CharOffset, Document, GROUPING_WINDOW_MS, History, Id, LogEntry, Operation, Origin,
    Position, Selection, Text, Transaction, UndoGrouping,
};
use std::sync::Arc;

struct Session {
    history: History,
    selection: Selection,
    now: i64,
}

impl Session {
    fn new() -> Self {
        let document = Document::with_one_paragraph(Id::generate());
        Self {
            selection: Selection::at(at(&document, 0, 0)),
            history: History::new(document, Id::generate(), Id::generate()),
            now: 1_000_000,
        }
    }

    fn text(&self) -> String {
        self.history.document().plain_text()
    }

    fn type_text(&mut self, text: &str) {
        for character in text.chars() {
            let caret = self.selection.caret;
            let insert = Operation::InsertText {
                node: caret.node,
                offset: caret.offset,
                text: Text::plain(&character.to_string()),
            };
            let after = Position::new(caret.node, caret.offset.0 + 1);
            self.commit(insert, UndoGrouping::Typing, after);
        }
    }

    fn backspace(&mut self) {
        let caret = self.selection.caret;
        let node = self.history.document().node(caret.node).unwrap();
        let start = CharOffset(caret.offset.0 - 1);
        let delete = Operation::DeleteText {
            node: caret.node,
            offset: start,
            text: node.text().unwrap().slice(start, caret.offset).unwrap(),
        };
        let after = Position::new(caret.node, start.0);
        self.commit(delete, UndoGrouping::Backspace, after);
    }

    fn start_paragraph(&mut self) {
        let new = paragraph("");
        let after = Position::new(new.id, 0);
        let insert = Operation::InsertNode {
            after: Some(self.selection.caret.node),
            node: Arc::new(new),
        };
        self.commit(insert, UndoGrouping::Separate, after);
    }

    fn commit(&mut self, operation: Operation, grouping: UndoGrouping, caret: Position) {
        let after = Selection::at(caret);
        let transaction = Transaction {
            grouping,
            selection_before: Some(self.selection),
            selection_after: Some(after),
            ..Transaction::new(vec![operation])
        };
        let committed = self.history.commit(transaction.at_time(self.now));
        assert!(committed.unwrap().is_some());
        self.selection = after;
    }

    fn undo(&mut self) {
        let entry = self.history.undo(self.now).unwrap();
        self.follow(entry);
    }

    fn redo(&mut self) {
        let entry = self.history.redo(self.now).unwrap();
        self.follow(entry);
    }

    fn follow(&mut self, entry: Option<LogEntry>) {
        self.selection = entry.unwrap().transaction.selection_after.unwrap();
    }
}

#[test]
fn a_typed_word_is_undone_in_one_step() {
    let mut session = Session::new();
    session.type_text("hello");
    assert_eq!(session.text(), "hello");
    session.undo();
    assert_eq!(session.text(), "");
    assert_eq!(session.selection.caret.offset, CharOffset(0));
    session.redo();
    assert_eq!(session.text(), "hello");
    assert_eq!(session.selection.caret.offset, CharOffset(5));
}

#[test]
fn undo_steps_end_at_words_pauses_and_jumps_of_the_caret() {
    let mut words = Session::new();
    words.type_text("one two");
    words.undo();
    assert_eq!(words.text(), "one ");

    let mut paused = Session::new();
    paused.type_text("ab");
    paused.now += GROUPING_WINDOW_MS + 1;
    paused.type_text("cd");
    paused.undo();
    assert_eq!(paused.text(), "ab");

    let mut hesitant = Session::new();
    hesitant.type_text("ab");
    hesitant.now += GROUPING_WINDOW_MS;
    hesitant.type_text("cd");
    hesitant.undo();
    assert_eq!(hesitant.text(), "");

    let mut jumped = Session::new();
    jumped.type_text("abc");
    jumped.selection = Selection::at(at(jumped.history.document(), 0, 1));
    jumped.type_text("X");
    jumped.undo();
    assert_eq!(jumped.text(), "abc");

    let mut left_and_returned = Session::new();
    left_and_returned.type_text("ab");
    left_and_returned.history.break_undo_group();
    left_and_returned.type_text("c");
    left_and_returned.undo();
    assert_eq!(left_and_returned.text(), "ab");
}

#[test]
fn backspacing_is_a_step_of_its_own() {
    let mut session = Session::new();
    session.type_text("abcd");
    session.backspace();
    session.backspace();
    assert_eq!(session.text(), "ab");
    session.undo();
    assert_eq!(session.text(), "abcd");
    session.undo();
    assert_eq!(session.text(), "");
    assert!(!session.history.can_undo());
    assert_eq!(session.history.undo(session.now), Ok(None));
}

#[test]
fn a_new_edit_ends_redoing() {
    let mut session = Session::new();
    session.type_text("abc");
    session.undo();
    assert!(session.history.can_redo());
    session.type_text("x");
    assert!(!session.history.can_redo());
    assert_eq!(session.history.redo(session.now), Ok(None));
}

#[test]
fn the_log_is_a_chain_of_numbered_events() {
    let mut session = Session::new();
    session.type_text("ab");
    session.start_paragraph();
    session.undo();
    let head = session.history.head();
    let log = session.history.take_log();
    assert_eq!(log.len(), 4);
    assert!(session.history.log().is_empty());
    assert!(log[0].parents.is_empty());
    for pair in log.windows(2) {
        assert_eq!(pair[1].parents, [pair[0].event]);
        assert_eq!(pair[1].event.agent, session.history.agent());
        assert!(pair[1].event.sequence > pair[0].event.sequence);
        assert_ne!(pair[1].transaction.author, Id::NIL);
    }
    assert_eq!(log[1].event.sequence - log[0].event.sequence, 1);
    assert_eq!(log[3].transaction.origin, Origin::Undo);
    assert_eq!(head, Some(log[3].event));

    let agent = session.history.agent();
    let document = session.history.document().clone();
    let next = session.history.next_sequence();
    session.history = History::resume(document, agent, Id::generate(), next, head);
    session.type_text("c");
    let resumed = &session.history.log()[0];
    assert_eq!(resumed.event.sequence, next);
    assert_eq!(resumed.parents, [log[3].event]);
}

#[test]
fn what_cannot_be_applied_leaves_the_history_alone() {
    let document = document_of(&["abc"]);
    let id = block(&document, 0).id;
    let mut history = History::new(document.clone(), Id::generate(), Id::generate());
    let wrong = Transaction::new(vec![Operation::DeleteText {
        node: id,
        offset: CharOffset(0),
        text: Text::plain("x"),
    }]);
    assert_eq!(history.commit(wrong), Err(ApplyError::ContentMismatch));
    assert_eq!(history.commit(Transaction::new(Vec::new())), Ok(None));
    assert_eq!(history.document(), &document);
    assert!(!history.can_undo());
    assert_eq!(history.next_sequence(), 0);
}
