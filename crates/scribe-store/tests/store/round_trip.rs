use crate::folder::Folder;
use crate::sample::{caret, commit, edit_at_random, history_of, picture, plain, rich, save};
use proptest::prelude::*;
use scribe_core::edit;
use scribe_core::{Document, Id};
use scribe_interchange::{Assets, to_json};
use scribe_store::{DocumentStore, StoreError};
use std::path::Path;

fn reopened(path: &Path) -> Document {
    let store = DocumentStore::open(path).unwrap();
    let document = store.document().clone();
    store.close().unwrap();
    document
}

#[test]
fn a_document_comes_back_with_everything_in_it() {
    let folder = Folder::new();
    let path = folder.file("a.scribe");
    let document = rich();
    let store = DocumentStore::create(&path, &document, &[picture()]).unwrap();
    store.close().unwrap();
    let store = DocumentStore::open(&path).unwrap();
    assert_eq!(store.document(), &document);
    let id = picture().id();
    assert_eq!(store.asset(&id).unwrap(), Some(picture()));
    assert_eq!(store.asset("0").unwrap(), None);
    let none = Assets::default();
    assert_eq!(to_json(store.document(), &none), to_json(&document, &none));
}

#[test]
fn opening_and_closing_changes_nothing_in_the_folder() {
    let folder = Folder::new();
    let path = folder.file("a.scribe");
    let created = DocumentStore::create(&path, &rich(), &[picture()]).unwrap();
    created.close().unwrap();
    let before = folder.contents();
    let store = DocumentStore::open(&path).unwrap();
    assert!(!store.was_left_open());
    store.asset(&picture().id()).unwrap();
    store.log().unwrap();
    assert_eq!(folder.contents(), before);
    store.close().unwrap();
    assert_eq!(folder.contents(), before);
}

#[test]
fn an_edited_file_is_a_single_file_after_closing() {
    let folder = Folder::new();
    let path = folder.file("a.scribe");
    let mut history = history_of(&rich());
    let mut store = DocumentStore::create(&path, history.document(), &[]).unwrap();
    let typed = edit::insert_text(history.document(), caret(history.document(), 0, 0), "New ");
    commit(&mut history, typed);
    save(&mut store, &mut history, &[picture()]).unwrap();
    store.save(history.document(), &[], &[picture()]).unwrap();
    store.close().unwrap();
    let names: Vec<String> = folder.contents().into_keys().collect();
    assert_eq!(names, ["a.scribe"]);
    assert_eq!(&reopened(&path), history.document());
}

#[test]
fn a_change_without_a_log_or_of_another_document_is_refused() {
    let folder = Folder::new();
    let path = folder.file("a.scribe");
    let mut history = history_of(&plain(&["one"]));
    let original = history.document().clone();
    let mut store = DocumentStore::create(&path, &original, &[]).unwrap();
    let typed = edit::insert_text(history.document(), caret(&original, 0, 0), "x");
    commit(&mut history, typed);
    let saved = store.save(history.document(), &[], &[]);
    assert_eq!(saved, Err(StoreError::ChangeWithoutLog));
    let other = store.save(&plain(&["other"]), &[], &[]);
    assert_eq!(other, Err(StoreError::OtherDocument));
    drop(store);
    assert_eq!(reopened(&path), original);
}

#[test]
fn a_file_is_never_created_over_another_one() {
    let folder = Folder::new();
    let path = folder.file("a.scribe");
    std::fs::write(&path, "my shopping list").unwrap();
    let before = folder.contents();
    let created = DocumentStore::create(&path, &rich(), &[]);
    assert_eq!(created.err(), Some(StoreError::AlreadyExists));
    assert_eq!(folder.contents(), before);
    let empty = folder.file("empty.scribe");
    std::fs::write(&empty, "").unwrap();
    assert!(DocumentStore::create(&empty, &rich(), &[]).is_ok());
    let nowhere = folder.file("no folder").join("a.scribe");
    let created = DocumentStore::create(&nowhere, &rich(), &[]);
    assert_eq!(created.err(), Some(StoreError::Missing));
}

#[test]
fn names_outside_ascii_and_long_paths_work() {
    let folder = Folder::new();
    let mut deep = folder.0.clone();
    for _ in 0..12 {
        deep.push("Kapitel über Drachen");
    }
    std::fs::create_dir_all(verbatim(&deep)).unwrap();
    let names = ["Äiti 🐉 日本語.scribe", "100% #1&mode=ro.scribe"];
    for path in names
        .map(|name| [folder.file(name), deep.join(name)])
        .concat()
    {
        let mut history = history_of(&plain(&["one"]));
        let mut store = DocumentStore::create(&path, history.document(), &[]).unwrap();
        let typed = edit::insert_text(history.document(), caret(history.document(), 0, 0), "x");
        commit(&mut history, typed);
        save(&mut store, &mut history, &[]).unwrap();
        assert_eq!(DocumentStore::open(&path).err(), Some(StoreError::InUse));
        store.close().unwrap();
        assert_eq!(&reopened(&path), history.document());
    }
    std::fs::remove_dir_all(verbatim(&folder.0)).unwrap();
}

fn verbatim(path: &Path) -> std::path::PathBuf {
    if cfg!(windows) {
        format!(r"\\?\{}", path.display()).into()
    } else {
        path.to_owned()
    }
}

#[test]
fn a_file_without_write_permission_opens_for_reading() {
    let folder = Folder::new();
    let path = folder.file("a.scribe");
    let mut history = history_of(&rich());
    let store = DocumentStore::create(&path, history.document(), &[]).unwrap();
    store.close().unwrap();
    let normal = path.metadata().unwrap().permissions();
    let mut protected = normal.clone();
    protected.set_readonly(true);
    std::fs::set_permissions(&path, protected).unwrap();
    if std::fs::OpenOptions::new().append(true).open(&path).is_ok() {
        println!("not tested: this user may write to protected files");
        return;
    }
    let before = folder.contents();
    let mut store = DocumentStore::open(&path).unwrap();
    assert!(store.is_read_only());
    assert_eq!(store.document(), history.document());
    let typed = edit::insert_text(history.document(), caret(history.document(), 0, 0), "x");
    commit(&mut history, typed);
    let saved = save(&mut store, &mut history, &[]);
    assert_eq!(saved, Err(StoreError::ReadOnly));
    store.close().unwrap();
    assert_eq!(folder.contents(), before);
    std::fs::set_permissions(&path, normal).unwrap();
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]
    #[test]
    fn whatever_is_edited_and_saved_comes_back(
        choices in prop::collection::vec((any::<[u32; 5]>(), 0_u8..4), 1..40)
    ) {
        let folder = Folder::new();
        let path = folder.file("a.scribe");
        let original = rich();
        let mut history = history_of(&original);
        let mut store = DocumentStore::create(&path, &original, &[]).unwrap();
        let mut length = 0;
        for (choice, saving) in choices {
            edit_at_random(&mut history, choice);
            if saving == 0 {
                continue;
            }
            let entries = history.take_log();
            length += entries.len();
            store.save(history.document(), &entries, &[]).unwrap();
            if saving == 1 {
                store.close().unwrap();
                store = DocumentStore::open(&path).unwrap();
                prop_assert_eq!(store.document(), history.document());
                prop_assert_eq!(store.head(), history.head());
                prop_assert_eq!(store.log().unwrap().len(), length);
            }
        }
        let log = store.log().unwrap();
        let saved = store.document().clone();
        store.close().unwrap();
        prop_assert_eq!(&reopened(&path), &saved);
        let mut replayed = scribe_core::History::new(original, Id::generate(), Id::NIL);
        for entry in log {
            replayed.commit((*entry.transaction).clone()).unwrap();
        }
        prop_assert_eq!(replayed.document(), &saved);
    }
}
