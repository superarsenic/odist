use crate::menus::finish;
use crate::shelf::{Shelf, TestFolder};
use gpui::TestAppContext;
use scribe_app::files::Project;
use scribe_core::{Document, DocumentParts, Id, Node, Text};
use scribe_interchange::{Asset, Picture, assets_used_by};
use scribe_store::DocumentStore;

const DOT: &[u8] = include_bytes!("data/dot.png");

fn write_picture(folder: &TestFolder, name: &str) -> String {
    let asset = Asset::image("image/png", DOT).unwrap();
    let picture = Picture {
        asset: asset.id(),
        pixel_width: 1,
        pixel_height: 1,
        description: "a dot".into(),
    };
    let nodes = vec![picture.to_block(), Node::paragraph(Text::plain("text"))];
    let parts = DocumentParts::in_order(Id::generate(), nodes);
    let document = Document::from_parts(parts).unwrap();
    let store = DocumentStore::create(&folder.chapter(name), &document, &[asset]).unwrap();
    store.close().unwrap();
    picture.asset
}

fn with_picture(folder: &TestFolder, cx: &mut TestAppContext) -> (Shelf, String) {
    let id = write_picture(folder, "One");
    folder.write("Two", "other");
    let mut shelf = Shelf::in_main_window(folder, cx);
    shelf.open_book(folder);
    shelf.open("One");
    shelf.strike("ctrl-alt-shift-v");
    shelf.feed("gg");
    (shelf, id)
}

fn has_picture(folder: &TestFolder, name: &str, id: &str) -> bool {
    let store = DocumentStore::open(&folder.chapter(name)).unwrap();
    let is_used = assets_used_by(store.document()).contains(id);
    let is_stored = store.asset(id).unwrap().is_some();
    store.close().unwrap();
    is_used && is_stored
}

#[gpui::test]
fn a_picture_in_a_named_register_goes_along_to_another_chapter(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let (mut shelf, id) = with_picture(&folder, cx);
    shelf.feed("\"ayyGyy");
    shelf.open("Two");
    shelf.feed("\"ap");
    shelf.wait_for("the picture is shown", |shelf| {
        shelf.view(|view, _, _| view.pictures_ready()) == 1
    });
    finish(&mut shelf);
    assert!(has_picture(&folder, "Two", &id));
}

#[gpui::test]
fn a_deleted_picture_can_be_put_into_another_chapter(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let (mut shelf, id) = with_picture(&folder, cx);
    shelf.feed("dd");
    shelf.open("Two");
    shelf.feed("p");
    finish(&mut shelf);
    assert!(has_picture(&folder, "Two", &id));
}

#[gpui::test]
fn a_chapter_waits_for_a_picture_on_its_way_before_it_closes(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let (mut shelf, id) = with_picture(&folder, cx);
    shelf.hold_pictures_back();
    shelf.feed("yy");
    shelf.open("Two");
    shelf.feed("pyy");
    shelf.act(Project::finish);
    shelf.cx.run_until_parked();
    assert!(!shelf.is_finished());
    shelf.let_pictures_arrive();
    shelf.wait_for("everything is closed", |shelf| shelf.is_finished());
    assert!(has_picture(&folder, "Two", &id));
}
