use crate::shelf::{Shelf, TestFolder};
use gpui::TestAppContext;
use sanat_app::files::Project;
use sanat_core::{NotePlace, PageSetup};
use sanat_store::{
    FORMER_PROJECT_FILE_NAME, PROJECT_FILE_NAME, ProjectFile, SettingChanges, Settings,
    SettingsKind,
};
use std::path::PathBuf;

const KIND: SettingsKind = SettingsKind::Project;

fn file_of(folder: &TestFolder) -> PathBuf {
    folder.book().join(PROJECT_FILE_NAME)
}

fn another_work_folder(folder: &TestFolder) -> PathBuf {
    folder.0.join("another computer")
}

fn setup_in_file(folder: &TestFolder) -> PageSetup {
    let file = ProjectFile::open(&file_of(folder), &another_work_folder(folder), KIND).unwrap();
    let settings = file.settings();
    settings
        .get("pageSetup")
        .map(PageSetup::from_json)
        .unwrap_or_default()
}

fn opened(folder: &TestFolder, cx: &mut TestAppContext) -> Shelf {
    let mut shelf = Shelf::new(folder, cx);
    shelf.open_book(folder);
    shelf
}

fn shown(shelf: &mut Shelf) -> (bool, NotePlace) {
    shelf.cx.run_until_parked();
    shelf.cx.read(|cx| {
        let chapter = shelf.project.read(cx).current().unwrap();
        let page = chapter.read(cx).view().read(cx).page();
        (page.paper().is_some(), page.note_place())
    })
}

fn change(shelf: &mut Shelf, change: impl FnOnce(&mut PageSetup)) {
    shelf.act(|project, _, cx| project.change_page_setup(change, cx));
}

#[gpui::test]
fn opening_a_folder_adds_no_file_until_a_setting_changes(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("One", "text");
    let mut shelf = opened(&folder, cx);
    assert_eq!(shown(&mut shelf), (true, NotePlace::EndOfChapter));
    shelf.close();
    shelf.wait_for_title(None);
    assert!(!file_of(&folder).exists());
    shelf.open("One");
    change(&mut shelf, |setup| setup.pageless = true);
    change(&mut shelf, |setup| setup.columns = 2);
    assert_eq!(shown(&mut shelf), (false, NotePlace::EndOfChapter));
    shelf.finish_and_wait();
    let kept = setup_in_file(&folder);
    assert_eq!((kept.pageless, kept.columns), (true, 2));
    let mut again = opened(&folder, cx);
    assert_eq!(shown(&mut again), (false, NotePlace::EndOfChapter));
    again.finish_and_wait();
}

#[gpui::test]
fn every_chapter_follows_the_page_setup_of_its_project(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("One", "text");
    folder.write("Two", "text");
    let mut shelf = opened(&folder, cx);
    shelf.open("Two");
    change(&mut shelf, |setup| {
        setup.note_place = NotePlace::FootOfPage;
    });
    assert_eq!(shown(&mut shelf), (true, NotePlace::FootOfPage));
    shelf.open("One");
    assert_eq!(shown(&mut shelf), (true, NotePlace::FootOfPage));
    shelf.start_opening(folder.book());
    shelf.wait_for("the project opens again", |shelf| {
        shelf.title().is_some() && shelf.cx.read(|cx| !shelf.project.read(cx).is_busy())
    });
    assert_eq!(shown(&mut shelf), (true, NotePlace::FootOfPage));
    shelf.finish_and_wait();
}

#[gpui::test]
fn a_page_setup_changed_in_another_window_is_taken_over(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("One", "text");
    let work = another_work_folder(&folder);
    let mut other = ProjectFile::create(&file_of(&folder), &work, &Settings::new(), KIND).unwrap();
    let mut shelf = opened(&folder, cx);
    let pageless = PageSetup {
        pageless: true,
        ..PageSetup::default()
    };
    let changes = SettingChanges::from([("pageSetup".to_owned(), Some(pageless.to_json()))]);
    other.exchange(&changes).unwrap();
    shelf.cx.deactivate_window();
    shelf.cx.update(|window, _| window.activate_window());
    shelf.wait_for("the other setup is shown", |shelf| !shown(shelf).0);
    shelf.finish_and_wait();
}

#[gpui::test]
fn a_damaged_project_file_is_left_alone(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("One", "text");
    std::fs::write(file_of(&folder), "damaged").unwrap();
    let mut shelf = opened(&folder, cx);
    shelf.wait_for_problem();
    assert!(!shelf.cx.read(|cx| shelf.project.read(cx).can_change_look()));
    change(&mut shelf, |setup| setup.pageless = true);
    assert!(shown(&mut shelf).0);
    shelf.finish_and_wait();
    let kept = std::fs::read_to_string(file_of(&folder)).unwrap();
    assert_eq!(kept, "damaged");
}

#[gpui::test]
fn pages_and_footnotes_are_switched_by_commands(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("One", "text");
    let mut shelf = Shelf::in_main_window(&folder, cx);
    shelf.open_book(&folder);
    shelf.cx.simulate_keystrokes("ctrl-alt-l");
    assert!(!shown(&mut shelf).0);
    shelf.cx.simulate_keystrokes("ctrl-alt-l");
    assert!(shown(&mut shelf).0);
    for (query, place) in [
        ("footnotes at the bottom", NotePlace::FootOfPage),
        ("reset the page setup", NotePlace::EndOfChapter),
    ] {
        shelf.cx.simulate_keystrokes("ctrl-shift-p");
        shelf.cx.simulate_input(query);
        shelf.cx.simulate_keystrokes("enter");
        assert_eq!(shown(&mut shelf), (true, place));
    }
    shelf.act(Project::finish);
    shelf.wait_for("everything is closed", |shelf| shelf.is_finished());
}

#[gpui::test]
fn a_project_file_with_the_former_name_stays_the_one_of_its_project(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("One", "text");
    let former = folder.book().join(FORMER_PROJECT_FILE_NAME);
    let setup = PageSetup {
        pageless: true,
        ..PageSetup::default()
    };
    let settings = Settings::from([("pageSetup".to_owned(), setup.to_json())]);
    ProjectFile::create(&former, &another_work_folder(&folder), &settings, KIND).unwrap();
    let mut shelf = opened(&folder, cx);
    assert_eq!(shown(&mut shelf), (false, NotePlace::EndOfChapter));
    change(&mut shelf, |setup| setup.columns = 2);
    shelf.finish_and_wait();
    assert!(!file_of(&folder).exists());
    let file = ProjectFile::open(&former, &another_work_folder(&folder), KIND).unwrap();
    let kept = PageSetup::from_json(&file.settings()["pageSetup"]);
    assert_eq!((kept.pageless, kept.columns), (true, 2));
}
