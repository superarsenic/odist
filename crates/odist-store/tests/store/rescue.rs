use crate::folder::Folder;
use crate::sample::{caret, commit, history_of, picture, plain, rich, save};
use odist_core::{Content, Document, Id, Node, NodeKind, StyleRef, Text, edit};
use odist_store::{
    DocumentStore, LeftOut, StoreError, name_for_rescued, read_document, rescue_document,
    set_journals_aside,
};
use proptest::prelude::*;
use rusqlite::Connection;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

fn saved_as(folder: &Folder, document: &Document) -> (PathBuf, Document) {
    let path = folder.file("a.odist");
    let mut history = history_of(document);
    let mut store = DocumentStore::create(&path, history.document(), &[picture()]).unwrap();
    for _ in 0..5 {
        let start = caret(history.document(), 0, 0);
        let typed = edit::insert_text(history.document(), start, "Some more words\nand lines");
        commit(&mut history, typed);
    }
    save(&mut store, &mut history, &[]).unwrap();
    store.close().unwrap();
    let setting = "INSERT INTO settings VALUES (x'01', 'zoom', '2')";
    change(&path, setting);
    (path, history.document().clone())
}

fn saved(folder: &Folder) -> (PathBuf, Document) {
    saved_as(folder, &rich())
}

fn long() -> Document {
    let texts: Vec<String> = (0..600)
        .map(|number| format!("Paragraph {number} {}", "with words ".repeat(number % 60)))
        .collect();
    plain(&texts.iter().map(String::as_str).collect::<Vec<_>>())
}

fn change(path: &Path, statements: &str) {
    let connection = Connection::open(path).unwrap();
    connection.execute_batch(statements).unwrap();
}

fn rescue(folder: &Folder, path: &Path) -> Result<(DocumentStore, Vec<LeftOut>), StoreError> {
    let before = folder.contents();
    let to = name_for_rescued(path);
    let rescued = rescue_document(path, &to, &folder.file("work"));
    if rescued.is_err() {
        assert!(
            folder.contents() == before,
            "a failed rescue left something"
        );
    }
    let left_out = rescued?;
    let mut after = folder.contents();
    after.remove(to.file_name().unwrap().to_str().unwrap());
    assert!(after == before, "the damaged file changed");
    let work = std::fs::read_dir(folder.file("work")).unwrap();
    assert_eq!(work.count(), 0);
    Ok((DocumentStore::open(&to).unwrap(), left_out))
}

fn rescued_file(folder: &Folder) -> PathBuf {
    let names = folder.contents().into_keys();
    let mut names = names.filter(|name| name.starts_with("a") && name.contains("rescued"));
    folder.file(&names.next().unwrap())
}

fn texts(document: &Document) -> Vec<String> {
    let texts = document.blocks().filter_map(|node| node.text());
    texts.map(|text| text.as_str().to_owned()).collect()
}

fn setting_of(store_path: &Path) -> Vec<String> {
    let connection = Connection::open(store_path).unwrap();
    let mut query = connection.prepare("SELECT value FROM settings").unwrap();
    let values = query.query_map([], |row| row.get(0)).unwrap();
    values.collect::<Result<_, _>>().unwrap()
}

#[test]
fn a_sound_file_is_copied_as_a_whole() {
    let folder = Folder::new();
    let (path, document) = saved(&folder);
    let log = DocumentStore::open(&path).unwrap().log().unwrap();
    let (store, left_out) = rescue(&folder, &path).unwrap();
    assert_eq!(left_out, []);
    assert_eq!(store.document(), &document);
    assert_eq!(store.asset(&picture().id()), Ok(Some(picture())));
    let copied = store.log().unwrap();
    assert_eq!(copied.len(), 5);
    for (one, other) in copied.iter().zip(&log) {
        assert_eq!((one.event, &one.parents), (other.event, &other.parents));
        assert_eq!(one.transaction.operations, other.transaction.operations);
    }
    assert_eq!(store.head(), log.last().map(|entry| entry.event));
    store.close().unwrap();
    assert_eq!(setting_of(&rescued_file(&folder)), ["2"]);
}

#[test]
fn a_damaged_history_costs_only_the_history() {
    for damage in [
        "DELETE FROM log WHERE ord = 3",
        "UPDATE documents SET log_seq = log_seq + 1",
        "UPDATE log SET operations = '[' WHERE ord = 2",
        "UPDATE log SET operations = '[{\"type\": \"glow\"}]' WHERE ord = 2",
        "UPDATE log SET parents = '7' WHERE ord = 2",
        "DROP TABLE log",
    ] {
        let folder = Folder::new();
        let (path, document) = saved(&folder);
        change(&path, damage);
        let (store, left_out) = rescue(&folder, &path).unwrap();
        assert_eq!(left_out, [LeftOut::History], "{damage}");
        assert_eq!(store.document(), &document, "{damage}");
        assert_eq!(store.log().unwrap().len(), 0);
        assert_eq!(store.asset(&picture().id()), Ok(Some(picture())));
    }
}

fn first_text() -> &'static str {
    "node_id = (SELECT node_id FROM nodes WHERE text IS NOT NULL ORDER BY position LIMIT 1)"
}

#[test]
fn a_damaged_part_of_a_paragraph_keeps_its_text() {
    let part = |part| LeftOut::Attributes { number: 1, part };
    for (set, named) in [
        ("attributes = '{\"a\": '", part("attributes")),
        ("attributes = '[]'", part("attributes")),
        ("meta = 'NaN'", part("additional data")),
        ("annotations = '[\"range\"]'", part("comments")),
        ("style = 'Heading 9'", part("style")),
        ("kind = ''", part("kind")),
        ("kind = 'table'", part("kind")),
        ("runs = '[{\"length\": 1}]'", LeftOut::Formatting(1)),
        ("runs = 'null'", LeftOut::Formatting(1)),
    ] {
        let folder = Folder::new();
        let (path, document) = saved(&folder);
        change(
            &path,
            &format!("UPDATE nodes SET {set} WHERE {}", first_text()),
        );
        let (store, left_out) = rescue(&folder, &path).unwrap();
        assert_eq!(left_out, [named, LeftOut::Unverified, LeftOut::History]);
        assert_eq!(texts(store.document()), texts(&document), "{set}");
        assert_eq!(store.document().node_count(), document.node_count());
    }
}

#[test]
fn a_document_is_read_only_when_it_could_be_opened_too() {
    for damage in [
        "UPDATE documents SET log_seq = log_seq + 1",
        "DELETE FROM log WHERE ord = 3",
        "UPDATE nodes SET text = 'other'",
    ] {
        let folder = Folder::new();
        let (path, _) = saved(&folder);
        assert!(read_document(&path).is_ok());
        change(&path, damage);
        assert!(DocumentStore::open(&path).is_err(), "{damage}");
        assert!(read_document(&path).is_err(), "{damage}");
    }
}

#[test]
fn broken_letters_are_named_and_the_rest_of_the_text_stays() {
    let folder = Folder::new();
    let (path, _) = saved_as(&folder, &plain(&["", "one"]));
    let broken = "UPDATE nodes SET text = CAST(x'6162ff6364' AS TEXT) WHERE text = 'one'";
    change(&path, broken);
    let (store, left_out) = rescue(&folder, &path).unwrap();
    let last = store.document().block_count();
    assert_eq!(texts(store.document())[last - 1], "ab\u{fffd}cd");
    assert_eq!(left_out[0], LeftOut::Characters(last));
}

#[test]
fn damaged_details_comments_settings_and_pictures_are_named() {
    for (damage, named) in [
        (
            "UPDATE details SET value = 'x' WHERE name = 'title'",
            vec![LeftOut::Detail("title".to_owned()), LeftOut::Unverified],
        ),
        (
            "UPDATE annotations SET former_look = '{\"glow\": 1}' WHERE kind = 'comment'",
            vec![LeftOut::Annotations(1), LeftOut::Unverified],
        ),
        (
            "UPDATE assets SET bytes = x'00'",
            vec![LeftOut::Picture(picture().id())],
        ),
        ("DELETE FROM assets", vec![LeftOut::Picture(picture().id())]),
        (
            "UPDATE settings SET value = CAST(x'ff' AS TEXT)",
            vec![LeftOut::Setting("zoom".to_owned())],
        ),
        ("DROP TABLE settings", vec![LeftOut::Table("settings")]),
        (
            "UPDATE details SET value = '\"B\"'",
            vec![LeftOut::Unverified],
        ),
    ] {
        let folder = Folder::new();
        let (path, document) = saved(&folder);
        change(&path, damage);
        let (store, mut left_out) = rescue(&folder, &path).unwrap();
        left_out.retain(|part| *part != LeftOut::History);
        assert_eq!(left_out, named, "{damage}");
        assert_eq!(texts(store.document()), texts(&document), "{damage}");
        assert_eq!(store.document().node_count(), document.node_count());
        let keeps_history = !named.contains(&LeftOut::Unverified);
        assert_eq!(store.log().unwrap().is_empty(), !keeps_history, "{damage}");
    }
}

#[test]
fn text_whose_container_is_lost_moves_to_the_end() {
    for kind in [
        "callout",
        "acme.ttrpg/statblock",
        "cell",
        "row",
        "table",
        "notes",
        "footnote",
    ] {
        let folder = Folder::new();
        let (path, document) = saved(&folder);
        change(&path, &format!("DELETE FROM nodes WHERE kind = '{kind}'"));
        let (store, left_out) = rescue(&folder, &path).unwrap();
        let sorted = |document: &Document| {
            let mut texts = texts(document);
            texts.retain(|text| !text.is_empty());
            texts.sort();
            texts
        };
        assert_eq!(sorted(store.document()), sorted(&document), "{kind}");
        let is_moved = left_out
            .iter()
            .any(|part| matches!(part, LeftOut::Moved(_)));
        assert!(is_moved, "{kind}: {left_out:?}");
        let count = |document: &Document, kind: &NodeKind| {
            let blocks = document.blocks();
            let holders = blocks.filter_map(|node| document.node(node.parent?));
            let holders: HashSet<Id> = holders
                .filter(|node| node.kind == *kind)
                .map(|node| node.id)
                .collect();
            holders.len()
        };
        if ["row", "table"].contains(&kind) {
            let cells = |document: &Document| count(document, &NodeKind::Cell);
            assert_eq!(cells(store.document()), cells(&document), "{kind}");
        }
        if kind == "notes" {
            assert_eq!(count(store.document(), &NodeKind::Footnote), 1);
        }
    }
}

#[test]
fn a_lost_paragraph_leaves_the_others_where_they_are() {
    for condition in ["text = 'Armour 15'", "text = 'bold'", "kind = 'image'"] {
        let folder = Folder::new();
        let (path, document) = saved(&folder);
        change(&path, &format!("DELETE FROM nodes WHERE {condition}"));
        let (store, left_out) = rescue(&folder, &path).unwrap();
        assert!(left_out.contains(&LeftOut::Unverified), "{condition}");
        let mut expected = texts(&document);
        expected.retain(|text| condition != format!("text = '{text}'"));
        assert_eq!(texts(store.document()), expected);
    }
}

#[test]
fn a_file_without_its_list_of_documents_keeps_its_text_and_id() {
    let folder = Folder::new();
    let (path, document) = saved(&folder);
    change(&path, "PRAGMA foreign_keys = OFF; DELETE FROM documents");
    let (store, left_out) = rescue(&folder, &path).unwrap();
    assert_eq!(left_out, [LeftOut::Unverified, LeftOut::History]);
    assert_eq!(store.document(), &document);
}

fn page_size() -> usize {
    4096
}

#[test]
fn any_damaged_page_costs_only_what_lies_on_it() {
    let folder = Folder::new();
    let (path, document) = saved_as(&folder, &long());
    let all = texts(&document);
    let known: HashSet<&String> = all.iter().collect();
    let sound = std::fs::read(&path).unwrap();
    let pages = sound.len() / page_size();
    let (mut most, mut whole) = (0, 0);
    for page in 0..pages {
        let mut damaged = sound.clone();
        damaged[page * page_size()..][..page_size()].fill(0xa5);
        std::fs::write(&path, &damaged).unwrap();
        let (store, left_out) = rescue(&folder, &path).unwrap();
        let found = texts(store.document());
        assert!(found.iter().all(|text| known.contains(text)), "page {page}");
        let lost = all.len() - found.len();
        assert!(
            lost == 0 || left_out.contains(&LeftOut::Paragraphs),
            "page {page}"
        );
        whole += usize::from(lost == 0);
        most = most.max(lost);
        assert_eq!(store.document().id(), document.id());
        store.close().unwrap();
        std::fs::remove_file(rescued_file(&folder)).unwrap();
    }
    println!(
        "{pages} pages, {} paragraphs, at most {most} lost, {whole} without loss",
        all.len()
    );
    assert!(most < 40, "{most} of {} paragraphs lost", all.len());
}

#[test]
fn a_file_cut_off_keeps_the_text_before_the_cut() {
    let folder = Folder::new();
    let (path, document) = saved_as(&folder, &long());
    let all = texts(&document);
    let sound = std::fs::read(&path).unwrap();
    let mut counts = Vec::new();
    for tenths in [9, 7, 5, 3] {
        std::fs::write(&path, &sound[..sound.len() * tenths / 10]).unwrap();
        let (store, _) = rescue(&folder, &path).unwrap();
        let found = texts(store.document());
        assert!(found.iter().all(|text| all.contains(text)));
        counts.push(found.len());
        store.close().unwrap();
        std::fs::remove_file(rescued_file(&folder)).unwrap();
    }
    println!("{} paragraphs, after the cuts {counts:?}", all.len());
    assert!(counts.is_sorted_by(|more, less| more >= less));
    assert!(counts[3] > 0);
}

fn journal(path: &Path) -> PathBuf {
    path.with_extension("odist-wal")
}

fn left_open(folder: &Folder) -> (PathBuf, Document, Document) {
    let (path, before) = saved(folder);
    let mut history = history_of(&before);
    let mut store = DocumentStore::open(&path).unwrap();
    let start = caret(history.document(), 0, 0);
    let typed = edit::insert_text(history.document(), start, "newest ");
    commit(&mut history, typed);
    save(&mut store, &mut history, &[]).unwrap();
    let copy = folder.file("left.odist");
    std::fs::copy(&path, &copy).unwrap();
    std::fs::copy(journal(&path), journal(&copy)).unwrap();
    store.close().unwrap();
    std::fs::remove_file(&path).unwrap();
    (copy, before, history.document().clone())
}

#[test]
fn changes_in_the_journal_are_rescued_too() {
    let folder = Folder::new();
    let (path, _, newest) = left_open(&folder);
    let (store, left_out) = rescue(&folder, &path).unwrap();
    assert_eq!(left_out, []);
    assert_eq!(store.document(), &newest);
}

#[test]
fn a_damaged_or_foreign_journal_is_named_and_the_file_itself_is_read() {
    let folder = Folder::new();
    let (path, before, _) = left_open(&folder);
    let sound = std::fs::read(journal(&path)).unwrap();
    let mut damaged = sound.clone();
    damaged[40..].fill(0xa5);
    std::fs::write(journal(&path), damaged).unwrap();
    let (store, left_out) = rescue(&folder, &path).unwrap();
    assert_eq!(left_out, [LeftOut::Journal]);
    assert_eq!(store.document(), &before);
    store.close().unwrap();

    let other = Folder::new();
    let (foreign, _, _) = left_open(&other);
    std::fs::copy(journal(&foreign), journal(&path)).unwrap();
    let opened = DocumentStore::open(&path).err();
    assert_eq!(opened, Some(StoreError::ForeignJournal));
    let (store, left_out) = rescue(&folder, &path).unwrap();
    assert_eq!(left_out, [LeftOut::Journal]);
    assert_eq!(store.document(), &before);
    assert!(!set_journals_aside(&path).unwrap().is_empty());
}

#[test]
fn a_journal_still_counts_when_the_page_that_names_it_is_damaged() {
    let folder = Folder::new();
    let (path, _, newest) = left_open(&folder);
    let mut damaged = std::fs::read(&path).unwrap();
    damaged[page_size()..][..page_size()].fill(0xa5);
    std::fs::write(&path, damaged).unwrap();
    let (store, left_out) = rescue(&folder, &path).unwrap();
    assert_eq!(left_out, []);
    assert_eq!(store.document(), &newest);
}

#[test]
fn what_is_no_damaged_document_is_refused() {
    let folder = Folder::new();
    let (path, _) = saved(&folder);
    let to = folder.file("b.odist");
    let work = folder.file("work");
    let refused = |path: &Path| {
        let before = folder.contents();
        let error = rescue_document(path, &to, &work).unwrap_err();
        assert!(folder.contents() == before);
        error
    };
    let store = DocumentStore::open(&path).unwrap();
    assert_eq!(refused(&path), StoreError::InUse);
    store.close().unwrap();
    assert_eq!(refused(&folder.file("none.odist")), StoreError::Missing);
    std::fs::write(&to, b"something").unwrap();
    assert_eq!(refused(&path), StoreError::AlreadyExists);
    std::fs::remove_file(&to).unwrap();
    change(&path, "PRAGMA user_version = 101");
    assert_eq!(refused(&path), StoreError::NewerFormat(101));
    change(&path, "PRAGMA user_version = 20");
    assert_eq!(refused(&path), StoreError::OlderFormat(20));
    change(&path, "PRAGMA application_id = 7");
    assert_eq!(refused(&path), StoreError::NotAnOdistFile);
    for bytes in [&b""[..], b"short", &[b'x'; 50_000]] {
        std::fs::write(&path, bytes).unwrap();
        assert_eq!(refused(&path), StoreError::NotAnOdistFile);
    }
}

#[test]
fn a_file_without_any_text_left_gives_no_empty_document() {
    let folder = Folder::new();
    let (path, _) = saved(&folder);
    change(&path, "DELETE FROM nodes");
    assert!(matches!(
        rescue(&folder, &path),
        Err(StoreError::Unreadable(_))
    ));
}

#[test]
fn deleted_text_does_not_come_back() {
    let folder = Folder::new();
    let (path, document) = saved_as(&folder, &long());
    let deleted = |text: &String| text.starts_with("Paragraph 3");
    change(&path, "DELETE FROM nodes WHERE text LIKE 'Paragraph 3%'");
    let free: u32 = Connection::open(&path)
        .unwrap()
        .query_row("PRAGMA freelist_count", [], |row| row.get(0))
        .unwrap();
    assert!(texts(&document).iter().any(deleted) && free > 2);
    let sound = std::fs::read(&path).unwrap();
    for page in 1..sound.len() / page_size() {
        let mut damaged = sound.clone();
        damaged[page * page_size()..][..page_size()].fill(0);
        std::fs::write(&path, &damaged).unwrap();
        let (store, left_out) = rescue(&folder, &path).unwrap();
        let found = texts(store.document());
        let returned = found.iter().filter(|text| deleted(text)).count();
        assert_eq!(returned, 0, "page {page}: {left_out:?}");
        store.close().unwrap();
        std::fs::remove_file(rescued_file(&folder)).unwrap();
    }
}

#[test]
fn text_and_pictures_survive_the_loss_of_the_first_page() {
    let folder = Folder::new();
    let (path, document) = saved(&folder);
    let mut damaged = std::fs::read(&path).unwrap();
    damaged[..page_size()].fill(0);
    std::fs::write(&path, &damaged).unwrap();
    assert_eq!(
        DocumentStore::open(&path).err(),
        Some(StoreError::NotAnOdistFile)
    );
    let (store, left_out) = rescue(&folder, &path).unwrap();
    assert_eq!(texts(store.document()), texts(&document));
    assert_eq!(store.document().id(), document.id());
    assert_eq!(store.asset(&picture().id()), Ok(Some(picture())));
    for named in [
        LeftOut::Table("details"),
        LeftOut::Table("settings"),
        LeftOut::History,
        LeftOut::Unverified,
    ] {
        assert!(left_out.contains(&named), "{named:?}: {left_out:?}");
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(40))]

    #[test]
    fn random_damage_never_stops_the_rescue_of_text_silently(
        places in prop::collection::vec((any::<prop::sample::Index>(), 1..600_usize, any::<u8>()), 1..12)
    ) {
        let folder = Folder::new();
        let (path, document) = saved(&folder);
        let mut bytes = std::fs::read(&path).unwrap();
        for (place, length, value) in places {
            let start = 100 + place.index(bytes.len() - 100);
            let end = bytes.len().min(start + length);
            bytes[start..end].fill(value);
        }
        std::fs::write(&path, bytes).unwrap();
        match rescue(&folder, &path) {
            Ok((store, left_out)) => {
                prop_assert!(store.document() == &document || !left_out.is_empty());
            }
            Err(StoreError::Unreadable(problem)) => prop_assert_eq!(problem, "the paragraphs"),
            Err(error) => prop_assert!(false, "{:?}", error),
        }
    }

    #[test]
    fn mixed_up_rows_always_give_a_valid_document(
        changes in prop::collection::vec((any::<prop::sample::Index>(), any::<prop::sample::Index>(), 0..6_u8), 1..12)
    ) {
        let folder = Folder::new();
        let (path, document) = saved(&folder);
        let connection = Connection::open(&path).unwrap();
        let mut query = connection.prepare("SELECT node_id FROM nodes").unwrap();
        let ids = query.query_map([], |row| row.get(0)).unwrap();
        let ids: Vec<Vec<u8>> = ids.collect::<Result<_, _>>().unwrap();
        drop(query);
        for (one, other, change) in changes {
            let set = match change {
                0 => "parent_id = ?2",
                1 => "parent_id = NULL",
                2 => "kind = (SELECT kind FROM nodes WHERE node_id = ?2)",
                3 => "position = (SELECT position FROM nodes WHERE node_id = ?2)",
                4 => "parent_id = zeroblob(16)",
                _ => "parent_id = x'07'",
            };
            let update = format!("UPDATE nodes SET {set} WHERE node_id = ?1 AND ?2 IS NOT NULL");
            connection.execute(&update, [one.get(&ids), other.get(&ids)]).unwrap();
        }
        drop(connection);
        let (store, _) = rescue(&folder, &path).unwrap();
        let sorted = |document: &Document| {
            let mut texts = texts(document);
            texts.retain(|text| !text.is_empty());
            texts.sort();
            texts
        };
        prop_assert_eq!(sorted(store.document()), sorted(&document));
    }
}

#[test]
fn a_paragraph_without_text_becomes_an_empty_one() {
    let folder = Folder::new();
    let heading = Node::paragraph(Text::plain("Title")).styled(StyleRef::Heading(1));
    let document = Document::from_nodes(Id::generate(), vec![heading.id], vec![heading]).unwrap();
    let (path, document) = saved_as(&folder, &document);
    change(
        &path,
        &format!("UPDATE nodes SET text = NULL WHERE {}", first_text()),
    );
    let (store, left_out) = rescue(&folder, &path).unwrap();
    assert_eq!(left_out[0], LeftOut::Characters(1));
    let first = store.document().block_at(0).unwrap();
    assert_eq!(first.content, Content::Text(Text::default()));
    assert_eq!(store.document().block_count(), document.block_count());
}
