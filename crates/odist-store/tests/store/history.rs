use crate::folder::Folder;
use crate::sample::{caret, commit, history_of, picture, plain, rich, save};
use odist_core::edit;
use odist_core::{EventRef, History, Id, Origin};
use odist_store::DocumentStore;

#[test]
fn the_log_comes_back_as_it_was_written() {
    let folder = Folder::new();
    let path = folder.file("a.odist");
    let mut history = history_of(&rich());
    let mut store = DocumentStore::create(&path, history.document(), &[]).unwrap();
    assert_eq!(store.head(), None);
    let typed = edit::insert_text(history.document(), caret(history.document(), 0, 1), "a\nb");
    commit(&mut history, typed.at_time(1_766_448_000_123));
    history.undo(5).unwrap();
    history.redo(6).unwrap();
    let entries = history.take_log();
    store.save(history.document(), &entries, &[]).unwrap();
    store.close().unwrap();
    let store = DocumentStore::open(&path).unwrap();
    let found = store.log().unwrap();
    assert_eq!(found.len(), 3);
    for (found, entry) in found.iter().zip(&entries) {
        assert_eq!((found.event, &found.parents), (entry.event, &entry.parents));
        let (read, written) = (&found.transaction, &entry.transaction);
        assert_eq!(read.operations, written.operations);
        assert_eq!((read.id, read.author), (written.id, written.author));
        let when = (read.timestamp_ms, read.origin);
        assert_eq!(when, (written.timestamp_ms, written.origin));
    }
    assert_eq!(found[1].transaction.origin, Origin::Undo);
    assert_eq!(store.head(), history.head());
}

#[test]
fn a_reopened_document_continues_the_sequence_of_its_agent() {
    let folder = Folder::new();
    let path = folder.file("a.odist");
    let agent = Id::generate();
    let mut history = History::new(plain(&["one"]), agent, Id::NIL);
    let mut store = DocumentStore::create(&path, history.document(), &[]).unwrap();
    assert_eq!(store.next_sequence(agent).unwrap(), 0);
    let mut last = None;
    for round in 0..3 {
        let typed = edit::insert_text(history.document(), caret(history.document(), 0, 0), "abc");
        commit(&mut history, typed);
        let entries = history.take_log();
        assert_eq!(entries[0].parents, Vec::<EventRef>::from_iter(last));
        last = Some(entries[0].event);
        store.save(history.document(), &entries, &[]).unwrap();
        store.close().unwrap();
        store = DocumentStore::open(&path).unwrap();
        let next = store.next_sequence(agent).unwrap();
        assert_eq!(next, (round + 1) * entries[0].transaction.sequence_length());
        assert_eq!(store.next_sequence(Id::generate()).unwrap(), 0);
        let document = store.document().clone();
        history = History::resume(document, agent, Id::NIL, next, store.head());
    }
}

#[test]
fn a_copy_without_history_holds_the_text_but_nothing_deleted() {
    const SECRET: &str = "Rosebud was the sledge";
    let holds = |bytes: &[u8], text: &str| {
        let text = text.as_bytes();
        bytes.windows(text.len()).any(|part| part == text)
    };
    let folder = Folder::new();
    let path = folder.file("a.odist");
    let mut history = history_of(&rich());
    let mut store = DocumentStore::create(&path, history.document(), &[picture()]).unwrap();
    let deleted_picture = odist_store::Asset {
        media_type: "image/png".to_owned(),
        bytes: SECRET.as_bytes().into(),
    };
    let typed = edit::insert_text(history.document(), caret(history.document(), 0, 0), SECRET);
    commit(&mut history, typed);
    let assets = [deleted_picture];
    save(&mut store, &mut history, &assets).unwrap();
    history.undo(0).unwrap();
    save(&mut store, &mut history, &[]).unwrap();
    let copy = folder.file("copy.odist");
    store.copy_without_history(&copy).unwrap();
    assert!(store.copy_without_history(&copy).is_err());
    store.close().unwrap();
    let files = folder.contents();
    assert_eq!(files.len(), 2);
    assert!(holds(&files["a.odist"], SECRET));
    assert!(!holds(&files["copy.odist"], SECRET));
    let copied = DocumentStore::open(&copy).unwrap();
    assert_eq!(copied.document(), history.document());
    assert_eq!(copied.asset(&picture().id()).unwrap(), Some(picture()));
    assert_eq!((copied.log().unwrap().len(), copied.head()), (0, None));
}

fn reopened(store: DocumentStore, path: &std::path::Path) -> (DocumentStore, History) {
    store.close().unwrap();
    let store = DocumentStore::open(path).unwrap();
    let agent = Id::generate();
    let recent = store.recent_changes().unwrap();
    let document = store.document().clone();
    let history = History::resume(document, agent, Id::NIL, 0, store.head());
    (store, history.remembering(&recent))
}

fn write_steps(history: &mut History, count: usize) {
    for number in 0..count {
        let place = caret(history.document(), 0, 0);
        let edit = edit::insert_text(history.document(), place, &format!("<{number}>"));
        commit(history, edit);
    }
}

fn holds(path: &std::path::Path, text: &str) -> bool {
    let bytes = std::fs::read(path).unwrap();
    bytes
        .windows(text.len())
        .any(|part| part == text.as_bytes())
}

#[test]
fn undo_and_redo_reach_back_before_the_file_was_closed() {
    let folder = Folder::new();
    let path = folder.file("a.odist");
    let mut history = history_of(&plain(&["one"]));
    let start = history.document().clone();
    let mut store = DocumentStore::create(&path, history.document(), &[]).unwrap();
    write_steps(&mut history, 3);
    let written = history.document().clone();
    history.undo(1).unwrap();
    save(&mut store, &mut history, &[]).unwrap();
    let (mut store, mut history) = reopened(store, &path);
    history.redo(2).unwrap();
    assert_eq!(history.document().plain_text(), written.plain_text());
    save(&mut store, &mut history, &[]).unwrap();
    let (_store, mut history) = reopened(store, &path);
    let undone = history.undo(3).unwrap().unwrap();
    assert!(undone.transaction.selection_after.is_some());
    history.undo(4).unwrap();
    history.undo(5).unwrap();
    assert_eq!(history.document().plain_text(), start.plain_text());
    assert!(!history.can_undo() && history.can_redo());
}

#[test]
fn a_closed_file_forgets_all_but_the_last_steps() {
    let folder = Folder::new();
    let path = folder.file("a.odist");
    let mut history = history_of(&plain(&["one"]));
    let mut store = DocumentStore::create(&path, history.document(), &[]).unwrap();
    let place = caret(history.document(), 0, 0);
    let secret = edit::insert_text(history.document(), place, "Rosebud");
    commit(&mut history, secret);
    history.undo(1).unwrap();
    save(&mut store, &mut history, &[]).unwrap();
    assert_eq!(store.log().unwrap().len(), 2);
    write_steps(&mut history, 60);
    save(&mut store, &mut history, &[]).unwrap();
    let head = store.head();
    let (store, mut history) = reopened(store, &path);
    assert_eq!((store.log().unwrap().len(), store.head()), (50, head));
    assert!(
        !holds(&path, "Rosebud"),
        "forgotten text is still in the file"
    );
    while history.undo(2).unwrap().is_some() {}
    let left = history.document().plain_text();
    assert!(
        left.starts_with("<9><8>") && left.ends_with("<0>one"),
        "{left}"
    );
}

#[test]
fn looking_at_a_file_changes_nothing_in_it() {
    let folder = Folder::new();
    let path = folder.file("a.odist");
    let mut history = history_of(&plain(&["one"]));
    let mut store = DocumentStore::create(&path, history.document(), &[]).unwrap();
    write_steps(&mut history, 60);
    save(&mut store, &mut history, &[]).unwrap();
    store.close().unwrap();
    let before = std::fs::read(&path).unwrap();
    let store = DocumentStore::open(&path).unwrap();
    store.recent_changes().unwrap();
    store.close().unwrap();
    assert!(std::fs::read(&path).unwrap() == before);
}

#[test]
fn a_file_of_an_earlier_version_opens_and_loses_its_long_log() {
    let folder = Folder::new();
    let path = folder.file("a.odist");
    let mut history = history_of(&plain(&["one"]));
    let mut store = DocumentStore::create(&path, history.document(), &[]).unwrap();
    for _ in 0..3 {
        write_steps(&mut history, 1500);
        let place = caret(history.document(), 0, 0);
        let edit = edit::insert_text(history.document(), place, &"x".repeat(500_000));
        commit(&mut history, edit);
        history.undo(1).unwrap();
    }
    let entries = history.take_log();
    store.save(history.document(), &entries, &[]).unwrap();
    store.close().unwrap();
    let old = rusqlite::Connection::open(&path).unwrap();
    old.execute_batch("ALTER TABLE log DROP COLUMN step; ALTER TABLE log DROP COLUMN selections;")
        .unwrap();
    drop(old);
    let (mut store, mut history) = reopened(DocumentStore::open(&path).unwrap(), &path);
    assert!(!history.can_undo());
    write_steps(&mut history, 1);
    save(&mut store, &mut history, &[]).unwrap();
    let head = store.head();
    let (store, mut history) = reopened(store, &path);
    assert_eq!(store.head(), head);
    history.undo(1).unwrap().unwrap();
    assert!(!history.can_undo());
    store.close().unwrap();
    let size = std::fs::metadata(&path).unwrap().len();
    assert!(size < 200_000, "the file still has {size} bytes");
}
