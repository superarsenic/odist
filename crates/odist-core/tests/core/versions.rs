use crate::page::Page;
use crate::sample::{at, build, paragraph};
use odist_core::edit::{self, RevisionError, Version, Versions};
use odist_core::{Document, Id, Selection, Transaction};

fn text(page: &Page) -> String {
    page.document.plain_text().trim_end().to_owned()
}

fn start(document: &Document) -> Selection {
    Selection::at(at(document, 0, 0))
}

fn revise(page: &mut Page, block: usize, from: u32, to: u32, text: &str) {
    page.change(|document| {
        let words = Selection {
            anchor: at(document, block, from),
            caret: at(document, block, to),
        };
        edit::create_revision(document, words, Id::NIL, 7).unwrap()
    });
    page.change(|document| {
        let words = Selection {
            anchor: at(document, block, from),
            caret: at(document, block, to),
        };
        edit::insert_text(document, words, text)
    });
}

fn show_first_revisions(page: &mut Page) {
    for index in 0..edit::revised_parts(&page.document).len() {
        page.change(|document| {
            let part = edit::revised_parts(document).remove(index);
            let first = part.revisions[0].id;
            edit::show_revision(document, start(document), part.id, first).unwrap()
        });
    }
}

fn save(page: &mut Page, name: &str) {
    page.change(|document| edit::save_version(document, start(document), name).unwrap());
}

fn named(page: &Page, name: &str) -> Version {
    let versions = Versions::of(&page.document).list.into_iter();
    versions.clone().find(|one| one.name == name).unwrap()
}

fn show(page: &mut Page, name: &str) {
    let id = named(page, name).id;
    page.change(|document| edit::show_version(document, start(document), id).unwrap());
}

fn shown(page: &Page) -> Option<String> {
    let versions = Versions::of(&page.document);
    let shown = versions
        .list
        .iter()
        .find(|one| Some(one.id) == versions.shown);
    shown.map(|one| one.name.clone())
}

fn with_two_versions() -> Page {
    let nodes = ["The door is locked.", "He sleeps", "End"].map(paragraph);
    let mut page = Page::from(build(nodes.into()).unwrap());
    revise(&mut page, 0, 12, 18, "open");
    revise(&mut page, 1, 0, 9, "He watches you");
    save(&mut page, "Hopeful");
    show_first_revisions(&mut page);
    save(&mut page, "Dark");
    page
}

const HOPEFUL: &str = "The door is open.\nHe watches you\nEnd";
const DARK: &str = "The door is locked.\nHe sleeps\nEnd";

#[test]
fn a_version_shows_its_revision_of_every_part_in_one_step() {
    let mut page = with_two_versions();
    assert_eq!(
        (text(&page).as_str(), shown(&page)),
        (DARK, Some("Dark".into()))
    );
    show(&mut page, "Hopeful");
    assert_eq!(text(&page), HOPEFUL);
    assert_eq!(shown(&page).as_deref(), Some("Hopeful"));
    let hopeful = named(&page, "Hopeful");
    assert!(!hopeful.is_changed(&page.document));
    assert!(named(&page, "Dark").is_changed(&page.document));
    show(&mut page, "Dark");
    assert_eq!(text(&page), DARK);
}

#[test]
fn what_is_written_outside_the_parts_belongs_to_every_version() {
    let mut page = with_two_versions();
    page.change(|document| edit::insert_text(document, Selection::at(at(document, 2, 3)), "ing"));
    show(&mut page, "Hopeful");
    assert_eq!(text(&page), format!("{HOPEFUL}ing"));
}

#[test]
fn a_part_that_a_version_does_not_know_shows_its_first_revision() {
    let mut page = with_two_versions();
    revise(&mut page, 2, 0, 3, "Finis");
    assert!(named(&page, "Dark").is_changed(&page.document));
    show(&mut page, "Hopeful");
    assert_eq!(text(&page), HOPEFUL);
    show(&mut page, "Dark");
    assert_eq!(text(&page), DARK);
}

#[test]
fn a_changed_version_is_updated_only_when_asked() {
    let mut page = with_two_versions();
    show(&mut page, "Hopeful");
    show_first_revisions(&mut page);
    show(&mut page, "Hopeful");
    assert_eq!(text(&page), HOPEFUL);
    show_first_revisions(&mut page);
    let id = named(&page, "Hopeful").id;
    page.change(|document| edit::update_version(document, start(document), id).unwrap());
    assert!(!named(&page, "Hopeful").is_changed(&page.document));
    show(&mut page, "Hopeful");
    assert_eq!(text(&page), DARK);
}

#[test]
fn versions_are_renamed_and_deleted_and_the_page_stays() {
    let mut page = with_two_versions();
    let (dark, hopeful) = (named(&page, "Dark").id, named(&page, "Hopeful").id);
    let refused = |edit: Result<Transaction, RevisionError>| edit.unwrap_err();
    let document = page.document.clone();
    let caret = start(&document);
    let twice = edit::rename_version(&document, caret, dark, " Hopeful ");
    assert_eq!(refused(twice), RevisionError::NamedTwice);
    let twice = edit::save_version(&document, caret, "Dark");
    assert_eq!(refused(twice), RevisionError::NamedTwice);
    page.change(|document| edit::rename_version(document, caret, dark, " Grim ").unwrap());
    assert_eq!(shown(&page).as_deref(), Some("Grim"));
    page.change(|document| edit::rename_version(document, caret, dark, " ").unwrap());
    assert_eq!(shown(&page).as_deref(), Some("Grim"));
    page.change(|document| edit::delete_version(document, caret, dark).unwrap());
    assert_eq!((text(&page).as_str(), shown(&page)), (DARK, None));
    let gone = edit::show_version(&page.document, caret, dark);
    assert_eq!(refused(gone), RevisionError::Unknown);
    page.change(|document| edit::delete_version(document, caret, hopeful).unwrap());
    assert!(page.document.details().is_empty());
}

#[test]
fn a_version_without_a_name_gets_a_number_and_needs_revisions() {
    let mut page = with_two_versions();
    save(&mut page, " ");
    assert_eq!(shown(&page).as_deref(), Some("Version 3"));
    let plain = build(vec![paragraph("One")]).unwrap();
    let refused = edit::save_version(&plain, start(&plain), "One").unwrap_err();
    assert_eq!(refused, RevisionError::NoParts);
}

#[test]
fn a_deleted_revision_gives_way_to_the_first_one() {
    let mut page = with_two_versions();
    let part = edit::revised_parts(&page.document).remove(0);
    page.change(|document| {
        let open = part.revisions[1].id;
        edit::delete_revision(document, start(document), part.id, open).unwrap()
    });
    show(&mut page, "Hopeful");
    assert_eq!(text(&page), "The door is locked.\nHe watches you\nEnd");
}

#[test]
fn a_duplicated_chapter_has_versions_of_its_own_that_work() {
    let page = with_two_versions();
    let mut copy = Page::from(page.document.duplicate());
    show(&mut copy, "Hopeful");
    assert_eq!(
        (text(&copy).as_str(), text(&page).as_str()),
        (HOPEFUL, DARK)
    );
}

#[test]
fn the_caret_stays_at_its_letter_when_a_part_before_it_changes() {
    let page = with_two_versions();
    let document = &page.document;
    let after_locked = Selection::at(at(document, 0, 19));
    let hopeful = named(&page, "Hopeful").id;
    let edit = edit::show_version(document, after_locked, hopeful).unwrap();
    assert_eq!(edit.selection_after.unwrap().caret.offset.0, 17);
}
