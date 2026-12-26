use crate::folder::Folder;
use crate::sample::plain;
use rusqlite::Connection;
use sanat_core::style::{BoxStyleRef, LineSpacing, LineSpacingRule, Styles};
use sanat_core::{Alignment, Document, Id, PageSetup, StyleRef, Text};
use sanat_store::{
    DocumentStore, ImportedProject, LeftOut, ProjectFile, Settings, SettingsKind, StoreError,
    entries_of, import_project,
};
use serde_json::json;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

const PROJECT_FILE: &str = "project.scribe-project";
const NEW_PROJECT_FILE: &str = "project.sanat-project";
const WRITING: &str = "2 Writing and formatting.scribe";
const TABLES: &str = "Part 2/4 Tables.scribe";
const PICTURES: &str = "5 Pictures, links and footnotes.scribe";

pub fn samples() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/former")
}

pub fn copy_folder(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_folder(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

pub fn state_of(folder: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    let mut state = BTreeMap::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            state.extend(state_of(&path));
            state.insert(path, None);
        } else {
            let bytes = fs::read(&path).unwrap();
            state.insert(path, Some(bytes));
        }
    }
    state
}

struct Former {
    folder: Folder,
}

impl Former {
    fn new() -> Self {
        let folder = Folder::new();
        copy_folder(&samples().join("project"), &folder.file("Büch 日本"));
        Self { folder }
    }

    fn path(&self) -> PathBuf {
        self.folder.file("Büch 日本")
    }

    fn new_path(&self) -> PathBuf {
        self.folder.file("Büch (new)")
    }

    fn work(&self) -> PathBuf {
        self.folder.file("work")
    }

    fn import(&self) -> Result<ImportedProject, StoreError> {
        let before = state_of(&self.path());
        let imported = import_project(&self.path(), &self.new_path(), &self.work(), None);
        assert!(state_of(&self.path()) == before, "the original changed");
        let left = fs::read_dir(&self.folder.0).unwrap();
        let drafts = left
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter(|name| name.starts_with('.'));
        assert_eq!(drafts.count(), 0);
        imported
    }

    fn settings(&self) -> Settings {
        let path = self.new_path().join(NEW_PROJECT_FILE);
        let file = ProjectFile::open(&path, &self.work(), SettingsKind::Project).unwrap();
        assert!(file.unreadable_settings().is_empty());
        file.settings()
    }

    fn document(&self, chapter: &str) -> Document {
        let store = DocumentStore::open(&self.new_path().join(chapter)).unwrap();
        store.document().clone()
    }

    fn change(&self, file: &str, statements: &str) {
        let connection = Connection::open(self.path().join(file)).unwrap();
        connection.execute_batch(statements).unwrap();
    }
}

fn links_in(document: &Document) -> Vec<String> {
    let runs = document
        .blocks()
        .flat_map(|node| node.text().map_or(&[][..], Text::runs).to_vec());
    let links = runs.filter_map(|run| run.marks.link.map(|link| link.to_string()));
    links.collect()
}

#[test]
fn a_project_comes_over_with_its_folders_chapters_and_settings() {
    let former = Former::new();
    fs::create_dir_all(former.path().join("Empty/deeper")).unwrap();
    let imported = former.import().unwrap();
    assert_eq!(imported.chapters, 3);
    assert_eq!(imported.incomplete_chapters, []);
    assert_eq!(imported.missing_chapters, []);
    assert_eq!(imported.left_out_settings, []);
    assert_eq!(imported.project_file_problem, None);
    assert_eq!(imported.other_files, [] as [PathBuf; 0]);
    assert!(former.new_path().join("Empty/deeper").is_dir());
    let names = |folder: PathBuf| -> Vec<String> {
        let entries = entries_of(&folder).unwrap().into_iter();
        entries.map(|entry| entry.name).collect()
    };
    let root = [
        "Empty",
        "Part 2",
        "2 Writing and formatting",
        "5 Pictures, links and footnotes",
    ];
    assert_eq!(names(former.new_path()), root);
    assert_eq!(names(former.new_path().join("Part 2")), ["4 Tables"]);

    let settings = former.settings();
    assert_eq!(settings["language"], json!("fi"));
    let setup = PageSetup::from_json(&settings["pageSetup"]);
    assert!(setup.landscape && setup.columns == 2 && setup.margins.left == 30.5);
    let styles = Styles::from_settings(&settings);
    let sizes = styles.paragraphs.look(StyleRef::Heading(1)).unwrap();
    assert_eq!(sizes.font_size, 21.0);
    let own = Id::parse("d4f1cf95-54c9-57a3-82e4-afb27aaf869a").unwrap();
    let own = BoxStyleRef::Custom(own);
    assert_eq!(styles.boxes.name(own).as_deref(), Some("Try it"));
    assert_eq!(styles.tables.own().count(), 1);
    assert!(!settings.contains_key("styles"));
}

#[test]
fn links_between_chapters_still_lead_to_the_right_place() {
    let former = Former::new();
    former.import().unwrap();
    let links = links_in(&former.document(PICTURES));
    let tables = former.document(TABLES);
    assert!(links.contains(&format!("scribe:{}", tables.id())));
    let writing = former.document(WRITING);
    let start = format!("scribe:{}#", writing.id());
    let place = links.iter().find_map(|link| link.strip_prefix(&start));
    let place = Id::parse(place.unwrap()).unwrap();
    assert!(writing.node(place).is_some());
}

#[test]
fn the_open_chapter_and_the_split_views_are_handed_back_as_stored() {
    let former = Former::new();
    let state = former.import().unwrap().former_state;
    assert_eq!(state["state.currentChapter"], TABLES);
    let splits = "{\"split\":\"right\",\"share\":0.6,\"first\":{\"chapter\":\
        \"2 Writing and formatting.scribe\",\"active\":true},\
        \"second\":{\"chapter\":\"Part 2/4 Tables.scribe\"}}";
    assert_eq!(state["state.splits"], splits);
    assert_eq!(state.len(), 2);
    let settings = former.settings();
    assert!(!settings.keys().any(|key| key.starts_with("state.")));
}

#[test]
fn text_settings_of_the_oldest_projects_become_the_body_style() {
    let former = Former::new();
    let old = samples().join("v2.scribe-project");
    fs::copy(old, former.path().join(PROJECT_FILE)).unwrap();
    assert_eq!(former.import().unwrap().left_out_settings, []);
    let settings = former.settings();
    let styles = Styles::from_settings(&settings);
    let body = styles.paragraphs.look(StyleRef::Body).unwrap();
    assert_eq!(&*body.font_family, "DejaVu Sans");
    assert_eq!((body.font_size, body.space_after), (14.0, 0.0));
    let spacing = LineSpacing {
        rule: LineSpacingRule::Exactly,
        value: 20.0,
    };
    assert_eq!(body.line_spacing, spacing);
    assert_eq!(body.alignment, Alignment::Justify);
    assert_eq!(body.columns, 0);
    assert_eq!(PageSetup::from_json(&settings["pageSetup"]).columns, 2);
}

#[test]
fn a_damaged_chapter_is_named_and_the_others_come_over() {
    let former = Former::new();
    fs::write(former.path().join(WRITING), "not a chapter").unwrap();
    former.change(
        TABLES,
        "UPDATE blocks SET marks = x'ff' WHERE block_id = \
         (SELECT block_id FROM blocks WHERE type = 'paragraph' ORDER BY position LIMIT 1)",
    );
    let imported = former.import().unwrap();
    assert_eq!(imported.chapters, 2);
    let missing = [(PathBuf::from(WRITING), StoreError::NotASanatFile)];
    assert_eq!(imported.missing_chapters, missing);
    let [(chapter, left_out)] = &imported.incomplete_chapters[..] else {
        panic!("{:?}", imported.incomplete_chapters);
    };
    assert_eq!(chapter, Path::new(TABLES));
    assert!(matches!(left_out[..], [LeftOut::Formatting(_)]));
    assert!(!former.new_path().join(WRITING).exists());
}

#[test]
fn a_chapter_that_is_open_stops_the_whole_import() {
    let former = Former::new();
    let new = former.path().join("new.scribe");
    let open = DocumentStore::create(&new, &plain(&["open"]), &[]).unwrap();
    assert_eq!(former.import().err(), Some(StoreError::InUse));
    assert!(!former.new_path().exists());
    assert_eq!(DocumentStore::open(&new).err(), Some(StoreError::InUse));
    open.close().unwrap();
    assert_eq!(former.import().unwrap().chapters, 4);
    assert_eq!(former.document("new.scribe").plain_text(), "open");
}

#[test]
fn other_files_and_links_are_named_and_not_followed() {
    let former = Former::new();
    let root = former.path();
    fs::write(root.join("Part 2/map.png"), "x").unwrap();
    fs::write(root.join("notes.txt"), "x").unwrap();
    fs::write(root.join("lost.scribe-wal"), "x").unwrap();
    fs::write(root.join("Part 2/4 Tables.scribe-shm"), "").unwrap();
    fs::create_dir_all(root.join(".git/objects")).unwrap();
    fs::write(root.join(".git/objects/a.scribe"), "x").unwrap();
    let elsewhere = former.folder.file("elsewhere");
    fs::create_dir(&elsewhere).unwrap();
    fs::copy(samples().join("v1.scribe"), elsewhere.join("far.scribe")).unwrap();
    let is_linked = link_folder(&elsewhere, &root.join("far"));
    let imported = former.import().unwrap();
    assert_eq!(imported.chapters, 3);
    let others = [".git", "Part 2/map.png", "lost.scribe-wal", "notes.txt"];
    assert_eq!(imported.other_files, others.map(PathBuf::from));
    assert!(is_linked);
    assert_eq!(imported.links, [PathBuf::from("far")]);
    assert!(!former.new_path().join("far").exists());
    assert!(!former.new_path().join("notes.txt").exists());
}

#[cfg(unix)]
fn link_folder(target: &Path, link: &Path) -> bool {
    std::os::unix::fs::symlink(target, link).is_ok()
}

#[cfg(windows)]
fn link_folder(target: &Path, link: &Path) -> bool {
    let mut command = std::process::Command::new("cmd");
    command.args(["/d", "/c", "mklink", "/J"]);
    command
        .args([link, target])
        .output()
        .unwrap()
        .status
        .success()
}

#[test]
fn a_damaged_project_file_costs_only_the_settings() {
    let former = Former::new();
    former.change(
        PROJECT_FILE,
        "UPDATE settings SET value = '{' WHERE key = 'pageSetup'; \
         UPDATE settings SET value = '{\"styles\": [{\"name\": \"x\"}, 5]}' WHERE key = 'styles'; \
         INSERT INTO settings VALUES (x'01', 'acme', 'x'); \
         INSERT INTO settings VALUES (x'', 'acme/plain', '{\"a\": 1}');",
    );
    let imported = former.import().unwrap();
    let mut left_out = imported.left_out_settings;
    left_out.sort_by_key(ToString::to_string);
    let expected = [
        LeftOut::Styles(2),
        LeftOut::Setting("acme".to_owned()),
        LeftOut::Setting("pageSetup".to_owned()),
    ];
    assert_eq!(left_out, expected);
    assert_eq!(former.settings()["acme/plain"], json!("{\"a\": 1}"));

    for (bytes, problem) in [
        (&b"SQLite format 3\0"[..], StoreError::NotASanatFile),
        (b"{\"format\": ", StoreError::Unreadable(String::new())),
    ] {
        fs::remove_dir_all(former.new_path()).unwrap();
        fs::write(former.path().join(PROJECT_FILE), bytes).unwrap();
        let imported = former.import().unwrap();
        assert_eq!(imported.chapters, 3);
        let found = match imported.project_file_problem {
            Some(StoreError::Unreadable(_)) => StoreError::Unreadable(String::new()),
            found => found.unwrap(),
        };
        assert_eq!(found, problem);
        assert_eq!(former.settings(), Settings::new());
    }
}

#[test]
fn a_new_project_file_beside_old_chapters_is_taken_as_it_is() {
    let former = Former::new();
    let path = former.path().join(PROJECT_FILE);
    fs::remove_file(&path).unwrap();
    let settings = Settings::from([("language".to_owned(), json!("sv"))]);
    ProjectFile::create(&path, &former.work(), &settings, SettingsKind::Project).unwrap();
    former.import().unwrap();
    assert_eq!(former.settings(), settings);
}

#[test]
fn folders_that_cannot_be_imported_are_refused() {
    let former = Former::new();
    let work = former.work();
    let import = |from: &Path, to: &Path| import_project(from, to, &work, None).err();
    let exists = Some(StoreError::AlreadyExists);
    assert_eq!(import(&former.path(), &former.path()), exists);
    let empty = former.folder.file("empty");
    fs::create_dir(&empty).unwrap();
    assert_eq!(import(&former.path(), &empty), exists);
    let nothing = Some(StoreError::NotASanatFile);
    assert_eq!(import(&empty, &former.new_path()), nothing);
    let missing = Some(StoreError::Missing);
    let nowhere = former.folder.file("nowhere");
    assert_eq!(import(&nowhere, &former.new_path()), missing);
    assert_eq!(import(&former.path(), &nowhere.join("new")), missing);
    let inside = import(&former.path(), &former.path().join("Part 2/new"));
    assert!(matches!(inside, Some(StoreError::Unreachable(_))));
    assert!(!former.new_path().exists());
}

#[test]
fn settings_left_from_an_earlier_project_of_that_name_do_not_come_back() {
    let former = Former::new();
    let path = former.new_path().join(NEW_PROJECT_FILE);
    fs::create_dir(former.new_path()).unwrap();
    let earlier = Settings::from([("language".to_owned(), json!("de"))]);
    let mut file =
        ProjectFile::create(&path, &former.work(), &earlier, SettingsKind::Project).unwrap();
    fs::write(&path, "damaged").unwrap();
    let change = BTreeMap::from([("language".to_owned(), Some(json!("sv")))]);
    assert!(file.exchange(&change).is_err());
    drop(file);
    fs::remove_dir_all(former.new_path()).unwrap();
    former.import().unwrap();
    assert_eq!(former.settings()["language"], json!("fi"));
}
