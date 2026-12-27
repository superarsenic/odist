use crate::shelf::{Shelf, TestFolder, text_in};
use gpui::TestAppContext;
use odist_app::files::{Project, ProjectEvent, SaveState};
use odist_store::DocumentStore;
use odist_workspace::ProjectPath;
use std::path::Path;

#[gpui::test]
fn a_chapter_is_written_closed_and_opened_again(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("One", "");
    let mut shelf = Shelf::new(&folder, cx);
    shelf.open_book(&folder);
    shelf.write("Salt");
    shelf.write(" and stone");
    shelf.wait_until_saved();
    assert_eq!(shelf.state(), SaveState::Saved);
    shelf.close();
    shelf.wait_for_title(None);
    assert_eq!(text_in(&folder.chapter("One")), "Salt and stone");
    shelf.open("One");
    assert_eq!(shelf.text(), "Salt and stone");
    shelf.finish_and_wait();
    assert!(!shelf.has_problem());
    assert_eq!(std::fs::read_dir(folder.book()).unwrap().count(), 1);
}

#[gpui::test]
fn closing_at_once_after_typing_loses_nothing(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("One", "");
    let mut shelf = Shelf::new(&folder, cx);
    shelf.open_book(&folder);
    for letter in 'a'..='z' {
        shelf.write_at_once(&letter.to_string());
    }
    shelf.finish_and_wait();
    let expected: String = ('a'..='z').collect();
    assert_eq!(text_in(&folder.chapter("One")), expected);
}

#[gpui::test]
fn text_typed_while_the_chapter_closes_is_saved_too(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("One", "");
    let mut shelf = Shelf::new(&folder, cx);
    shelf.open_book(&folder);
    shelf.write("before ");
    shelf.close();
    shelf.write_at_once("and during");
    shelf.wait_for_title(None);
    assert_eq!(text_in(&folder.chapter("One")), "before and during");
}

#[gpui::test]
fn quitting_without_closing_the_window_saves_everything(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("One", "");
    let mut shelf = Shelf::new(&folder, cx);
    shelf.open_book(&folder);
    shelf.write("last words");
    shelf.cx.cx.update(|cx| cx.shutdown());
    assert_eq!(text_in(&folder.chapter("One")), "last words");
}

#[gpui::test]
fn chapters_stay_open_beside_each_other_and_the_last_one_comes_back(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    for name in ["One", "Two", "Three"] {
        folder.write(name, name);
    }
    let mut shelf = Shelf::new(&folder, cx);
    shelf.open_book(&folder);
    assert_eq!(shelf.title().as_deref(), Some("One"));
    shelf.act(|project, window, cx| project.step(true, window, cx));
    shelf.wait_for_title(Some("Three"));
    shelf.act(|project, window, cx| project.step(false, window, cx));
    shelf.wait_for_title(Some("One"));
    shelf.act(|project, window, cx| project.step(false, window, cx));
    shelf.wait_for_title(Some("Two"));
    shelf.write("2: ");
    shelf.close();
    shelf.wait_for_title(Some("Three"));
    shelf.finish_and_wait();
    assert_eq!(text_in(&folder.chapter("Two")), "2: Two");
    let mut again = Shelf::new(&folder, cx);
    again.act(Project::open_last);
    again.wait_for("a chapter opens", |shelf| shelf.title().is_some());
    assert_eq!(again.title().as_deref(), Some("Three"));
    again.finish_and_wait();
}

#[gpui::test]
fn a_new_chapter_gets_a_free_name_and_can_be_renamed_while_open(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("Untitled", "first");
    let mut shelf = Shelf::new(&folder, cx);
    shelf.open_book(&folder);
    shelf.act(Project::create_chapter);
    shelf.wait_for_title(Some("Untitled 2"));
    let from = folder.chapter("Untitled 2");
    assert!(shelf.has_heard(&ProjectEvent::Named(from.clone())));
    shelf.write("Salt");
    let rename = |shelf: &mut Shelf, name: &str| {
        let project = shelf.project.clone();
        let task = shelf.cx.update(|window, cx| {
            project.update(cx, |project, cx| project.rename(&from, name, window, cx))
        });
        shelf.finish_task(task)
    };
    for refused in ["", ".a", "a/b", "Untitled"] {
        assert!(rename(&mut shelf, refused).is_err(), "{refused}");
    }
    assert_eq!(rename(&mut shelf, " Büch.odist "), Ok(()));
    shelf.write(" and stone");
    assert_eq!(shelf.title().as_deref(), Some("Büch"));
    shelf.act(|project, _, _| assert_eq!(project.chapters().len(), 2));
    shelf.finish_and_wait();
    assert!(!from.exists());
    let store = DocumentStore::open(&folder.chapter("Büch")).unwrap();
    assert_eq!(store.document().plain_text().trim_end(), "Salt and stone");
    assert_eq!(store.log().unwrap().len(), 2);
}

#[gpui::test]
fn a_copy_holds_the_newest_text_and_the_chapter_stays_open(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("One", "");
    let mut shelf = Shelf::new(&folder, cx);
    shelf.open_book(&folder);
    shelf.write("Salt");
    shelf.will_choose(folder.0.join("Copy"));
    shelf.act(Project::save_copy);
    shelf.wait_for("the copy", |shelf| !shelf.messages().is_empty());
    shelf.write("!");
    assert_eq!(text_in(&folder.0.join("Copy.odist")), "Salt");
    assert_eq!(shelf.title().as_deref(), Some("One"));
    shelf.finish_and_wait();
    assert_eq!(text_in(&folder.chapter("One")), "Salt!");
}

#[gpui::test]
fn projects_are_created_opened_and_remembered(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("One", "");
    let mut shelf = Shelf::new(&folder, cx);
    shelf.open_book(&folder);
    shelf.write("kept");
    let novel = folder.0.join("Odist").join("Novel");
    shelf.act(|project, window, cx| {
        for refused in ["", "a/b", "."] {
            assert!(project.create_project(refused, window, cx).is_err());
        }
        project.create_project(" Novel ", window, cx).unwrap();
    });
    shelf.wait_for_title(Some("Untitled"));
    assert_eq!(text_in(&folder.chapter("One")), "kept");
    shelf.will_choose(folder.book());
    shelf.act(Project::choose_folder);
    shelf.wait_for_title(Some("One"));
    let expected = [folder.book(), novel];
    shelf.wait_for("both projects are known", |shelf| {
        shelf
            .cx
            .read(|cx| shelf.project.read(cx).recent_projects() == expected)
    });
    shelf.finish_and_wait();
}

#[gpui::test]
fn the_sample_project_opens_with_its_pictures(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = Shelf::new(&folder, cx);
    shelf.act(Project::open_sample);
    shelf.wait_for_title(Some("1 Start here"));
    shelf.open("5 Pictures, links and footnotes");
    shelf.wait_for("a picture is ready", |shelf| {
        let project = shelf.project.clone();
        shelf.cx.update(|window, cx| {
            window.draw(cx).clear(cx);
            let chapter = project.read(cx).current().unwrap();
            chapter.read(cx).view().read(cx).pictures_ready() > 0
        })
    });
    shelf.finish_and_wait();
    assert!(!shelf.has_problem());
}

#[gpui::test]
fn a_project_is_opened_by_any_of_its_files(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("One", "");
    let mut shelf = Shelf::new(&folder, cx);
    shelf.act(Project::open_sample);
    shelf.wait_for_title(Some("1 Start here"));
    let sample = folder.0.join("Odist").join("Sample project");
    let deeper = sample.join("Part").join("4 Tables.odist");
    std::fs::create_dir(sample.join("Part")).unwrap();
    std::fs::rename(sample.join("4 Tables.odist"), &deeper).unwrap();

    shelf.will_choose(folder.chapter("One"));
    shelf.act(Project::choose_project_file);
    shelf.wait_for_title(Some("One"));
    assert!(shelf.is_in(&folder.book()));
    shelf.will_choose(deeper);
    shelf.act(Project::choose_project_file);
    shelf.wait_for_title(Some("4 Tables"));
    assert!(shelf.is_in(&sample));

    shelf.open_book(&folder);
    shelf.will_choose(sample.join("project.odist-project"));
    shelf.act(Project::choose_project_file);
    shelf.wait_for("the sample is open", |shelf| shelf.is_in(&sample));
    assert!(!shelf.has_problem());

    let other = folder.0.join("notes.txt");
    std::fs::write(&other, "").unwrap();
    shelf.will_choose(other);
    shelf.act(Project::choose_project_file);
    let problem = shelf.wait_for_problem();
    assert!(problem.title.contains("does not belong"));
    assert!(shelf.is_in(&sample));
    shelf.finish_and_wait();
}

fn rename(shelf: &mut Shelf, from: &Path, name: &str) -> Result<(), String> {
    let (project, from) = (shelf.project.clone(), from.to_owned());
    let task = shelf.cx.update(|window, cx| {
        project.update(cx, |project, cx| project.rename(&from, name, window, cx))
    });
    shelf.finish_task(task)
}

#[gpui::test]
fn a_name_that_is_taken_is_refused_and_a_new_chapter_avoids_it(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("One", "new");
    folder.write("Two", "");
    let mut shelf = Shelf::new(&folder, cx);
    shelf.open_book(&folder);
    let chapter = ProjectPath::new("Two.odist").unwrap();
    shelf.act(move |project, _, _| {
        assert_eq!(project.chapter_named("two"), Some(chapter.clone()));
        assert_eq!(project.chapter_named("Two.odist"), Some(chapter));
    });
    let two = folder.chapter("Two");
    assert!(rename(&mut shelf, &two, "One").is_err());
    assert_eq!(rename(&mut shelf, &two, "Untitled"), Ok(()));
    assert!(folder.chapter("Untitled").exists() && !two.exists());
    shelf.act(Project::create_chapter);
    shelf.wait_for_title(Some("Untitled 2"));
    assert!(folder.chapter("Untitled 2").exists());
    shelf.finish_and_wait();
}
