use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use gpui::TestAppContext;

const SHOW: &str = "ctrl-alt-p";

impl Shelf {
    fn find_project(&mut self, keys: &str, typed: &str) {
        self.strike(keys);
        assert!(self.has("palette"));
        self.cx.simulate_input(typed);
        self.strike("enter");
    }
}

#[gpui::test]
fn projects_are_created_found_and_remembered(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.find_project(SHOW, "Novel");
    assert!(!shelf.has("palette"));
    shelf.enter_project("Novel");
    shelf.wait_for_title(Some("Untitled"));
    assert!(shelf.is_text_focused());
    shelf.cx.simulate_input("chapter");
    shelf.strike(SHOW);
    let titles: Vec<String> = shelf
        .offered_titles()
        .into_iter()
        .map(|row| row.0)
        .collect();
    assert_eq!(
        titles,
        [
            "Novel",
            "book",
            "Create project…",
            "Open project file…",
            "Open folder…",
            "New project from files…",
            "Import Obsidian vault…",
        ]
    );
    shelf.strike("escape");

    shelf.find_project(SHOW, "oo");
    shelf.enter_project("book");
    shelf.wait_for_title(Some("One"));
    assert_eq!(shelf.written(), "text");
    assert!(shelf.is_text_focused());

    shelf.find_project(SHOW, "novel");
    shelf.enter_project("Novel");
    shelf.wait_for_title(Some("Untitled"));
    assert_eq!(shelf.written(), "chapter");
    finish(&mut shelf);
}

#[gpui::test]
fn a_name_that_is_refused_can_be_changed_in_the_list(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.find_project(SHOW, "a/b");
    assert!(shelf.has("palette") && shelf.has("error"));
    shelf.cx.simulate_input("c");
    assert!(!shelf.has("error"));
    shelf.strike("ctrl-a");
    shelf.cx.simulate_input("ab");
    shelf.strike("enter");
    shelf.enter_project("ab");
    shelf.wait_for_title(Some("Untitled"));
    finish(&mut shelf);
}

#[gpui::test]
fn the_button_of_the_project_opens_the_list_and_another_folder_can_be_chosen(
    cx: &mut TestAppContext,
) {
    let folder = TestFolder::new();
    let other = folder.0.join("other");
    std::fs::create_dir_all(&other).unwrap();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.command("view.sidebar.toggle");
    shelf.point_and_click("tool-project");
    assert!(shelf.has("palette") && !shelf.has("Create project"));
    shelf.strike("escape");
    assert!(!shelf.has("palette") && shelf.is_text_focused());
    shelf.point_and_click("tool-project");
    shelf.will_choose(other.clone());
    shelf.strike("down down down enter");
    shelf.wait_for("the folder is open", |shelf| shelf.is_in(&other));
    finish(&mut shelf);
}
