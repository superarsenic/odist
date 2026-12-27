use crate::folder::Folder;
use crate::sample::{caret, commit, history_of, picture, plain, rich};
use crate::working_copy::{Cloud, first_text, text_in};
use odist_core::{History, edit};
use odist_store::{Closed, CopyAs, DocumentStore, DocumentWriter, Pace, StoreError};
use std::fs;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const LONG: Duration = Duration::from_secs(3600);
const PATIENCE: Duration = Duration::from_secs(20);

fn quiet_pace() -> Pace {
    Pace {
        publish_when_idle: LONG,
        publish_at_latest: LONG,
        publish_again: LONG,
        save_again: Duration::from_millis(20),
    }
}

fn writer(store: DocumentStore, pace: Pace) -> DocumentWriter {
    DocumentWriter::new(store, pace, || {}).unwrap()
}

fn type_into(writer: &DocumentWriter, history: &mut History, text: &str) {
    let caret = caret(history.document(), 0, 0);
    let typed = edit::insert_text(history.document(), caret, text);
    commit(history, typed);
    writer.save(history.document().clone(), history.take_log(), Vec::new());
}

fn wait_for(mut is_reached: impl FnMut() -> bool) {
    let start = Instant::now();
    while !is_reached() {
        assert!(start.elapsed() < PATIENCE, "it never happened");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn assert_closed(closed: Closed) {
    assert!(closed.unsaved.is_none() && closed.still_open.is_none());
    closed.outcome.unwrap();
}

#[test]
fn edits_go_on_while_the_writer_saves() {
    let folder = Folder::new();
    let path = folder.file("a.odist");
    let mut history = history_of(&rich());
    let store = DocumentStore::create(&path, history.document(), &[]).unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let counted = calls.clone();
    let writer = DocumentWriter::new(store, quiet_pace(), move || {
        counted.fetch_add(1, Ordering::Relaxed);
    });
    let writer = writer.unwrap();
    for _ in 0..200 {
        type_into(&writer, &mut history, "x");
    }
    assert!(writer.wait_until_saved(PATIENCE));
    assert_eq!(writer.status(), odist_store::SaveStatus::default());
    wait_for(|| calls.load(Ordering::Relaxed) > 0);
    assert_closed(writer.close());
    let store = DocumentStore::open(&path).unwrap();
    assert_eq!(store.document(), history.document());
    assert_eq!(store.log().unwrap().len(), 50);
}

#[test]
fn closing_saves_what_is_waiting_without_blocking() {
    let folder = Folder::new();
    let path = folder.file("a.odist");
    let mut history = history_of(&plain(&["one"]));
    let store = DocumentStore::create(&path, history.document(), &[]).unwrap();
    let writer = writer(store, quiet_pace());
    type_into(&writer, &mut history, "x");
    writer.start_closing();
    wait_for(|| writer.is_ready_to_close());
    assert_closed(writer.close());
    let store = DocumentStore::open(&path).unwrap();
    assert_eq!(store.document(), history.document());
}

#[test]
fn text_that_cannot_be_saved_is_reported_and_handed_back() {
    let folder = Folder::new();
    let path = folder.file("a.odist");
    let mut history = history_of(&rich());
    let store = DocumentStore::create(&path, history.document(), &[picture()]).unwrap();
    let writer = writer(store, quiet_pace());
    let lost = edit::insert_text(history.document(), caret(history.document(), 0, 0), "lost");
    commit(&mut history, lost);
    history.take_log();
    let start = Instant::now();
    writer.save(history.document().clone(), Vec::new(), Vec::new());
    wait_for(|| writer.status().save_problem.is_some());
    assert!(!writer.wait_until_saved(Duration::from_millis(60)));
    let status = writer.status();
    assert_eq!(status.save_problem, Some(StoreError::ChangeWithoutLog));
    assert!(status.unsaved_since.unwrap() >= start);
    assert_eq!(writer.unsaved().unwrap().document, *history.document());

    let (send, receive) = mpsc::channel();
    let copy = folder.file("rescued.odist");
    writer.request_copy(copy.clone(), CopyAs::SameChapter, move |copied| {
        send.send(copied).unwrap()
    });
    let missing = receive.recv_timeout(PATIENCE).unwrap().unwrap();
    assert!(missing.is_empty());
    let rescued = DocumentStore::open(&copy).unwrap();
    assert_eq!(rescued.document(), history.document());
    assert_eq!(rescued.asset(&picture().id()).unwrap(), Some(picture()));

    let closed = writer.close();
    assert_eq!(closed.outcome, Err(StoreError::ChangeWithoutLog));
    assert_eq!(closed.unsaved.unwrap().document, *history.document());
    let store = closed.still_open.unwrap();
    assert_eq!(DocumentStore::open(&path).err(), Some(StoreError::InUse));
    store.close().unwrap();
}

#[test]
fn pictures_are_read_by_the_writer() {
    let folder = Folder::new();
    let path = folder.file("a.odist");
    let store = DocumentStore::create(&path, &rich(), &[picture()]).unwrap();
    let writer = writer(store, quiet_pace());
    let (send, receive) = mpsc::channel();
    for id in [picture().id(), "none".to_owned()] {
        let send = send.clone();
        writer.request_asset(&id, move |found| send.send(found).unwrap());
    }
    assert_eq!(receive.recv_timeout(PATIENCE).unwrap(), Ok(Some(picture())));
    assert_eq!(receive.recv_timeout(PATIENCE).unwrap(), Ok(None));
    writer.start_closing();
    wait_for(|| writer.is_ready_to_close());
    writer.request_asset("late", move |found| send.send(found).unwrap());
    assert!(receive.recv_timeout(PATIENCE).unwrap().is_err());
}

#[test]
fn the_cloud_folder_is_updated_after_a_pause_and_on_request() {
    for is_requested in [false, true] {
        let cloud = Cloud::with(&plain(&["start"]));
        let store = cloud.open();
        let mut history = history_of(store.document());
        let idle = if is_requested {
            LONG
        } else {
            Duration::from_millis(50)
        };
        let pace = Pace {
            publish_when_idle: idle,
            ..quiet_pace()
        };
        let writer = writer(store, pace);
        type_into(&writer, &mut history, "sent ");
        assert!(writer.wait_until_saved(PATIENCE));
        if is_requested {
            assert!(writer.status().has_unpublished_changes);
            writer.publish_now();
        }
        let mut news = Vec::new();
        wait_for(|| {
            news.extend(writer.take_publications());
            !news.is_empty()
        });
        assert!(news[0].is_written && !writer.status().has_unpublished_changes);
        assert_eq!(text_in(&cloud.chapter()), "sent start");
        assert_closed(writer.close());
    }
}

#[test]
fn typing_without_a_pause_does_not_hold_back_the_cloud_folder_for_ever() {
    let cloud = Cloud::with(&plain(&["start"]));
    let store = cloud.open();
    let mut history = history_of(store.document());
    let pace = Pace {
        publish_when_idle: LONG,
        publish_at_latest: Duration::from_millis(100),
        ..quiet_pace()
    };
    let writer = writer(store, pace);
    wait_for(|| {
        type_into(&writer, &mut history, "x");
        !writer.take_publications().is_empty()
    });
    assert_closed(writer.close());
}

#[test]
fn the_writer_tries_again_until_the_cloud_folder_is_back() {
    let cloud = Cloud::with(&plain(&["start"]));
    let away = cloud.folder.file("away");
    let store = cloud.open();
    let mut history = history_of(store.document());
    let pace = Pace {
        publish_when_idle: Duration::ZERO,
        publish_again: Duration::from_millis(30),
        ..quiet_pace()
    };
    fs::rename(cloud.shared(), &away).unwrap();
    let writer = writer(store, pace);
    type_into(&writer, &mut history, "offline ");
    wait_for(|| writer.status().publish_problem.is_some());
    let status = writer.status();
    assert!(status.has_unpublished_changes && status.unsaved_since.is_none());
    fs::rename(&away, cloud.shared()).unwrap();
    wait_for(|| !writer.status().has_unpublished_changes);
    assert_eq!(writer.status().publish_problem, None);
    assert_eq!(text_in(&cloud.chapter()), "offline start");
    assert_closed(writer.close());
    let store = cloud.open();
    assert_eq!(first_text(store.document()), "offline start");
}
