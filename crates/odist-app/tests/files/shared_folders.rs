use crate::shelf::{Shelf, TestFolder, text_in};
use gpui::TestAppContext;
use odist_app::files::{Remedy, SaveState};
use odist_core::{History, Id, Position, Selection, edit};
use odist_store::DocumentStore;
use std::path::Path;

fn names_in(folder: &Path) -> Vec<String> {
    let entries = std::fs::read_dir(folder).unwrap();
    let names = entries.map(|entry| entry.unwrap().file_name().into_string().unwrap());
    let mut names: Vec<_> = names.collect();
    names.sort();
    names
}

fn change_on_another_computer(folder: &TestFolder, name: &str, text: &str) {
    let there = folder.0.join("another computer.odist");
    std::fs::copy(folder.chapter(name), &there).unwrap();
    let mut store = DocumentStore::open(&there).unwrap();
    let mut history = History::new(store.document().clone(), Id::generate(), Id::generate());
    let start = Position::new(history.document().block_at(0).unwrap().id, 0);
    let typed = edit::insert_text(history.document(), Selection::at(start), text);
    history.commit(typed).unwrap();
    let entries = history.take_log();
    store.save(history.document(), &entries, &[]).unwrap();
    store.close().unwrap();
    std::fs::rename(&there, folder.chapter(name)).unwrap();
}

fn in_a_shared_folder(folder: &TestFolder, cx: &mut TestAppContext) -> Shelf {
    folder.write("One", "");
    let mut shelf = Shelf::in_folders(folder, true, cx);
    shelf.open_book(folder);
    shelf
}

#[gpui::test]
fn a_shared_folder_holds_only_whole_files_while_a_chapter_is_edited(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_shared_folder(&folder, cx);
    shelf.write("text");
    shelf.wait_until_saved();
    assert_eq!(names_in(&folder.book()), ["One.odist"]);
    assert_eq!(text_in(&folder.chapter("One")), "");
    shelf.act(|project, _, cx| project.save_now(cx));
    shelf.wait_for("the folder has the text", |_| {
        text_in(&folder.chapter("One")) == "text"
    });
    let path = folder.chapter("One");
    let renaming = shelf.cx.update(|window, cx| {
        let project = shelf.project.clone();
        project.update(cx, |project, cx| project.rename(&path, "Two", window, cx))
    });
    assert_eq!(shelf.finish_task(renaming), Ok(()));
    shelf.write(" more");
    shelf.finish_and_wait();
    assert_eq!(names_in(&folder.book()), ["Two.odist"]);
    assert_eq!(text_in(&folder.chapter("Two")), "text more");
    assert!(shelf.messages().is_empty() && !shelf.has_problem());
}

#[gpui::test]
fn a_chapter_that_was_also_changed_elsewhere_is_kept_twice_and_the_user_is_told(
    cx: &mut TestAppContext,
) {
    let folder = TestFolder::new();
    let mut shelf = in_a_shared_folder(&folder, cx);
    change_on_another_computer(&folder, "One", "theirs");
    shelf.write("mine");
    shelf.act(|project, _, cx| project.save_now(cx));
    shelf.wait_for("the user is told", |shelf| !shelf.messages().is_empty());
    assert!(shelf.messages()[0].contains("was also changed somewhere else"));
    let names = names_in(&folder.book());
    assert_eq!(names.len(), 2, "{names:?}");
    let other = names.iter().find(|name| *name != "One.odist").unwrap();
    assert!(shelf.messages()[0].contains(other.trim_end_matches(".odist")));
    assert_eq!(text_in(&folder.book().join(other)), "theirs");
    assert_eq!(text_in(&folder.chapter("One")), "mine");
    assert_eq!(shelf.state(), SaveState::Saved);
    shelf.finish_and_wait();
}

#[gpui::test]
fn text_written_while_the_shared_folder_is_away_reaches_it_later(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let away = folder.0.join("away");
    let mut shelf = in_a_shared_folder(&folder, cx);
    std::fs::rename(folder.book(), &away).unwrap();
    shelf.write("offline");
    shelf.act(|project, _, cx| project.save_now(cx));
    shelf.wait_for("the chapter is on this computer only", |shelf| {
        shelf.state() == SaveState::OnThisComputerOnly
    });
    shelf.finish_and_wait();
    std::fs::rename(&away, folder.book()).unwrap();

    let mut next = Shelf::in_folders(&folder, true, cx);
    next.act(|project, _, cx| project.recover(cx));
    let told = next.wait_for_problem();
    assert!(told.text.contains("“One”") && told.text.contains("recovered"));
    next.open_book(&folder);
    assert_eq!(next.text(), "offline");
    next.finish_and_wait();
    assert_eq!(text_in(&folder.chapter("One")), "offline");
}

#[gpui::test]
fn a_deleted_chapter_does_not_return_from_its_working_copy(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_shared_folder(&folder, cx);
    shelf.write("gone");
    let path = folder.chapter("One");
    let remedy = Remedy::ThrowAway(path.clone());
    shelf.act(|project, window, cx| project.apply(remedy, window, cx));
    shelf.wait_for("the chapter is deleted", |_| !path.exists());
    shelf.finish_and_wait();
    let mut next = Shelf::in_folders(&folder, true, cx);
    next.act(|project, _, cx| project.recover(cx));
    next.start_opening(folder.book());
    next.wait_for("the project is open", |next| next.is_in(&folder.book()));
    assert!(!path.exists() && !next.has_problem());
    next.finish_and_wait();
}
