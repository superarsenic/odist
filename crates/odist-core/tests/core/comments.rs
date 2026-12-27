use crate::page::Page;
use odist_core::edit::{self, Author, Comment, CommentError};
use odist_core::{Annotation, Id, Marks, Operation, Position, Selection, Transaction};
use std::sync::Arc;

const ADA: Author = Author {
    id: Id::NIL,
    name: "Ada",
};

fn remark(page: &mut Page, from: (usize, u32), to: (usize, u32), text: &str) {
    let selection = page.between(from, to);
    page.change(|document| edit::add_comment(document, selection, ADA, text, 1).unwrap());
}

fn only(page: &Page) -> Comment {
    let mut comments = edit::comments(&page.document);
    assert_eq!(comments.len(), 1);
    comments.remove(0)
}

fn commented(page: &Page) -> Vec<(String, String)> {
    let comments = edit::comments(&page.document).into_iter();
    comments
        .map(|comment| {
            let selection = Selection {
                anchor: comment.start,
                caret: comment.end,
            };
            let part = edit::copy_fragment(&page.document, selection);
            let part = part.plain_text().trim_end().to_owned();
            (part, comment.remark.text)
        })
        .collect()
}

fn pair(part: &str, text: &str) -> (String, String) {
    (part.into(), text.into())
}

fn show(page: &mut Page, index: usize) {
    let part = edit::revised_parts(&page.document).remove(0);
    let caret = page.caret(0, 0);
    let revision = part.revisions[index].id;
    page.change(|document| edit::show_revision(document, caret, part.id, revision).unwrap());
}

#[test]
fn a_comment_names_its_author_and_follows_its_words() {
    let mut page = Page::of(&["The old house", "End"]);
    remark(&mut page, (0, 4), (0, 7), "  How old?  ");
    let caret = page.caret(0, 0);
    page.change(|document| edit::insert_text(document, caret, "Then: "));
    let found = only(&page).remark;
    assert_eq!((found.author_name.as_str(), found.created_ms), ("Ada", 1));
    assert_eq!(commented(&page), [pair("old", "How old?")]);
}

#[test]
fn comments_are_listed_in_the_order_of_the_text_and_may_overlap() {
    let mut page = Page::of(&["one two three", "four"]);
    remark(&mut page, (0, 8), (1, 4), "last");
    remark(&mut page, (0, 0), (0, 7), "first");
    remark(&mut page, (0, 4), (0, 13), "second");
    let expected = [
        pair("one two", "first"),
        pair("two three", "second"),
        pair("three\nfour", "last"),
    ];
    assert_eq!(commented(&page), expected);
}

#[test]
fn without_a_selection_the_paragraph_gets_the_comment() {
    let mut page = Page::of(&["one two", "End"]);
    remark(&mut page, (0, 3), (0, 3), "all of it");
    assert_eq!(commented(&page), [pair("one two", "all of it")]);
}

#[test]
fn a_thread_is_answered_changed_resolved_and_opened_again() {
    let mut page = Page::of(&["one two"]);
    remark(&mut page, (0, 0), (0, 3), "Why?");
    let id = only(&page).remark.id;
    let caret = page.caret(0, 0);
    for (text, time) in [("Later", 9), ("Because", 5)] {
        page.change(|document| {
            edit::reply_to_comment(document, caret, id, ADA, text, time).unwrap()
        });
    }
    let texts = |page: &Page| -> Vec<String> {
        let replies = only(page).replies.into_iter();
        replies.map(|reply| reply.text).collect()
    };
    assert_eq!(texts(&page), ["Because", "Later"]);
    let first = only(&page).replies[0].id;
    page.change(|document| {
        edit::reply_to_comment(document, caret, first, ADA, "Really", 10).unwrap()
    });
    page.change(|document| edit::change_comment(document, caret, first, "So").unwrap());
    assert_eq!(texts(&page), ["So", "Later", "Really"]);
    for is_resolved in [true, false] {
        page.change(|document| edit::resolve_comment(document, caret, id, is_resolved).unwrap());
        assert_eq!(only(&page).is_resolved, is_resolved);
        assert_eq!(only(&page).remark.author_name, "Ada");
    }
    page.change(|document| edit::delete_comment(document, caret, first).unwrap());
    assert_eq!(texts(&page), ["Later", "Really"]);
}

#[test]
fn deleting_a_comment_leaves_the_text_and_no_records() {
    let mut page = Page::of(&["one two", "three"]);
    remark(&mut page, (0, 4), (1, 5), "Why?");
    let id = only(&page).remark.id;
    let caret = page.caret(0, 0);
    page.change(|document| edit::reply_to_comment(document, caret, id, ADA, "So", 2).unwrap());
    page.change(|document| edit::delete_comment(document, caret, id).unwrap());
    assert_eq!(page.document.annotations().count(), 0);
    assert_eq!(page.texts(), ["one two", "three"]);
}

#[test]
fn deleting_an_answer_takes_what_answered_it_along() {
    let mut page = Page::of(&["one two", "End"]);
    remark(&mut page, (0, 0), (0, 3), "Why?");
    let caret = page.caret(0, 0);
    let thread = only(&page).remark.id;
    page.change(|document| {
        edit::reply_to_comment(document, caret, thread, ADA, "Because", 2).unwrap()
    });
    let answer = page.document.annotation(only(&page).replies[0].id).unwrap();
    let answer = answer.id;
    let further = Annotation {
        id: Id::generate(),
        parent: Some(answer),
        ..Annotation::clone(page.document.annotation(answer).unwrap())
    };
    page.change(|_| Transaction {
        selection_after: Some(caret),
        ..Transaction::new(vec![Operation::InsertAnnotation(Arc::new(further.clone()))])
    });
    page.change(|document| edit::delete_comment(document, caret, answer).unwrap());
    let left: Vec<Id> = page
        .document
        .annotations()
        .map(|record| record.id)
        .collect();
    assert_eq!(left, [thread]);
}

#[test]
fn a_comment_needs_text_and_must_exist() {
    let mut page = Page::of(&["one"]);
    let caret = page.caret(0, 0);
    let empty = edit::add_comment(&page.document, caret, ADA, " \n", 0);
    assert_eq!(empty.err(), Some(CommentError::Empty));
    let unknown = edit::delete_comment(&page.document, caret, Id::generate());
    assert_eq!(unknown.err(), Some(CommentError::Unknown));
    let whole = page.whole(0, 0);
    page.change(|document| edit::create_revision(document, whole, Id::NIL, 0).unwrap());
    let part = edit::revised_parts(&page.document).remove(0).id;
    let other_kind = edit::change_comment(&page.document, caret, part, "x");
    assert_eq!(other_kind.err(), Some(CommentError::Unknown));
}

#[test]
fn a_comment_inside_revised_words_stays_with_its_revision() {
    let mut page = Page::of(&["The old house stood", "End"]);
    let words = page.between((0, 4), (0, 13));
    page.change(|document| edit::create_revision(document, words, Id::NIL, 0).unwrap());
    remark(&mut page, (0, 8), (0, 13), "Which?");
    let id = only(&page).remark.id;
    let caret = page.caret(0, 0);
    page.change(|document| edit::reply_to_comment(document, caret, id, ADA, "Ours", 2).unwrap());
    show(&mut page, 0);
    assert_eq!(edit::comments(&page.document), []);
    page.change(|document| edit::insert_text(document, caret, "Then: "));
    show(&mut page, 1);
    assert_eq!(commented(&page), [pair("house", "Which?")]);
    assert_eq!(only(&page).replies.len(), 1);
}

#[test]
fn comments_in_revised_paragraphs_come_back_to_the_same_words() {
    let mut page = Page::of(&["Before", "one two", "three", "End"]);
    let whole = page.whole(1, 2);
    page.change(|document| edit::create_revision(document, whole, Id::NIL, 0).unwrap());
    remark(&mut page, (1, 4), (2, 5), "both");
    remark(&mut page, (2, 0), (2, 0), "paragraph");
    show(&mut page, 0);
    assert_eq!(edit::comments(&page.document), []);
    show(&mut page, 1);
    let expected = [pair("two\nthree", "both"), pair("three", "paragraph")];
    assert_eq!(commented(&page), expected);
}

#[test]
fn a_comment_that_reaches_beyond_a_revised_part_stays_on_the_rest() {
    let mut page = Page::of(&["one two three", "End"]);
    let word = page.between((0, 4), (0, 7));
    page.change(|document| edit::create_revision(document, word, Id::NIL, 0).unwrap());
    remark(&mut page, (0, 0), (0, 7), "wide");
    show(&mut page, 0);
    assert_eq!(commented(&page), [pair("one", "wide")]);
    show(&mut page, 1);
    assert_eq!(commented(&page), [pair("one two", "wide")]);
    show(&mut page, 0);
    let id = only(&page).remark.id;
    let caret = page.caret(0, 0);
    page.change(|document| edit::delete_comment(document, caret, id).unwrap());
    show(&mut page, 1);
    assert_eq!(edit::comments(&page.document), []);
}

#[test]
fn a_comment_in_a_footnote_of_a_revised_part_comes_back() {
    let mut page = Page::of(&["one two", "End"]);
    let place = page.caret(0, 3);
    page.change(|document| edit::insert_footnote(document, place, &Marks::default()));
    let note = page.document.footnote_marks()[0].0;
    let inside = page.document.first_block_within(note).unwrap().id;
    let inside = Selection::at(Position::new(inside, 0));
    page.change(|document| edit::insert_text(document, inside, "Source"));
    let whole = page.whole(0, 0);
    page.change(|document| edit::create_revision(document, whole, Id::NIL, 0).unwrap());
    page.change(|document| edit::add_comment(document, inside, ADA, "Check", 0).unwrap());
    show(&mut page, 0);
    assert_eq!(edit::comments(&page.document), []);
    show(&mut page, 1);
    assert_eq!(commented(&page), [pair("Source", "Check")]);
}

fn revise(page: &mut Page) {
    let id = only(page).remark.id;
    let caret = page.caret(0, 0);
    page.change(|document| {
        edit::create_revision_for_comment(document, caret, id, Id::NIL, 0).unwrap()
    });
}

fn words(page: &Page) -> Selection {
    let comment = only(page);
    Selection {
        anchor: comment.start,
        caret: comment.end,
    }
}

#[test]
fn a_revision_from_a_comment_keeps_the_comment_with_every_wording() {
    let mut page = Page::of(&["The old house stood", "End"]);
    remark(&mut page, (0, 4), (0, 9), "Dull");
    let id = only(&page).remark.id;
    let caret = page.caret(0, 0);
    let edit = edit::create_revision_for_comment(&page.document, caret, id, Id::NIL, 0).unwrap();
    assert_eq!(edit.selection_before, Some(caret));
    assert_eq!(edit.selection_after, Some(words(&page)));
    revise(&mut page);
    assert_eq!(commented(&page), [pair("old h", "Dull")]);
    page.change(|document| edit::reply_to_comment(document, caret, id, ADA, "Yes", 2).unwrap());

    let typed = words(&page);
    page.change(|document| edit::insert_text(document, typed, "crooked m"));
    assert_eq!(commented(&page), [pair("crooked m", "Dull")]);
    show(&mut page, 0);
    assert_eq!(commented(&page), [pair("old h", "Dull")]);
    assert_eq!(only(&page).replies.len(), 1);
    show(&mut page, 1);
    assert_eq!(commented(&page), [pair("crooked m", "Dull")]);
    revise(&mut page);
    let parts = edit::revised_parts(&page.document);
    assert_eq!((parts.len(), parts[0].revisions.len()), (1, 3));
}

#[test]
fn a_revised_comment_goes_with_its_part_and_stays_when_only_the_revisions_go() {
    let mut page = Page::of(&["one two three", "End"]);
    remark(&mut page, (0, 4), (0, 7), "Why?");
    revise(&mut page);
    let typed = words(&page);
    page.change(|document| edit::insert_text(document, typed, "deux"));
    let part = edit::revised_parts(&page.document).remove(0);
    let caret = page.caret(0, 0);
    let mut kept = page.document.clone();
    let gone = edit::delete_revision(&kept, caret, part.id, part.shown).unwrap();
    kept = kept.apply(&edit::settled(&kept, gone)).unwrap();
    let left = edit::comments(&kept);
    assert_eq!(
        (left.len(), left[0].start.offset.0, left[0].end.offset.0),
        (1, 4, 7)
    );
    assert_eq!(edit::revised_parts(&kept), []);

    let emptied = words(&page);
    page.change(|document| edit::delete_selection(document, emptied));
    assert_eq!(only(&page).start, only(&page).end);
    let id = only(&page).remark.id;
    page.change(|document| edit::delete_comment(document, caret, id).unwrap());
    assert_eq!(edit::comments(&page.document), []);
    assert_eq!(edit::revised_parts(&page.document).len(), 1);
}

#[test]
fn a_revised_comment_is_deleted_with_its_paragraph() {
    let mut page = Page::of(&["before", "one two", "End"]);
    remark(&mut page, (1, 3), (1, 3), "Why?");
    revise(&mut page);
    let around = page.between((0, 6), (2, 0));
    page.change(|document| edit::delete_selection(document, around));
    assert_eq!(edit::comments(&page.document), []);
    assert_eq!(page.document.annotations().count(), 0);
}

#[test]
fn a_comment_on_a_paragraph_becomes_a_revision_of_the_paragraph() {
    let mut page = Page::of(&["one two", "End"]);
    remark(&mut page, (0, 3), (0, 3), "All of it");
    revise(&mut page);
    let part = edit::revised_parts(&page.document).remove(0);
    assert!(matches!(part.place, edit::RevisedPlace::Blocks(_)));
    show(&mut page, 0);
    assert_eq!(commented(&page), [pair("one two", "All of it")]);
}

#[test]
fn a_comment_that_reaches_beyond_a_revised_part_cannot_be_revised() {
    let mut page = Page::of(&["one two three", "End"]);
    let word = page.between((0, 4), (0, 7));
    page.change(|document| edit::create_revision(document, word, Id::NIL, 0).unwrap());
    remark(&mut page, (0, 0), (0, 7), "wide");
    let id = only(&page).remark.id;
    let edit = edit::create_revision_for_comment(&page.document, word, id, Id::NIL, 0);
    assert_eq!(edit.err(), Some(edit::RevisionError::Overlaps));
}
