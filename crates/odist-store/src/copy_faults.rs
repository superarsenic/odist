use crate::faults::{
    CHILD_STEP, ENDED_ON_PURPOSE, Folder, child, child_file, no_process_starts, replayed, start,
    type_text,
};
use crate::files::interruption::{Effect, plan, was_reached};
use crate::{
    DocumentStore, ProjectFile, Publication, SettingChanges, Settings, SettingsKind, StoreError,
    recover_working_copies,
};
use odist_core::{Document, History, Id};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

struct Places {
    folder: Folder,
    cloud: PathBuf,
    work: PathBuf,
    path: PathBuf,
}

fn places_in(folder: Folder) -> Places {
    let cloud = folder.file("cloud");
    Places {
        path: cloud.join("a.odist"),
        work: folder.file("work"),
        cloud,
        folder,
    }
}

fn places() -> Places {
    let places = places_in(Folder::new());
    fs::create_dir(&places.cloud).unwrap();
    places
}

fn history_of(document: &Document) -> History {
    History::new(document.clone(), Id::generate(), Id::NIL)
}

fn saved_text(path: &Path) -> String {
    let folder = Folder::new();
    let copy = folder.file("copy.odist");
    fs::copy(path, &copy).unwrap();
    let store = DocumentStore::open(&copy).unwrap();
    let start = Document::with_one_paragraph(store.document().id());
    assert_eq!(
        store.log().unwrap().is_empty(),
        store.document().block_count() == 1
    );
    assert!(start.block_count() == 1);
    let blocks = store.document().blocks();
    blocks
        .map(|block| block.text().unwrap().as_str().to_owned() + "\n")
        .collect()
}

fn texts_in(cloud: &Path) -> Vec<String> {
    let entries = fs::read_dir(cloud)
        .unwrap()
        .map(|entry| entry.unwrap().path());
    let documents = entries.filter(|path| path.extension().is_some_and(|kind| kind == "odist"));
    let mut texts: Vec<String> = documents.map(|path| saved_text(&path)).collect();
    texts.sort();
    texts
}

fn change_elsewhere(places: &Places) {
    let other = places.folder.file("other.odist");
    fs::copy(&places.path, &other).unwrap();
    let mut store = DocumentStore::open(&other).unwrap();
    let mut history = history_of(store.document());
    let entries = type_text(&mut history, "\nthere");
    store.save(history.document(), &entries, &[]).unwrap();
    store.close().unwrap();
    fs::copy(&other, &places.path).unwrap();
}

fn edit_through_copy(places: &Places, has_rival: bool) -> Result<Publication, StoreError> {
    let mut store = DocumentStore::open_through_copy(&places.path, &places.work)?;
    let mut history = history_of(store.document());
    let entries = type_text(&mut history, "\nhere");
    store.save(history.document(), &entries, &[])?;
    if has_rival {
        change_elsewhere(places);
    }
    fs::write(places.folder.file("saved"), "").unwrap();
    store.close()
}

fn check_after_interruption(places: &Places, has_rival: bool) -> Option<PathBuf> {
    let is_saved = places.folder.file("saved").exists();
    let present = texts_in(&places.cloud);
    assert!(present.len() <= 2);
    let recovered = recover_working_copies(&places.work).unwrap();
    let mut recovered = recovered.into_iter().map(|file| file.outcome.unwrap());
    let reported = recovered.next_back().and_then(|file| file.conflict_copy);
    let mut expected = vec![if is_saved { "\nhere\n" } else { "\n" }];
    if has_rival && is_saved {
        expected.push("\nthere\n");
    }
    let found = texts_in(&places.cloud);
    if !is_saved && found == ["\nhere\n"] {
        return reported;
    }
    assert_eq!(found, expected);
    assert!(recover_working_copies(&places.work).unwrap().is_empty());
    reported
}

#[test]
fn an_update_of_a_cloud_folder_that_fails_at_any_step_loses_nothing() {
    for has_rival in [false, true] {
        let mut failures = 0;
        for step in 0.. {
            let _calm = no_process_starts();
            let places = places();
            start(&places.path).0.close().unwrap();
            plan(step, Effect::Failure);
            let edited = edit_through_copy(&places, has_rival);
            if !was_reached() {
                edited.unwrap();
                check_after_interruption(&places, has_rival);
                break;
            }
            failures += 1;
            let recovered = check_after_interruption(&places, has_rival);
            let edited = edited.ok().and_then(|published| published.conflict_copy);
            let is_reported = edited.or(recovered).is_some();
            assert_eq!(is_reported, texts_in(&places.cloud).len() == 2);
        }
        println!("{failures} steps of an update failed in turn");
        assert!(failures > 15);
    }
}

#[test]
fn a_program_that_ends_while_it_updates_a_cloud_folder_loses_nothing() {
    if let Some(folder) = child_file() {
        let step: usize = std::env::var(CHILD_STEP).unwrap().parse().unwrap();
        let places = std::mem::ManuallyDrop::new(places_in(Folder(folder)));
        plan(step / 2, Effect::ProcessEnd(ENDED_ON_PURPOSE));
        edit_through_copy(&places, step % 2 == 1).unwrap();
        return;
    }
    let test = "copy_faults::a_program_that_ends_while_it_updates_a_cloud_folder_loses_nothing";
    for rival in [0, 1] {
        let mut ends = 0;
        for step in 0.. {
            let places = places();
            start(&places.path).0.close().unwrap();
            let folder = &places.folder.0;
            let ended = child(test, folder, step * 2 + rival).wait().unwrap();
            let _calm = no_process_starts();
            check_after_interruption(&places, rival == 1);
            if ended.success() {
                break;
            }
            assert_eq!(ended.code(), Some(ENDED_ON_PURPOSE));
            ends += 1;
        }
        println!("ended at {ends} steps of an update");
        assert!(ends > 15);
    }
}

#[test]
fn a_recovery_that_fails_at_any_step_can_be_repeated() {
    for step in 0.. {
        let _calm = no_process_starts();
        let places = places();
        start(&places.path).0.close().unwrap();
        let away = places.folder.file("away");
        let mut store = DocumentStore::open_through_copy(&places.path, &places.work).unwrap();
        let original = store.document().clone();
        let mut history = history_of(&original);
        let entries = type_text(&mut history, "\nhere");
        store.save(history.document(), &entries, &[]).unwrap();
        assert_eq!(
            &replayed(&original, &store.log().unwrap()),
            store.document()
        );
        fs::rename(&places.cloud, &away).unwrap();
        assert!(matches!(store.close(), Err(StoreError::NotPublished(_))));
        fs::rename(&away, &places.cloud).unwrap();
        plan(step, Effect::Failure);
        recover_working_copies(&places.work).ok();
        let is_done = !was_reached();
        recover_working_copies(&places.work).unwrap();
        assert_eq!(texts_in(&places.cloud), ["\nhere\n"]);
        if is_done {
            assert!(step > 8);
            break;
        }
    }
}

#[test]
fn a_project_file_that_fails_at_any_step_holds_the_old_or_the_new_settings() {
    for step in 0.. {
        let folder = Folder::new();
        let (path, work) = (folder.file("p.odist-project"), folder.file("work"));
        let old = Settings::from([("a".to_owned(), json!(1))]);
        let mut file = ProjectFile::create(&path, &work, &old, SettingsKind::Project).unwrap();
        plan(step, Effect::Failure);
        let changes = SettingChanges::from([("a".to_owned(), Some(json!(2)))]);
        let changed = file.exchange(&changes);
        let is_done = !was_reached();
        let held = serde_json::from_slice::<Value>(&fs::read(&path).unwrap()).unwrap();
        let held = held["settings"]["a"].as_i64().unwrap();
        assert!(held == 2 || (held == 1 && changed.is_err()));
        file.exchange(&changes).unwrap();
        let again = ProjectFile::open(&path, &work, SettingsKind::Project).unwrap();
        assert_eq!(again.settings()["a"], json!(2));
        assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 2);
        if is_done {
            changed.unwrap();
            assert!(step >= 5);
            break;
        }
    }
}
