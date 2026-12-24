use crate::folder::Folder;
use crate::sample::{caret, commit, history_of, plain, save};
use scribe_core::edit;
use scribe_store::{DocumentStore, StoreError};
use std::process::Command;

const OPENED_BY_CHILD: &str = "SCRIBE_OPENED_BY_CHILD";
const TEST: &str = "locking::a_second_program_is_told_that_the_file_is_in_use";

#[test]
fn a_second_window_is_told_that_the_file_is_in_use() {
    let folder = Folder::new();
    let path = folder.file("a.scribe");
    let store = DocumentStore::create(&path, &plain(&["one"]), &[]).unwrap();
    for _ in 0..2 {
        assert_eq!(DocumentStore::open(&path).err(), Some(StoreError::InUse));
    }
    let again = folder.0.join(".").join("a.scribe");
    assert_eq!(DocumentStore::open(&again).err(), Some(StoreError::InUse));
    store.close().unwrap();
    let store = DocumentStore::open(&path).unwrap();
    assert_eq!(DocumentStore::open(&path).err(), Some(StoreError::InUse));
    drop(store);
    assert!(DocumentStore::open(&path).is_ok());
}

fn opened_by_another_program(path: &std::path::Path) -> bool {
    let program = std::env::current_exe().unwrap();
    let mut child = Command::new(program);
    child.args(["--exact", TEST]).env(OPENED_BY_CHILD, path);
    child.output().unwrap().status.success()
}

#[test]
fn a_second_program_is_told_that_the_file_is_in_use() {
    if let Some(path) = std::env::var_os(OPENED_BY_CHILD) {
        let opened = DocumentStore::open(path.as_ref());
        let is_open = opened.map(|_| true).or_else(|error| match error {
            StoreError::InUse => Ok(false),
            error => Err(error),
        });
        std::process::exit(if is_open.unwrap() { 0 } else { 1 });
    }
    let folder = Folder::new();
    let path = folder.file("a.scribe");
    let mut history = history_of(&plain(&["one"]));
    let mut store = DocumentStore::create(&path, history.document(), &[]).unwrap();
    assert!(!opened_by_another_program(&path));
    let typed = edit::insert_text(history.document(), caret(history.document(), 0, 0), "x");
    commit(&mut history, typed);
    save(&mut store, &mut history, &[]).unwrap();
    assert!(DocumentStore::open(&path).is_err());
    assert!(!opened_by_another_program(&path));
    store.close().unwrap();
    assert!(opened_by_another_program(&path));
}

fn copy_with_another_program(from: &std::path::Path, to: &std::path::Path) -> bool {
    let mut copy = if cfg!(windows) {
        let mut copy = Command::new("cmd");
        copy.args(["/d", "/c", "copy", "/b"]);
        copy
    } else {
        Command::new("cp")
    };
    copy.args([from, to]).output().unwrap().status.success()
}

#[test]
fn another_program_can_copy_an_open_file() {
    let folder = Folder::new();
    let path = folder.file("a.scribe");
    let mut history = history_of(&plain(&["one"]));
    let mut store = DocumentStore::create(&path, history.document(), &[]).unwrap();
    let copy = folder.file("copy.scribe");
    assert!(copy_with_another_program(&path, &copy));
    let original = history.document().clone();
    let typed = edit::insert_text(history.document(), caret(history.document(), 0, 0), "x");
    commit(&mut history, typed);
    save(&mut store, &mut history, &[]).unwrap();
    std::fs::remove_file(&copy).unwrap();
    assert!(copy_with_another_program(&path, &copy));
    let without_journal = DocumentStore::open(&copy).unwrap();
    assert_eq!(without_journal.document(), &original);
    assert!(without_journal.is_journal_missing());
    drop(without_journal);
    std::fs::remove_file(&copy).unwrap();
    assert!(copy_with_another_program(&path, &copy));
    let journals = [&path, &copy].map(|path| path.with_extension("scribe-wal"));
    assert!(copy_with_another_program(&journals[0], &journals[1]));
    let copied = DocumentStore::open(&copy).unwrap();
    assert_eq!(copied.document(), history.document());
}
