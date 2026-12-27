use crate::page::Page;
use crate::sample::{at, build, paragraph};
use odist_core::edit::{self, RevisedPart, RevisedPlace, RevisionError};
use odist_core::{Document, Id, Look, NamedColor, NodeKind, Selection, StyleRef, TableExtent};

fn page(paragraphs: &[&str]) -> Page {
    let nodes = paragraphs.iter().map(|text| paragraph(text)).collect();
    build(nodes).unwrap().into()
}

fn between(document: &Document, from: (usize, u32), to: (usize, u32)) -> Selection {
    Selection {
        anchor: at(document, from.0, from.1),
        caret: at(document, to.0, to.1),
    }
}

fn revise(page: &mut Page, from: (usize, u32), to: (usize, u32)) {
    page.change(|document| {
        let selection = between(document, from, to);
        edit::create_revision(document, selection, Id::NIL, 7).unwrap()
    });
}

fn part(page: &Page) -> RevisedPart {
    let parts = edit::revised_parts(&page.document);
    assert_eq!(parts.len(), 1);
    parts[0].clone()
}

fn show(page: &mut Page, index: usize) {
    let part = part(page);
    let revision = part.revisions[index].id;
    page.change(|document| {
        let start = Selection::at(at(document, 0, 0));
        edit::show_revision(document, start, part.id, revision).unwrap()
    });
}

fn write(page: &mut Page, from: (usize, u32), to: (usize, u32), text: &str) {
    page.change(|document| edit::insert_text(document, between(document, from, to), text));
}

fn text(page: &Page) -> String {
    page.document.plain_text().trim_end().to_owned()
}

fn names(page: &Page) -> Vec<String> {
    let revisions = part(page).revisions.into_iter();
    revisions.map(|revision| revision.name).collect()
}

#[test]
fn a_few_words_have_revisions_and_the_rest_of_the_paragraph_stays() {
    let mut page = page(&["The old house stood.", "End"]);
    revise(&mut page, (0, 4), (0, 13));
    assert_eq!(names(&page), ["Revision 1", "Revision 2"]);
    assert_eq!(text(&page), "The old house stood.\nEnd");
    write(&mut page, (0, 4), (0, 13), "dark tower");
    write(&mut page, (0, 14), (0, 14), "s");
    assert_eq!(text(&page), "The dark towers stood.\nEnd");
    show(&mut page, 0);
    assert_eq!(text(&page), "The old house stood.\nEnd");
    show(&mut page, 1);
    assert_eq!(text(&page), "The dark towers stood.\nEnd");
}

#[test]
fn a_selected_paragraph_keeps_its_style_and_its_id_in_every_revision() {
    let mut page = page(&["First", "Second", "Third"]);
    let id = page.document.block_at(1).unwrap().id;
    page.change(|document| {
        let place = Selection::at(at(document, 1, 0));
        edit::set_style(document, place, StyleRef::Heading(1))
    });
    revise(&mut page, (1, 0), (1, 6));
    assert_eq!(part(&page).place, RevisedPlace::Blocks(vec![id]));
    page.change(|document| {
        let place = Selection::at(at(document, 1, 0));
        edit::set_style(document, place, StyleRef::Quote)
    });
    write(&mut page, (1, 6), (1, 6), " one");
    show(&mut page, 0);
    let node = page.document.block_at(1).unwrap().clone();
    assert_eq!((node.id, node.style), (id, StyleRef::Heading(1)));
    assert_eq!(text(&page), "First\nSecond\nThird");
}

#[test]
fn what_is_split_or_inserted_inside_belongs_to_the_part() {
    let mut page = page(&["Before", "one", "two", "After"]);
    revise(&mut page, (1, 0), (2, 3));
    write(&mut page, (1, 3), (1, 3), "\nnew");
    write(&mut page, (1, 1), (1, 1), "\n");
    assert_eq!(text(&page), "Before\no\nne\nnew\ntwo\nAfter");
    show(&mut page, 0);
    assert_eq!(text(&page), "Before\none\ntwo\nAfter");
    show(&mut page, 1);
    assert_eq!(text(&page), "Before\no\nne\nnew\ntwo\nAfter");
}

#[test]
fn writing_on_after_a_part_does_not_make_it_grow() {
    let mut page = page(&["one", "End"]);
    revise(&mut page, (0, 0), (0, 3));
    write(&mut page, (0, 3), (0, 3), " more\nnext");
    show(&mut page, 0);
    assert_eq!(text(&page), "one\nnext\nEnd");
}

#[test]
fn words_whose_text_was_deleted_keep_their_revisions_and_take_what_is_typed_there() {
    let mut page = page(&["The old house"]);
    revise(&mut page, (0, 4), (0, 7));
    page.change(|document| edit::delete_selection(document, between(document, (0, 4), (0, 7))));
    assert_eq!(names(&page).len(), 2);
    write(&mut page, (0, 0), (0, 3), "This");
    write(&mut page, (0, 5), (0, 5), "new");
    assert_eq!(text(&page), "This new house");
    show(&mut page, 0);
    assert_eq!(text(&page), "This old house");
    show(&mut page, 1);
    assert_eq!(text(&page), "This new house");
}

#[test]
fn a_revision_without_text_can_be_shown_again() {
    let mut page = page(&["The old house"]);
    revise(&mut page, (0, 4), (0, 8));
    page.change(|document| edit::delete_selection(document, between(document, (0, 4), (0, 8))));
    show(&mut page, 0);
    assert_eq!(text(&page), "The old house");
    show(&mut page, 1);
    assert_eq!(text(&page), "The house");
    show(&mut page, 0);
    assert_eq!(text(&page), "The old house");
}

#[test]
fn a_part_with_revisions_gets_another_one_and_parts_do_not_overlap() {
    let mut page = page(&["one two three", "four"]);
    revise(&mut page, (0, 4), (0, 7));
    revise(&mut page, (0, 5), (0, 5));
    assert_eq!(names(&page), ["Revision 1", "Revision 2", "Revision 3"]);
    let part = part(&page);
    assert_eq!(part.shown, part.revisions[2].id);
    for (from, to) in [((0, 0), (0, 5)), ((0, 0), (0, 13)), ((0, 6), (1, 2))] {
        let selection = between(&page.document, from, to);
        let refused = edit::create_revision(&page.document, selection, Id::NIL, 0);
        assert_eq!(refused.err(), Some(RevisionError::Overlaps));
    }
    let beside = between(&page.document, (0, 7), (0, 13));
    assert!(edit::create_revision(&page.document, beside, Id::NIL, 0).is_ok());
}

#[test]
fn revisions_are_renamed_and_deleted_until_only_the_shown_one_is_left() {
    let mut page = page(&["one", "two"]);
    revise(&mut page, (0, 0), (0, 3));
    write(&mut page, (0, 3), (0, 3), "!");
    let known = part(&page);
    let caret = Selection::at(at(&page.document, 0, 0));
    page.change(|document| {
        let first = known.revisions[0].id;
        edit::rename_revision(document, caret, known.id, first, " Draft ").unwrap()
    });
    assert_eq!(names(&page), ["Draft", "Revision 2"]);
    page.change(|document| {
        edit::delete_revision(document, caret, known.id, known.revisions[0].id).unwrap()
    });
    assert!(!edit::has_revisions(&page.document));
    assert_eq!(page.document.annotations().count(), 0);
    assert_eq!(text(&page), "one!\ntwo");
}

#[test]
fn deleting_the_shown_revision_shows_its_neighbour() {
    let mut page = page(&["one", "two"]);
    revise(&mut page, (0, 0), (0, 3));
    write(&mut page, (0, 3), (0, 3), "!");
    revise(&mut page, (0, 0), (0, 0));
    write(&mut page, (0, 4), (0, 4), "!");
    for (left, expected) in [(2, "one!\ntwo"), (0, "one\ntwo")] {
        let known = part(&page);
        let caret = Selection::at(at(&page.document, 0, 0));
        page.change(|document| {
            edit::delete_revision(document, caret, known.id, known.shown).unwrap()
        });
        assert_eq!(text(&page), expected);
        let parts = edit::revised_parts(&page.document);
        assert_eq!(parts.first().map_or(0, |part| part.revisions.len()), left);
    }
}

#[test]
fn deleting_the_shown_revision_of_words_leaves_the_other_text() {
    let mut page = page(&["text of the chapter"]);
    revise(&mut page, (0, 12), (0, 19));
    write(&mut page, (0, 12), (0, 19), "book");
    let known = part(&page);
    let caret = Selection::at(at(&page.document, 0, 16));
    page.change(|document| edit::delete_revision(document, caret, known.id, known.shown).unwrap());
    assert_eq!(text(&page), "text of the chapter");
    assert!(!edit::has_revisions(&page.document));
}

#[test]
fn a_table_is_a_part_as_a_whole() {
    let mut page = page(&["Before", "After"]);
    page.change(|document| {
        let place = Selection::at(at(document, 0, 6));
        edit::insert_table(document, place, 2, 2)
    });
    let table = page
        .document
        .table_at(page.document.block_at(1).unwrap().id);
    let table = table.unwrap().id();
    let inside = Selection::at(at(&page.document, 1, 0));
    let whole = page.document.extend_in_table(inside, TableExtent::Table);
    page.change(|document| edit::create_revision(document, whole, Id::NIL, 0).unwrap());
    assert_eq!(part(&page).place, RevisedPlace::Blocks(vec![table]));
    write(&mut page, (1, 0), (1, 0), "cell");
    show(&mut page, 0);
    assert!(!text(&page).contains("cell"));
    assert_eq!(page.document.node(table).unwrap().kind, NodeKind::Table);
    show(&mut page, 1);
    assert!(text(&page).contains("cell"));
}

#[test]
fn a_copy_of_the_text_takes_no_revisions_along() {
    let mut page = page(&["one two", "End"]);
    revise(&mut page, (0, 0), (0, 3));
    let copied = edit::copy_fragment(&page.document, between(&page.document, (0, 0), (1, 3)));
    assert!(!edit::has_revisions(&copied));
}

#[test]
fn a_comparison_shows_words_that_were_added_and_removed() {
    let old = page(&["Title", "The old house stood here.", "Gone for good"]).document;
    let new = page(&[
        "Title",
        "The dark house stood there.",
        "Something else entirely",
    ])
    .document;
    let compared = edit::compared(&old, &new);
    let look_of = |index: usize| -> String {
        let text = compared.block_at(index).unwrap().text().unwrap().clone();
        let mut letters = text.as_str().chars();
        let mut shown = String::new();
        for run in text.runs() {
            let part: String = letters.by_ref().take(run.length as usize).collect();
            let is_removed = run.marks.look.contains(Look::STRIKETHROUGH);
            let color = run.marks.highlight.map(|color| color.text().into_owned());
            shown += &match (is_removed, color.as_deref()) {
                (true, Some(color)) if color == NamedColor::Red.name() => format!("[-{part}]"),
                (false, Some(color)) if color == NamedColor::Green.name() => format!("[+{part}]"),
                _ => part,
            };
        }
        shown
    };
    assert_eq!(look_of(0), "Title");
    assert_eq!(look_of(1), "The [-old][+dark] house stood [-here][+there].");
    let last: Vec<String> = (2..compared.block_count()).map(look_of).collect();
    assert!(last.contains(&"[-Gone for good]".to_owned()));
    assert!(last.contains(&"[+Something else entirely]".to_owned()));
}
