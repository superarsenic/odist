use crate::page::Page;
use crate::sample::{build, comment, everything, marked, paragraph};
use scribe_core::edit::{self, is_followed_by_body};
use scribe_core::{
    Annotation, AnnotationRole, AnnotationSet, ApplyError, CharOffset, Content, Document,
    FOOTNOTE_OBJECT, History, Id, InlineObject, Marks, Node, NodeKind, Operation, Place, Position,
    Selection, StyleRef, Text, Transaction,
};
use serde_json::json;
use std::collections::HashSet;
use std::sync::Arc;

struct Session {
    history: History,
    caret: Selection,
}

impl Session {
    fn of(texts: &[&str]) -> Self {
        Self::with(Page::of(texts).document)
    }

    fn with(document: Document) -> Self {
        let first = document.first_block().unwrap().id;
        Self {
            history: History::new(document, Id::generate(), Id::generate()),
            caret: Selection::at(Position::new(first, 0)),
        }
    }

    fn page(&self) -> Page {
        self.history.document().clone().into()
    }

    fn caret(&self, index: usize, offset: u32) -> Selection {
        self.page().caret(index, offset)
    }

    fn between(&self, from: (usize, u32), to: (usize, u32)) -> Selection {
        self.page().between(from, to)
    }

    fn change(&mut self, edit: impl FnOnce(&Document) -> Transaction) {
        self.history.break_undo_group();
        let entry = self.history.commit(edit(self.history.document())).unwrap();
        if let Some(entry) = entry {
            self.caret = entry.transaction.selection_after.unwrap_or(self.caret);
        }
        let document = self.history.document();
        assert_settled(document);
        assert!(document.holds_selection(self.caret));
    }

    fn note(&mut self, index: usize, offset: u32, text: &str) {
        let caret = self.caret(index, offset);
        self.change(|document| edit::insert_footnote(document, caret, &Marks::default()));
        self.type_text(self.caret, text);
    }

    fn type_text(&mut self, selection: Selection, text: &str) {
        self.change(|document| edit::insert_text(document, selection, text));
    }

    fn delete(&mut self, selection: Selection) {
        self.change(|document| edit::delete_selection(document, selection));
    }

    fn annotate(&mut self, selection: Selection) -> Annotation {
        let record = comment();
        self.change(|document| edit::annotate(document, selection, &record, AnnotationRole::Range));
        record
    }

    fn reply(&mut self, parent: Id) -> Annotation {
        let answer = Annotation {
            parent: Some(parent),
            ..comment()
        };
        let record = Arc::new(answer.clone());
        self.change(|_| Transaction::new(vec![Operation::InsertAnnotation(record)]));
        answer
    }

    fn undo(&mut self) {
        assert!(self.history.undo(0).unwrap().is_some());
        assert_settled(self.history.document());
    }

    fn redo(&mut self) {
        assert!(self.history.redo(0).unwrap().is_some());
        assert_settled(self.history.document());
    }

    fn shown(&self) -> String {
        shown(self.history.document())
    }
}

pub fn shown(document: &Document) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut number = 0;
    for node in document.body_blocks() {
        let mut line = String::new();
        let text = node.text().map_or("", Text::as_str);
        for character in text.chars() {
            if character == '\u{FFFC}' {
                number += 1;
                line.push_str(&format!("[{number}]"));
            } else {
                line.push(character);
            }
        }
        lines.push(line);
    }
    let notes = document.notes().map_or(&[][..], |notes| notes.children());
    for (index, note) in notes.iter().enumerate() {
        let texts: Vec<&str> = document
            .blocks_within(*note)
            .map(|node| node.text().map_or("", Text::as_str))
            .collect();
        lines.push(format!("[{}] {}", index + 1, texts.join("|")));
    }
    lines.join("\n")
}

pub fn assert_settled(document: &Document) {
    assert_eq!(document.validate(), Ok(()));
    let marked: Vec<Id> = document
        .footnote_marks()
        .into_iter()
        .map(|(note, _)| note)
        .collect();
    let notes = document.notes().map_or(&[][..], |notes| notes.children());
    assert_eq!(marked, notes);
    let used = annotations_used_by(document);
    for id in &used {
        assert!(document.annotation(*id).is_some());
    }
    for record in document.annotations() {
        assert!(match record.parent {
            Some(parent) => document.annotation(parent).is_some(),
            None => used.contains(&record.id),
        });
    }
}

fn annotations_used_by(document: &Document) -> HashSet<Id> {
    let mut used = HashSet::new();
    let mut open: Vec<Id> = document.roots().to_vec();
    while let Some(id) = open.pop() {
        let node = document.node(id).unwrap();
        open.extend(node.children());
        let runs = node.text().map_or(&[][..], Text::runs);
        let sets = runs.iter().map(|run| &run.marks.annotations);
        for set in sets.chain([&node.annotations]) {
            used.extend(set.iter().map(|mark| mark.annotation));
        }
    }
    used
}

fn backspace(selection: Selection) -> impl Fn(&Document) -> Transaction {
    move |document| edit::delete_backward(document, selection, 1)
}

fn split(selection: Selection) -> impl Fn(&Document) -> Transaction {
    move |document| edit::split_paragraph(document, selection, &is_followed_by_body)
}

fn without_block(caret: Selection, block: Id) -> impl Fn(&Document) -> Transaction {
    move |document| edit::remove_blocks(document, caret, block, block)
}

#[test]
fn a_new_note_gets_its_number_from_its_place_and_the_caret_moves_into_it() {
    let mut session = Session::of(&["one two", "three"]);
    session.note(1, 5, "last");
    let holder = session.page().document;
    let style = holder.node(session.caret.caret.node).unwrap().style;
    assert_eq!(style, StyleRef::Footnote);
    session.note(0, 3, "first");
    assert_eq!(session.shown(), "one[1] two\nthree[2]\n[1] first\n[2] last");
    let before = session.page().document;
    session.note(0, 8, "middle");
    let expected = "one[1] two[2]\nthree[3]\n[1] first\n[2] middle\n[3] last";
    assert_eq!(session.shown(), expected);
    session.undo();
    session.undo();
    assert_eq!(session.page().document, before);
}

#[test]
fn a_mark_and_its_note_are_deleted_and_brought_back_together() {
    let mut session = Session::of(&["one two", "three"]);
    session.note(0, 3, "first");
    session.note(1, 5, "last");
    let before = session.page().document;
    session.change(backspace(session.caret(0, 4)));
    assert_eq!(session.shown(), "one two\nthree[1]\n[1] last");
    session.undo();
    assert_eq!(session.page().document, before);
    session.redo();
    assert_eq!(session.shown(), "one two\nthree[1]\n[1] last");
    session.undo();
    session.delete(session.between((0, 0), (3, 4)));
    assert_eq!(session.shown(), "");
    assert!(session.page().document.notes().is_none());
    session.undo();
    assert_eq!(session.page().document, before);
}

#[test]
fn a_note_stays_while_its_mark_is_there() {
    let mut session = Session::of(&["one"]);
    session.note(0, 3, "first");
    let note = session.page().block(1).id;
    session.change(without_block(session.caret, note));
    assert_eq!(session.shown(), "one[1]\n[1] ");
    assert_eq!(session.page().block(1).style, StyleRef::Footnote);
    session.type_text(session.caret(1, 0), "again");
    let before = session.page().document;
    session.change(backspace(session.caret(1, 0)));
    let end = session.caret(0, 4);
    session.change(|document| edit::delete_forward(document, end, 1));
    assert_eq!(session.page().document, before);
    let first = session.page().block(0).id;
    session.change(without_block(session.caret(0, 0), first));
    assert_eq!(session.shown(), "");
}

#[test]
fn notes_hold_paragraphs_but_no_marks() {
    let mut session = Session::of(&["one"]);
    session.note(0, 3, "first");
    session.change(split(session.caret));
    session.type_text(session.caret, "more");
    assert_eq!(session.shown(), "one[1]\n[1] first|more");
    let caret = session.caret;
    let inside = edit::insert_footnote(&session.page().document, caret, &Marks::default());
    assert!(inside.is_empty());
    let mark = mark_text(Id::generate());
    session.change(|_| inserting(caret.caret, mark));
    assert_eq!(session.shown(), "one[1]\n[1] first|more");
}

fn mark_text(note: Id) -> Text {
    let object = InlineObject::footnote_mark(note);
    let marks = Marks {
        object: Some(Arc::new(object)),
        ..Marks::default()
    };
    Text::marked("\u{FFFC}", marks)
}

fn inserting(at: Position, text: Text) -> Transaction {
    Transaction::new(vec![Operation::InsertText {
        node: at.node,
        offset: at.offset,
        text,
    }])
}

#[test]
fn a_second_mark_for_a_note_gets_a_copy_of_it() {
    let mut session = Session::of(&["one", "two"]);
    session.note(0, 3, "first");
    let note = session.page().document.footnote_marks()[0].0;
    let record = comment();
    let inside = session.between((2, 0), (2, 5));
    session.change(|document| edit::annotate(document, inside, &record, AnnotationRole::Range));
    let place = session.caret(1, 3).caret;
    session.change(|_| inserting(place, mark_text(note)));
    assert_eq!(session.shown(), "one[1]\ntwo[2]\n[1] first\n[2] first");
    let page = session.page();
    let annotated: Vec<bool> = [2, 3]
        .map(|index| !page.runs(index)[0].1.annotations.is_empty())
        .to_vec();
    assert_eq!(annotated, [true, false]);
}

#[test]
fn a_mark_without_a_usable_note_gets_an_empty_one() {
    let mut session = Session::of(&["one", "two"]);
    let taken = session.page().block(1).id;
    for note in [Id::generate(), taken, Id::NIL] {
        let place = session.caret(0, 0).caret;
        session.change(|_| inserting(place, mark_text(note)));
    }
    assert_eq!(session.shown(), "[1][2][3]one\ntwo\n[1] \n[2] \n[3] ");
}

#[test]
fn notes_follow_text_that_is_moved() {
    let mut session = Session::of(&["a", "b", "c"]);
    session.note(0, 1, "note a");
    session.note(1, 1, "note b");
    session.note(2, 1, "note c");
    let page = session.page();
    let (first, last) = (page.block(0).id, page.block(2).id);
    session.change(|_| {
        Transaction::new(vec![Operation::MoveNode {
            node: first,
            from_parent: None,
            from_after: None,
            to_parent: None,
            to_after: Some(last),
        }])
    });
    let expected = "b[1]\nc[2]\na[3]\n[1] note b\n[2] note c\n[3] note a";
    assert_eq!(session.shown(), expected);
    let place = session.page().document.place_of(first);
    let after = Some(last);
    assert_eq!(
        place,
        Some(Place {
            parent: None,
            after
        })
    );
}

#[test]
fn a_caret_in_a_removed_note_goes_to_the_end_of_the_text() {
    let mut session = Session::of(&["one", "two"]);
    session.note(0, 3, "first");
    let in_the_note = session.caret;
    let page = session.page();
    let delete = edit::delete_backward(&page.document, page.caret(0, 4), 1);
    session.change(|_| Transaction {
        selection_after: Some(in_the_note),
        ..delete
    });
    assert_eq!(session.caret, session.caret(1, 3));
}

#[test]
fn unreadable_footnote_marks_are_kept() {
    let object = InlineObject {
        kind: FOOTNOTE_OBJECT.into(),
        data: json!({"note": 7, "acme": true}),
    };
    let marks = Marks {
        object: Some(Arc::new(object)),
        ..Marks::default()
    };
    let document = build(vec![marked("\u{FFFC}", marks.clone()), paragraph("")]).unwrap();
    let mut session = Session::with(document);
    session.note(1, 0, "note");
    assert_eq!(session.page().runs(0), [(1, marks)]);
    let mark = InlineObject {
        kind: FOOTNOTE_OBJECT.into(),
        data: json!({"note": Id::generate().to_string(), "acme": true}),
    };
    let copy = mark.marking(Id::NIL);
    assert_eq!(copy.footnote(), Some(Id::NIL));
    assert_eq!(copy.data["acme"], json!(true));
}

#[test]
fn a_look_leaves_the_notes_alone() {
    let mut session = Session::of(&["one"]);
    session.note(0, 3, "first");
    let page = session.page();
    let bold = edit::toggle_look(&page.document, page.whole(0, 0), scribe_core::Look::BOLD);
    let settled = edit::settled(&page.document, bold.clone());
    assert_eq!(settled, bold);
}

#[test]
fn a_record_and_its_replies_go_with_the_last_annotated_text() {
    let mut session = Session::of(&["one two three"]);
    let range = session.annotate(session.between((0, 4), (0, 7)));
    let answer = session.reply(range.id);
    session.reply(answer.id);
    let before = session.page().document;
    assert_eq!(before.annotations().count(), 3);
    session.delete(session.between((0, 4), (0, 6)));
    assert_eq!(session.page().document.annotations().count(), 3);
    session.delete(session.between((0, 3), (0, 6)));
    assert_eq!(session.page().document.annotations().count(), 0);
    session.undo();
    session.undo();
    assert_eq!(session.page().document, before);
}

#[test]
fn a_record_stays_while_other_text_carries_it() {
    let mut session = Session::of(&["one", "two", "three"]);
    let record = session.annotate(session.between((0, 1), (2, 2)));
    session.delete(session.between((0, 0), (0, 3)));
    session.change(split(session.caret(1, 1)));
    let removed = session.page().block(1).id;
    session.change(without_block(session.caret(0, 0), removed));
    assert!(session.page().document.annotation(record.id).is_some());
    let page = session.page();
    let (first, last) = (page.block(1).id, page.block(2).id);
    let caret = page.caret(0, 0);
    session.change(|document| edit::remove_blocks(document, caret, first, last));
    assert!(session.page().document.annotation(record.id).is_none());
}

#[test]
fn an_annotated_paragraph_loses_its_record_when_it_is_removed() {
    let mut session = Session::of(&["one", "two"]);
    let record = session.annotate(session.caret(1, 0));
    let block = session.page().block(1).clone();
    assert!(block.annotations.holds(record.id));
    session.change(without_block(session.caret(0, 0), block.id));
    assert_eq!(session.page().document.annotations().count(), 0);
    session.undo();
    let removal = Operation::SetNodeAnnotations {
        node: block.id,
        from: block.annotations.clone(),
        to: AnnotationSet::default(),
    };
    session.change(|_| Transaction::new(vec![removal]));
    assert_eq!(session.page().document.annotations().count(), 0);
}

#[test]
fn records_go_with_a_removed_note() {
    let mut session = Session::of(&["one"]);
    session.note(0, 3, "first");
    session.annotate(session.between((1, 0), (1, 5)));
    session.change(backspace(session.caret(0, 4)));
    assert_eq!(session.shown(), "one");
    assert_eq!(session.page().document.annotations().count(), 0);
}

#[test]
fn damaged_and_repeated_annotations_are_not_added() {
    let mut session = Session::of(&["one"]);
    let all = session.between((0, 0), (0, 3));
    let record = session.annotate(all);
    let document = session.page().document;
    let refused = |record: &Annotation| {
        edit::annotate(&document, all, record, AnnotationRole::Range).is_empty()
    };
    assert!(refused(&record));
    let nameless = Annotation {
        kind: "".into(),
        ..comment()
    };
    assert!(refused(&nameless));
}

#[test]
fn a_change_that_touches_no_mark_leaves_everything_else_alone() {
    let document = everything();
    let caret = Page::from(document.clone()).caret(0, 0);
    let typed = edit::insert_text(&document, caret, "x");
    assert_eq!(edit::settled(&document, typed.clone()), typed);
}

#[test]
fn a_transaction_that_does_not_fit_is_still_refused() {
    let document = Page::of(&["one"]).document;
    let mut history = History::new(document.clone(), Id::generate(), Id::generate());
    let node = document.first_block().unwrap().id;
    let wrong = Transaction::new(vec![Operation::DeleteText {
        node,
        offset: CharOffset(0),
        text: mark_text(Id::generate()),
    }]);
    assert_eq!(history.commit(wrong), Err(ApplyError::ContentMismatch));
    assert_eq!(history.document(), &document);
}

#[test]
fn a_note_put_in_by_hand_is_placed_among_the_others() {
    let mut session = Session::of(&["one", "two"]);
    session.note(1, 3, "second");
    let notes = session.page().document.notes().unwrap().id;
    let new = Node::container(NodeKind::Footnote).inside(notes);
    let id = new.id;
    let last = session
        .page()
        .document
        .siblings(Some(notes))
        .last()
        .copied();
    let text = Node {
        content: Content::Text(Text::plain("first")),
        ..paragraph("").inside(id)
    };
    let place = session.caret(0, 3).caret;
    session.change(|_| {
        let mark = inserting(place, mark_text(id)).operations;
        let insert = |after, node| Operation::InsertNode {
            after,
            node: Arc::new(node),
        };
        let nodes = [insert(last, new), insert(None, text)];
        Transaction::new(nodes.into_iter().chain(mark).collect())
    });
    assert_eq!(session.shown(), "one[1]\ntwo[2]\n[1] first\n[2] second");
}
