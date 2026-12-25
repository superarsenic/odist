use crate::shelf::{Shelf, TestFolder, copy_folder};
use gpui::TestAppContext;
use scribe_store::resolved_path;
use std::fs;
use std::path::Path;

const COPY: &str = "Make the copy and open it";

#[gpui::test]
fn an_older_project_is_opened_as_a_copy_at_its_former_chapter(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    fs::create_dir(folder.0.join("Büch copy")).unwrap();
    let mut shelf = Shelf::new(&folder, cx);
    let problem = shelf.open_sample_of_the_earlier_version(&folder);
    assert!(problem.title.contains("“Büch”"));
    assert!(problem.text.contains("“Büch copy 2”"));
    assert!(!folder.0.join("Büch copy 2").exists());
    let old = folder.0.join("Büch/project.scribe-project");
    let before = fs::read(&old).unwrap();
    shelf.choose(&problem, COPY);
    shelf.wait_for_title(Some("2 Writing and formatting"));
    assert!(shelf.is_in(&folder.0.join("Büch copy 2")));
    assert!(!shelf.has_problem());
    assert_eq!(fs::read(&old).unwrap(), before);
    shelf.finish_and_wait();
}

#[gpui::test]
fn an_older_project_without_a_project_file_is_offered_as_a_copy_too(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = Shelf::new(&folder, cx);
    shelf.open_sample_of_the_earlier_version(&folder);
    let old = folder.0.join("Büch");
    fs::remove_file(old.join("project.scribe-project")).unwrap();
    fs::write(old.join("notes.txt"), "words").unwrap();
    shelf.start_opening(old);
    let problem = shelf.wait_for_problem();
    shelf.choose(&problem, COPY);
    let left_out = shelf.wait_for_problem();
    assert!(left_out.title.contains("3 chapters"));
    assert!(left_out.text.contains("“notes.txt” was not copied."));
    shelf.wait_for("the copy opens", |shelf| shelf.title().is_some());
    shelf.finish_and_wait();
}

#[gpui::test]
fn an_older_project_left_alone_changes_nothing(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = Shelf::new(&folder, cx);
    let problem = shelf.open_sample_of_the_earlier_version(&folder);
    shelf.choose(&problem, "Not now");
    shelf.cx.run_until_parked();
    assert!(!folder.0.join("Büch copy").exists());
    assert_eq!(shelf.title(), None);
    shelf.finish_and_wait();
}

const PLACE_IN_THE_SAMPLES: &str = "/w/project/";

fn write_sample_with_newer_copies(folder: &TestFolder) {
    let samples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../scribe-store/tests/former/copies");
    let project = resolved_path(&folder.0).unwrap().join("Cloud");
    copy_folder(&samples.join("project"), &project);
    let copies = folder.0.join("former copies");
    fs::create_dir(&copies).unwrap();
    for entry in fs::read_dir(samples.join("copies")).unwrap() {
        let from = entry.unwrap().path();
        let name = from.file_name().unwrap().to_str().unwrap();
        let to = copies.join(name.replace(".journal", ".scribe-wal"));
        if name.ends_with(".origin") {
            let text = fs::read_to_string(&from).unwrap();
            let (numbers, original) = text.split_once('\n').unwrap();
            let original = original.strip_prefix(PLACE_IN_THE_SAMPLES).unwrap();
            let original = project.join(original);
            fs::write(to, format!("{numbers}\n{}", original.display())).unwrap();
        } else {
            fs::copy(&from, to).unwrap();
        }
    }
}

#[gpui::test]
fn newer_text_that_the_earlier_version_kept_apart_comes_over_and_is_told(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    write_sample_with_newer_copies(&folder);
    let mut shelf = Shelf::new(&folder, cx);
    shelf.start_opening(folder.0.join("Cloud"));
    let problem = shelf.wait_for_problem();
    shelf.choose(&problem, COPY);
    let told = shelf.wait_for_problem();
    assert!(told.text.contains("holds newer text"), "{}", told.text);
    shelf.wait_for("the copy opens", |shelf| shelf.title().is_some());
    shelf.finish_and_wait();
}
