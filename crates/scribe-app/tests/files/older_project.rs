use crate::shelf::{Shelf, TestFolder};
use gpui::TestAppContext;
use std::fs;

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
    shelf.wait_for_title(Some("4 Tables"));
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
