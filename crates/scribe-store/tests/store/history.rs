use crate::folder::Folder;
use crate::sample::{caret, commit, history_of, picture, plain, rich, save};
use scribe_core::edit;
use scribe_core::{EventRef, History, Id, Origin};
use scribe_store::DocumentStore;

#[test]
fn the_log_comes_back_as_it_was_written() {
    let folder = Folder::new();
    let path = folder.file("a.scribe");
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
    let path = folder.file("a.scribe");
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
    let path = folder.file("a.scribe");
    let mut history = history_of(&rich());
    let mut store = DocumentStore::create(&path, history.document(), &[picture()]).unwrap();
    let deleted_picture = scribe_store::Asset {
        media_type: "image/png".to_owned(),
        bytes: SECRET.as_bytes().into(),
    };
    let typed = edit::insert_text(history.document(), caret(history.document(), 0, 0), SECRET);
    commit(&mut history, typed);
    let assets = [deleted_picture];
    save(&mut store, &mut history, &assets).unwrap();
    history.undo(0).unwrap();
    save(&mut store, &mut history, &[]).unwrap();
    let copy = folder.file("copy.scribe");
    store.copy_without_history(&copy).unwrap();
    assert!(store.copy_without_history(&copy).is_err());
    store.close().unwrap();
    let files = folder.contents();
    assert_eq!(files.len(), 2);
    assert!(holds(&files["a.scribe"], SECRET));
    assert!(!holds(&files["copy.scribe"], SECRET));
    let copied = DocumentStore::open(&copy).unwrap();
    assert_eq!(copied.document(), history.document());
    assert_eq!(copied.asset(&picture().id()).unwrap(), Some(picture()));
    assert_eq!((copied.log().unwrap().len(), copied.head()), (0, None));
}
