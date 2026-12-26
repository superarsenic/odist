use crate::folder::{Folder, assert_all_succeed};
use crate::sample::{caret, commit, history_of, plain, save};
use crate::working_copy::{first_text, text_in};
use scribe_core::edit;
use scribe_store::{
    DocumentStore, EntryKind, ProjectFile, ProjectPace, ProjectStore, SettingChanges, Settings,
    SettingsKind, StoreError, documents_named_like, entries_of, last_good_settings, move_document,
    restore_last_good, without_document_ending,
};
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const KIND: SettingsKind = SettingsKind::Project;
const LONGEST_CLOSING: Duration = Duration::from_secs(16);
const PATIENCE: Duration = Duration::from_secs(20);
const SHARED_BY_CHILD: &str = "SCRIBE_PROJECT_FOLDER";
const NAME_OF_CHILD: &str = "SCRIBE_PROJECT_CHILD";
const CHANGES_OF_CHILD: usize = 60;

struct Project {
    folder: Folder,
}

impl Project {
    fn new() -> Self {
        let folder = Folder::new();
        fs::create_dir(folder.file("Büch 日本")).unwrap();
        let project = Self { folder };
        ProjectFile::create(&project.path(), &project.work(), &Settings::new(), KIND).unwrap();
        project
    }

    fn shared(&self) -> PathBuf {
        self.folder.file("Büch 日本")
    }

    fn path(&self) -> PathBuf {
        self.shared().join("project.scribe-project")
    }

    fn work(&self) -> PathBuf {
        self.folder.file("work")
    }

    fn open(&self) -> ProjectFile {
        ProjectFile::open(&self.path(), &self.work(), KIND).unwrap()
    }

    fn store(&self) -> ProjectStore {
        let pace = ProjectPace {
            save_when_idle: Duration::from_millis(10),
            save_again: Duration::from_millis(20),
        };
        ProjectStore::new(self.open(), pace, || {}).unwrap()
    }

    fn pending(&self) -> usize {
        let files = fs::read_dir(self.work()).unwrap();
        let names = files.map(|file| file.unwrap().file_name().into_string().unwrap());
        names.filter(|name| name.ends_with(".settings")).count()
    }
}

fn changes(changes: &[(&str, Option<Value>)]) -> SettingChanges {
    let changes = changes.iter();
    changes
        .map(|(key, value)| ((*key).to_owned(), value.clone()))
        .collect()
}

fn wait_for(is_reached: impl Fn() -> bool) {
    let start = Instant::now();
    while !is_reached() {
        assert!(start.elapsed() < PATIENCE, "it never happened");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn settings_are_saved_replaced_removed_and_read_again() {
    let project = Project::new();
    let store = project.store();
    assert_eq!(store.setting("page"), None);
    store.set("page", json!({"paper": "A4"}));
    store.set("state", json!("chapter-1"));
    store.set("page", json!({"paper": "Letter", "margin": 12.5}));
    store.set("empty", Value::Null);
    store.close().unwrap();
    let store = project.store();
    assert_eq!(
        store.setting("page"),
        Some(json!({"paper": "Letter", "margin": 12.5}))
    );
    assert_eq!(store.setting("empty"), Some(Value::Null));
    store.remove("state");
    wait_for(|| store.status().unsaved_since.is_none());
    assert_eq!(project.open().settings().len(), 2);
    store.close().unwrap();
    assert_eq!(fs::read_dir(project.shared()).unwrap().count(), 1);
    assert_eq!(project.pending(), 0);
}

#[test]
fn two_windows_keep_what_the_other_one_changed() {
    let project = Project::new();
    let (mut here, mut there) = (project.open(), project.open());
    let mine = changes(&[("styles", Some(json!("mine"))), ("old", Some(json!(1)))]);
    here.exchange(&mine).unwrap();
    let theirs = changes(&[("page", Some(json!("theirs")))]);
    assert_eq!(there.exchange(&theirs).unwrap().len(), 3);
    here.exchange(&changes(&[("old", None)])).unwrap();
    let last = project.open().settings();
    assert_eq!(last["styles"], json!("mine"));
    assert_eq!(last["page"], json!("theirs"));
    assert_eq!(last.len(), 2);
}

#[test]
fn programs_that_write_at_the_same_moment_lose_nothing() {
    if let Some(folder) = std::env::var_os(SHARED_BY_CHILD).map(PathBuf::from) {
        let name = std::env::var(NAME_OF_CHILD).unwrap();
        let path = folder.join("project.scribe-project");
        let mut file = ProjectFile::open(&path, &folder.join("work"), KIND).unwrap();
        for number in 0..CHANGES_OF_CHILD {
            let key = format!("{name}{number}");
            let change = changes(&[(&key, Some(json!(number))), (&name, Some(json!(number)))]);
            file.exchange(&change).unwrap();
        }
        return;
    }
    let folder = Folder::new();
    let path = folder.file("project.scribe-project");
    ProjectFile::create(&path, &folder.file("work"), &Settings::new(), KIND).unwrap();
    let names = ["one", "two", "three"];
    let programs = names.map(|name| {
        Command::new(std::env::current_exe().unwrap())
            .args(["--exact"])
            .arg("project::programs_that_write_at_the_same_moment_lose_nothing")
            .env(SHARED_BY_CHILD, &folder.0)
            .env(NAME_OF_CHILD, name)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
    });
    assert_all_succeed(programs);
    let file = ProjectFile::open(&path, &folder.file("work"), KIND).unwrap();
    let settings = file.settings();
    assert_eq!(settings.len(), names.len() * (CHANGES_OF_CHILD + 1));
    for name in names {
        assert_eq!(settings[name], json!(CHANGES_OF_CHILD - 1));
    }
}

#[test]
fn a_window_learns_what_changed_elsewhere() {
    let project = Project::new();
    let store = project.store();
    let mut other = project.open();
    let theirs = changes(&[("page", Some(json!("theirs")))]);
    other.exchange(&theirs).unwrap();
    store.read_again();
    wait_for(|| store.setting("page").is_some());
    let news = store.take_changed_elsewhere();
    assert_eq!(news.into_iter().collect::<Vec<_>>(), ["page"]);
    store.set("own", json!(1));
    wait_for(|| store.status().unsaved_since.is_none());
    assert!(store.take_changed_elsewhere().is_empty());
    store.close().unwrap();
}

#[test]
fn nothing_is_written_without_a_change() {
    let project = Project::new();
    let value = json!({"a": 1, "b": 2});
    let same = changes(&[("page", Some(value)), ("none", None)]);
    project.open().exchange(&same).unwrap();
    let handmade = fs::read_to_string(project.path()).unwrap() + "\n\n";
    fs::write(project.path(), &handmade).unwrap();
    let time = || project.path().metadata().unwrap().modified().unwrap();
    let before = time();
    project.open().exchange(&same).unwrap();
    assert_eq!(fs::read_to_string(project.path()).unwrap(), handmade);
    assert_eq!(time(), before);
}

#[test]
fn a_setting_that_cannot_be_read_is_named_and_kept() {
    let project = Project::new();
    let text = fs::read_to_string(project.path()).unwrap();
    let odd = r#""settings": {"odd": 1e999, "page": "A4"}"#;
    fs::write(project.path(), text.replace(r#""settings": {}"#, odd)).unwrap();
    let store = project.store();
    assert_eq!(store.status().unreadable_settings, ["odd"]);
    assert_eq!(store.setting("page"), Some(json!("A4")));
    store.set("page", json!("A5"));
    store.close().unwrap();
    let after = fs::read_to_string(project.path()).unwrap();
    assert!(after.contains(r#""odd": 1e999"#) && after.contains(r#""page": "A5""#));
    let kept = last_good_settings(&project.path(), &project.work(), KIND).unwrap();
    assert_eq!(kept, Some(Settings::new()));
}

#[test]
fn changes_wait_on_this_computer_while_the_folder_is_missing() {
    let project = Project::new();
    let away = project.folder.file("away");
    let store = project.store();
    store.set("kept", json!(true));
    wait_for(|| store.status().unsaved_since.is_none());
    fs::rename(project.shared(), &away).unwrap();
    store.set("page", json!("offline"));
    wait_for(|| store.status().problem.is_some());
    assert!(store.status().unsaved_since.is_some());
    assert!(store.close().is_err());
    assert_eq!(project.pending(), 1);
    fs::rename(&away, project.shared()).unwrap();
    let settings = project.open().settings();
    assert_eq!(settings["page"], json!("offline"));
    assert_eq!(settings["kept"], json!(true));
    assert_eq!(project.pending(), 0);
}

#[test]
fn changes_that_wait_on_this_computer_are_added_up() {
    let project = Project::new();
    let away = project.folder.file("away");
    let mut file = project.open();
    fs::rename(project.shared(), &away).unwrap();
    for (key, value) in [("a", 1), ("b", 2), ("a", 3)] {
        let change = changes(&[(key, Some(json!(value)))]);
        assert!(file.exchange(&change).is_err());
        assert!(file.exchange(&change).is_err());
        assert_eq!(project.pending(), 1);
    }
    drop(file);
    fs::rename(&away, project.shared()).unwrap();
    let settings = project.open().settings();
    assert_eq!((&settings["a"], &settings["b"]), (&json!(3), &json!(2)));
    assert_eq!(project.pending(), 0);
}

fn held_lock(project: &Project) -> fs::File {
    let entries = fs::read_dir(project.work()).unwrap();
    let mut files = entries.map(|entry| entry.unwrap().path());
    let lock = files.find(|file| file.extension().is_some_and(|end| end == "lock"));
    let lock = fs::File::options().write(true).open(lock.unwrap()).unwrap();
    lock.lock().unwrap();
    lock
}

#[test]
fn a_window_that_closes_while_the_lock_is_held_loses_no_change() {
    let project = Project::new();
    let store = project.store();
    let lock = held_lock(&project);
    store.set("page", json!("A5"));
    wait_for(|| project.pending() == 1);
    let start = Instant::now();
    assert_eq!(store.close(), Err(StoreError::InUse));
    assert!(start.elapsed() < LONGEST_CLOSING);
    assert_eq!(project.pending(), 1);
    drop(lock);
    assert_eq!(project.open().settings()["page"], json!("A5"));
    assert_eq!(project.pending(), 0);
}

#[test]
fn saving_is_repeated_until_the_folder_is_back() {
    let project = Project::new();
    let away = project.folder.file("away");
    let store = project.store();
    fs::rename(project.shared(), &away).unwrap();
    store.set("page", json!("offline"));
    wait_for(|| store.status().problem.is_some());
    fs::rename(&away, project.shared()).unwrap();
    wait_for(|| store.status() == Default::default());
    assert_eq!(project.open().settings()["page"], json!("offline"));
    store.close().unwrap();
}

#[test]
fn a_missing_project_file_is_not_a_damaged_one() {
    let project = Project::new();
    let mut file = project.open();
    file.exchange(&changes(&[("old", Some(json!(1)))])).unwrap();
    fs::remove_file(project.path()).unwrap();
    let opened = ProjectFile::open(&project.path(), &project.work(), KIND);
    assert_eq!(opened.err(), Some(StoreError::Missing));
    file.exchange(&changes(&[("new", Some(json!(2)))])).unwrap();
    assert_eq!(project.open().settings().len(), 2);
}

fn kind_of(error: &StoreError) -> &'static str {
    match error {
        StoreError::NewerFormat(99) => "newer",
        StoreError::Unreadable(_) => "damaged",
        StoreError::NotAScribeFile => "foreign",
        StoreError::OlderFormat(20) => "older",
        other => panic!("{other}"),
    }
}

#[test]
fn files_that_cannot_be_read_are_never_overwritten_and_the_last_good_version_comes_back() {
    let project = Project::new();
    let mut open_before = project.open();
    let styles = changes(&[("styles", Some(json!({"mine": [1, 2]})))]);
    open_before.exchange(&styles).unwrap();
    let good = fs::read_to_string(project.path()).unwrap();
    let mut sqlite = b"SQLite format 3\0".to_vec();
    sqlite.resize(4096, 0);
    let mut older = sqlite.clone();
    older[60..64].copy_from_slice(&20u32.to_be_bytes());
    older[68..72].copy_from_slice(&scribe_store::APPLICATION_ID.to_be_bytes());
    let replaced = |from: &str, to: &str| good.replace(from, to).into_bytes();
    let cases = [
        (replaced("\"version\": 1", "\"version\": 99"), "newer"),
        (replaced("\"version\": 1", "\"version\": \"1\""), "damaged"),
        (good.as_bytes()[..good.len() / 2].to_vec(), "damaged"),
        (Vec::new(), "damaged"),
        (vec![0; good.len()], "damaged"),
        (replaced("settings", "sittings"), "damaged"),
        (b"{\"some\": \"json\"}".to_vec(), "foreign"),
        (sqlite, "foreign"),
        (older, "older"),
    ];
    for (bytes, kind) in cases {
        fs::write(project.path(), &bytes).unwrap();
        let opened = ProjectFile::open(&project.path(), &project.work(), KIND);
        assert_eq!(kind_of(&opened.err().unwrap()), kind);
        let exchanged = open_before.exchange(&changes(&[("x", Some(json!(1)))]));
        assert_eq!(kind_of(&exchanged.err().unwrap()), kind);
        let created = ProjectFile::create(&project.path(), &project.work(), &Settings::new(), KIND);
        assert_eq!(created.err(), Some(StoreError::AlreadyExists));
        assert!(fs::read(project.path()).unwrap() == bytes);

        let offered = last_good_settings(&project.path(), &project.work(), KIND);
        let offered = offered.unwrap().unwrap();
        assert_eq!(offered["styles"], json!({"mine": [1, 2]}));
        let restored = restore_last_good(&project.path(), &project.work(), KIND);
        if ["newer", "older"].contains(&kind) {
            assert_eq!(kind_of(&restored.err().unwrap()), kind);
            assert!(fs::read(project.path()).unwrap() == bytes);
            continue;
        }
        let (file, aside) = restored.unwrap();
        assert_eq!(file.settings(), offered);
        assert!(fs::read(aside.unwrap()).unwrap() == bytes);
        let again = restore_last_good(&project.path(), &project.work(), KIND);
        assert_eq!(again.err(), Some(StoreError::AlreadyExists));
    }
}

#[test]
fn a_new_project_under_an_old_name_keeps_the_old_last_good_version() {
    let project = Project::new();
    let styles = changes(&[("styles", Some(json!("work")))]);
    project.open().exchange(&styles).unwrap();
    fs::remove_file(project.path()).unwrap();
    let new =
        ProjectFile::create(&project.path(), &project.work(), &Settings::new(), KIND).unwrap();
    assert!(new.settings().is_empty());
    let files = fs::read_dir(project.work()).unwrap();
    let mut texts = files.map(|file| fs::read_to_string(file.unwrap().path()).unwrap());
    assert!(texts.any(|text| text.contains("\"work\"")));
}

#[test]
fn a_protected_project_file_is_not_replaced() {
    let project = Project::new();
    let before = fs::read(project.path()).unwrap();
    let writable = project.path().metadata().unwrap().permissions();
    let mut protected = writable.clone();
    protected.set_readonly(true);
    fs::set_permissions(project.path(), protected).unwrap();
    let change = changes(&[("x", Some(json!(1)))]);
    let changed = project.open().exchange(&change);
    assert_eq!(changed.err(), Some(StoreError::ReadOnly));
    assert!(fs::read(project.path()).unwrap() == before);
    fs::set_permissions(project.path(), writable).unwrap();
}

#[test]
fn a_project_lists_its_folders_and_chapters_and_nothing_else() {
    let project = Project::new();
    let shared = project.shared();
    for name in [
        "b.scribe",
        "A.scribe",
        "c.SCRIBE",
        "b (conflict 2026-12-25).scribe",
        "b.scribe-wal",
        "b.scribe-wal (left 2026-12-25)",
        "b.scribe (left 2026-12-25)",
        "b.scribe.1234.tmp",
        "notes.md",
        ".hidden.scribe",
    ] {
        fs::write(shared.join(name), "").unwrap();
    }
    fs::create_dir(shared.join("Part two")).unwrap();
    fs::create_dir(shared.join(".stfolder")).unwrap();
    let entries = entries_of(&shared).unwrap();
    let names: Vec<&str> = entries.iter().map(|entry| entry.name.as_str()).collect();
    assert_eq!(
        names,
        ["Part two", "A", "b", "b (conflict 2026-12-25)", "c"]
    );
    assert_eq!(entries[0].kind, EntryKind::Folder);
    assert_eq!(entries[1].kind, EntryKind::Document);
}

#[test]
fn a_chapter_is_moved_with_its_journal_and_replaces_nothing() {
    let project = Project::new();
    let file = |name: &str| project.shared().join(name);
    let mut history = history_of(&plain(&["one"]));
    let mut store = DocumentStore::create(&file("a.scribe"), history.document(), &[]).unwrap();
    let typed = edit::insert_text(history.document(), caret(history.document(), 0, 3), " two");
    commit(&mut history, typed);
    save(&mut store, &mut history, &[]).unwrap();
    let moved = move_document(&file("a.scribe"), &file("b.scribe"));
    assert_eq!(moved, Err(StoreError::InUse));
    let crashed = [
        ("c.scribe", fs::read(file("a.scribe")).unwrap()),
        ("c.scribe-wal", fs::read(file("a.scribe-wal")).unwrap()),
    ];
    store.close().unwrap();
    for (name, bytes) in crashed {
        fs::write(file(name), bytes).unwrap();
    }
    let taken = move_document(&file("c.scribe"), &file("a.scribe"));
    assert_eq!(taken, Err(StoreError::AlreadyExists));
    move_document(&file("c.scribe"), &file("Ä.scribe")).unwrap();
    assert!(!file("c.scribe").exists() && !file("c.scribe-wal").exists());
    let store = DocumentStore::open(&file("Ä.scribe")).unwrap();
    assert_eq!(first_text(store.document()), "one two");
    store.close().unwrap();
    move_document(&file("a.scribe"), &file("A.scribe")).unwrap();
    assert_eq!(text_in(&file("A.scribe")), "one two");
    let names = entries_of(&project.shared()).unwrap();
    assert!(names.iter().any(|entry| entry.name == "A"));
    assert_eq!(names.len(), 2);
    let gone = move_document(&file("none.scribe"), &file("x.scribe"));
    assert_eq!(gone, Err(StoreError::Missing));
}

#[test]
fn documents_are_known_by_the_ending_of_today_and_the_former_one() {
    let project = Project::new();
    let file = |name: &str| project.shared().join(name);
    for name in [
        "a.sana",
        "a.scribe",
        "b.SANA",
        "c.1.scribe",
        "d.txt",
        "sana",
    ] {
        fs::write(file(name), "").unwrap();
    }
    let entries = entries_of(&project.shared()).unwrap();
    let names: Vec<&str> = entries.iter().map(|entry| entry.name.as_str()).collect();
    assert_eq!(names, ["a", "a", "b", "c.1"]);
    let both = [file("a.sana"), file("a.scribe")];
    assert_eq!(documents_named_like(&file("a.sana")), both);
    assert_eq!(
        documents_named_like(&file("c.1.sana")),
        [file("c.1.scribe")]
    );
    assert!(documents_named_like(&file("d.sana")).is_empty());
    for (name, without) in [
        ("a.sana", "a"),
        ("part/a.b.scribe", "part/a.b"),
        ("Version 1.2", "Version 1.2"),
        ("sana", "sana"),
    ] {
        assert_eq!(without_document_ending(name), without);
    }
}
