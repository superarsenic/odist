use crate::folder::Folder;
use crate::sample::plain;
use odist_store::{
    CHAPTER_TYPE, ChapterType, DocumentStore, StoreError, chapter_type, files_beside,
    read_document, rescue_document,
};
use rusqlite::Connection;
use std::fs;
use std::path::{Path, PathBuf};

fn chapter_of_type(folder: &Folder, value: &str) -> PathBuf {
    let path = folder.file("chapter.odist");
    let store = DocumentStore::create(&path, &plain(&["one"]), &[]).unwrap();
    store.close().unwrap();
    let connection = Connection::open(&path).unwrap();
    let write = "INSERT INTO settings (scope, key, value) VALUES (x'00', ?, ?)";
    connection.execute(write, [CHAPTER_TYPE, value]).unwrap();
    connection.close().unwrap();
    path
}

fn is_refused(error: Option<StoreError>, name: &str) {
    assert_eq!(error, Some(StoreError::OtherType(name.to_owned())));
}

fn is_untouched(path: &Path, name: &str, folder: &Folder) {
    let before = fs::read(path).unwrap();
    let work = folder.file("work");
    is_refused(DocumentStore::open(path).err(), name);
    is_refused(DocumentStore::open_through_copy(path, &work).err(), name);
    is_refused(read_document(path).err(), name);
    let rescued = folder.file("rescued.odist");
    is_refused(rescue_document(path, &rescued, &work).err(), name);
    assert!(!rescued.exists());
    assert!(fs::read(path).unwrap() == before);
    assert!(files_beside(path).is_empty());
}

#[test]
fn a_chapter_of_an_unknown_type_is_named_and_left_untouched() {
    let long = "x".repeat(500);
    for (value, name) in [
        ("\"map\"", "map"),
        ("damaged {", "damaged {"),
        ("7", "7"),
        ("\"\"", ""),
        (&*long, &long[..40]),
    ] {
        let folder = Folder::new();
        let path = chapter_of_type(&folder, value);
        let kind = ChapterType::Other(name.to_owned());
        assert_eq!(chapter_type(&path), Ok(kind));
        is_untouched(&path, name, &folder);
    }
}

#[test]
fn a_chapter_without_a_type_is_text() {
    let folder = Folder::new();
    let path = chapter_of_type(&folder, "\"text\"");
    assert_eq!(chapter_type(&path), Ok(ChapterType::Text));
    DocumentStore::open(&path).unwrap().close().unwrap();
    let bare = folder.file("bare.odist");
    let store = DocumentStore::create(&bare, &plain(&["one"]), &[]).unwrap();
    assert_eq!(chapter_type(&bare).err(), Some(StoreError::InUse));
    store.close().unwrap();
    assert_eq!(chapter_type(&bare), Ok(ChapterType::Text));
}
