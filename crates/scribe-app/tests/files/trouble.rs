use crate::shelf::{Shelf, TestFolder, text_in};
use gpui::TestAppContext;
use scribe_app::files::SaveState;
use scribe_store::{DocumentStore, StoreError};
use std::fs;
use std::path::PathBuf;

fn journal_of(chapter: PathBuf) -> PathBuf {
    let mut name = chapter.into_os_string();
    name.push("-wal");
    name.into()
}

fn leave_open(folder: &TestFolder, name: &str, text: &str, cx: &mut TestAppContext) {
    folder.write(name, "");
    let mut shelf = Shelf::new(folder, cx);
    shelf.open_book(folder);
    shelf.write(text);
    shelf.wait_until_saved();
    let chapter = folder.chapter(name);
    let files = [chapter.clone(), journal_of(chapter)];
    let copies = files.map(|file| {
        let copy = folder.0.join(file.file_name().unwrap());
        fs::copy(&file, &copy).unwrap();
        (file, copy)
    });
    shelf.finish_and_wait();
    for (file, copy) in &copies {
        fs::rename(copy, file).unwrap();
    }
}

#[gpui::test]
fn on_a_full_disk_nothing_typed_is_lost_when_closing_is_cancelled(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("One", "");
    let mut shelf = Shelf::new(&folder, cx);
    shelf.open_book(&folder);
    shelf.write("saved ");
    shelf.wait_until_saved();
    shelf.break_disk(StoreError::DiskFull);
    shelf.write("precious ");
    assert_eq!(shelf.state(), SaveState::NotSaved(StoreError::DiskFull));
    shelf.finish();
    shelf.write_at_once("during ");
    let problem = shelf.wait_for_problem();
    assert!(problem.title.contains("“One”"));
    assert!(problem.text.contains("disk is full"));
    assert!(!shelf.is_finished());
    shelf.write("while asked ");
    shelf.choose(&problem, "Keep it open");
    shelf.write("after");
    let expected = "saved precious during while asked after";
    assert_eq!(shelf.text(), expected);
    shelf.repair_disk();
    shelf.write("!");
    shelf.finish_and_wait();
    assert_eq!(text_in(&folder.chapter("One")), format!("{expected}!"));
}

#[gpui::test]
fn text_that_cannot_be_saved_goes_into_a_copy_and_the_window_closes(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("One", "");
    let mut shelf = Shelf::new(&folder, cx);
    shelf.open_book(&folder);
    shelf.break_disk(StoreError::DiskFull);
    shelf.write("precious");
    shelf.finish();
    let problem = shelf.wait_for_problem();
    let copy = folder.0.join("rescued.scribe");
    shelf.will_choose(copy.clone());
    shelf.choose(&problem, "Save a copy…");
    shelf.wait_for("the window closes", |shelf| shelf.is_finished());
    assert_eq!(text_in(&copy), "precious");
}

#[gpui::test]
fn a_cancelled_copy_keeps_the_chapter_open(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("One", "");
    let mut shelf = Shelf::new(&folder, cx);
    shelf.open_book(&folder);
    shelf.break_disk(StoreError::DiskFull);
    shelf.write("precious");
    shelf.finish();
    let problem = shelf.wait_for_problem();
    shelf.choose(&problem, "Save a copy…");
    shelf.cx.run_until_parked();
    assert_eq!(shelf.text(), "precious");
    shelf.close();
    let problem = shelf.wait_for_problem();
    shelf.choose(&problem, "Close and lose the changes");
    shelf.wait_for_title(None);
    assert!(!shelf.is_finished());
}

#[gpui::test]
fn another_project_waits_until_the_unsaved_text_is_dealt_with(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("One", "");
    let other = folder.0.join("other");
    fs::create_dir(&other).unwrap();
    let mut shelf = Shelf::new(&folder, cx);
    shelf.open_book(&folder);
    shelf.break_disk(StoreError::DiskFull);
    shelf.write("precious");
    shelf.start_opening(other.clone());
    let problem = shelf.wait_for_problem();
    assert!(shelf.is_in(&folder.book()));
    shelf.choose(&problem, "Close and lose the changes");
    shelf.wait_for("the other project", |shelf| shelf.is_in(&other));
}

#[gpui::test]
fn a_chapter_open_elsewhere_is_refused_and_opens_when_it_is_free(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("One", "text");
    let elsewhere = DocumentStore::open(&folder.chapter("One")).unwrap();
    let mut shelf = Shelf::new(&folder, cx);
    shelf.start_opening(folder.book());
    let problem = shelf.wait_for_problem();
    assert!(problem.title.contains("“One”"));
    assert!(problem.text.contains("another window"));
    elsewhere.close().unwrap();
    shelf.choose(&problem, "Try again");
    shelf.wait_for_title(Some("One"));
    shelf.finish_and_wait();
}

#[gpui::test]
fn a_chapter_that_was_not_closed_properly_is_named_once(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    leave_open(&folder, "One", "kept", cx);
    let mut shelf = Shelf::new(&folder, cx);
    shelf.open_book(&folder);
    assert_eq!(shelf.text(), "kept");
    assert!(shelf.messages()[0].contains("“One”"));
    shelf.close();
    shelf.wait_for_title(None);
    shelf.open("One");
    assert_eq!(shelf.messages().len(), 1);
    shelf.finish_and_wait();
}

#[gpui::test]
fn a_missing_journal_is_told(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    leave_open(&folder, "One", "kept", cx);
    fs::remove_file(journal_of(folder.chapter("One"))).unwrap();
    let mut shelf = Shelf::new(&folder, cx);
    shelf.open_book(&folder);
    let problem = shelf.wait_for_problem();
    assert!(problem.title.contains("may lack the newest changes"));
    assert!(problem.text.contains("One.scribe-wal"));
    shelf.finish_and_wait();
}

#[gpui::test]
fn a_foreign_journal_is_set_aside_only_when_asked(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    leave_open(&folder, "One", "kept", cx);
    let journal = journal_of(folder.chapter("One"));
    let foreign = fs::read(&journal).unwrap();
    fs::remove_file(&journal).unwrap();
    fs::remove_file(folder.chapter("One")).unwrap();
    folder.write("One", "other state");
    fs::write(&journal, &foreign).unwrap();
    let mut shelf = Shelf::new(&folder, cx);
    shelf.start_opening(folder.book());
    let problem = shelf.wait_for_problem();
    assert_eq!(fs::read(&journal).unwrap(), foreign);
    shelf.choose(&problem, "Open without them");
    shelf.wait_for_title(Some("One"));
    assert_eq!(shelf.text(), "other state");
    shelf.finish_and_wait();
    let mut files = fs::read_dir(folder.book()).unwrap();
    assert!(files.any(|file| fs::read(file.unwrap().path()).unwrap() == foreign));
}

#[cfg(unix)]
#[gpui::test]
fn a_chapter_whose_folder_disappears_is_put_back_with_its_newest_text(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("One", "");
    let mut shelf = Shelf::new(&folder, cx);
    shelf.open_book(&folder);
    shelf.write("Salt");
    shelf.wait_until_saved();
    fs::remove_dir_all(folder.book()).unwrap();
    shelf.write(" and stone");
    let problem = shelf.wait_for_problem();
    assert!(problem.title.contains("has disappeared"));
    assert_eq!(shelf.state(), SaveState::Gone);
    shelf.write(", ");
    shelf.choose(&problem, "Save it there again");
    shelf.write_at_once("again");
    shelf.wait_for("it is back", |shelf| shelf.state() == SaveState::Saved);
    shelf.finish_and_wait();
    assert_eq!(text_in(&folder.chapter("One")), "Salt and stone, again");
}

#[cfg(unix)]
#[gpui::test]
fn closing_never_forgets_a_chapter_whose_file_is_gone(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("One", "");
    let mut shelf = Shelf::new(&folder, cx);
    shelf.open_book(&folder);
    shelf.write("Salt");
    shelf.wait_until_saved();
    fs::remove_dir_all(folder.book()).unwrap();
    shelf.finish();
    let problem = shelf.wait_for_problem();
    assert!(!shelf.is_finished());
    let copy = folder.0.join("rescued.scribe");
    shelf.will_choose(copy.clone());
    shelf.choose(&problem, "Save a copy…");
    shelf.wait_for("the window closes", |shelf| shelf.is_finished());
    assert_eq!(text_in(&copy), "Salt");
}

#[cfg(unix)]
#[gpui::test]
fn closing_waits_until_the_chapter_is_put_back(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("One", "");
    let mut shelf = Shelf::new(&folder, cx);
    shelf.open_book(&folder);
    shelf.write("Salt");
    shelf.wait_until_saved();
    fs::remove_dir_all(folder.book()).unwrap();
    shelf.write(" and stone");
    let problem = shelf.wait_for_problem();
    shelf.choose(&problem, "Save it there again");
    shelf.write_at_once(", again");
    shelf.finish_and_wait();
    assert_eq!(text_in(&folder.chapter("One")), "Salt and stone, again");
}
