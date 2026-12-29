use crate::shelf::{Shelf, TestFolder, text_in};
use gpui::{KeyUpEvent, Keystroke, Modifiers, TestAppContext};
use odist_app::files::Project;
use odist_app::theme::Theme;
use odist_store::StoreError;
use odist_workspace::Switch;
use std::time::Duration;

impl Shelf {
    pub fn press(&mut self, keys: &'static str) {
        for key in keys.split(' ') {
            self.cx.simulate_keystrokes(key);
            let keystroke = Keystroke::parse(key).unwrap();
            self.cx.simulate_event(KeyUpEvent { keystroke });
        }
        self.cx.run_until_parked();
    }

    fn wait_for_words(&mut self, text: &'static str) {
        self.wait_for(text, |shelf| {
            shelf.cx.executor().advance_clock(Duration::from_millis(50));
            shelf.is_visible(text)
        });
    }

    fn type_text(&mut self, text: &str) {
        self.cx.simulate_input(text);
        self.cx.run_until_parked();
    }

    fn is_visible(&mut self, name: &'static str) -> bool {
        self.cx.debug_bounds(name).is_some()
    }

    fn wait_until_visible(&mut self, name: &'static str) {
        self.wait_for(name, |shelf| shelf.is_visible(name));
    }

    fn click(&mut self, name: &'static str) {
        let place = self.cx.debug_bounds(name).unwrap().center();
        self.cx.simulate_click(place, Modifiers::none());
        self.cx.run_until_parked();
    }

    fn window_title(&mut self) -> String {
        self.cx.window_title().unwrap_or_default()
    }

    fn is_on(&mut self, switch: Switch) -> bool {
        self.cx.read(|cx| {
            let settings = self.project.read(cx).settings();
            settings.unwrap().is_on(switch)
        })
    }
}

fn in_a_chapter(folder: &TestFolder, cx: &mut TestAppContext) -> Shelf {
    folder.write("One", "");
    let mut shelf = Shelf::in_main_window(folder, cx);
    shelf.open_book(folder);
    shelf
}

#[gpui::test]
fn typed_text_is_in_the_file_when_the_window_has_closed(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.type_text("precious");
    assert!(!shelf.cx.simulate_close());
    shelf.wait_for("the window closes", |shelf| shelf.is_finished());
    assert_eq!(text_in(&folder.chapter("One")), "precious");
    assert_eq!(cx.windows().len(), 0);
}

#[gpui::test]
fn cancelling_the_closing_keeps_the_window_and_everything_typed(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.break_disk(StoreError::DiskFull);
    shelf.type_text("precious");
    assert!(!shelf.cx.simulate_close());
    shelf.wait_until_visible("Keep it open");
    assert!(!shelf.cx.simulate_close());
    shelf.press("escape");
    assert!(!shelf.is_visible("Keep it open"));
    shelf.type_text(" wor");
    assert_eq!(shelf.text(), "precious wor");
    assert!(!shelf.is_finished());
    shelf.repair_disk();
    shelf.type_text("ds");
    shelf.cx.simulate_close();
    shelf.wait_for("the window closes", |shelf| shelf.is_finished());
    assert_eq!(text_in(&folder.chapter("One")), "precious words");
}

#[gpui::test]
fn a_problem_is_answered_with_the_keyboard_and_keeps_its_keys(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.break_disk(StoreError::DiskFull);
    shelf.type_text("precious");
    shelf.press("ctrl-w");
    shelf.wait_until_visible("Keep it open");
    shelf.press("x ctrl-n f2 tab tab tab tab shift-tab");
    assert_eq!(shelf.text(), "precious");
    assert!(shelf.is_visible("Keep it open"));
    shelf.press("enter");
    assert!(!shelf.is_visible("Keep it open"));
    assert_eq!(shelf.text(), "precious");
}

#[gpui::test]
fn a_new_chapter_is_named_and_then_written_in(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.press("ctrl-n");
    shelf.wait_until_visible("Rename");
    shelf.type_text("One");
    shelf.press("enter");
    shelf.wait_until_visible("error");
    shelf.press("ctrl-a");
    shelf.type_text("Two");
    assert!(!shelf.is_visible("error"));
    shelf.press("enter");
    shelf.wait_for_title(Some("Two"));
    shelf.wait_for("the dialog closes", |shelf| !shelf.is_visible("Rename"));
    shelf.type_text("text");
    assert_eq!(shelf.text(), "text");
    shelf.wait_for("the title of the window", |shelf| {
        shelf.window_title() == "Two — book"
    });
    shelf.press("f2");
    shelf.wait_until_visible("Rename");
    shelf.press("escape");
    assert_eq!(shelf.title().as_deref(), Some("Two"));
}

#[gpui::test]
fn the_window_starts_with_the_projects_and_opens_one_with_the_keyboard(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("One", "text");
    let mut shelf = Shelf::in_main_window(&folder, cx);
    shelf.act(Project::open_last_if_wanted);
    shelf.wait_until_visible("Create project");
    shelf.press("enter");
    shelf.wait_until_visible("error");
    shelf.type_text("Novel");
    shelf.press("enter");
    shelf.wait_for_title(Some("Untitled"));
    shelf.open_book(&folder);
    shelf.wait_for_title(Some("One"));
    shelf.command("app.welcome");
    shelf.wait_until_visible("recent-1");
    shelf.press("down enter");
    shelf.wait_for_title(Some("Untitled"));
    assert!(!shelf.is_visible("Create project"));
    shelf.command("app.welcome");
    shelf.press("x escape");
    assert_eq!(shelf.text(), "");
    shelf.type_text("y");
    assert_eq!(shelf.text(), "y");
}

#[gpui::test]
fn the_last_project_opens_at_once_when_the_start_screen_is_off(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.command("app.welcome");
    shelf.click("Show this when Odist starts");
    assert!(!shelf.is_on(Switch::WelcomeScreen));
    shelf.finish_and_wait();
    let mut again = Shelf::in_main_window(&folder, cx);
    again.act(Project::open_last_if_wanted);
    again.wait_for_title(Some("One"));
    assert!(!again.is_visible("Create project"));
}

#[gpui::test]
fn shortcuts_of_the_window_work_without_a_chapter(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = Shelf::in_main_window(&folder, cx);
    shelf.start_opening(folder.book());
    shelf.wait_until_visible("New chapter  Ctrl+N");
    shelf.press("ctrl-b ctrl-w ctrl-s f2");
    assert!(!shelf.is_visible("Rename"));
    shelf.press("enter");
    shelf.wait_until_visible("Rename");
}

#[gpui::test]
fn the_theme_and_the_status_bar_are_switched_and_remembered(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    let is_dark = |shelf: &mut Shelf| shelf.cx.read(|cx| Theme::of(cx).is_dark);
    let before = is_dark(&mut shelf);
    shelf.command("view.theme.toggle");
    assert_eq!(is_dark(&mut shelf), !before);
    shelf.finish_and_wait();
    let mut again = Shelf::in_main_window(&folder, cx);
    again.wait_for("the theme comes back", |shelf| is_dark(shelf) != before);
}

#[gpui::test]
fn the_status_bar_counts_words_and_tells_when_the_text_is_saved(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.type_text("three little words");
    shelf.wait_for_words("3 words");
    shelf.wait_until_visible("Saved");
    shelf.press("ctrl-shift-left");
    shelf.wait_for_words("1 of 3 words");
    shelf.break_disk(StoreError::DiskFull);
    shelf.type_text("x");
    shelf.wait_until_visible("Not saved");
}

#[gpui::test]
fn commands_are_found_by_a_part_of_their_name_and_run(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.type_text("text");
    shelf.press("ctrl-shift-p");
    assert!(shelf.is_visible("palette"));
    assert!(shelf.is_visible("entry-9"));
    shelf.type_text("new chap");
    assert!(!shelf.is_visible("entry-9"));
    shelf.press("enter");
    assert!(!shelf.is_visible("palette"));
    shelf.wait_until_visible("Rename");
    shelf.press("escape");
    shelf.press("ctrl-shift-p");
    shelf.type_text("bold");
    shelf.press("escape");
    assert!(!shelf.is_visible("palette"));
    shelf.type_text("!");
    assert_eq!(shelf.text(), "!");
    shelf.click("commands");
    assert!(shelf.is_visible("palette"));
    shelf.cx.simulate_click(
        gpui::point(gpui::px(5.0), gpui::px(500.0)),
        Modifiers::none(),
    );
    assert!(!shelf.is_visible("palette"));
}

#[gpui::test]
fn chapters_headings_and_paragraphs_are_reached_from_the_palette(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("Two", "second");
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.open("One");
    shelf.type_text("Intro");
    shelf.press("alt-t enter");
    shelf.type_text("body");
    shelf.press("enter");
    shelf.type_text("Chapter two");
    shelf.press("alt-2 enter");
    shelf.type_text("end");
    shelf.press("ctrl-shift-o down down up down enter");
    shelf.type_text("a");
    assert_eq!(shelf.text(), "Intro\nbody\naChapter two\nend");
    shelf.press("ctrl-shift-o");
    shelf.type_text("int");
    shelf.press("enter");
    shelf.type_text("b");
    assert_eq!(shelf.text(), "bIntro\nbody\naChapter two\nend");
    shelf.press("ctrl-p");
    shelf.type_text(":2");
    shelf.press("enter");
    shelf.type_text("c");
    assert_eq!(shelf.text(), "bIntro\ncbody\naChapter two\nend");
    shelf.press("ctrl-p");
    shelf.type_text("tw");
    shelf.press("enter");
    shelf.wait_for_title(Some("Two"));
    shelf.type_text("d");
    assert!(shelf.text().contains('d'));
}
