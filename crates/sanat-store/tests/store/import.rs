use crate::folder::Folder;
use rusqlite::Connection;
use sanat_core::{Attributes, Document, Id, Node, NodeKind};
use sanat_interchange::{assets_used_by, from_json};
use sanat_store::{
    DocumentStore, FormerImport, LeftOut, StoreError, import_document, read_former_document,
};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;

const FORMER_VERSIONS: std::ops::RangeInclusive<u32> = 1..=20;
const LEFT_OPEN: [u32; 2] = [6, 20];
const HELD_BY_CHILD: &str = "SANAT_HELD_BY_CHILD";
pub const HELD: &str = "the file is held";

fn former(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/former")
        .join(name)
}

fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

fn placed(folder: &Folder, name: &str) -> PathBuf {
    let path = folder.file("old.scribe");
    std::fs::copy(former(&format!("{name}.scribe")), &path).unwrap();
    let journal = former(&format!("{name}.journal"));
    if journal.exists() {
        std::fs::copy(journal, beside(&path, "-wal")).unwrap();
    }
    path
}

fn changed(folder: &Folder, version: u32, statements: &str) -> PathBuf {
    let path = placed(folder, &format!("v{version}"));
    let connection = Connection::open(&path).unwrap();
    let statements = format!("PRAGMA foreign_keys = OFF; {statements}");
    connection.execute_batch(&statements).unwrap();
    path
}

fn read(folder: &Folder, path: &Path) -> Result<FormerImport, StoreError> {
    let work = folder.file("work");
    let read = read_former_document(path, &work);
    let left = std::fs::read_dir(&work).map_or(0, Iterator::count);
    assert_eq!(left, 0, "private copies are left behind");
    read
}

type Parts = (Vec<Node>, Vec<sanat_core::Annotation>, Attributes);

fn parts(document: &Document) -> Parts {
    let mut waiting: Vec<Id> = document.roots().iter().rev().copied().collect();
    let mut nodes: Vec<Node> = Vec::new();
    while let Some(id) = waiting.pop() {
        let node = document.node(id).unwrap();
        waiting.extend(node.children().iter().rev());
        nodes.push(Node::clone(node));
    }
    let notes: BTreeSet<Id> = nodes
        .iter()
        .filter(|node| node.kind == NodeKind::Notes)
        .map(|node| node.id)
        .collect();
    for node in &mut nodes {
        if notes.contains(&node.id) {
            node.id = Id::NIL;
        }
        node.parent = node.parent.map(|id| match notes.contains(&id) {
            true => Id::NIL,
            false => id,
        });
    }
    let annotations = document.annotations().map(|one| (**one).clone());
    (nodes, annotations.collect(), document.details().clone())
}

fn assert_like_its_export(import: &FormerImport, name: &str) {
    let json = std::fs::read(former(&format!("{name}.json"))).unwrap();
    let exported = from_json(&json).unwrap();
    assert_eq!(parts(&import.document), parts(&exported.document), "{name}");
    let used = assets_used_by(&import.document);
    for (id, asset) in &exported.assets {
        assert!(used.contains(&**id));
        assert!(import.assets.contains(asset), "{name}: {id}");
    }
    assert_eq!(used.len(), exported.assets.len());
}

fn paragraph(import: &FormerImport, index: usize) -> &Arc<Node> {
    import.document.block_at(index).unwrap()
}

fn plain_text(node: &Node) -> String {
    node.text().unwrap().as_str().to_owned()
}

#[test]
fn every_older_file_gives_the_same_document_as_its_json_export() {
    for version in FORMER_VERSIONS {
        let folder = Folder::new();
        let path = placed(&folder, &format!("v{version}"));
        let connection = Connection::open(&path).unwrap();
        let stored = connection.query_row("PRAGMA user_version", [], |row| row.get(0));
        assert_eq!(stored, Ok(version), "the sample is not what its name says");
        drop(connection);
        let import = read(&folder, &path).unwrap();
        assert_eq!(import.left_out, [], "version {version}");
        assert_like_its_export(&import, &format!("v{version}"));
    }
}

#[test]
fn the_newest_sample_holds_every_kind_of_content() {
    let folder = Folder::new();
    let import = read(&folder, &placed(&folder, "v20")).unwrap();
    let document = &import.document;
    let (nodes, annotations, details) = parts(document);
    let kinds: BTreeSet<String> = nodes
        .iter()
        .map(|node| node.kind.name().to_owned())
        .collect();
    for kind in [
        "paragraph",
        "table",
        "row",
        "cell",
        "callout",
        "image",
        "notes",
        "footnote",
        "acme/map",
        "acme/verse",
        "acme/stat-block",
    ] {
        assert!(kinds.contains(kind), "{kind}");
    }
    assert_eq!(annotations.len(), 5);
    assert_eq!(details.get("title"), Some(&json!("The täst")));
    assert_eq!(import.assets.len(), 2);
}

#[test]
fn changes_that_are_only_in_the_journal_come_along() {
    for version in LEFT_OPEN {
        let folder = Folder::new();
        let name = format!("left_open{version}");
        let path = placed(&folder, &name);
        let before = folder.contents();
        let import = read(&folder, &path).unwrap();
        assert_eq!(import.left_out, []);
        assert_like_its_export(&import, &name);
        let text = plain_text(paragraph(&import, 0));
        assert!(text.ends_with(" and only in the journal"), "{text}");
        std::fs::remove_dir(folder.file("work")).unwrap();
        assert!(folder.contents() == before);
    }
}

#[test]
fn the_original_keeps_its_bytes_and_its_time() {
    let folder = Folder::new();
    let path = placed(&folder, "left_open20");
    let journal = beside(&path, "-wal");
    let state = || {
        let state = |path: &Path| {
            let modified = path.metadata().unwrap().modified().unwrap();
            (std::fs::read(path).unwrap(), modified)
        };
        (state(&path), state(&journal))
    };
    let before = state();
    let new = folder.file("new.scribe");
    import_document(&path, &new, &folder.file("work"), None).unwrap();
    assert!(state() == before);
    assert!(!beside(&path, "-shm").exists());
}

#[test]
fn an_imported_file_opens_and_keeps_its_id_time_and_pictures() {
    let folder = Folder::new();
    let statements = "INSERT INTO settings VALUES (x'', 'language', 'fi')";
    let path = changed(&folder, 20, statements);
    let new = folder.file("new.scribe");
    let imported = import_document(&path, &new, &folder.file("work"), None).unwrap();
    assert_eq!(imported.left_out, []);
    assert_eq!(imported.later_text, None);
    let store = DocumentStore::open(&new).unwrap();
    let import = read(&folder, &path).unwrap();
    assert_eq!(parts(store.document()), parts(&import.document));
    assert_eq!(store.document().id(), import.document.id());
    assert_eq!(store.log().unwrap(), []);
    for asset in &import.assets {
        assert_eq!(store.asset(&asset.id()).unwrap().as_ref(), Some(asset));
    }
    store.close().unwrap();
    let ask = |path: &Path| -> (Vec<u8>, i64, String) {
        let query = "SELECT doc_id, created_ms, (SELECT value FROM settings WHERE key = 'language') \
            FROM documents";
        let connection = Connection::open(path).unwrap();
        let read =
            connection.query_row(query, [], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)));
        read.unwrap()
    };
    assert_eq!(ask(&new), ask(&path));
}

#[test]
fn a_present_file_is_never_replaced() {
    let folder = Folder::new();
    let path = placed(&folder, "v20");
    let work = folder.file("work");
    for target in [&path, &folder.file("other.scribe")] {
        if *target != path {
            std::fs::write(target, "mine").unwrap();
        }
        let before = std::fs::read(target).unwrap();
        let refused = import_document(&path, target, &work, None);
        assert_eq!(refused, Err(StoreError::AlreadyExists));
        assert!(std::fs::read(target).unwrap() == before);
    }
}

pub fn hold_as_the_older_program_does(path: &Path) {
    let connection = Connection::open(path).unwrap();
    connection
        .execute_batch(
            "PRAGMA locking_mode = EXCLUSIVE; BEGIN EXCLUSIVE; COMMIT; PRAGMA journal_mode = WAL;",
        )
        .unwrap();
    println!("\n{HELD}");
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    connection
        .execute_batch("UPDATE blocks SET text = 'changed', marks = NULL WHERE style = 'Title'")
        .unwrap();
    println!("\n{HELD}");
    std::io::stdin().read_line(&mut line).unwrap();
}

#[test]
#[cfg_attr(
    target_os = "macos",
    ignore = "the older program was never made for macOS"
)]
fn a_file_that_the_older_program_holds_open_is_not_read() {
    if let Some(path) = std::env::var_os(HELD_BY_CHILD) {
        hold_as_the_older_program_does(path.as_ref());
        return;
    }
    let folder = Folder::new();
    let path = placed(&folder, "v20");
    let mut program = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "--nocapture"])
        .arg("import::a_file_that_the_older_program_holds_open_is_not_read")
        .env(HELD_BY_CHILD, &path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut orders = program.stdin.take().unwrap();
    let mut answers = BufReader::new(program.stdout.take().unwrap()).lines();
    for _ in 0..2 {
        assert!(answers.any(|line| line.unwrap() == HELD));
        assert_eq!(read(&folder, &path).err(), Some(StoreError::InUse));
        writeln!(orders, "go on").unwrap();
    }
    drop(orders);
    answers.for_each(drop);
    assert!(program.wait().unwrap().success());
    let import = read(&folder, &path).unwrap();
    assert_eq!(import.left_out, []);
    assert_eq!(plain_text(paragraph(&import, 0)), "changed");
}

#[test]
fn other_files_are_told_apart() {
    let folder = Folder::new();
    let error = |statements: &str| {
        let path = changed(&folder, 20, statements);
        read(&folder, &path).err()
    };
    let newer = Some(StoreError::NewerFormat(21));
    assert_eq!(error("PRAGMA user_version = 21"), newer);
    let foreign = Some(StoreError::NotASanatFile);
    assert_eq!(error("PRAGMA user_version = 0"), foreign);
    assert_eq!(error("PRAGMA application_id = 7"), foreign);
    assert_eq!(error("DELETE FROM blocks; DELETE FROM documents"), foreign);
    let missing = read(&folder, &folder.file("none.scribe")).err();
    assert_eq!(missing, Some(StoreError::Missing));
    for bytes in [&b""[..], b"short", &[b'x'; 5000]] {
        let path = folder.file("text.scribe");
        std::fs::write(&path, bytes).unwrap();
        assert_eq!(read(&folder, &path).err(), foreign);
    }
}

#[test]
fn unknown_styles_and_overrides_of_a_paragraph_are_kept() {
    let folder = Folder::new();
    let path = changed(
        &folder,
        20,
        "UPDATE blocks SET style = 'Epigraph', overrides = jsonb('{\"alignment\":\"spiral\",\
         \"indent\":3,\"format\":{\"glow\":3,\"spaceBefore\":7.35}}') WHERE style = 'Title'",
    );
    let import = read(&folder, &path).unwrap();
    assert_eq!(import.left_out, []);
    let node = paragraph(&import, 0);
    assert_eq!(node.attributes.get("spaceBefore"), Some(&json!(7.35)));
    let kept: Vec<String> = [&node.attributes, &node.meta]
        .into_iter()
        .flat_map(Attributes::iter)
        .map(|(name, value)| format!("{name}={value}"))
        .collect();
    let kept = kept.join(" ");
    for part in ["Epigraph", "spiral", "indent=3", "glow"] {
        assert!(kept.contains(part), "{part} in {kept}");
    }
}

#[test]
fn what_cannot_be_read_is_named_and_the_text_stays() {
    let title = "WHERE style = 'Title'";
    let cases: [(&str, String, LeftOut); 11] = [
        (
            "marks of a later version",
            format!("UPDATE blocks SET marks = x'01098080807001' {title}"),
            LeftOut::Formatting(1),
        ),
        (
            "marks that are too short",
            format!("UPDATE blocks SET marks = x'010100' {title}"),
            LeftOut::Formatting(1),
        ),
        (
            "attributes",
            format!("UPDATE blocks SET attrs = x'ff' {title}"),
            LeftOut::Attributes {
                number: 1,
                part: "attributes",
            },
        ),
        (
            "overrides",
            format!("UPDATE blocks SET overrides = '{{' {title}"),
            LeftOut::Attributes {
                number: 1,
                part: "formatting",
            },
        ),
        (
            "text",
            format!("UPDATE blocks SET text = CAST(x'41ff42' AS TEXT) {title}"),
            LeftOut::Characters(1),
        ),
        (
            "picture",
            "UPDATE assets SET bytes = x'00' WHERE rowid = 1".to_owned(),
            LeftOut::Picture(String::new()),
        ),
        (
            "detail",
            "INSERT INTO details SELECT doc_id, 'custom/', 'x' FROM documents".to_owned(),
            LeftOut::Detail("custom/".to_owned()),
        ),
        (
            "comment",
            "UPDATE annotations SET former_look = x'ff' WHERE text = 'Yes'".to_owned(),
            LeftOut::Annotations(1),
        ),
        (
            "marks of comments",
            "UPDATE annotated_elements SET annotations = x'ff' \
             WHERE block_id = (SELECT min(block_id) FROM annotated_elements)"
                .to_owned(),
            LeftOut::Annotations(1),
        ),
        (
            "a table of the wrong shape",
            "DROP TABLE details; CREATE TABLE details (doc_id, name, value); \
             INSERT INTO details SELECT doc_id, x'00', 5 FROM documents"
                .to_owned(),
            LeftOut::Table("details"),
        ),
        (
            "another document",
            "INSERT INTO documents VALUES (randomblob(16), NULL, 9999999999999)".to_owned(),
            LeftOut::OtherDocuments(1),
        ),
    ];
    for (name, statements, expected) in cases {
        let folder = Folder::new();
        let path = changed(&folder, 20, &statements);
        let import = read(&folder, &path);
        let import = import.unwrap_or_else(|error| panic!("{name}: {error}"));
        let found = match &*import.left_out {
            [LeftOut::Picture(id)] if !id.is_empty() => LeftOut::Picture(String::new()),
            [one] => one.clone(),
            several => panic!("{name}: {several:?}"),
        };
        assert_eq!(found, expected, "{name}");
        assert!(!found.to_string().is_empty());
        let text = plain_text(paragraph(&import, 0));
        let is_damaged = name == "text";
        let wanted = match is_damaged {
            true => "A\u{fffd}B",
            false => "Chapter one typed",
        };
        assert_eq!(text, wanted, "{name}");
        import_document(
            &path,
            &folder.file("new.scribe"),
            &folder.file("work"),
            None,
        )
        .unwrap();
    }
}

#[test]
fn elements_without_a_place_are_counted() {
    let folder = Folder::new();
    for (statements, count) in [
        (
            "UPDATE blocks SET parent_id = randomblob(16) WHERE style = 'Title'",
            1,
        ),
        (
            "UPDATE blocks SET parent_id = block_id WHERE style = 'Title'",
            1,
        ),
        (
            "UPDATE blocks SET doc_id = randomblob(16) WHERE style = 'Title'",
            1,
        ),
        (
            "UPDATE blocks SET parent_id = (SELECT block_id FROM blocks WHERE type = 'cell' LIMIT 1) \
             WHERE type = 'table'",
            30,
        ),
    ] {
        let path = changed(&folder, 20, statements);
        let import = read(&folder, &path).unwrap();
        let [LeftOut::WithoutPlace(found)] = import.left_out[..] else {
            panic!("{statements}: {:?}", import.left_out);
        };
        assert!(found >= 1 && (count > 1 || found == count), "{statements}");
        let whole =
            Connection::open(&path)
                .unwrap()
                .query_row("SELECT count(*) FROM blocks", [], |row| {
                    row.get::<_, i64>(0)
                });
        let notes = 1;
        let kept = import.document.node_count() as i64 - notes;
        assert_eq!(kept + found as i64, whole.unwrap(), "{statements}");
    }
}

#[test]
fn a_file_without_any_readable_paragraph_is_refused() {
    let folder = Folder::new();
    for statements in [
        "UPDATE blocks SET parent_id = block_id",
        "UPDATE blocks SET doc_id = x'00'",
        "UPDATE documents SET doc_id = x'00'",
        "UPDATE blocks SET type = x'00' WHERE style = 'Title'",
        "UPDATE blocks SET block_id = 5 WHERE style = 'Title'",
        "UPDATE documents SET created_ms = 'yesterday'",
        "DROP TABLE blocks",
        "DROP TABLE documents",
        "DROP TABLE blocks; CREATE VIEW blocks AS SELECT * FROM documents",
        "INSERT INTO blocks SELECT CAST(block_id AS TEXT), doc_id, parent_id, position, type, \
         style, overrides, attrs, meta, text, marks, atoms, crdt FROM blocks WHERE style = 'Title'",
    ] {
        let path = changed(&folder, 20, statements);
        match read(&folder, &path).map(|import| import.left_out) {
            Err(StoreError::Unreadable(_)) => {}
            other => panic!("{statements}: {other:?}"),
        }
    }
}

#[test]
fn an_unreadable_journal_is_named_and_the_file_before_it_comes_over() {
    let whole = std::fs::read(former("left_open20.journal")).unwrap();
    let mut flipped = whole.clone();
    flipped[4000] ^= 1;
    let mut foreign = whole.clone();
    foreign[..32].fill(7);
    let cut = whole[..whole.len() - 1000].to_vec();
    for (name, journal) in [("flipped", flipped), ("foreign", foreign), ("cut", cut)] {
        let folder = Folder::new();
        let path = placed(&folder, "left_open20");
        std::fs::write(beside(&path, "-wal"), journal).unwrap();
        let import = read(&folder, &path).unwrap();
        assert_eq!(import.left_out, [LeftOut::Journal], "{name}");
        assert_like_its_export(&import, "v20");
    }
}

#[test]
fn damaged_pages_give_an_error_or_name_what_is_missing() {
    for version in [1, 6, 20] {
        let folder = Folder::new();
        let path = placed(&folder, &format!("v{version}"));
        let whole = read(&folder, &path).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let mut refused = 0;
        for start in (0..bytes.len()).step_by(4096) {
            for damage in [0x00, 0xff] {
                let mut damaged = bytes.clone();
                damaged[start..start + 4096].fill(damage);
                std::fs::write(&path, damaged).unwrap();
                match read(&folder, &path) {
                    Ok(import) if import.left_out.is_empty() => {
                        let same = parts(&import.document) == parts(&whole.document);
                        assert!(same, "version {version} at {start}");
                    }
                    Ok(_) => {}
                    Err(StoreError::Unreadable(_) | StoreError::NotASanatFile) => refused += 1,
                    Err(other) => panic!("version {version} at {start}: {other}"),
                }
            }
        }
        assert!(refused > 4, "{refused}");
    }
}

#[test]
fn truncated_files_never_lose_text_silently() {
    let folder = Folder::new();
    let path = placed(&folder, "v20");
    let whole = read(&folder, &path).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    for length in (0..bytes.len()).step_by(1000) {
        std::fs::write(&path, &bytes[..length]).unwrap();
        match read(&folder, &path) {
            Ok(import) if import.left_out.is_empty() => {
                assert!(
                    parts(&import.document) == parts(&whole.document),
                    "{length}"
                );
            }
            Ok(_) | Err(StoreError::Unreadable(_) | StoreError::NotASanatFile) => {}
            Err(other) => panic!("cut at {length}: {other}"),
        }
    }
}

#[test]
fn flipped_bytes_never_make_the_import_panic() {
    let folder = Folder::new();
    let path = placed(&folder, "v20");
    let bytes = std::fs::read(&path).unwrap();
    for start in (0..bytes.len()).step_by(97) {
        let mut damaged = bytes.clone();
        damaged[start] ^= 1 << (start % 8);
        std::fs::write(&path, damaged).unwrap();
        if let Ok(import) = read(&folder, &path) {
            import.document.validate().unwrap();
        }
    }
}

#[test]
fn deeply_nested_and_long_chains_of_parents_end() {
    let folder = Folder::new();
    let path = changed(
        &folder,
        20,
        "WITH RECURSIVE depth(level) AS (SELECT 1 UNION ALL SELECT level + 1 FROM depth \
         WHERE level < 20000) \
         INSERT INTO blocks (block_id, doc_id, parent_id, position, type, text) \
         SELECT CAST(printf('%016d', level) AS BLOB), (SELECT doc_id FROM documents), \
         iif(level = 1, NULL, CAST(printf('%016d', level - 1) AS BLOB)), x'fe', 'callout', NULL \
         FROM depth",
    );
    let import = read(&folder, &path).unwrap();
    assert_eq!(import.left_out, [LeftOut::WithoutPlace(20_000)]);
}

#[test]
fn text_is_read_from_a_folder_with_an_unusual_name() {
    let folder = Folder::new();
    let inside = folder.file("Brouillons — 日本語 ✍");
    std::fs::create_dir(&inside).unwrap();
    let path = inside.join("old #1%20.scribe");
    std::fs::copy(former("v1.scribe"), &path).unwrap();
    let import = read_former_document(&path, &inside.join("work")).unwrap();
    assert_like_its_export(&import, "v1");
}

#[test]
fn values_of_unknown_attributes_keep_their_type() {
    let folder = Folder::new();
    let path = changed(
        &folder,
        20,
        "UPDATE blocks SET attrs = jsonb('[1, null]') WHERE style = 'Title'",
    );
    let import = read(&folder, &path).unwrap();
    let kept: Vec<&Value> = paragraph(&import, 0)
        .meta
        .iter()
        .map(|(_, value)| value)
        .collect();
    assert_eq!(kept, [&json!([1, null])]);
}

#[test]
fn a_change_that_a_crash_cut_off_is_rolled_back() {
    let folder = Folder::new();
    let path = placed(&folder, "v20");
    let connection = Connection::open(&path).unwrap();
    connection
        .execute_batch(
            "PRAGMA cache_size = 1; BEGIN; UPDATE blocks SET text = 'half', marks = NULL; \
             UPDATE log SET operations = zeroblob(500000)",
        )
        .unwrap();
    let copy = folder.file("copy.scribe");
    let journal = beside(&path, "-journal");
    assert!(journal.metadata().unwrap().len() > 0);
    std::fs::copy(&journal, beside(&copy, "-journal")).unwrap();
    std::fs::copy(&path, &copy).unwrap();
    assert!(std::fs::read(&copy).unwrap() != std::fs::read(former("v20.scribe")).unwrap());
    drop(connection);
    let import = read(&folder, &copy).unwrap();
    assert_eq!(import.left_out, []);
    assert_like_its_export(&import, "v20");
}

#[cfg(unix)]
#[test]
fn copies_that_a_crash_left_behind_are_removed_after_a_day() {
    let folder = Folder::new();
    let path = placed(&folder, "v1");
    let work = folder.file("work");
    let day = std::time::Duration::from_secs(90_000);
    for (name, is_old) in [("import-old", true), ("import-new", false), ("other", true)] {
        let left = work.join(name);
        std::fs::create_dir_all(&left).unwrap();
        if is_old {
            let time = std::time::SystemTime::now() - day;
            let left = std::fs::File::open(&left).unwrap();
            left.set_modified(time).unwrap();
        }
    }
    read_former_document(&path, &work).unwrap();
    assert!(!work.join("import-old").exists());
    assert!(work.join("import-new").exists());
    assert!(work.join("other").exists());
}
