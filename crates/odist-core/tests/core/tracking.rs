use crate::page::Page;
use crate::sample::{build, image, paragraph};
use odist_core::edit::{self, Change, ChangeKind, TextReplacement, is_followed_by_body};
use odist_core::{
    AnnotationRole, CharOffset, Document, History, Id, Look, Marks, Reviewer, Selection, StyleRef,
    Transaction,
};
use proptest::prelude::*;
use std::collections::HashSet;
use std::sync::Arc;

fn writing(document: Document, id: Id, name: &str) -> Document {
    document.written_by(Some(Arc::new(Reviewer {
        id,
        name: name.into(),
    })))
}

fn tracked(mut page: Page) -> Page {
    let caret = page.caret(0, 0);
    page.change(|document| edit::track_changes(document, caret, true));
    page.document = writing(page.document, Id::generate(), "Ada");
    page
}

fn page_of(texts: &[&str]) -> Page {
    tracked(Page::of(texts))
}

fn by_another(page: &Page) -> Page {
    writing(page.document.clone(), Id::generate(), "Ben").into()
}

fn shown(page: &Page) -> Vec<String> {
    let blocks = page.document.blocks();
    blocks
        .map(|node| {
            let mut line = String::new();
            for mark in node.annotations.iter() {
                line.push_str(match mark.role {
                    AnnotationRole::Insertion => "+",
                    AnnotationRole::Deletion => "-",
                    _ => "?",
                });
            }
            let Some(text) = node.text() else {
                return line;
            };
            let mut start = 0;
            for run in text.runs() {
                let end = start + run.length;
                let part = text.slice(CharOffset(start), CharOffset(end)).unwrap();
                let mut roles: Vec<_> = run.marks.annotations.iter().map(|one| one.role).collect();
                roles.sort_by_key(|role| *role as u8);
                let mut shown = part.as_str().to_owned();
                for role in roles {
                    shown = match role {
                        AnnotationRole::Insertion => format!("[{shown}]"),
                        AnnotationRole::Deletion => format!("({shown})"),
                        AnnotationRole::Formatting => format!("*{shown}*"),
                        AnnotationRole::Range => shown,
                    };
                }
                line.push_str(&shown);
                start = end;
            }
            line
        })
        .collect()
}

fn every(page: &Page) -> HashSet<Id> {
    let changes = edit::changes(&page.document).into_iter();
    changes.map(|change| change.id).collect()
}

fn resolved(page: &Page, is_accepted: bool) -> Page {
    let ids = every(page);
    let caret = page.caret(0, 0);
    let after = page.after(|document| edit::resolve_changes(document, caret, &ids, is_accepted));
    assert!(!edit::has_changes(&after.document));
    after
}

fn listed(page: &Page) -> Vec<(ChangeKind, String)> {
    let changes = edit::changes(&page.document).into_iter();
    changes
        .map(|Change { kind, text, .. }| (kind, text))
        .collect()
}

fn type_at(page: &mut Page, index: usize, offset: u32, text: &str) -> Selection {
    let caret = page.caret(index, offset);
    page.change(|document| edit::insert_text(document, caret, text))
}

fn delete(page: &mut Page, from: (usize, u32), to: (usize, u32)) -> Selection {
    let selection = page.between(from, to);
    page.change(|document| edit::delete_selection(document, selection))
}

#[test]
fn nothing_is_tracked_unless_the_chapter_and_an_author_ask_for_it() {
    let mut page: Page = writing(Page::of(&["one"]).document, Id::NIL, "Ada").into();
    type_at(&mut page, 0, 3, "!");
    delete(&mut page, (0, 0), (0, 1));
    assert_eq!(shown(&page), ["ne!"]);
    let mut page = page_of(&["one"]);
    page.document = page.document.written_by(None);
    type_at(&mut page, 0, 3, "!");
    assert_eq!(shown(&page), ["one!"]);
}

#[test]
fn typing_makes_one_change_and_deleting_it_again_leaves_nothing() {
    let mut page = page_of(&["one two"]);
    type_at(&mut page, 0, 3, " a");
    type_at(&mut page, 0, 5, "b");
    assert_eq!(shown(&page), ["one[ ab] two"]);
    assert_eq!(listed(&page), [(ChangeKind::Insertion, " ab".to_owned())]);
    assert_eq!(edit::changes(&page.document)[0].author_name, "Ada");
    let caret = page.caret(0, 6);
    page.change(|document| edit::delete_backward(document, caret, 1));
    assert_eq!(shown(&page), ["one[ a] two"]);
    delete(&mut page, (0, 3), (0, 5));
    assert_eq!(shown(&page), ["one two"]);
    assert_eq!(page.document.annotations().count(), 0);
}

#[test]
fn deleted_text_stays_until_it_is_accepted_and_the_caret_passes_it() {
    let mut page = page_of(&["one two"]);
    let caret = page.caret(0, 7);
    let after = page.change(|document| edit::delete_backward(document, caret, 1));
    assert_eq!(after, page.caret(0, 6));
    let after = page.change(|document| edit::delete_backward(document, after, 1));
    assert_eq!(after, page.caret(0, 5));
    assert_eq!(shown(&page), ["one t(wo)"]);
    assert_eq!(listed(&page), [(ChangeKind::Deletion, "wo".to_owned())]);
    let caret = page.caret(0, 0);
    let after = page.change(|document| edit::delete_forward(document, caret, 1));
    assert_eq!(after, page.caret(0, 1));
    assert_eq!(resolved(&page, true).texts(), ["ne t"]);
    assert_eq!(resolved(&page, false).texts(), ["one two"]);
}

#[test]
fn what_replaces_a_selection_stands_after_it() {
    let mut page = page_of(&["one two"]);
    let selection = page.between((0, 0), (0, 3));
    let after = page.change(|document| edit::insert_text(document, selection, "1"));
    assert_eq!(shown(&page), ["(one)[1] two"]);
    assert_eq!(after, page.caret(0, 4));
    assert_eq!(resolved(&page, true).texts(), ["1 two"]);
}

#[test]
fn the_insertion_of_another_author_is_only_marked_as_deleted() {
    let mut page = page_of(&["one"]);
    type_at(&mut page, 0, 3, " two");
    let mut page = by_another(&page);
    type_at(&mut page, 0, 5, "X");
    delete(&mut page, (0, 2), (0, 8));
    assert_eq!(shown(&page), ["on(e)([ two])"]);
    assert_eq!(resolved(&page, true).texts(), ["on"]);
    assert_eq!(resolved(&page, false).texts(), ["one"]);
}

#[test]
fn a_new_paragraph_joins_the_former_one_when_it_is_rejected() {
    let mut page = page_of(&["one two", "end"]);
    let caret = page.caret(0, 3);
    let caret =
        page.change(|document| edit::split_paragraph(document, caret, &is_followed_by_body));
    page.change(|document| edit::insert_text(document, caret, "new"));
    assert_eq!(shown(&page), ["one", "+[new] two", "end"]);
    assert_eq!(listed(&page), [(ChangeKind::Insertion, "new".to_owned())]);
    assert_eq!(resolved(&page, true).texts(), ["one", "new two", "end"]);
    assert_eq!(resolved(&page, false).texts(), ["one two", "end"]);
    let caret = page.caret(1, 0);
    let joined = page.after(|document| edit::delete_backward(document, caret, 1));
    assert_eq!(shown(&joined), ["one[new] two", "end"]);
}

#[test]
fn a_deletion_across_paragraphs_is_one_change() {
    let mut page = page_of(&["one", "two", "three", "end"]);
    delete(&mut page, (0, 1), (2, 2));
    assert_eq!(shown(&page), ["o(ne)", "-(two)", "-(th)ree", "end"]);
    assert_eq!(edit::changes(&page.document).len(), 1);
    assert_eq!(resolved(&page, true).texts(), ["oree", "end"]);
    assert_eq!(
        resolved(&page, false).texts(),
        ["one", "two", "three", "end"]
    );
}

#[test]
fn whole_paragraphs_can_go_even_the_first_and_keep_the_look_of_what_follows() {
    let heading = paragraph("one").styled(StyleRef::Heading(1));
    let document = build(vec![heading, paragraph("two"), paragraph("end")]).unwrap();
    let mut page = tracked(document.into());
    let (caret, first) = (page.caret(0, 0), page.block(0).id);
    let after = page.change(|document| edit::remove_blocks(document, caret, first, first));
    assert_eq!(after, page.caret(1, 0));
    assert_eq!(shown(&page), ["-(one)", "two", "end"]);
    let accepted = resolved(&page, true);
    assert_eq!(accepted.texts(), ["two", "end"]);
    assert_eq!(accepted.block(0).style, StyleRef::Body);
    assert_eq!(resolved(&page, false).block(0).style, StyleRef::Heading(1));
}

#[test]
fn pasted_paragraphs_and_images_are_insertions() {
    let copied = build(vec![paragraph("a"), image(), paragraph("b")]).unwrap();
    let mut page = page_of(&["one two", "end"]);
    let caret = page.caret(0, 3);
    page.change(|document| edit::paste_fragment(document, caret, &copied));
    assert_eq!(shown(&page), ["one[a]", "+", "+[b] two", "end"]);
    assert_eq!(resolved(&page, true).texts(), ["onea", "", "b two", "end"]);
    let rejected = resolved(&page, false);
    assert_eq!(rejected.texts(), ["one two", "end"]);
    let mut page = tracked(resolved(&page, true));
    delete(&mut page, (0, 3), (3, 0));
    assert_eq!(shown(&page), ["one(a)", "-", "-(b two)", "-end"]);
    assert_eq!(resolved(&page, false).texts(), ["onea", "", "b two", "end"]);
    assert_eq!(resolved(&page, true).texts(), ["oneend"]);
}

#[test]
fn formatting_remembers_the_look_before_the_first_change() {
    let mut page = page_of(&["one two"]);
    let word = page.between((0, 0), (0, 3));
    page.change(|document| edit::toggle_look(document, word, Look::BOLD));
    page.change(|document| edit::toggle_look(document, word, Look::ITALIC));
    assert_eq!(shown(&page), ["*one* two"]);
    let both = Look::BOLD | Look::ITALIC;
    assert_eq!(resolved(&page, true).looks(0)[0], (3, both));
    assert_eq!(resolved(&page, false).looks(0), [(7, Look::default())]);
    page.change(|document| edit::toggle_look(document, word, Look::BOLD));
    page.change(|document| edit::toggle_look(document, word, Look::ITALIC));
    assert_eq!(shown(&page), ["one two"]);
    assert_eq!(page.document.annotations().count(), 0);
}

#[test]
fn each_replaced_word_can_be_judged_alone() {
    let mut page = page_of(&["a cat, a cat"]);
    let caret = page.caret(0, 0);
    let node = page.block(0).id;
    let replacements = [(2, 5), (9, 12)].map(|(from, to)| TextReplacement {
        node,
        from: CharOffset(from),
        to: CharOffset(to),
        text: "dog".into(),
    });
    page.change(|document| edit::replace_text(document, caret, &replacements));
    assert_eq!(shown(&page), ["a (cat)[dog], a (cat)[dog]"]);
    assert_eq!(edit::changes(&page.document).len(), 4);
    let second = page.between((0, 12), (0, 18));
    let chosen = edit::changes_in(&page.document, second);
    assert_eq!(chosen.len(), 2);
    page.change(|document| edit::resolve_changes(document, caret, &chosen, false));
    assert_eq!(shown(&page), ["a (cat)[dog], a cat"]);
}

#[test]
fn a_comment_on_deleted_text_stays_until_the_deletion_is_accepted() {
    let mut page = page_of(&["one two"]);
    let author = edit::Author {
        id: Id::NIL,
        name: "Ada",
    };
    let word = page.between((0, 4), (0, 7));
    page.change(|document| edit::add_comment(document, word, author, "Why?", 1).unwrap());
    delete(&mut page, (0, 3), (0, 7));
    assert_eq!(edit::comments(&page.document).len(), 1);
    let accepted = resolved(&page, true);
    assert_eq!(accepted.texts(), ["one"]);
    assert_eq!(accepted.document.annotations().count(), 0);
}

#[test]
fn a_copy_leaves_out_deleted_text() {
    let mut page = page_of(&["one two"]);
    delete(&mut page, (0, 3), (0, 7));
    let copy = edit::copy_fragment(&page.document, page.whole(0, 0));
    assert_eq!(copy.plain_text(), "one");
}

#[test]
fn an_export_gets_the_accepted_text() {
    let mut page = page_of(&["one", "two", "end"]);
    delete(&mut page, (0, 3), (1, 3));
    type_at(&mut page, 2, 3, "!");
    let accepted = edit::accepted(&page.document);
    assert_eq!(accepted.plain_text(), "one\nend!");
    assert!(!edit::has_changes(&accepted));
}

#[test]
fn changes_belong_to_the_revision_that_holds_them() {
    let mut page = page_of(&["one two", "end"]);
    delete(&mut page, (0, 0), (0, 3));
    let part = page.whole(0, 0);
    page.change(|document| edit::create_revision(document, part, Id::NIL, 0).unwrap());
    let accepted = resolved(&page, true);
    let part = edit::revised_parts(&accepted.document).remove(0);
    let first = part.revisions[0].id;
    let caret = accepted.caret(0, 0);
    assert!(edit::hides_changes(&accepted.document));
    assert!(!edit::has_changes(&accepted.document));
    let back =
        accepted.after(|document| edit::show_revision(document, caret, part.id, first).unwrap());
    assert_eq!(shown(&back)[0], "?(one) two");
}

#[test]
fn undo_takes_a_tracked_change_back_and_the_change_has_a_date() {
    let page = page_of(&["one"]);
    let mut history = History::new(page.document.clone(), Id::generate(), Id::NIL);
    let caret = page.caret(0, 3);
    let typed = edit::insert_text(history.document(), caret, "!");
    history.commit(Transaction::at_time(typed, 77)).unwrap();
    assert_eq!(edit::changes(history.document())[0].created_ms, 77);
    history.undo(78).unwrap();
    assert_eq!(history.document(), &page.document);
}

#[test]
fn the_change_at_the_caret_is_found_from_both_sides() {
    let mut page = page_of(&["one two"]);
    type_at(&mut page, 0, 3, "X");
    let at = |offset| edit::change_at(&page.document, page.at(0, offset)).is_some();
    assert_eq!([2, 3, 4, 5].map(at), [false, true, true, false]);
    assert_eq!(page.runs(0)[0].1, Marks::default());
}

#[test]
fn a_heading_that_joins_an_empty_paragraph_stays_a_heading() {
    let heading = paragraph("Title").styled(StyleRef::Heading(1));
    let nodes = vec![paragraph("one"), heading, paragraph("end")];
    let mut page = tracked(build(nodes).unwrap().into());
    let caret = page.caret(0, 3);
    let opened =
        page.change(|document| edit::split_paragraph(document, caret, &is_followed_by_body));
    page.change(|document| edit::insert_text(document, opened, "new"));
    delete(&mut page, (1, 0), (2, 0));
    assert_eq!(shown(&page), ["one", "+", "-Title", "end"]);
    let accepted = resolved(&page, true);
    assert_eq!(accepted.texts(), ["one", "Title", "end"]);
    assert_eq!(accepted.block(1).style, StyleRef::Heading(1));
    let rejected = resolved(&page, false);
    assert_eq!(rejected.texts(), ["one", "Title", "end"]);
    assert_eq!(rejected.block(1).style, StyleRef::Heading(1));
}

type Step = [u32; 5];

fn sample_page() -> Page {
    let nodes = vec![
        paragraph("Title").styled(StyleRef::Heading(1)),
        paragraph("one two"),
        image(),
        paragraph("three"),
        paragraph(""),
        paragraph("four five"),
        paragraph("end"),
    ];
    build(nodes).unwrap().into()
}

fn random_edit(document: &Document, step: Step) -> Transaction {
    let [kind, block, offset, other, end] = step;
    let position = |block: u32, offset: u32| {
        let node = document
            .block_at(block as usize % document.block_count())
            .unwrap();
        odist_core::Position::new(node.id, offset % (node.text_length() + 1))
    };
    let caret = Selection::at(position(block, offset));
    let range = Selection {
        anchor: caret.caret,
        caret: position(other, end),
    };
    let (start, last) = document.ordered(range);
    match kind % 10 {
        0 | 1 => edit::insert_text(document, caret, "xy"),
        2 => edit::insert_text(document, range, "p\nq\nr"),
        3 => edit::delete_backward(document, caret, 1),
        4 => edit::delete_forward(document, caret, 1),
        5 => edit::delete_selection(document, range),
        6 => edit::split_paragraph(document, caret, &is_followed_by_body),
        7 => edit::toggle_look(document, range, Look::BOLD),
        8 => edit::remove_blocks(document, caret, start.node, last.node),
        _ => {
            let copied = build(vec![paragraph("a"), image(), paragraph("b")]).unwrap();
            edit::paste_fragment(document, caret, &copied)
        }
    }
}

fn content(page: &Page) -> Vec<(String, Vec<(u32, Marks)>)> {
    let blocks = page.document.blocks();
    blocks
        .map(|node| {
            let text = node.text().cloned().unwrap_or_default();
            let runs = text.runs().iter();
            let runs = runs.map(|run| (run.length, run.marks.clone())).collect();
            (text.as_str().to_owned(), runs)
        })
        .collect()
}

proptest! {
    #[test]
    fn rejecting_everything_brings_the_text_back(
        steps in prop::collection::vec(any::<Step>(), 1..12)
    ) {
        let original = sample_page();
        let mut page = tracked(original.clone());
        for step in steps {
            page.change(|document| random_edit(document, step));
        }
        prop_assert_eq!(content(&resolved(&page, false)), content(&original));
        let exported = edit::accepted(&page.document);
        prop_assert_eq!(content(&exported.into()), content(&resolved(&page, true)));
    }

    #[test]
    fn an_accepted_edit_has_the_text_of_an_untracked_one(step in any::<Step>()) {
        let plain = sample_page();
        let is_on_the_image = step[1] % 7 == 2 && [3, 4].contains(&(step[0] % 10));
        prop_assume!(!is_on_the_image);
        let expected = plain.after(|document| random_edit(document, step));
        let page = tracked(plain).after(|document| random_edit(document, step));
        let accepted = resolved(&page, true);
        prop_assert_eq!(accepted.document.plain_text(), expected.document.plain_text());
    }
}

#[test]
fn signs_typed_around_the_text_of_another_are_tracked() {
    let mut page = page_of(&["say *old"]);
    let caret = page.caret(0, 8);
    let caret = page.change(|document| edit::insert_text(document, caret, "*"));
    page.change(|document| edit::format_typed_marks(document, caret, &|_| None));
    assert_eq!(shown(&page), ["say (*)*old*"]);
    let mut page = page_of(&["# old"]);
    let caret = page.caret(0, 2);
    page.change(|document| edit::start_typed_format(document, caret, &is_followed_by_body));
    assert_eq!(shown(&page), ["(# )old"]);
    assert_eq!(page.block(0).style, StyleRef::Heading(1));
}
