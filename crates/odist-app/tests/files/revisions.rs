use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder, text_in};
use gpui::{TestAppContext, px, size};
use odist_core::edit::{RevisedPart, revised_parts};
use odist_workspace::Switch;

const ADD: &str = "create-revision";
const MARK: &str = "revisions-1";
const WINDOW: &str = "revisions-dialog";

fn with_revisions(folder: &TestFolder, cx: &mut TestAppContext) -> Shelf {
    let mut shelf = in_a_chapter(folder, cx);
    shelf.cx.simulate_resize(size(px(1400.0), px(900.0)));
    shelf.command("app.extensions.revisions");
    assert!(shelf.is_turned_on(Switch::RevisionsExtension));
    shelf.strike("end");
    shelf.cx.simulate_input(" of the chapter");
    shelf.strike("ctrl-shift-left");
    shelf
}

fn parts(shelf: &mut Shelf) -> Vec<RevisedPart> {
    shelf.cx.run_until_parked();
    shelf.cx.read(|cx| {
        let chapter = shelf.project.read(cx).current().unwrap().read(cx);
        revised_parts(chapter.view().read(cx).page().document())
    })
}

fn names(shelf: &mut Shelf) -> Vec<String> {
    let parts = parts(shelf);
    let revisions = parts.iter().flat_map(|part| &part.revisions);
    revisions.map(|revision| revision.name.clone()).collect()
}

#[gpui::test]
fn the_button_at_the_selection_makes_a_revision_that_is_marked(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_revisions(&folder, cx);
    assert!(shelf.has(ADD) && !shelf.has(MARK));
    shelf.point_and_click(ADD);
    let (mark, add) = (shelf.area(MARK).unwrap(), shelf.area(ADD).unwrap());
    assert!(add.left() >= mark.right(), "the button covers the mark");
    assert_eq!(names(&mut shelf), ["Revision 1", "Revision 2"]);
    assert!(shelf.has(MARK));
    shelf.cx.simulate_input("book");
    assert_eq!(shelf.written(), "text of the book");
    assert_eq!(names(&mut shelf).len(), 2);
    assert!(!shelf.has(ADD));

    shelf.command("app.extensions.revisions");
    shelf.strike("shift-home");
    assert!(!shelf.has(ADD) && !shelf.has(MARK));
    finish(&mut shelf);
    assert_eq!(text_in(&folder.chapter("One")), "text of the book");
}

#[gpui::test]
fn the_window_names_previews_shows_and_deletes_revisions(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_revisions(&folder, cx);
    shelf.strike("ctrl-alt-r");
    shelf.cx.simulate_input("book");
    shelf.point_and_click(MARK);
    assert!(shelf.has(WINDOW));

    shelf.point_and_click("revision-Revision 1");
    shelf.strike("f2");
    shelf.cx.simulate_input("First idea");
    shelf.strike("enter");
    assert_eq!(names(&mut shelf), ["First idea", "Revision 2"]);
    assert_eq!(shelf.written(), "text of the book");
    shelf.point_and_click("show-changes");
    shelf.point_and_click("Show on the page");
    assert_eq!(shelf.written(), "text of the chapter");

    shelf.point_and_click("New");
    shelf.cx.simulate_input("Third");
    shelf.strike("enter");
    assert_eq!(names(&mut shelf), ["First idea", "Revision 2", "Third"]);
    shelf.strike("up delete");
    assert_eq!(names(&mut shelf), ["First idea", "Third"]);
    shelf.strike("escape");
    assert!(!shelf.has(WINDOW));

    shelf.strike("ctrl-z ctrl-z ctrl-z");
    assert_eq!(names(&mut shelf), ["First idea", "Revision 2"]);
    finish(&mut shelf);
}

#[gpui::test]
fn revisions_are_there_again_when_the_chapter_is_opened_again(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_revisions(&folder, cx);
    shelf.strike("ctrl-alt-r");
    shelf.cx.simulate_input("book");
    finish(&mut shelf);

    let mut again = Shelf::in_main_window(&folder, cx);
    again.open_book(&folder);
    assert!(again.has(MARK));
    again.strike("ctrl-alt-shift-r");
    assert!(again.has(WINDOW));
    again.strike("up enter escape");
    assert_eq!(again.written(), "text of the chapter");
    finish(&mut again);
}

#[gpui::test]
fn deleting_the_last_other_revision_closes_the_window(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_revisions(&folder, cx);
    shelf.strike("ctrl-alt-r");
    shelf.cx.simulate_input("book");
    shelf.strike("ctrl-alt-shift-r");
    assert!(shelf.has(WINDOW));
    shelf.point_and_click("Delete");
    assert_eq!(names(&mut shelf), [""; 0]);
    assert!(!shelf.has(WINDOW));
    assert!(!shelf.has(MARK));
    assert_eq!(shelf.written(), "text of the chapter");
    finish(&mut shelf);
}

#[gpui::test]
fn the_revisions_tab_lists_the_parts_and_the_version_the_page_shows(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_revisions(&folder, cx);
    shelf.command("editor.revision.list");
    assert_eq!(shelf.tab(), "Revisions");
    assert!(!shelf.has("part-row-1"));
    shelf.point_and_click("action-editor.revision.create");
    shelf.cx.simulate_input("book");
    assert_eq!(shelf.written(), "text of the book");
    shelf.strike("home");
    assert!(shelf.has("part-row-1") && !shelf.has("part-row-2"));
    shelf.point_and_click("part-row-1");
    let caret = shelf.view(|view, _, _| view.page().selection().caret.offset.0);
    assert_eq!(caret, 12);
    shelf.point_and_click("action-editor.revision.show");
    assert!(shelf.has(WINDOW));
    shelf.strike("escape");
    shelf.command("app.extensions.revisions");
    assert!(!shelf.has("tool-settingsRevisions"));
    assert_eq!(shelf.tab(), "Page");
    finish(&mut shelf);
}
