use crate::folder::Folder;
use crate::sample::{caret, commit, history_of, picture, rich, save};
use rusqlite::Connection;
use scribe_core::{Document, edit};
use scribe_store::{DocumentStore, StoreError};
use std::path::{Path, PathBuf};

fn saved(folder: &Folder) -> (PathBuf, Document) {
    let path = folder.file("a.scribe");
    let mut history = history_of(&rich());
    let mut store = DocumentStore::create(&path, history.document(), &[picture()]).unwrap();
    for _ in 0..30 {
        let start = caret(history.document(), 0, 0);
        let typed = edit::insert_text(history.document(), start, "Some more words\nand lines");
        commit(&mut history, typed);
    }
    save(&mut store, &mut history, &[]).unwrap();
    store.close().unwrap();
    (path, history.document().clone())
}

fn change(path: &Path, statements: &str) {
    let connection = Connection::open(path).unwrap();
    connection.execute_batch(statements).unwrap();
}

fn refused(folder: &Folder, path: &Path) -> StoreError {
    let before = folder.contents();
    let error = DocumentStore::open(path).err();
    assert!(folder.contents() == before, "opening changed something");
    error.expect("the file was opened")
}

#[test]
fn files_of_other_programs_and_versions_are_told_apart() {
    let folder = Folder::new();
    let (path, _) = saved(&folder);
    change(&path, "PRAGMA user_version = 101");
    let error = refused(&folder, &path);
    assert_eq!(error, StoreError::NewerFormat(101));
    assert!(error.to_string().contains("newer version of scribe"));
    change(&path, "PRAGMA user_version = 20");
    assert_eq!(refused(&folder, &path), StoreError::OlderFormat(20));
    change(&path, "PRAGMA application_id = 7");
    assert_eq!(refused(&folder, &path), StoreError::NotAScribeFile);
    for bytes in [&b""[..], b"short", &[b'x'; 5000]] {
        std::fs::write(&path, bytes).unwrap();
        assert_eq!(refused(&folder, &path), StoreError::NotAScribeFile);
    }
    let missing = DocumentStore::open(&folder.file("none.scribe")).err();
    assert_eq!(missing, Some(StoreError::Missing));
    let opened = DocumentStore::open(&folder.0).err();
    assert_eq!(opened, Some(StoreError::NotAScribeFile));
}

#[test]
fn a_newer_file_left_open_by_a_crash_stays_as_it_is() {
    let folder = Folder::new();
    let (path, _) = saved(&folder);
    let connection = Connection::open(&path).unwrap();
    connection
        .execute_batch("PRAGMA journal_mode = WAL; PRAGMA user_version = 101")
        .unwrap();
    let copy = folder.file("copy.scribe");
    let journal = |path: &Path| path.with_extension("scribe-wal");
    std::fs::copy(&path, &copy).unwrap();
    std::fs::copy(journal(&path), journal(&copy)).unwrap();
    drop(connection);
    assert_eq!(refused(&folder, &copy), StoreError::NewerFormat(101));
}

#[test]
fn whatever_cannot_be_read_is_refused_and_left_alone() {
    let text = "SELECT node_id FROM nodes WHERE text IS NOT NULL LIMIT 1";
    let update = |set: &str| format!("UPDATE nodes SET {set} WHERE node_id = ({text})");
    for damage in [
        update("attributes = '{\"a\": '"),
        update("attributes = '[]'"),
        update("attributes = ''"),
        update("meta = 'NaN'"),
        update("runs = '[{\"length\": 1}]'"),
        update("runs = '[{\"length\": 1, \"glow\": true}]'"),
        update("runs = 'null'"),
        update("annotations = '[\"range\"]'"),
        update("style = 'Heading 9'"),
        update("kind = ''"),
        update("kind = 'table'"),
        update("parent_id = x'00'"),
        update("parent_id = zeroblob(16)"),
        update("parent_id = node_id"),
        update("node_id = x'01'"),
        format!("UPDATE nodes SET text = NULL WHERE node_id = ({text})"),
        "UPDATE nodes SET text = 'a' WHERE kind = 'table'".to_owned(),
        "UPDATE annotations SET former_look = '{\"glow\": 1}'".to_owned(),
        "UPDATE annotations SET data = '1'".to_owned(),
        "UPDATE details SET value = 'x'".to_owned(),
        "DELETE FROM nodes".to_owned(),
        "DELETE FROM documents".to_owned(),
        "DELETE FROM log WHERE ord = 5".to_owned(),
        "UPDATE documents SET log_seq = log_seq + 1".to_owned(),
        "DROP TABLE details".to_owned(),
        "ALTER TABLE nodes DROP COLUMN runs".to_owned(),
    ] {
        let folder = Folder::new();
        let (path, _) = saved(&folder);
        change(&path, &format!("PRAGMA foreign_keys = OFF; {damage}"));
        let error = refused(&folder, &path);
        let is_noticed = matches!(&error, StoreError::Unreadable(problem)
            if !problem.contains("check value"));
        assert!(is_noticed, "{damage}: {error:?}");
    }
}

#[test]
fn a_damaged_page_is_refused_or_does_no_harm() {
    let folder = Folder::new();
    let (path, document) = saved(&folder);
    let sound = std::fs::read(&path).unwrap();
    let (mut refusals, mut harmless) = (0, 0);
    for page in 0..sound.len() / 4096 {
        for (start, length) in [(0, 4096), (0, 16), (2048, 512), (4000, 96)] {
            let mut damaged = sound.clone();
            damaged[page * 4096 + start..][..length].fill(0xa5);
            std::fs::write(&path, &damaged).unwrap();
            match DocumentStore::open(&path) {
                Err(_) => refusals += 1,
                Ok(store) if store.document() == &document => harmless += 1,
                Ok(_) => panic!("page {page}, {length} bytes at {start}: changed text"),
            }
            assert!(std::fs::read(&path).unwrap() == damaged);
        }
    }
    println!("{refusals} refused, {harmless} without effect");
    assert!(refusals > harmless);
}

#[test]
fn a_change_that_still_looks_sound_is_noticed() {
    for change_of_a_row in [
        "UPDATE nodes SET text = 'Armour 95' WHERE text = 'Armour 15'",
        "UPDATE nodes SET position = CAST(position || x'05' AS BLOB) WHERE kind = 'image'",
        "UPDATE nodes SET style = 'Title' WHERE style = 'Heading 1'",
        "UPDATE annotations SET text = 'who?'",
        "UPDATE annotations SET created_ms = created_ms + 1",
        "UPDATE details SET value = '\"B\"' WHERE name = 'title'",
        "DELETE FROM details WHERE name = 'title'",
        "UPDATE documents SET check_value = zeroblob(16)",
    ] {
        let folder = Folder::new();
        let (path, _) = saved(&folder);
        change(&path, change_of_a_row);
        let error = refused(&folder, &path);
        let is_noticed = matches!(&error, StoreError::Unreadable(problem)
            if problem.contains("check value"));
        assert!(is_noticed, "{change_of_a_row}: {error:?}");
    }
}

#[test]
fn a_file_cut_off_anywhere_is_refused() {
    let folder = Folder::new();
    let (path, _) = saved(&folder);
    let sound = std::fs::read(&path).unwrap();
    for length in (0..sound.len()).step_by(1024) {
        std::fs::write(&path, &sound[..length]).unwrap();
        refused(&folder, &path);
    }
}

#[test]
fn a_damaged_picture_is_reported() {
    let folder = Folder::new();
    let (path, _) = saved(&folder);
    change(&path, "UPDATE assets SET bytes = x'00'");
    let store = DocumentStore::open(&path).unwrap();
    let found = store.asset(&picture().id());
    assert!(matches!(found, Err(StoreError::Unreadable(_))));
}

#[test]
fn tables_and_columns_of_an_extension_stay_in_the_file() {
    let folder = Folder::new();
    let (path, document) = saved(&folder);
    change(
        &path,
        "CREATE TABLE acme (a); INSERT INTO acme VALUES (1);
         ALTER TABLE nodes ADD COLUMN acme TEXT; UPDATE nodes SET acme = 'kept';
         ALTER TABLE annotations ADD COLUMN acme TEXT; UPDATE annotations SET acme = 'kept';",
    );
    let mut history = history_of(&document);
    let mut store = DocumentStore::open(&path).unwrap();
    let start = caret(history.document(), 0, 0);
    let typed = edit::insert_text(history.document(), start, "x");
    commit(&mut history, typed);
    save(&mut store, &mut history, &[]).unwrap();
    store.close().unwrap();
    let connection = Connection::open(&path).unwrap();
    let count = |query: &str| connection.query_row(query, [], |row| row.get::<_, i64>(0));
    assert_eq!(count("SELECT a FROM acme").unwrap(), 1);
    let lost = "SELECT count(*) FROM nodes WHERE acme IS NOT 'kept'";
    assert_eq!(count(lost).unwrap(), 0);
}

#[test]
fn triggers_and_views_in_a_file_do_nothing() {
    let folder = Folder::new();
    let (path, document) = saved(&folder);
    change(
        &path,
        "CREATE TRIGGER wipe AFTER UPDATE ON nodes BEGIN DELETE FROM nodes; END;
         CREATE TRIGGER wipe_log AFTER INSERT ON log BEGIN DELETE FROM log; END;",
    );
    let mut history = history_of(&document);
    let mut store = DocumentStore::open(&path).unwrap();
    let start = caret(history.document(), 0, 0);
    let typed = edit::insert_text(history.document(), start, "x");
    commit(&mut history, typed);
    save(&mut store, &mut history, &[]).unwrap();
    store.close().unwrap();
    let store = DocumentStore::open(&path).unwrap();
    assert_eq!(store.document(), history.document());
    store.close().unwrap();
    change(
        &path,
        "ALTER TABLE details RENAME TO d; CREATE VIEW details AS SELECT * FROM d;",
    );
    assert!(matches!(refused(&folder, &path), StoreError::Unreadable(_)));
}
