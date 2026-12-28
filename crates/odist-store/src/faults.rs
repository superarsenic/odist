use crate::database::Database;
use crate::files::interruption::{Effect, plan, was_reached};
use crate::sidecars::journal_of;
use crate::{DocumentStore, StoreError};
use odist_core::edit;
use odist_core::{Document, History, Id, LogEntry, Selection, Text};
use rusqlite::hooks::Action;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{PoisonError, RwLock, RwLockReadGuard};
use std::time::Duration;

static STARTS: RwLock<()> = RwLock::new(());

const CHILD_FILE: &str = "ODIST_FAULT_FILE";
pub(crate) const CHILD_STEP: &str = "ODIST_FAULT_STEP";
pub(crate) const ENDED_ON_PURPOSE: i32 = 77;
const PAGE: usize = 4096;
const WAL_HEADER: usize = 32;
const WAL_FRAME: usize = PAGE + 24;

pub(crate) struct Folder(pub(crate) PathBuf);

impl Folder {
    pub(crate) fn new() -> Self {
        let folder = std::env::temp_dir().join(format!("odist-faults-{}", Id::generate()));
        fs::create_dir(&folder).unwrap();
        Self(folder)
    }

    pub(crate) fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).ok();
    }
}

pub(crate) fn start(path: &Path) -> (DocumentStore, History) {
    let document = Document::with_one_paragraph(Id::generate());
    let store = DocumentStore::create(path, &document, &[]).unwrap();
    (store, History::new(document, Id::generate(), Id::NIL))
}

pub(crate) fn type_text(history: &mut History, text: &str) -> Vec<LogEntry> {
    let document = history.document();
    let last = document.blocks().last().unwrap();
    let caret = Selection::at(odist_core::Position::new(last.id, last.text_length()));
    let typed = edit::insert_text(document, caret, text);
    history.commit(typed).unwrap();
    history.break_undo_group();
    history.take_log()
}

pub(crate) fn large_text(number: usize) -> String {
    let line = format!("{number} {}\n", "word ".repeat(60));
    line.repeat(40)
}

pub(crate) fn replayed(document: &Document, log: &[LogEntry]) -> Document {
    let mut history = History::new(document.clone(), Id::generate(), Id::NIL);
    for entry in log {
        history.commit((*entry.transaction).clone()).unwrap();
    }
    history.document().clone()
}

fn assert_holds(path: &Path, original: &Document, states: &[&Document]) -> usize {
    let store = DocumentStore::open(path).unwrap();
    let found = states.iter().position(|state| *state == store.document());
    assert_eq!(&replayed(original, &store.log().unwrap()), store.document());
    store.close().unwrap();
    assert!(!journal_of(path).exists());
    found.expect("the file holds a mixture of two states")
}

#[test]
fn a_save_that_fails_at_any_step_leaves_the_old_state() {
    let folder = Folder::new();
    let path = folder.file("a.odist");
    let (mut store, mut history) = start(&path);
    let original = history.document().clone();
    let first = type_text(&mut history, "first\nsecond");
    store.save(history.document(), &first, &[]).unwrap();
    let old = history.document().clone();
    let entries = type_text(&mut history, "a\nb\nc");
    let mut failures = 0;
    for step in 1.. {
        let mut passed = 0;
        let fail_at_step = move || {
            passed += 1;
            passed == step
        };
        let connection = store.connection_mut();
        connection.progress_handler(1, Some(fail_at_step)).unwrap();
        let saved = store.save(history.document(), &entries, &[]);
        let connection = store.connection_mut();
        connection
            .progress_handler(1, None::<fn() -> bool>)
            .unwrap();
        if saved.is_ok() {
            break;
        }
        failures += 1;
        assert_eq!(store.document(), &old);
        assert_eq!(
            crate::loading::load(connection_of(&mut store))
                .unwrap()
                .document,
            old
        );
        assert_eq!(store.log().unwrap().len(), 1);
    }
    println!("{failures} steps failed in turn");
    assert!(failures > 100);
    store.close().unwrap();
    assert_eq!(
        assert_holds(&path, &original, &[&old, history.document()]),
        1
    );
}

pub(crate) fn connection_of(store: &mut DocumentStore) -> &rusqlite::Connection {
    store.connection_mut()
}

#[test]
fn a_full_disk_leaves_the_old_state_and_the_next_save_works() {
    let folder = Folder::new();
    let path = folder.file("a.odist");
    let (mut store, mut history) = start(&path);
    let original = history.document().clone();
    let entries = type_text(&mut history, &large_text(1));
    let mut failures = 0;
    for extra in 0.. {
        let connection = store.connection_mut();
        let pages: u32 = connection
            .query_row("PRAGMA page_count", [], |row| row.get(0))
            .unwrap();
        let limit = |pages: u32| format!("PRAGMA max_page_count = {pages}");
        let set = connection.query_row(&limit(pages + extra), [], |_| Ok(()));
        set.unwrap();
        match store.save(history.document(), &entries, &[]) {
            Ok(()) => break,
            Err(error) => assert_eq!(error, StoreError::DiskFull),
        }
        failures += 1;
        assert_eq!(store.document(), &original);
        assert_eq!(
            crate::loading::load(connection_of(&mut store))
                .unwrap()
                .document,
            original
        );
    }
    assert!(failures > 5);
    drop(store);
    assert_eq!(
        assert_holds(&path, &original, &[&original, history.document()]),
        1
    );
}

#[test]
fn a_journal_cut_off_anywhere_gives_a_state_that_was_saved() {
    let folder = Folder::new();
    let path = folder.file("a.odist");
    let (mut store, mut history) = start(&path);
    let original = history.document().clone();
    let mut states = vec![original.clone()];
    for number in 0..4 {
        let entries = type_text(&mut history, &format!("{number}\n{number}"));
        store.save(history.document(), &entries, &[]).unwrap();
        states.push(history.document().clone());
    }
    let states: Vec<&Document> = states.iter().collect();
    let file = fs::read(&path).unwrap();
    let journal = fs::read(journal_of(&path)).unwrap();
    let copy = folder.file("copy.odist");
    let mut reached = vec![false; states.len()];
    let starts = (WAL_HEADER..=journal.len()).step_by(WAL_FRAME);
    let cuts = starts.flat_map(|start| [0, 1, 24, PAGE / 2, WAL_FRAME - 1].map(|at| start + at));
    let cuts = [0, 1, WAL_HEADER - 1].into_iter().chain(cuts);
    for cut in cuts.filter(|cut| *cut <= journal.len()) {
        fs::write(&copy, &file).unwrap();
        fs::write(journal_of(&copy), &journal[..cut]).unwrap();
        reached[assert_holds(&copy, &original, &states)] = true;
    }
    assert_eq!(reached, vec![true; states.len()]);
}

#[test]
fn a_file_updated_only_in_part_is_completed_from_its_journal() {
    let folder = Folder::new();
    let path = folder.file("a.odist");
    let (mut store, mut history) = start(&path);
    let original = history.document().clone();
    let entries = type_text(&mut history, &large_text(1));
    store.save(history.document(), &entries, &[]).unwrap();
    let before = fs::read(&path).unwrap();
    let journal = fs::read(journal_of(&path)).unwrap();
    let merge = "PRAGMA wal_checkpoint(PASSIVE)";
    let merged = store.connection_mut().query_row(merge, [], |_| Ok(()));
    merged.unwrap();
    let after = fs::read(&path).unwrap();
    assert_ne!(before, after);
    let copy = folder.file("copy.odist");
    for cut in (0..=after.len()).step_by(PAGE / 2) {
        let rest = before.get(cut..).unwrap_or_default();
        fs::write(&copy, [&after[..cut], rest].concat()).unwrap();
        fs::write(journal_of(&copy), &journal).unwrap();
        assert_eq!(assert_holds(&copy, &original, &[history.document()]), 0);
    }
}

pub(crate) fn end_process() -> ! {
    std::process::exit(ENDED_ON_PURPOSE)
}

fn end_at(step: usize) -> impl Fn() + Clone + Send + 'static {
    static PASSED: AtomicUsize = AtomicUsize::new(0);
    move || {
        if PASSED.fetch_add(1, Ordering::Relaxed) + 1 == step {
            end_process();
        }
    }
}

pub(crate) fn child_file() -> Option<PathBuf> {
    std::env::var_os(CHILD_FILE).map(PathBuf::from)
}

pub(crate) fn no_process_starts() -> RwLockReadGuard<'static, ()> {
    STARTS.read().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn child(test: &str, path: &Path, step: usize) -> Child {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", test, "--nocapture", "--test-threads=1"])
        .env(CHILD_FILE, path)
        .env(CHILD_STEP, step.to_string())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let _alone = STARTS.write().unwrap_or_else(PoisonError::into_inner);
    command.spawn().unwrap()
}

fn save_and_end_at(path: &Path, step: usize) {
    let mut store = DocumentStore::open(path).unwrap();
    let mut history = History::new(store.document().clone(), Id::generate(), Id::NIL);
    let entries = type_text(&mut history, "a\nb\nc");
    let end = end_at(step);
    let connection = store.connection_mut();
    let on_update = end.clone();
    let update = move |_: Action, _: &str, _: &str, _: i64| on_update();
    connection.update_hook(Some(update)).unwrap();
    let on_commit = end.clone();
    let commit = move || {
        on_commit();
        false
    };
    connection.commit_hook(Some(commit)).unwrap();
    let on_step = end.clone();
    let progress = move || {
        on_step();
        false
    };
    connection.progress_handler(20, Some(progress)).unwrap();
    store.save(history.document(), &entries, &[]).unwrap();
    end();
    store.close().unwrap();
}

#[test]
fn a_program_that_ends_in_the_middle_of_a_save_leaves_a_whole_state() {
    if let Some(path) = child_file() {
        let step = std::env::var(CHILD_STEP).unwrap().parse().unwrap();
        return save_and_end_at(&path, step);
    }
    let test = "faults::a_program_that_ends_in_the_middle_of_a_save_leaves_a_whole_state";
    let folder = Folder::new();
    let path = folder.file("a.odist");
    let mut held = [0, 0];
    for step in 1.. {
        fs::remove_file(&path).ok();
        let (store, history) = start(&path);
        store.close().unwrap();
        let ended = child(test, &path, step).wait().unwrap();
        let store = DocumentStore::open(&path).unwrap();
        let log = store.log().unwrap();
        assert_eq!(&replayed(history.document(), &log), store.document());
        assert_eq!(store.document() == history.document(), log.is_empty());
        held[log.len()] += 1;
        if ended.success() {
            break;
        }
        assert_eq!(ended.code(), Some(ENDED_ON_PURPOSE));
    }
    println!(
        "{} times the old state, {} times the new one",
        held[0], held[1]
    );
    assert!(held[0] > 10 && held[1] > 1);
}

fn save_for_ever(path: &Path) {
    let mut store = DocumentStore::open(path).unwrap();
    let mut history = History::new(store.document().clone(), Id::generate(), Id::NIL);
    let mut number = 0;
    loop {
        number += 1;
        let entries = type_text(&mut history, &large_text(number));
        store.save(history.document(), &entries, &[]).unwrap();
        println!("\nsaved {number}");
    }
}

#[test]
fn a_program_killed_at_any_time_loses_nothing_it_had_saved() {
    if let Some(path) = child_file() {
        return save_for_ever(&path);
    }
    let test = "faults::a_program_killed_at_any_time_loses_nothing_it_had_saved";
    let folder = Folder::new();
    for round in 0..12 {
        let path = folder.file(&format!("{round}.odist"));
        let (store, history) = start(&path);
        store.close().unwrap();
        let mut running = child(test, &path, 0);
        let mut lines = BufReader::new(running.stdout.take().unwrap()).lines();
        let number = |line: String| line.strip_prefix("saved ")?.parse::<usize>().ok();
        let mut saves = lines.by_ref().map_while(Result::ok).filter_map(number);
        let mut last = saves.nth(round).unwrap();
        assert_eq!(DocumentStore::open(&path).err(), Some(StoreError::InUse));
        std::thread::sleep(Duration::from_millis(7 * round as u64));
        running.kill().unwrap();
        running.wait().unwrap();
        last = saves.last().unwrap_or(last);
        let store = DocumentStore::open(&path).unwrap();
        assert!(store.was_left_open());
        let log = store.log().unwrap();
        assert!([last, last + 1].contains(&log.len()));
        assert_eq!(&replayed(history.document(), &log), store.document());
        store.close().unwrap();
        assert!(!journal_of(&path).exists());
    }
}

#[test]
fn a_program_that_ends_while_it_creates_a_file_leaves_no_half_document() {
    if let Some(path) = child_file() {
        let created = Database::create(&path, |transaction| {
            let filler = "x".repeat(10_000_000);
            let query = "INSERT INTO settings (scope, key, value) VALUES (x'', 'a', ?)";
            transaction.execute(query, [filler])?;
            end_process()
        });
        return created.map(|_| ()).unwrap();
    }
    let test = "faults::a_program_that_ends_while_it_creates_a_file_leaves_no_half_document";
    let folder = Folder::new();
    let path = folder.file("a.odist");
    let ended = child(test, &path, 0).wait().unwrap();
    assert_eq!(ended.code(), Some(ENDED_ON_PURPOSE));
    assert_eq!(path.metadata().unwrap().len(), 0);
    let opened = DocumentStore::open(&path).err();
    assert_eq!(opened, Some(StoreError::NotAnOdistFile));
    let (store, history) = start(&path);
    assert_eq!(store.document(), history.document());
}

#[test]
fn every_file_opens_only_with_a_journal_that_belongs_to_it() {
    let folder = Folder::new();
    let path = folder.file("a.odist");
    let (mut store, mut history) = start(&path);
    let document = history.document().clone();
    let twin_path = folder.file("twin.odist");
    let mut twin = DocumentStore::create(&twin_path, &document, &[]).unwrap();
    let mut seen = Vec::new();
    let mut merges = 0;
    for number in 0..14 {
        let entries = type_text(&mut history, &large_text(number));
        for (store, path) in [(&mut store, &path), (&mut twin, &twin_path)] {
            store.save(history.document(), &entries, &[]).unwrap();
            let journal = fs::read(journal_of(path)).unwrap();
            merges += usize::from(journal.is_empty());
            let file = fs::read(path).unwrap();
            seen.push((file, journal, history.document().clone()));
        }
    }
    assert!((4..20).contains(&merges), "{merges} merges");
    let copy = folder.file("copy.odist");
    let (mut refused, mut opened) = (0, 0);
    for (index, (file, _, state)) in seen.iter().enumerate() {
        for (other, (_, journal, newest)) in seen.iter().enumerate() {
            fs::write(&copy, file).unwrap();
            fs::write(journal_of(&copy), journal).unwrap();
            let expected = if journal.is_empty() {
                None
            } else {
                Some(newest)
            };
            match DocumentStore::open(&copy) {
                Ok(store) => {
                    opened += 1;
                    if let Some(newest) = expected {
                        assert_eq!(index % 2, other % 2);
                        assert_eq!(store.document(), newest);
                    }
                    assert_eq!(
                        replayed(&document, &store.log().unwrap()),
                        *store.document()
                    );
                }
                Err(error) => {
                    refused += 1;
                    assert_eq!(error, StoreError::ForeignJournal);
                    assert!(fs::read(&copy).unwrap() == *file);
                    assert!(fs::read(journal_of(&copy)).unwrap() == *journal);
                    assert_ne!(index, other);
                }
            }
            assert!(index != other || expected.is_none() || state == newest);
        }
    }
    println!("{refused} pairs refused, {opened} opened");
    assert!(refused > opened && opened >= seen.len());
}

#[test]
fn a_merge_that_fails_at_any_step_loses_nothing() {
    let folder = Folder::new();
    let path = folder.file("a.odist");
    let copy = folder.file("copy.odist");
    let (mut store, mut history) = start(&path);
    let original = history.document().clone();
    let entries = type_text(&mut history, "first\nsecond");
    store.save(history.document(), &entries, &[]).unwrap();
    let mut failures = 0;
    for step in 1.. {
        let mut passed = 0;
        let fail_at_step = move || {
            passed += 1;
            passed == step
        };
        let connection = store.connection_mut();
        connection.progress_handler(1, Some(fail_at_step)).unwrap();
        let settled = store.settle();
        let connection = store.connection_mut();
        connection
            .progress_handler(1, None::<fn() -> bool>)
            .unwrap();
        fs::copy(&path, &copy).unwrap();
        fs::copy(journal_of(&path), journal_of(&copy)).unwrap();
        assert_holds(&copy, &original, &[history.document()]);
        if settled.is_ok() {
            break;
        }
        failures += 1;
        let entries = type_text(&mut history, "x");
        store.save(history.document(), &entries, &[]).unwrap();
    }
    println!("{failures} steps of a merge failed in turn");
    assert!(failures > 5);
    store.close().unwrap();
    let store = DocumentStore::open(&path).unwrap();
    assert_eq!(store.document(), history.document());
    let kept = store.log().unwrap().len();
    assert_eq!(kept, (failures + 1).min(crate::log::KEPT_STEPS as usize));
}

fn left_behind(folder: &Folder, path: &Path) -> Vec<u8> {
    let (mut store, mut history) = start(path);
    let entries = type_text(&mut history, "old\nold");
    store.save(history.document(), &entries, &[]).unwrap();
    let journal = fs::read(journal_of(path)).unwrap();
    store.close().unwrap();
    fs::remove_file(path).unwrap();
    fs::write(journal_of(path), &journal).unwrap();
    assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 1);
    journal
}

fn assert_never_paired(folder: &Folder, path: &Path, journal: &[u8], new: &Document) -> bool {
    let files = fs::read_dir(&folder.0).unwrap();
    let files: Vec<Vec<u8>> = files
        .map(|entry| fs::read(entry.unwrap().path()).unwrap())
        .collect();
    assert!(files.iter().any(|bytes| bytes == journal));
    match DocumentStore::open(path) {
        Ok(store) => {
            assert_eq!(store.document(), new);
            true
        }
        Err(error) => {
            let expected = [StoreError::Missing, StoreError::NotAnOdistFile];
            assert!(expected.contains(&error), "{error:?}");
            false
        }
    }
}

#[test]
fn creating_beside_an_old_journal_can_fail_anywhere_without_harm() {
    let new = Document::with_one_paragraph(Id::generate());
    let mut steps = 0;
    loop {
        let folder = Folder::new();
        let path = folder.file("a.odist");
        let journal = left_behind(&folder, &path);
        plan(steps, Effect::Failure);
        let created = DocumentStore::create(&path, &new, &[]);
        let is_done = !was_reached();
        assert_eq!(created.is_ok(), is_done);
        drop(created);
        assert_eq!(assert_never_paired(&folder, &path, &journal, &new), is_done);
        if is_done {
            break;
        }
        steps += 1;
    }
    println!("creating failed at {steps} steps");
    assert!(steps >= 4);
}

#[test]
fn a_program_that_ends_while_creating_beside_an_old_journal_does_no_harm() {
    if let Some(path) = child_file() {
        let step = std::env::var(CHILD_STEP).unwrap().parse().unwrap();
        plan(step, Effect::ProcessEnd(ENDED_ON_PURPOSE));
        let id = Id::from_bytes([7; 16]);
        let node = odist_core::Node {
            id,
            ..odist_core::Node::paragraph(Text::plain("new"))
        };
        let new = Document::from_nodes(id, vec![id], vec![node]).unwrap();
        DocumentStore::create(&path, &new, &[]).unwrap();
        return;
    }
    let test = "faults::a_program_that_ends_while_creating_beside_an_old_journal_does_no_harm";
    let id = Id::from_bytes([7; 16]);
    let node = odist_core::Node {
        id,
        ..odist_core::Node::paragraph(Text::plain("new"))
    };
    let new = Document::from_nodes(id, vec![id], vec![node]).unwrap();
    for step in 0.. {
        let folder = Folder::new();
        let path = folder.file("a.odist");
        let journal = left_behind(&folder, &path);
        let ended = child(test, &path, step).wait().unwrap();
        let is_there = assert_never_paired(&folder, &path, &journal, &new);
        if ended.success() {
            assert!(is_there && step >= 4);
            break;
        }
        assert_eq!(ended.code(), Some(ENDED_ON_PURPOSE));
    }
}

#[test]
fn a_file_that_could_not_be_created_is_gone() {
    let folder = Folder::new();
    let path = folder.file("a.odist");
    let created = Database::create(&path, |_| Err(StoreError::DiskFull));
    assert_eq!(created.err(), Some(StoreError::DiskFull));
    assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 0);
    let text = Text::plain("kept");
    let node = odist_core::Node::paragraph(text);
    let document = Document::from_nodes(Id::generate(), vec![node.id], vec![node]).unwrap();
    let store = DocumentStore::create(&path, &document, &[]).unwrap();
    assert_eq!(store.document(), &document);
}
