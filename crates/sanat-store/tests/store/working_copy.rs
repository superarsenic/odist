use crate::folder::Folder;
use crate::sample::{caret, commit, history_of, picture, plain, rich, save};
use proptest::prelude::*;
use sanat_core::{Document, edit};
use sanat_store::{
    DocumentStore, Publication, StoreError, discard_working_copy, recover_working_copies,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const WAIT_FOR_A_LOCK: Duration = Duration::from_secs(10);

pub struct Cloud {
    pub folder: Folder,
}

impl Cloud {
    pub fn new() -> Self {
        let folder = Folder::new();
        fs::create_dir(folder.file("Wölke")).unwrap();
        Self { folder }
    }

    pub fn with(document: &Document) -> Self {
        let cloud = Self::new();
        let assets = [picture()];
        let created =
            DocumentStore::create_through_copy(&cloud.chapter(), &cloud.work(), document, &assets);
        created.unwrap().close().unwrap();
        cloud
    }

    pub fn shared(&self) -> PathBuf {
        self.folder.file("Wölke")
    }

    pub fn work(&self) -> PathBuf {
        self.folder.file("work")
    }

    pub fn chapter(&self) -> PathBuf {
        self.shared().join("Chapter.sana")
    }

    pub fn open(&self) -> DocumentStore {
        DocumentStore::open_through_copy(&self.chapter(), &self.work()).unwrap()
    }

    fn copies(&self) -> Vec<PathBuf> {
        let mut files = files_in(&self.work());
        files.retain(|file| file.extension().is_none_or(|end| end != "lock"));
        files
    }

    fn change_elsewhere(&self, text: &str) {
        let other = self.folder.file("other.sana");
        fs::copy(self.chapter(), &other).unwrap();
        let mut store = DocumentStore::open(&other).unwrap();
        append(&mut store, text);
        store.close().unwrap();
        fs::copy(&other, self.chapter()).unwrap();
    }

    fn crash(&self, stores: impl IntoIterator<Item = DocumentStore>) {
        let saved = self.folder.file("saved");
        copy_folder(&self.work(), &saved.join("work"));
        copy_folder(&self.shared(), &saved.join("shared"));
        stores.into_iter().for_each(drop);
        for (from, to) in [("work", self.work()), ("shared", self.shared())] {
            fs::remove_dir_all(&to).unwrap();
            copy_folder(&saved.join(from), &to);
        }
        fs::remove_dir_all(&saved).unwrap();
    }
}

fn copy_folder(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for file in files_in(from) {
        fs::copy(&file, to.join(file.file_name().unwrap())).unwrap();
    }
}

fn files_in(folder: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(folder).unwrap();
    entries.map(|entry| entry.unwrap().path()).collect()
}

fn append(store: &mut DocumentStore, text: &str) {
    let mut history = history_of(store.document());
    let end = history.document().block_at(0).unwrap().text_length();
    let caret = caret(history.document(), 0, end);
    let typed = edit::insert_text(history.document(), caret, text);
    commit(&mut history, typed);
    save(store, &mut history, &[]).unwrap();
}

pub fn first_text(document: &Document) -> String {
    let block = document.block_at(0).unwrap();
    block.text().unwrap().as_str().to_owned()
}

pub fn text_in(path: &Path) -> String {
    let folder = Folder::new();
    let copy = folder.file("inspected.sana");
    fs::copy(path, &copy).unwrap();
    let store = DocumentStore::open(&copy).unwrap();
    assert!(!store.is_journal_missing());
    first_text(store.document())
}

#[test]
fn a_document_in_a_cloud_folder_is_edited_in_a_copy_and_written_back_whole() {
    let cloud = Cloud::with(&rich());
    let mut store = cloud.open();
    assert!(store.is_working_copy() && !store.has_unpublished_changes().unwrap());
    let before = fs::read(cloud.chapter()).unwrap();
    append(&mut store, " one");
    assert!(store.has_unpublished_changes().unwrap());
    assert!(fs::read(cloud.chapter()).unwrap() == before);
    assert_eq!(files_in(&cloud.shared()).len(), 1);
    let published = store.publish().unwrap();
    assert!(published.is_written && published.conflict_copy.is_none());
    assert!(!store.has_unpublished_changes().unwrap());
    assert_eq!(store.publish().unwrap(), Publication::default());
    append(&mut store, " two");
    let edited = store.document().clone();
    assert!(store.close().unwrap().is_written);
    assert_eq!(files_in(&cloud.shared()).len(), 1);
    assert!(cloud.copies().is_empty());
    let store = DocumentStore::open(&cloud.chapter()).unwrap();
    assert_eq!(store.document(), &edited);
    assert_eq!(store.log().unwrap().len(), 2);
    assert_eq!(store.asset(&picture().id()).unwrap(), Some(picture()));
}

#[test]
fn opening_and_closing_leaves_the_file_in_the_cloud_folder_untouched() {
    let cloud = Cloud::with(&rich());
    let before = fs::read(cloud.chapter()).unwrap();
    let time = || cloud.chapter().metadata().unwrap().modified().unwrap();
    let changed = time();
    let store = cloud.open();
    assert_eq!(files_in(&cloud.shared()).len(), 1);
    assert_eq!(store.close().unwrap(), Publication::default());
    assert!(fs::read(cloud.chapter()).unwrap() == before && time() == changed);
    assert!(cloud.copies().is_empty());
}

#[test]
fn a_version_changed_elsewhere_is_kept_beside_the_own_one() {
    let cloud = Cloud::with(&plain(&["start"]));
    let mut store = cloud.open();
    append(&mut store, " here");
    cloud.change_elsewhere(" there");
    let first = store.publish().unwrap().conflict_copy.unwrap();
    assert_eq!(text_in(&first), "start there");
    assert_eq!(text_in(&cloud.chapter()), "start here");
    let name = first.file_name().unwrap().to_str().unwrap();
    assert!(name.starts_with("Chapter (conflict 20") && name.ends_with(").sana"));
    append(&mut store, " again");
    cloud.change_elsewhere(" too");
    let second = store.publish().unwrap().conflict_copy.unwrap();
    assert_ne!(first, second);
    assert_eq!(text_in(&second), "start here too");
    store.close().unwrap();
    assert_eq!(files_in(&cloud.shared()).len(), 3);
}

#[test]
fn a_version_changed_elsewhere_is_not_replaced_without_own_changes() {
    let cloud = Cloud::with(&plain(&["start"]));
    let store = cloud.open();
    cloud.change_elsewhere(" there");
    store.close().unwrap();
    assert_eq!(text_in(&cloud.chapter()), "start there");
    assert_eq!(files_in(&cloud.shared()).len(), 1);
}

#[test]
fn a_journal_that_came_along_belongs_to_the_document() {
    let cloud = Cloud::with(&plain(&["start"]));
    let local = cloud.folder.file("local.sana");
    fs::copy(cloud.chapter(), &local).unwrap();
    let mut writer = DocumentStore::open(&local).unwrap();
    append(&mut writer, " in the journal");
    let shared_journal = cloud.shared().join("Chapter.sana-wal");
    fs::copy(&local, cloud.chapter()).unwrap();
    fs::copy(cloud.folder.file("local.sana-wal"), &shared_journal).unwrap();
    let before = fs::read(&shared_journal).unwrap();
    let mut store = cloud.open();
    assert_eq!(first_text(store.document()), "start in the journal");
    assert!(fs::read(&shared_journal).unwrap() == before);
    append(&mut store, " and here");
    assert!(store.close().unwrap().conflict_copy.is_none());
    assert_eq!(files_in(&cloud.shared()), [cloud.chapter()]);
    let read = DocumentStore::open(&cloud.chapter()).unwrap();
    assert_eq!(first_text(read.document()), "start in the journal and here");
}

#[test]
fn a_foreign_version_keeps_its_journal() {
    let cloud = Cloud::with(&plain(&["start"]));
    let mut store = cloud.open();
    append(&mut store, " here");
    let local = cloud.folder.file("local.sana");
    fs::copy(cloud.chapter(), &local).unwrap();
    let mut writer = DocumentStore::open(&local).unwrap();
    append(&mut writer, " there");
    fs::copy(&local, cloud.chapter()).unwrap();
    let journal = cloud.shared().join("Chapter.sana-wal");
    fs::copy(cloud.folder.file("local.sana-wal"), journal).unwrap();
    let conflict = store.close().unwrap().conflict_copy.unwrap();
    assert_eq!(text_in(&cloud.chapter()), "start here");
    let foreign = DocumentStore::open(&conflict).unwrap();
    assert_eq!(first_text(foreign.document()), "start there");
    foreign.close().unwrap();
    assert_eq!(files_in(&cloud.shared()).len(), 2);
}

#[test]
fn a_journal_that_does_not_belong_to_the_file_is_refused_and_kept() {
    let cloud = Cloud::with(&plain(&["start"]));
    let other = cloud.folder.file("other.sana");
    let mut writer = DocumentStore::create(&other, &plain(&["other"]), &[]).unwrap();
    append(&mut writer, " text");
    let journal = cloud.shared().join("Chapter.sana-wal");
    fs::copy(cloud.folder.file("other.sana-wal"), &journal).unwrap();
    let before = [
        fs::read(cloud.chapter()).unwrap(),
        fs::read(&journal).unwrap(),
    ];
    let opened = DocumentStore::open_through_copy(&cloud.chapter(), &cloud.work());
    assert_eq!(opened.err(), Some(StoreError::ForeignJournal));
    let after = [
        fs::read(cloud.chapter()).unwrap(),
        fs::read(&journal).unwrap(),
    ];
    assert!(before == after);
    assert!(cloud.copies().is_empty());
}

#[test]
fn changes_left_by_a_crash_reach_the_cloud_folder_at_the_next_start() {
    let crashed = || {
        let cloud = Cloud::with(&plain(&["start"]));
        let mut store = cloud.open();
        append(&mut store, " unsent");
        cloud.crash([store]);
        assert_eq!(text_in(&cloud.chapter()), "start");
        cloud
    };
    let cloud = crashed();
    let recovered = recover_working_copies(&cloud.work()).unwrap();
    assert_eq!(recovered.len(), 1);
    assert!(recovered[0].outcome.as_ref().unwrap().is_written);
    assert_eq!(
        recovered[0].original.file_name(),
        cloud.chapter().file_name()
    );
    assert_eq!(text_in(&cloud.chapter()), "start unsent");
    assert!(cloud.copies().is_empty());
    assert!(recover_working_copies(&cloud.work()).unwrap().is_empty());

    let cloud = crashed();
    let store = cloud.open();
    assert_eq!(first_text(store.document()), "start unsent");
    assert!(store.leftover().published.as_ref().unwrap().is_written);
    assert_eq!(text_in(&cloud.chapter()), "start unsent");

    let cloud = crashed();
    cloud.change_elsewhere(" there");
    let recovered = recover_working_copies(&cloud.work()).unwrap();
    let conflict = recovered[0].outcome.clone().unwrap().conflict_copy.unwrap();
    assert_eq!(text_in(&conflict), "start there");
    assert_eq!(text_in(&cloud.chapter()), "start unsent");

    let cloud = crashed();
    discard_working_copy(&cloud.chapter(), &cloud.work()).unwrap();
    assert!(recover_working_copies(&cloud.work()).unwrap().is_empty());
    assert_eq!(text_in(&cloud.chapter()), "start");
}

#[test]
fn a_working_copy_with_the_former_ending_loses_nothing() {
    let crashed = || {
        let cloud = Cloud::with(&plain(&["start"]));
        let mut store = cloud.open();
        append(&mut store, " unsent");
        cloud.crash([store]);
        let mut renamed = 0;
        for file in cloud.copies() {
            let name = file.file_name().unwrap().to_str().unwrap().to_owned();
            if name.contains(".sana") {
                let former = file.with_file_name(name.replace(".sana", ".scribe"));
                fs::rename(&file, former).unwrap();
                renamed += 1;
            }
        }
        assert!(renamed > 0);
        cloud
    };
    let cloud = crashed();
    let recovered = recover_working_copies(&cloud.work()).unwrap();
    assert!(recovered[0].outcome.as_ref().unwrap().is_written);
    assert_eq!(text_in(&cloud.chapter()), "start unsent");
    assert!(cloud.copies().is_empty());
    let cloud = crashed();
    let store = cloud.open();
    assert_eq!(first_text(store.document()), "start unsent");
    store.close().unwrap();
    assert_eq!(text_in(&cloud.chapter()), "start unsent");
    assert!(cloud.copies().is_empty());
}

#[test]
fn changes_stay_on_this_computer_while_the_cloud_folder_is_missing() {
    let cloud = Cloud::with(&plain(&["start"]));
    let away = cloud.folder.file("away");
    let mut store = cloud.open();
    append(&mut store, " offline");
    fs::rename(cloud.shared(), &away).unwrap();
    assert!(matches!(store.publish(), Err(StoreError::NotPublished(_))));
    assert!(store.has_unpublished_changes().unwrap());
    append(&mut store, " and more");
    assert!(store.close().is_err());
    let waiting = recover_working_copies(&cloud.work()).unwrap();
    assert!(matches!(
        waiting[0].outcome,
        Err(StoreError::NotPublished(_))
    ));
    let mut store = cloud.open();
    assert!(store.leftover().is_still_unpublished);
    assert_eq!(first_text(store.document()), "start offline and more");
    append(&mut store, " again");
    assert!(store.close().is_err());
    fs::rename(&away, cloud.shared()).unwrap();
    let recovered = recover_working_copies(&cloud.work()).unwrap();
    assert!(
        recovered[0]
            .outcome
            .as_ref()
            .unwrap()
            .conflict_copy
            .is_none()
    );
    assert_eq!(text_in(&cloud.chapter()), "start offline and more again");
}

#[cfg(unix)]
#[test]
fn a_chapter_behind_a_link_opens_while_its_cloud_folder_is_missing() {
    let cloud = Cloud::with(&plain(&["start"]));
    let link = cloud.folder.file("link");
    std::os::unix::fs::symlink(cloud.folder.file("."), &link).unwrap();
    let chapter = link.join("Wölke").join("Chapter.sana");
    let open = || DocumentStore::open_through_copy(&chapter, &cloud.work()).unwrap();
    let mut store = open();
    append(&mut store, " offline");
    fs::rename(cloud.shared(), cloud.folder.file("away")).unwrap();
    assert!(store.close().is_err());
    assert_eq!(first_text(open().document()), "start offline");
}

fn held_lock(cloud: &Cloud, chapter: &str) -> fs::File {
    let mut files = files_in(&cloud.work()).into_iter();
    let origin = files.find(|file| {
        let is_origin = file.extension().is_some_and(|end| end == "origin");
        is_origin && fs::read_to_string(file).unwrap().contains(chapter)
    });
    let lock = origin.unwrap().with_extension("copy.lock");
    let lock = fs::File::options().write(true).open(lock).unwrap();
    lock.lock().unwrap();
    lock
}

#[test]
fn a_chapter_that_takes_long_holds_up_only_itself() {
    let cloud = Cloud::with(&plain(&["slow"]));
    let (quick, work) = (cloud.shared().join("Quick.sana"), cloud.work());
    let document = plain(&["quick"]);
    let created = DocumentStore::create_through_copy(&quick, &work, &document, &[]);
    let mut stores = [cloud.open(), created.unwrap()];
    for store in &mut stores {
        append(store, " unsent");
    }
    cloud.crash(stores);
    let lock = held_lock(&cloud, "Chapter.sana");

    let start = Instant::now();
    let recovered = recover_working_copies(&work).unwrap();
    assert_eq!(recovered.len(), 1);
    assert_eq!(recovered[0].original.file_name(), quick.file_name());
    assert_eq!(text_in(&quick), "quick unsent");
    let store = DocumentStore::open_through_copy(&quick, &work).unwrap();
    store.close().unwrap();
    assert!(start.elapsed() < WAIT_FOR_A_LOCK, "{:?}", start.elapsed());

    let opened = DocumentStore::open_through_copy(&cloud.chapter(), &work);
    assert_eq!(opened.err(), Some(StoreError::InUse));
    assert_eq!(text_in(&cloud.chapter()), "slow");
    drop(lock);
    let recovered = recover_working_copies(&work).unwrap();
    assert!(recovered[0].outcome.as_ref().unwrap().is_written);
    assert_eq!(text_in(&cloud.chapter()), "slow unsent");
}

#[test]
fn a_document_in_a_cloud_folder_can_be_open_only_once() {
    let cloud = Cloud::with(&plain(&["start"]));
    let mut first = cloud.open();
    append(&mut first, " one");
    let second = DocumentStore::open_through_copy(&cloud.chapter(), &cloud.work());
    assert_eq!(second.err(), Some(StoreError::InUse));
    assert!(recover_working_copies(&cloud.work()).unwrap().is_empty());
    let discarded = discard_working_copy(&cloud.chapter(), &cloud.work());
    assert_eq!(discarded, Err(StoreError::InUse));
    append(&mut first, " two");
    first.close().unwrap();
    assert_eq!(text_in(&cloud.chapter()), "start one two");
}

#[test]
fn files_that_are_not_documents_are_refused_and_left_alone() {
    let cloud = Cloud::new();
    let open = || DocumentStore::open_through_copy(&cloud.chapter(), &cloud.work()).err();
    assert_eq!(open(), Some(StoreError::Missing));
    let foreign = "this is not a database, and it is long enough to be mistaken for one".repeat(9);
    fs::write(cloud.chapter(), &foreign).unwrap();
    assert_eq!(open(), Some(StoreError::NotASanatFile));
    let document = plain(&["x"]);
    let created =
        DocumentStore::create_through_copy(&cloud.chapter(), &cloud.work(), &document, &[]);
    assert_eq!(created.err(), Some(StoreError::AlreadyExists));
    assert_eq!(fs::read_to_string(cloud.chapter()).unwrap(), foreign);
    assert!(cloud.copies().is_empty());
}

#[test]
fn a_protected_document_is_opened_only_for_reading() {
    let cloud = Cloud::with(&plain(&["start"]));
    let set_protected = |is_protected| {
        let mut permissions = cloud.chapter().metadata().unwrap().permissions();
        permissions.set_readonly(is_protected);
        fs::set_permissions(cloud.chapter(), permissions).unwrap();
    };
    set_protected(true);
    let mut store = cloud.open();
    assert!(store.is_read_only());
    let mut history = history_of(store.document());
    let caret = caret(history.document(), 0, 0);
    let typed = edit::insert_text(history.document(), caret, "x");
    commit(&mut history, typed);
    let saved = save(&mut store, &mut history, &[]);
    assert_eq!(saved, Err(StoreError::ReadOnly));
    store.close().unwrap();
    #[cfg(windows)]
    set_protected(false);
    assert_eq!(text_in(&cloud.chapter()), "start");
}

#[test]
fn a_damaged_working_copy_is_kept_and_the_document_still_opens() {
    let cloud = Cloud::with(&plain(&["start"]));
    let mut store = cloud.open();
    append(&mut store, " unsent");
    cloud.crash([store]);
    for file in cloud.copies() {
        if file.extension().is_some_and(|kind| kind != "origin") {
            fs::write(file, "damaged".repeat(2_000)).unwrap();
        }
    }
    let store = cloud.open();
    assert_eq!(first_text(store.document()), "start");
    let damaged = store.leftover().damaged_copy.clone().unwrap();
    assert!(fs::read(&damaged).unwrap().starts_with(b"damaged"));
    store.close().unwrap();
    assert!(damaged.exists());
}

#[test]
fn a_copy_without_its_origin_is_reported() {
    let cloud = Cloud::with(&plain(&["start"]));
    let mut store = cloud.open();
    append(&mut store, " unsent");
    cloud.crash([store]);
    let copies = cloud.copies();
    let origin = copies
        .iter()
        .find(|file| file.extension().unwrap() == "origin");
    fs::write(origin.unwrap(), "{").unwrap();
    let recovered = recover_working_copies(&cloud.work()).unwrap();
    assert!(matches!(
        recovered[0].outcome,
        Err(StoreError::Unreadable(_))
    ));
    assert_eq!(text_in_work(&cloud), "start unsent");
}

fn text_in_work(cloud: &Cloud) -> String {
    let copies = cloud.copies();
    let is_document = |file: &&PathBuf| file.extension().unwrap() == "sana";
    let store = DocumentStore::open(copies.iter().find(is_document).unwrap()).unwrap();
    first_text(store.document())
}

#[test]
fn every_published_file_has_a_mark_of_its_own() {
    let cloud = Cloud::with(&plain(&["start"]));
    let first = cloud.folder.file("first.sana");
    fs::copy(cloud.chapter(), &first).unwrap();
    let mut store = cloud.open();
    append(&mut store, " one");
    store.publish().unwrap();
    let mut writer = DocumentStore::open(&first).unwrap();
    append(&mut writer, " two");
    let journal = cloud.folder.file("first.sana-wal");
    let beside = cloud.shared().join("Chapter.sana-wal");
    fs::copy(&journal, &beside).unwrap();
    let opened = DocumentStore::open(&cloud.chapter());
    assert_eq!(opened.err(), Some(StoreError::ForeignJournal));
    fs::remove_file(&beside).unwrap();
    let mut direct = DocumentStore::open(&cloud.chapter()).unwrap();
    append(&mut direct, " direct");
    fs::copy(cloud.chapter(), cloud.folder.file("c.sana")).unwrap();
    fs::copy(&beside, cloud.folder.file("c.sana-wal")).unwrap();
    let copy = DocumentStore::open(&cloud.folder.file("c.sana")).unwrap();
    assert_eq!(first_text(copy.document()), "start one direct");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(12))]

    #[test]
    fn random_edits_updates_and_crashes_never_lose_saved_text(
        steps in prop::collection::vec(0..5u8, 1..25),
    ) {
        let cloud = Cloud::with(&plain(&[""]));
        let mut store = cloud.open();
        let mut expected = String::new();
        for step in steps {
            match step {
                0 => prop_assert!(store.publish().unwrap().conflict_copy.is_none()),
                1 => {
                    store.close().unwrap();
                    store = cloud.open();
                }
                2 => {
                    cloud.crash([store]);
                    store = cloud.open();
                }
                _ => {
                    append(&mut store, "x");
                    expected.push('x');
                }
            }
            prop_assert_eq!(first_text(store.document()), expected.clone());
        }
        store.close().unwrap();
        prop_assert_eq!(text_in(&cloud.chapter()), expected);
        prop_assert_eq!(files_in(&cloud.shared()).len(), 1);
    }
}
