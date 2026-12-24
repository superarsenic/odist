use crate::faults::{Folder, large_text, start, type_text};
use crate::files::interruption::close_gate;
use crate::sidecars::journal_of;
use crate::{DocumentStore, DocumentWriter, Pace, StoreError, resolved_path};
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use tracing::span::{self, Attributes, Record};
use tracing::{Event, Level, Metadata, Subscriber};

const COMMITS_OF_A_FIRST_SAVE: usize = 2;
const PATIENCE: Duration = Duration::from_secs(20);

fn impatient() -> Pace {
    Pace {
        save_again: Duration::from_millis(20),
        ..Pace::default()
    }
}

fn wait_for(is_reached: impl Fn() -> bool) {
    let start = Instant::now();
    while !is_reached() {
        assert!(start.elapsed() < PATIENCE, "it never happened");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_failed_save_is_repeated_without_another_keystroke() {
    let folder = Folder::new();
    let path = folder.file("a.scribe");
    let (mut store, mut history) = start(&path);
    let is_broken = Arc::new(AtomicBool::new(true));
    let broken = is_broken.clone();
    let fail = move || broken.load(Ordering::Relaxed);
    let connection = store.connection_mut();
    connection.progress_handler(1, Some(fail)).unwrap();
    let writer = DocumentWriter::new(store, impatient(), || {}).unwrap();
    let start = Instant::now();
    for text in ["one", " two"] {
        let entries = type_text(&mut history, text);
        writer.save(history.document().clone(), entries, Vec::new());
        wait_for(|| writer.status().save_problem.is_some());
    }
    let since = writer.status().unsaved_since.unwrap();
    std::thread::sleep(Duration::from_millis(60));
    assert_eq!(writer.status().unsaved_since, Some(since));
    assert!(since >= start);
    is_broken.store(false, Ordering::Relaxed);
    assert!(writer.wait_until_saved(PATIENCE));
    assert_eq!(writer.status().save_problem, None);
    assert_eq!(writer.unsaved(), None);
    assert!(writer.close().outcome.is_ok());
    let store = DocumentStore::open(&path).unwrap();
    assert_eq!(store.document(), history.document());
    assert_eq!(store.log().unwrap().len(), 2);
}

#[test]
fn a_failed_merge_is_repeated_without_another_keystroke() {
    for types_meanwhile in [false, true] {
        let folder = Folder::new();
        let path = folder.file("a.scribe");
        let (mut store, mut history) = start(&path);
        let is_broken = Arc::new(AtomicBool::new(true));
        let broken = is_broken.clone();
        let commits = AtomicUsize::new(0);
        let refuse_after_the_save = move || {
            commits.fetch_add(1, Ordering::Relaxed) >= COMMITS_OF_A_FIRST_SAVE
                && broken.load(Ordering::Relaxed)
        };
        let connection = store.connection_mut();
        connection.commit_hook(Some(refuse_after_the_save)).unwrap();
        let writer = DocumentWriter::new(store, impatient(), || {}).unwrap();
        let entries = (0..12)
            .flat_map(|number| type_text(&mut history, &large_text(number)))
            .collect();
        writer.save(history.document().clone(), entries, Vec::new());
        wait_for(|| writer.status().merge_problem.is_some());
        assert_eq!(writer.status().unsaved_since, None);
        if types_meanwhile {
            let entries = type_text(&mut history, "more");
            writer.save(history.document().clone(), entries, Vec::new());
            wait_for(|| writer.status().save_problem.is_some());
            assert!(writer.status().unsaved_since.is_some());
        }
        is_broken.store(false, Ordering::Relaxed);
        wait_for(|| writer.status().merge_problem.is_none());
        assert!(writer.wait_until_saved(PATIENCE));
        assert!(journal_of(&path).metadata().unwrap().len() < 200_000);
        assert!(writer.close().outcome.is_ok());
        let store = DocumentStore::open(&path).unwrap();
        assert_eq!(store.document(), history.document());
    }
}

#[test]
fn closing_gives_up_after_some_attempts_and_keeps_the_text() {
    let folder = Folder::new();
    let path = folder.file("a.scribe");
    let (mut store, mut history) = start(&path);
    let connection = store.connection_mut();
    connection.progress_handler(1, Some(|| true)).unwrap();
    let writer = DocumentWriter::new(store, Pace::default(), || {}).unwrap();
    let entries = type_text(&mut history, "kept");
    writer.save(history.document().clone(), entries, Vec::new());
    let closed = writer.close();
    assert!(matches!(closed.outcome, Err(error) if error != StoreError::Missing));
    let unsaved = closed.unsaved.unwrap();
    let mut store = closed.still_open.unwrap();
    let connection = store.connection_mut();
    connection
        .progress_handler(1, None::<fn() -> bool>)
        .unwrap();
    store
        .save(&unsaved.document, &unsaved.entries, &unsaved.assets)
        .unwrap();
    assert_eq!(store.document(), history.document());
}

#[test]
fn saving_goes_on_while_the_cloud_folder_does_not_answer() {
    let folder = Folder::new();
    let cloud = folder.file("cloud");
    fs::create_dir(&cloud).unwrap();
    let cloud = resolved_path(&cloud).unwrap();
    let path = cloud.join("a.scribe");
    let (store, mut history) = start(&path);
    store.close().unwrap();
    let store = DocumentStore::open_through_copy(&path, &folder.file("work")).unwrap();
    let writer = DocumentWriter::new(store, impatient(), || {}).unwrap();
    close_gate(Some(&cloud));
    let mut type_and_wait = |text| {
        let entries = type_text(&mut history, text);
        writer.save(history.document().clone(), entries, Vec::new());
        assert!(writer.wait_until_saved(PATIENCE));
    };
    type_and_wait("one");
    writer.publish_now();
    type_and_wait(" two");
    type_and_wait(" three");
    assert!(writer.take_publications().is_empty());
    close_gate(None);
    wait_for(|| writer.status().publish_problem.is_none() && has_text(&path, 1));
    writer.start_closing();
    wait_for(|| writer.is_ready_to_close());
    let closed = writer.close();
    assert!(closed.outcome.unwrap().conflict_copy.is_none());
    let store = DocumentStore::open(&path).unwrap();
    assert_eq!(store.document(), history.document());
    assert_eq!(fs::read_dir(&cloud).unwrap().count(), 1);
}

fn has_text(path: &Path, entries: usize) -> bool {
    let opened = DocumentStore::open(path);
    opened.is_ok_and(|store| store.log().unwrap().len() >= entries)
}

struct Errors(Arc<AtomicUsize>);

impl Subscriber for Errors {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        *metadata.level() == Level::ERROR
    }

    fn new_span(&self, _: &Attributes<'_>) -> span::Id {
        span::Id::from_u64(1)
    }

    fn record(&self, _: &span::Id, _: &Record<'_>) {}

    fn record_follows_from(&self, _: &span::Id, _: &span::Id) {}

    fn event(&self, _: &Event<'_>) {
        self.0.fetch_add(1, Ordering::Relaxed);
    }

    fn enter(&self, _: &span::Id) {}

    fn exit(&self, _: &span::Id) {}
}

#[test]
fn dropping_a_writer_with_unsaved_text_leaves_an_error_in_the_log() {
    for is_broken in [false, true] {
        let folder = Folder::new();
        let (mut store, mut history) = start(&folder.file("a.scribe"));
        let connection = store.connection_mut();
        connection
            .progress_handler(1, Some(move || is_broken))
            .unwrap();
        let writer = DocumentWriter::new(store, impatient(), || {}).unwrap();
        let entries = type_text(&mut history, "text");
        writer.save(history.document().clone(), entries, Vec::new());
        let errors = Arc::new(AtomicUsize::new(0));
        tracing::subscriber::with_default(Errors(errors.clone()), || drop(writer));
        assert_eq!(errors.load(Ordering::Relaxed), usize::from(is_broken));
    }
}
