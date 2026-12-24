use crate::folder::Folder;
use crate::sample::{caret, commit, history_of, picture, plain, rich, save};
use rusqlite::Connection;
use scribe_core::{Document, History, edit};
use scribe_store::{Asset, DocumentStore, StoreError, set_journals_aside};
use std::fs;
use std::path::{Path, PathBuf};

fn journal_of(path: &Path) -> PathBuf {
    path.with_extension("scribe-wal")
}

fn type_and_save(store: &mut DocumentStore, history: &mut History, text: &str) {
    let start = caret(history.document(), 0, 0);
    let typed = edit::insert_text(history.document(), start, text);
    commit(history, typed);
    save(store, history, &[]).unwrap();
}

fn left_by_a_crash(path: &Path, text: &str) -> (Vec<u8>, Vec<u8>, Document) {
    let mut history = history_of(&plain(&["start"]));
    let mut store = DocumentStore::create(path, history.document(), &[]).unwrap();
    for _ in 0..5 {
        type_and_save(&mut store, &mut history, text);
    }
    let file = fs::read(path).unwrap();
    let journal = fs::read(journal_of(path)).unwrap();
    store.close().unwrap();
    (file, journal, history.document().clone())
}

#[test]
fn a_new_file_ignores_the_journal_of_a_deleted_one_and_keeps_it() {
    let folder = Folder::new();
    let path = folder.file("a.scribe");
    let copied = folder.file("copied.scribe");
    let (_, journal, _) = left_by_a_crash(&path, "old\nold ");
    fs::remove_file(&path).unwrap();
    for name in ["a.scribe", "copied.scribe"] {
        fs::write(folder.file(&format!("{name}-wal")), &journal).unwrap();
        fs::write(folder.file(&format!("{name}-shm")), "shared").unwrap();
        fs::write(folder.file(&format!("{name}-journal")), "rollback").unwrap();
    }
    let new = plain(&["new"]);
    let store = DocumentStore::create(&path, &new, &[]).unwrap();
    assert_eq!(store.journals_set_aside().len(), 3);
    assert_eq!(fs::read(&store.journals_set_aside()[0]).unwrap(), journal);
    store.copy_without_history(&copied).unwrap();
    store.close().unwrap();
    for path in [&path, &copied] {
        let store = DocumentStore::open(path).unwrap();
        assert_eq!(store.document(), &new);
        assert!(!store.was_left_open() && !store.is_journal_missing());
    }
    let kept = folder.contents();
    assert_eq!(kept.len(), 8);
    assert_eq!(kept.values().filter(|bytes| **bytes == journal).count(), 2);
}

#[test]
fn a_file_put_over_another_one_is_not_mixed_with_its_journal() {
    let folder = Folder::new();
    let path = folder.file("a.scribe");
    let (_, journal, _) = left_by_a_crash(&path, "old\nold ");
    let same_document = fs::read(&path).unwrap();
    let other = folder.file("other.scribe");
    let (_, _, document) = left_by_a_crash(&other, "other\nwords ");
    let other_document = fs::read(&other).unwrap();
    fs::remove_file(&other).unwrap();
    for file in [&other_document, &same_document] {
        fs::write(&path, file).unwrap();
        fs::write(journal_of(&path), &journal).unwrap();
        let before = folder.contents();
        let opened = DocumentStore::open(&path).err();
        assert_eq!(opened, Some(StoreError::ForeignJournal));
        assert!(folder.contents() == before);
        let moved = set_journals_aside(&path).unwrap();
        assert_eq!(fs::read(&moved[0]).unwrap(), journal);
        assert_eq!(&fs::read(&path).unwrap(), file);
        assert!(set_journals_aside(&path).unwrap().is_empty());
        assert!(DocumentStore::open(&path).is_ok());
    }
    fs::write(&path, &other_document).unwrap();
    assert_eq!(DocumentStore::open(&path).unwrap().document(), &document);
}

#[test]
fn a_journal_that_fits_is_not_set_aside() {
    let folder = Folder::new();
    let path = folder.file("a.scribe");
    let (file, journal, document) = left_by_a_crash(&path, "old\nold ");
    fs::write(&path, file).unwrap();
    fs::write(journal_of(&path), journal).unwrap();
    assert!(set_journals_aside(&path).unwrap().is_empty());
    assert_eq!(DocumentStore::open(&path).unwrap().document(), &document);
}

#[test]
fn a_missing_journal_is_reported_until_the_next_save() {
    let folder = Folder::new();
    let path = folder.file("a.scribe");
    let (file, _, _) = left_by_a_crash(&path, "old\nold ");
    fs::write(&path, &file).unwrap();
    let before = folder.contents();
    for _ in 0..2 {
        let store = DocumentStore::open(&path).unwrap();
        assert!(store.is_journal_missing() && !store.was_left_open());
        assert_eq!(store.document().plain_text(), "start");
        store.close().unwrap();
        assert!(folder.contents() == before);
    }
    let mut store = DocumentStore::open(&path).unwrap();
    let mut history = history_of(store.document());
    type_and_save(&mut store, &mut history, "x");
    store.close().unwrap();
    let store = DocumentStore::open(&path).unwrap();
    assert!(!store.is_journal_missing());
    assert_eq!(store.document(), history.document());
}

#[test]
fn an_empty_journal_shows_that_the_file_was_not_closed() {
    let folder = Folder::new();
    let path = folder.file("a.scribe");
    let (file, _, _) = left_by_a_crash(&path, "old");
    fs::write(&path, &file).unwrap();
    fs::write(journal_of(&path), "").unwrap();
    let store = DocumentStore::open(&path).unwrap();
    assert!(store.was_left_open() && !store.is_journal_missing());
    store.close().unwrap();
    assert_eq!(folder.contents().len(), 1);
    assert!(!DocumentStore::open(&path).unwrap().was_left_open());
}

fn with_rollback_journal(folder: &Folder, change: &str) -> (Vec<u8>, Vec<u8>) {
    let path = folder.file("made.scribe");
    let store = DocumentStore::create(&path, &rich(), &[]).unwrap();
    store.close().unwrap();
    let file = fs::read(&path).unwrap();
    let mut connection = Connection::open(&path).unwrap();
    connection
        .execute_batch("PRAGMA cache_spill = 1; PRAGMA cache_size = 1;")
        .unwrap();
    let transaction = connection.transaction().unwrap();
    transaction.execute_batch(change).unwrap();
    transaction
        .execute_batch("CREATE TABLE filler (a); INSERT INTO filler VALUES (zeroblob(200000));")
        .unwrap();
    let journal = fs::read(folder.file("made.scribe-journal")).unwrap();
    drop(transaction);
    drop(connection);
    fs::remove_file(&path).unwrap();
    (file, journal)
}

#[test]
fn a_rollback_journal_of_another_file_is_never_applied() {
    let folder = Folder::new();
    let (file, journal) = with_rollback_journal(&folder, "UPDATE nodes SET text = 'x'");
    assert!(!journal.is_empty());
    let path = folder.file("a.scribe");
    for file in [file, {
        let store = DocumentStore::create(&path, &plain(&["other"]), &[]).unwrap();
        store.close().unwrap();
        fs::read(&path).unwrap()
    }] {
        fs::write(&path, &file).unwrap();
        fs::write(folder.file("a.scribe-journal"), &journal).unwrap();
        assert_eq!(
            DocumentStore::open(&path).err(),
            Some(StoreError::ForeignJournal)
        );
        assert_eq!(fs::read(&path).unwrap(), file);
        assert_eq!(set_journals_aside(&path).unwrap().len(), 1);
        assert!(DocumentStore::open(&path).is_ok());
    }
}

fn journal_of_a_mode_change(file: &[u8]) -> Vec<u8> {
    const SECTOR: usize = 512;
    const NONCE: u32 = 7;
    let page = &file[..4096];
    let pages = u32::try_from(file.len() / page.len()).unwrap();
    let mut journal = vec![0xd9, 0xd5, 0x05, 0xf9, 0x20, 0xa1, 0x63, 0xd7];
    for number in [1, NONCE, pages, 512, 4096] {
        journal.extend(u32::to_be_bytes(number));
    }
    journal.resize(SECTOR, 0);
    journal.extend(u32::to_be_bytes(1));
    journal.extend(page);
    let sampled = (96..4096).step_by(200).map(|at| u32::from(page[at]));
    let sum = NONCE + sampled.sum::<u32>();
    journal.extend(sum.to_be_bytes());
    journal
}

#[test]
fn a_crash_while_the_first_journal_was_made_is_repaired() {
    let folder = Folder::new();
    let path = folder.file("a.scribe");
    let document = rich();
    let store = DocumentStore::create(&path, &document, &[]).unwrap();
    store.close().unwrap();
    let file = fs::read(&path).unwrap();
    let mut changed = file.clone();
    changed[18..20].fill(2);
    fs::write(&path, &changed).unwrap();
    let rollback = folder.file("a.scribe-journal");
    fs::write(&rollback, journal_of_a_mode_change(&file)).unwrap();
    let store = DocumentStore::open(&path).unwrap();
    assert_eq!(store.document(), &document);
    store.close().unwrap();
    assert!(fs::read(&path).unwrap() == file);
    assert!(!rollback.exists());
}

#[test]
fn a_repeated_save_that_fails_does_not_count_as_done() {
    let folder = Folder::new();
    let path = folder.file("a.scribe");
    let mut history = history_of(&plain(&["start"]));
    let mut store = DocumentStore::create(&path, history.document(), &[]).unwrap();
    let start = caret(history.document(), 0, 0);
    let typed = edit::insert_text(history.document(), start, "x");
    commit(&mut history, typed);
    let entries = history.take_log();
    store.save(history.document(), &entries, &[]).unwrap();
    let first = history.document().clone();
    commit(&mut history, edit::insert_text(&first, start, "y"));
    let pictures: [Asset; 1] = [picture()];
    assert!(store.save(history.document(), &entries, &pictures).is_err());
    assert_eq!(store.document(), &first);
    assert_eq!(store.asset(&picture().id()).unwrap(), None);
    save(&mut store, &mut history, &pictures).unwrap();
    store.close().unwrap();
    let store = DocumentStore::open(&path).unwrap();
    assert_eq!(store.document(), history.document());
}
