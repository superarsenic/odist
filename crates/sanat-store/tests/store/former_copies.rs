use crate::folder::Folder;
use crate::import::{HELD, hold_as_the_older_program_does};
use crate::import_project::{copy_folder, samples, state_of};
use sanat_core::Document;
use sanat_store::{
    DocumentStore, ImportedDocument, ImportedProject, StoreError, entries_of, import_document,
    import_project, resolved_path,
};
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const HELD_BY_CHILD: &str = "SANAT_COPY_HELD_BY_CHILD";
const PLACE_IN_THE_SAMPLES: &str = "/w/project/";
const CONFLICT: &str = "(conflict ";

struct Former {
    folder: Folder,
}

impl Former {
    fn new() -> Self {
        let former = Self {
            folder: Folder::new(),
        };
        copy_folder(&samples().join("copies/project"), &former.project());
        fs::create_dir(former.copies()).unwrap();
        for entry in fs::read_dir(samples().join("copies/copies")).unwrap() {
            let from = entry.unwrap().path();
            let name = from.file_name().unwrap().to_str().unwrap();
            let to = former
                .copies()
                .join(name.replace(".journal", ".scribe-wal"));
            if name.ends_with(".origin") {
                let text = fs::read_to_string(&from).unwrap();
                let (numbers, original) = text.split_once('\n').unwrap();
                let original = original.strip_prefix(PLACE_IN_THE_SAMPLES).unwrap();
                let original = former.project().join(original);
                fs::write(to, format!("{numbers}\n{}", original.display())).unwrap();
            } else {
                fs::copy(&from, to).unwrap();
            }
        }
        former
    }

    fn project(&self) -> PathBuf {
        let folder = resolved_path(&self.folder.0).unwrap();
        folder.join("Büch in the cloud")
    }

    fn copies(&self) -> PathBuf {
        self.folder.file("WorkingCopies")
    }

    fn new_project(&self) -> PathBuf {
        self.folder.file("new")
    }

    fn copy_of(&self, chapter: &str) -> PathBuf {
        let entries = fs::read_dir(self.copies()).unwrap();
        let mut files = entries.map(|entry| entry.unwrap().path());
        let origin = files.find(|file| {
            let is_origin = file.extension().is_some_and(|end| end == "origin");
            is_origin && fs::read_to_string(file).unwrap().ends_with(chapter)
        });
        origin.unwrap().with_extension("scribe")
    }

    fn import(&self) -> Result<ImportedProject, StoreError> {
        let state = || (state_of(&self.project()), state_of(&self.copies()));
        let before = state();
        let (work, copies) = (self.folder.file("work"), self.copies());
        let imported = import_project(&self.project(), &self.new_project(), &work, Some(&copies));
        assert!(state() == before, "a file of the older program changed");
        imported
    }

    fn import_chapter(&self, chapter: &str) -> Result<ImportedDocument, StoreError> {
        let before = state_of(&self.copies());
        let (work, copies) = (self.folder.file("work"), self.copies());
        let from = self.project().join(chapter);
        let to = self.folder.file("chapter.scribe");
        let imported = import_document(&from, &to, &work, Some(&copies));
        assert!(state_of(&self.copies()) == before);
        imported
    }

    fn document(&self, chapter: impl AsRef<Path>) -> Document {
        let store = DocumentStore::open(&self.new_project().join(chapter)).unwrap();
        store.document().clone()
    }

    fn text(&self, chapter: impl AsRef<Path>) -> String {
        self.document(chapter).plain_text()
    }
}

fn older_versions(imported: &ImportedProject, chapter: &str) -> Vec<PathBuf> {
    let mut later = imported.later_texts.iter();
    let later = later.find(|later| later.chapter == Path::new(chapter));
    let older = later.unwrap().older_versions.iter();
    older.map(|(path, _)| path.clone()).collect()
}

#[test]
fn text_that_never_reached_the_cloud_folder_is_imported_and_named() {
    let former = Former::new();
    let imported = former.import().unwrap();
    let mut later: Vec<&Path> = imported
        .later_texts
        .iter()
        .map(|one| &*one.chapter)
        .collect();
    later.sort();
    let expected = [
        "Part/away.scribe",
        "crashed.scribe",
        "deleted.scribe",
        "elsewhere.scribe",
    ];
    assert_eq!(later, expected.map(Path::new));
    assert_eq!(former.text("crashed.scribe"), "One later");
    assert_eq!(former.text("Part/away.scribe"), "Seven later");
    assert_eq!(former.text("elsewhere.scribe"), "Three here");
    assert_eq!(former.text("deleted.scribe"), "Four later and more");
    for (chapter, text) in [
        ("crashed.scribe", "One"),
        ("Part/away.scribe", "Seven"),
        ("elsewhere.scribe", "Three there"),
    ] {
        let older = older_versions(&imported, chapter);
        let [older] = &older[..] else {
            panic!("{older:?}");
        };
        assert_eq!(older.parent(), Path::new(chapter).parent());
        assert!(older.to_str().unwrap().contains(CONFLICT), "{older:?}");
        assert_eq!(former.text(older), text);
        assert_ne!(former.document(older).id(), former.document(chapter).id());
    }
    assert!(older_versions(&imported, "deleted.scribe").is_empty());
    assert_eq!(imported.chapters, 9);
    assert_eq!(imported.copy_problems, []);
    assert_eq!(imported.unknown_copies, [] as [PathBuf; 0]);
    assert_eq!(imported.missing_chapters, []);
}

#[test]
fn copies_without_later_text_change_nothing() {
    let former = Former::new();
    former.import().unwrap();
    assert_eq!(former.text("published.scribe"), "Two later");
    assert_eq!(former.text("untouched.scribe"), "Six");
    let names = entries_of(&former.new_project()).unwrap().into_iter();
    let names: Vec<String> = names.map(|entry| entry.name).collect();
    assert!(!names.iter().any(|name| name.starts_with("gone")));
    let conflicts = names.iter().filter(|name| name.contains(CONFLICT));
    assert_eq!(conflicts.count(), 2);
}

#[test]
fn a_crash_right_after_writing_back_leaves_no_later_text() {
    let former = Former::new();
    let origin = former.copy_of("published.scribe").with_extension("origin");
    let text = fs::read_to_string(&origin).unwrap();
    fs::write(&origin, text.replacen("2 ", "1 ", 1)).unwrap();
    let imported = former.import_chapter("published.scribe").unwrap();
    assert_eq!(imported.later_text, None);
}

#[test]
fn a_single_chapter_brings_its_later_text() {
    let former = Former::new();
    let imported = former.import_chapter("elsewhere.scribe").unwrap();
    let later = imported.later_text.unwrap();
    let text = |path: &Path| {
        let store = DocumentStore::open(path).unwrap();
        store.document().plain_text()
    };
    assert_eq!(text(&later.chapter), "Three here");
    assert_eq!(later.older_versions.len(), 1);
    assert_eq!(text(&later.older_versions[0].0), "Three there");
    let gone = former.folder.file("none.scribe");
    let work = former.folder.file("work");
    let copies = former.copies();
    let missing = import_document(
        &former.project().join("gone.scribe"),
        &gone,
        &work,
        Some(&copies),
    );
    assert_eq!(missing.err(), Some(StoreError::Missing));
    let without = import_document(&former.project().join("crashed.scribe"), &gone, &work, None);
    assert_eq!(without.unwrap().later_text, None);
    assert_eq!(text(&gone), "One");
}

#[test]
fn a_damaged_original_is_replaced_by_its_copy() {
    let former = Former::new();
    fs::write(former.project().join("published.scribe"), "damaged").unwrap();
    let imported = former.import().unwrap();
    assert_eq!(former.text("published.scribe"), "Two later");
    let mut later = imported.later_texts.iter();
    let later = later.find(|one| one.chapter == Path::new("published.scribe"));
    let problem = later.unwrap().original_problem.clone();
    assert_eq!(problem, Some(StoreError::NotASanatFile));
    assert!(older_versions(&imported, "published.scribe").is_empty());
}

#[test]
fn copies_that_cannot_be_read_or_placed_are_named() {
    let former = Former::new();
    fs::write(former.copy_of("crashed.scribe"), "damaged").unwrap();
    fs::write(former.copy_of("deleted.scribe"), "damaged").unwrap();
    let lost = former.copy_of("elsewhere.scribe");
    fs::write(lost.with_extension("origin"), "damaged").unwrap();
    let aside = former.copies().join("1.scribe.2.damaged");
    fs::write(&aside, "").unwrap();
    let imported = former.import().unwrap();
    let problem = |chapter: &str| (PathBuf::from(chapter), StoreError::NotASanatFile);
    assert_eq!(imported.copy_problems, [problem("crashed.scribe")]);
    assert_eq!(imported.missing_chapters, [problem("deleted.scribe")]);
    let mut unknown = [lost, aside];
    unknown.sort();
    assert_eq!(imported.unknown_copies, unknown);
    assert_eq!(former.text("crashed.scribe"), "One");
    assert_eq!(former.text("elsewhere.scribe"), "Three there");
}

#[test]
#[cfg_attr(
    target_os = "macos",
    ignore = "the older program was never made for macOS"
)]
fn a_chapter_that_is_open_in_the_older_program_stops_the_import() {
    if let Some(path) = std::env::var_os(HELD_BY_CHILD) {
        hold_as_the_older_program_does(path.as_ref());
        return;
    }
    let former = Former::new();
    let mut program = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "--nocapture"])
        .arg("former_copies::a_chapter_that_is_open_in_the_older_program_stops_the_import")
        .env(HELD_BY_CHILD, former.copy_of("untouched.scribe"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let orders = program.stdin.take().unwrap();
    let mut answers = BufReader::new(program.stdout.take().unwrap()).lines();
    assert!(answers.any(|line| line.unwrap() == HELD));
    let (work, copies) = (former.folder.file("work"), former.copies());
    let new = former.new_project();
    let refused = import_project(&former.project(), &new, &work, Some(&copies));
    assert_eq!(refused.err(), Some(StoreError::InUse));
    assert!(!new.exists());
    drop(orders);
    answers.for_each(drop);
    assert!(program.wait().unwrap().success());
    assert_eq!(former.import().unwrap().chapters, 9);
}

#[test]
fn a_folder_without_copies_is_no_obstacle() {
    let former = Former::new();
    fs::remove_dir_all(former.copies()).unwrap();
    let (work, copies) = (former.folder.file("work"), former.copies());
    let imported = import_project(
        &former.project(),
        &former.new_project(),
        &work,
        Some(&copies),
    );
    assert_eq!(imported.unwrap().chapters, 5);
    assert!(!copies.exists());
}

#[test]
fn a_copy_whose_journal_is_damaged_is_named() {
    let former = Former::new();
    let copy = former.copy_of("crashed.scribe");
    let journal = copy.with_extension("scribe-wal");
    let mut bytes = fs::read(&journal).unwrap();
    let middle = bytes.len() / 2;
    bytes[40..middle].fill(0xff);
    fs::write(&journal, bytes).unwrap();
    let imported = former.import().unwrap();
    let named = imported
        .copy_problems
        .iter()
        .any(|(chapter, _)| chapter == Path::new("crashed.scribe"));
    assert!(named, "{imported:?}");
    assert_eq!(former.text("crashed.scribe"), "One");
}
