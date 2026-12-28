use crate::menus::finish;
use crate::shelf::{Shelf, TestFolder};
use gpui::TestAppContext;
use odist_core::{Document, DocumentParts, Id, Node, Text};
use odist_store::DocumentStore;

const PANEL: &str = "project-search";
const FIND: &str = "ctrl-alt-shift-f";

pub fn write_chapter(folder: &TestFolder, name: &str, paragraphs: &[&str]) {
    let nodes = paragraphs
        .iter()
        .map(|text| Node::paragraph(Text::plain(text)));
    let parts = DocumentParts::in_order(Id::generate(), nodes.collect());
    let contents = Document::from_parts(parts).unwrap();
    let store = DocumentStore::create(&folder.chapter(name), &contents, &[]).unwrap();
    store.close().unwrap();
}

fn with_chapters(folder: &TestFolder, cx: &mut TestAppContext) -> Shelf {
    write_chapter(folder, "Arrival", &["The harbour lay still.", "No ship."]);
    write_chapter(
        folder,
        "Departure",
        &["Morning.", "They left the Harbour, the old harbour."],
    );
    write_chapter(folder, "Letters", &["Dear friend"]);
    let mut shelf = Shelf::in_main_window(folder, cx);
    shelf.open_book(folder);
    shelf.open("Arrival");
    shelf
}

fn chosen(shelf: &mut Shelf) -> (usize, String) {
    let selection = shelf.selection();
    shelf.view(|view, _, _| {
        let document = view.page().document();
        let block = document.block_index(selection.anchor.node).unwrap();
        let text = document.block_at(block).unwrap().text().unwrap();
        let part = text.slice(selection.anchor.offset, selection.caret.offset);
        (block, part.unwrap().as_str().to_owned())
    })
}

#[gpui::test]
fn matches_of_all_chapters_are_listed_and_opened(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_chapters(&folder, cx);
    shelf.strike(FIND);
    assert!(shelf.has(PANEL));
    shelf.cx.simulate_input("harbour");
    shelf.wait_for("the matches are listed", |shelf| {
        shelf.has("found-3 in 2 chapters")
    });
    assert!(shelf.has("found-0-0") && shelf.has("found-1-0") && shelf.has("found-1-1"));
    assert!(!shelf.has("found-2-0"));
    shelf.strike("down");
    shelf.strike("down");
    shelf.strike("enter");
    assert!(!shelf.has(PANEL));
    shelf.wait_for_title(Some("Departure"));
    assert_eq!(chosen(&mut shelf), (1, "harbour".to_owned()));
    shelf.strike("f3");
    shelf.wait_for("the next match is selected", |shelf| {
        chosen(shelf) == (1, "Harbour".to_owned())
    });
    finish(&mut shelf);
}

#[gpui::test]
fn the_options_of_the_find_bar_apply_to_all_chapters(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_chapters(&folder, cx);
    shelf.strike(FIND);
    shelf.cx.simulate_input("Harbour");
    shelf.strike("alt-c");
    shelf.wait_for("one is left", |shelf| shelf.has("found-1 in 1 chapter"));
    shelf.strike("alt-r");
    shelf.cx.simulate_input("(");
    assert!(shelf.has("found-Invalid expression"));
    shelf.strike("ctrl-a");
    shelf.cx.simulate_input("nowhere");
    shelf.wait_for("nothing is found", |shelf| shelf.has("found-No results"));
    shelf.strike("enter");
    assert!(shelf.has(PANEL));
    shelf.strike("escape");
    assert!(!shelf.has(PANEL));
    finish(&mut shelf);
}

#[gpui::test]
fn text_which_is_not_saved_yet_is_found_and_the_selection_is_searched(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_chapters(&folder, cx);
    shelf.strike("ctrl-a");
    shelf.insert("friend");
    shelf.strike("ctrl-a");
    shelf.strike(FIND);
    shelf.wait_for("both are found", |shelf| shelf.has("found-2 in 2 chapters"));
    shelf.point_and_click("found-1-0");
    shelf.wait_for_title(Some("Letters"));
    assert_eq!(chosen(&mut shelf), (0, "friend".to_owned()));
    finish(&mut shelf);
}
