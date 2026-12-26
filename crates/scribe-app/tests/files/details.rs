use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use gpui::TestAppContext;
use scribe_app::files::Project;
use scribe_core::edit::{ChapterDetails, OwnField};
use scribe_store::DocumentStore;

const OPEN: &str = "ctrl-alt-i";

impl Shelf {
    fn details(&mut self) -> ChapterDetails {
        self.view(|view, _, _| ChapterDetails::of(view.page().document()))
    }

    fn call_the_author(&mut self, name: &str) {
        self.act(|project, _, _| project.settings().unwrap().set_author_name(name));
    }
}

fn details(title: &str, author: &str, own: &[(&str, &str)]) -> ChapterDetails {
    let field = |(name, value): &(&str, &str)| OwnField {
        name: (*name).to_owned(),
        value: (*value).to_owned(),
    };
    ChapterDetails {
        title: title.to_owned(),
        author: author.to_owned(),
        own: own.iter().map(field).collect(),
    }
}

#[gpui::test]
fn the_details_of_a_chapter_are_changed_in_a_window_and_undone_at_once(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.call_the_author("Ann");
    shelf.strike(OPEN);
    assert!(shelf.has("details-dialog"));
    shelf.cx.simulate_input("The start");
    shelf.point_and_click("Use my name");
    assert!(!shelf.has("Use my name"));
    shelf.point_and_click("Add a field");
    shelf.cx.simulate_input("Status");
    shelf.strike("tab");
    shelf.cx.simulate_input("Draft");
    shelf.point_and_click("Add a field");
    shelf.cx.simulate_input("Status");
    shelf.strike("tab");
    shelf.cx.simulate_input("Done");
    shelf.strike("enter");
    assert!(shelf.has("error"));
    assert_eq!(shelf.details(), ChapterDetails::default());
    shelf.point_and_click("remove-field-2");
    assert!(!shelf.has("error"));
    shelf.point_and_click("Save");
    assert!(!shelf.has("details-dialog"));
    let wanted = details("The start", "Ann", &[("Status", "Draft")]);
    assert_eq!(shelf.details(), wanted);

    shelf.strike(OPEN);
    assert!(shelf.has("field-value-1"));
    shelf.cx.simulate_input("not kept");
    shelf.strike("escape");
    assert!(!shelf.has("details-dialog"));
    assert_eq!(shelf.details(), wanted);
    shelf.strike("ctrl-z");
    assert_eq!(shelf.details(), ChapterDetails::default());
    shelf.strike("ctrl-y");
    assert_eq!(shelf.details(), wanted);
    let title = shelf.title().unwrap();
    finish(&mut shelf);
    let store = DocumentStore::open(&folder.chapter(&title)).unwrap();
    assert_eq!(ChapterDetails::of(store.document()), wanted);
}

#[gpui::test]
fn the_details_can_be_reached_and_saved_with_the_keyboard_alone(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.strike(OPEN);
    shelf.strike("tab");
    shelf.cx.simulate_input("Ben");
    shelf.strike("tab");
    shelf.press_and_release_enter();
    shelf.cx.simulate_input("Place");
    shelf.strike("tab");
    shelf.cx.simulate_input("Bay");
    shelf.strike("enter");
    assert!(!shelf.has("details-dialog"));
    assert_eq!(shelf.details(), details("", "Ben", &[("Place", "Bay")]));
    finish(&mut shelf);
}

#[gpui::test]
fn the_name_of_the_author_is_written_into_new_chapters(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.call_the_author("Ann Lee");
    assert_eq!(shelf.details(), ChapterDetails::default());
    shelf.act(Project::create_chapter);
    shelf.wait_for_title(Some("Untitled"));
    let wanted = details("", "Ann Lee", &[]);
    assert_eq!(shelf.details(), wanted);
    shelf.strike("escape ctrl-z");
    assert_eq!(shelf.details(), wanted);
    shelf.call_the_author("Ben");
    assert_eq!(shelf.details(), wanted);
    finish(&mut shelf);
}
