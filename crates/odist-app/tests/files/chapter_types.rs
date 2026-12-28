use crate::menus::finish;
use crate::shelf::{Shelf, TestFolder, text_in};
use gpui::TestAppContext;
use odist_store::CHAPTER_TYPE;
use rusqlite::Connection;

fn write_of_type(folder: &TestFolder, name: &str, kind: &str) {
    folder.write(name, "words of a map");
    let connection = Connection::open(folder.chapter(name)).unwrap();
    let write = "INSERT INTO settings (scope, key, value) VALUES (x'00', ?, ?)";
    let value = format!("\"{kind}\"");
    connection.execute(write, [CHAPTER_TYPE, &value]).unwrap();
    connection.close().unwrap();
}

#[gpui::test]
fn a_chapter_of_an_unknown_type_is_named_and_never_opened(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    write_of_type(&folder, "Coast", "map");
    folder.write("One", "words of one");
    folder.write("Two", "words of two");
    let before = std::fs::read(folder.chapter("Coast")).unwrap();
    let mut shelf = Shelf::in_main_window(&folder, cx);
    shelf.open_book(&folder);
    shelf.wait_for_title(Some("One"));
    shelf.strike("ctrl-shift-f");
    assert!(shelf.has("chapter-Coast") && shelf.has("type-map"));

    shelf.act(|project, window, cx| project.step(true, window, cx));
    shelf.wait_for_title(Some("Two"));
    shelf.act(|project, window, cx| project.step(true, window, cx));
    shelf.wait_for_title(Some("One"));
    shelf.act(|project, window, cx| project.step(false, window, cx));
    shelf.wait_for_title(Some("Two"));

    let coast = shelf.act_with(|project, _, _| project.chapter_named("Coast").unwrap());
    shelf.act(|project, window, cx| project.open_chapter(&coast, window, cx));
    let problem = shelf.wait_for_problem();
    assert!(problem.title.contains("Coast") && problem.text.contains("“map”"));
    assert_eq!(problem.choices.len(), 1);
    assert_eq!(shelf.title().as_deref(), Some("Two"));

    let search = shelf.act_with(|project, _, cx| project.documents_to_search(cx));
    let searched = shelf.finish_task(search);
    assert_eq!((searched.documents.len(), searched.unread), (2, 0));
    finish(&mut shelf);
    assert!(std::fs::read(folder.chapter("Coast")).unwrap() == before);
    assert_eq!(text_in(&folder.chapter("Two")), "words of two");
}
