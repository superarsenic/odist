use crate::folder::Folder;
use crate::sample::{caret, commit, history_of, picture, plain, rich, save};
use scribe_core::edit;
use scribe_store::{DocumentStore, StoreError, read_document, read_with_pictures};
use std::fs;
use std::path::Path;
use std::sync::Barrier;

fn names_beside(path: &Path) -> Vec<String> {
    let entries = fs::read_dir(path.parent().unwrap()).unwrap();
    let names = entries.map(|entry| entry.unwrap().file_name().into_string().unwrap());
    names.collect()
}

#[test]
fn a_closed_document_is_read_without_touching_its_file() {
    let folder = Folder::new();
    for name in ["a.scribe", "100% ü #1 & more+.scribe"] {
        let path = folder.file(name);
        let document = plain(&["one", "two"]);
        let store = DocumentStore::create(&path, &document, &[]).unwrap();
        store.close().unwrap();
        let (bytes, names) = (fs::read(&path).unwrap(), names_beside(&path));
        assert!(read_document(&path).unwrap() == document);
        assert!(fs::read(&path).unwrap() == bytes);
        assert_eq!(names_beside(&path), names);
    }
}

#[test]
fn a_closed_document_is_read_with_the_pictures_it_shows() {
    let folder = Folder::new();
    let (shown, plain_text) = (folder.file("shown.scribe"), folder.file("plain.scribe"));
    let document = rich();
    let store = DocumentStore::create(&shown, &document, &[picture()]).unwrap();
    store.close().unwrap();
    let (read, pictures) = read_with_pictures(&shown).unwrap();
    assert!(read == document);
    assert_eq!(pictures.get(&picture().id()), Some(&picture()));
    let store = DocumentStore::create(&plain_text, &plain(&["one"]), &[picture()]).unwrap();
    store.close().unwrap();
    assert!(read_with_pictures(&plain_text).unwrap().1.is_empty());
}

#[test]
fn what_is_no_closed_document_is_refused() {
    let folder = Folder::new();
    let missing = folder.file("missing.scribe");
    assert!(read_document(&missing).is_err());
    assert!(!missing.exists());
    let other = folder.file("other.scribe");
    fs::write(&other, b"something else").unwrap();
    assert!(read_document(&other).is_err());
    assert_eq!(
        read_document(other.parent().unwrap()).err(),
        Some(StoreError::NotAScribeFile)
    );
}

#[test]
fn an_open_document_is_left_alone() {
    let folder = Folder::new();
    let path = folder.file("a.scribe");
    let mut store = DocumentStore::create(&path, &plain(&["one"]), &[]).unwrap();
    assert_eq!(read_document(&path).err(), Some(StoreError::InUse));
    let mut history = history_of(store.document());
    let start = caret(history.document(), 0, 0);
    let typed = edit::insert_text(history.document(), start, "x");
    commit(&mut history, typed);
    save(&mut store, &mut history, &[]).unwrap();
    assert_eq!(read_document(&path).err(), Some(StoreError::InUse));
    store.close().unwrap();
    assert!(read_document(&path).unwrap() == *history.document());
}

#[test]
fn opening_waits_for_a_reader_instead_of_failing() {
    let folder = Folder::new();
    let path = folder.file("a.scribe");
    let text = "word ".repeat(200);
    let document = plain(&vec![text.as_str(); 500]);
    let store = DocumentStore::create(&path, &document, &[]).unwrap();
    store.close().unwrap();
    let start = Barrier::new(2);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            start.wait();
            for _ in 0..20 {
                let read = read_document(&path);
                assert!(matches!(read, Ok(_) | Err(StoreError::InUse)));
            }
        });
        start.wait();
        for _ in 0..20 {
            DocumentStore::open(&path).unwrap().close().unwrap();
        }
    });
}
