use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use gpui::TestAppContext;
use odist_app::files::{Problem, ProjectEvent};

const SCREEN: &str = "Create project";
const SHOW: &str = "app.welcome";

impl Shelf {
    fn project_name(&mut self) -> String {
        self.cx.read(|cx| {
            let folder = self.project.read(cx).folder().unwrap();
            folder.file_name().unwrap().to_string_lossy().into_owned()
        })
    }

    pub fn enter_project(&mut self, name: &str) {
        self.wait_for("the project is open", |shelf| {
            shelf.project_name() == name && !shelf.has(SCREEN)
        });
    }
}

#[gpui::test]
fn a_name_that_is_taken_is_refused_and_can_be_changed(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    for (typed, keeps_asking) in [("Novel", false), ("Novel", true)] {
        shelf.command(SHOW);
        shelf.point_and_click("project-name");
        shelf.cx.simulate_input(typed);
        shelf.strike("enter");
        if keeps_asking {
            assert!(shelf.has("error") && shelf.has(SCREEN));
        } else {
            shelf.enter_project("Novel");
        }
    }
    shelf.cx.simulate_input("2");
    assert!(!shelf.has("error"));
    shelf.strike("enter");
    shelf.enter_project("Novel2");
    shelf.wait_for_title(Some("Untitled"));
    assert!(shelf.is_text_focused());
    finish(&mut shelf);
}

#[gpui::test]
fn the_sample_project_opens_as_a_copy_that_can_be_changed(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.command(SHOW);
    shelf.point_and_click("Sample project");
    shelf.enter_project("Sample project");
    shelf.wait_for("the first chapter is open", |shelf| {
        shelf.written().starts_with("Start here")
    });
    let (chapters, language, first, recent) = shelf.cx.read(|cx| {
        let project = shelf.project.read(cx);
        (
            project.chapters().len(),
            project.language(cx),
            project.folder().unwrap().to_owned(),
            project.recent_projects().first().cloned(),
        )
    });
    assert_eq!((chapters, language.as_str()), (10, "en-GB"));
    assert_eq!(recent.as_ref(), Some(&first));
    let before = shelf.written();
    shelf.strike("ctrl-z");
    assert_eq!(shelf.written(), before);
    shelf.cx.simulate_input("Mine ");
    assert!(shelf.written().starts_with("Mine Start here"));

    shelf.command("workspace.openSample");
    shelf.enter_project("Sample project 2");
    shelf.wait_for("the second copy is untouched", |shelf| {
        shelf.written().starts_with("Start here")
    });
    shelf.start_opening(first);
    shelf.enter_project("Sample project");
    shelf.wait_for("the first copy is as it was left", |shelf| {
        shelf.written().starts_with("Mine Start here")
    });
    finish(&mut shelf);
}

#[gpui::test]
fn messages_stay_above_the_screen_and_come_one_after_the_other(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.act(|_, _, cx| {
        for title in ["first", "second"] {
            cx.emit(ProjectEvent::Problem(Problem::plain(title, title)));
        }
    });
    assert!(shelf.has("problem-first") && !shelf.has("problem-second"));
    shelf.strike("escape");
    assert!(!shelf.has("problem-first") && shelf.has("problem-second"));
    shelf.strike("escape");
    assert!(!shelf.has("problem-second"));
    shelf.command(SHOW);
    shelf.act(|_, _, cx| cx.emit(ProjectEvent::Problem(Problem::plain("third", "third"))));
    assert!(shelf.has("problem-third") && shelf.has(SCREEN));
    shelf.strike("escape");
    assert!(!shelf.has("problem-third") && shelf.has(SCREEN));
    shelf.strike("escape");
    assert!(!shelf.has(SCREEN));
    finish(&mut shelf);
}

#[gpui::test]
fn recent_projects_are_removed_from_the_list_and_keep_their_files(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    let mut folders = vec![folder.book()];
    for name in ["Novel", "Diary"] {
        shelf.command(SHOW);
        shelf.point_and_click("project-name");
        shelf.cx.simulate_input(name);
        shelf.strike("enter");
        shelf.enter_project(name);
        folders.insert(
            0,
            shelf
                .cx
                .read(|cx| shelf.project.read(cx).folder().unwrap().to_owned()),
        );
    }
    let recent = |shelf: &mut Shelf| {
        shelf.cx.run_until_parked();
        shelf
            .cx
            .read(|cx| shelf.project.read(cx).recent_projects().to_vec())
    };
    shelf.wait_for("all projects are listed", |shelf| recent(shelf) == folders);
    shelf.command(SHOW);
    shelf.point_and_click("forget-1");
    assert!(shelf.has(SCREEN) && shelf.has("recent-1") && !shelf.has("recent-2"));
    assert_eq!(recent(&mut shelf), [folders[0].clone(), folders[2].clone()]);
    assert_eq!(shelf.project_name(), "Diary");
    shelf.strike("delete");
    assert_eq!(recent(&mut shelf), [folders[0].clone()]);
    shelf.strike("delete");
    assert!(recent(&mut shelf).is_empty() && !shelf.has("recent-0"));
    shelf.cx.simulate_input("typed");
    shelf.strike("backspace");
    assert!(shelf.has(SCREEN));
    assert!(folders.iter().all(|folder| folder.is_dir()));
    shelf.start_opening(folders[1].clone());
    shelf.enter_project("Novel");
    shelf.wait_for("an opened project is listed again", |shelf| {
        recent(shelf) == [folders[1].clone()]
    });
    finish(&mut shelf);
}

#[gpui::test]
fn the_import_menu_opens_and_closes_with_the_mouse_and_the_keys(cx: &mut TestAppContext) {
    const FILES: &str = "Word, LibreOffice, Markdown, JSON…";
    const VAULT: &str = "Obsidian vault…";
    let folder = TestFolder::new();
    let file = folder.beside("Road.md", "text\n");
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.command(SHOW);
    assert!(!shelf.has(FILES));
    shelf.point_and_click("Import…");
    assert!(shelf.has(FILES) && shelf.has(VAULT));
    shelf.point_and_click("Import…");
    assert!(!shelf.has(FILES) && shelf.has(SCREEN));
    shelf.point_and_click("Import…");
    shelf.strike("escape");
    assert!(!shelf.has(FILES) && shelf.has(SCREEN));
    shelf.press("enter");
    assert!(shelf.has(FILES));
    shelf.point_and_click("project-name");
    assert!(!shelf.has(FILES));
    shelf.cx.simulate_input("Typed");
    shelf.press("tab tab tab enter");
    assert!(shelf.has(VAULT));
    shelf.will_choose(file);
    shelf.press("down enter");
    shelf.enter_project("Typed");
    shelf.wait_for_title(Some("Road"));
    finish(&mut shelf);
}
