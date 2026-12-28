use crate::menus::finish;
use crate::shelf::{Shelf, TestFolder};
use gpui::{TestAppContext, px, size};
use odist_app::keys::Keys;
use odist_core::edit::extension_values;
use serde_json::{Value, json};
use std::time::Duration;

const GOALS: &str = include_str!("goals.odist-extension");
const ROW: &str = "extension-odist.goals";
const HEADING: &str = "settings-heading-Goals";
const TAB: &str = "tool-settingsExtension-Goals";
const CHAPTER_FIELD: &str = "Chapter-field-Word goal";
const PROJECT_FIELD: &str = "Project-field-Word goal";
const PAUSE: Duration = Duration::from_secs(1);

fn package(code: &str) -> String {
    let mut package: Value = serde_json::from_str(GOALS).unwrap();
    package["code"] = code.into();
    package.to_string()
}

fn with_extension(folder: &TestFolder, package: &str, cx: &mut TestAppContext) -> Shelf {
    folder.write("One", "one two three four");
    folder.write("Two", "five six");
    let mut shelf = Shelf::in_main_window(folder, cx);
    shelf.cx.simulate_resize(size(px(1300.0), px(850.0)));
    shelf.open_book(folder);
    shelf.wait_for("the count", |shelf| shelf.has("4 words"));
    shelf.command("app.extensions");
    shelf.enable_community();
    shelf.will_choose(folder.beside("own.odist-extension", package));
    shelf.point_and_click("Install from a file…");
    shelf
}

fn with_goals(folder: &TestFolder, cx: &mut TestAppContext) -> Shelf {
    let mut shelf = with_extension(folder, GOALS, cx);
    shelf.strike("escape");
    shelf
}

impl Shelf {
    fn choose_command(&mut self, title: &str) {
        self.strike("ctrl-shift-p");
        self.cx.simulate_input(title);
        self.strike("enter");
    }

    fn wait_for_count(&mut self, what: &str, is_reached: impl FnMut(&mut Self) -> bool) {
        self.cx.executor().advance_clock(PAUSE);
        self.wait_for(what, is_reached);
    }

    fn offers_command(&mut self) -> bool {
        self.cx.read(|cx| {
            let keys = cx.global::<Keys>();
            keys.title_of("extension.odist.goals.show").is_some()
        })
    }

    fn type_goal(&mut self, digits: &str) {
        self.strike("ctrl-a backspace");
        self.cx.simulate_input(digits);
        self.strike("enter");
    }

    fn chapter_goal(&mut self) -> Option<Value> {
        self.on_page(|page| {
            let values = extension_values(page.document(), "odist.goals");
            values.get("goal").cloned()
        })
    }

    fn project_goal(&mut self) -> Option<Value> {
        self.cx.read(|cx| {
            let values = self.project.read(cx).extension_values("odist.goals");
            values.get("goal").cloned()
        })
    }
}

#[gpui::test]
fn a_chapter_has_a_goal_that_can_be_undone(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_goals(&folder, cx);
    shelf.choose_command("Writing goals");
    assert!(shelf.has(HEADING) && shelf.has("Chapter-4 words"));
    shelf.type_goal("8");
    assert_eq!(shelf.chapter_goal(), Some(json!(8)));
    assert!(shelf.has("Chapter-4 of 8 words") && shelf.has("status-50% of goal"));
    let all = shelf.area("progress-4 of 8 words").unwrap().size.width;
    let reached = shelf.area("reached-4 of 8 words").unwrap().size.width;
    assert!((reached / all - 0.5).abs() < 0.02);

    shelf.strike("escape");
    assert!(shelf.has(HEADING) && shelf.is_text_focused());
    shelf.cx.simulate_input("zero ");
    shelf.wait_for_count("the new count", |shelf| shelf.has("Chapter-5 of 8 words"));
    shelf.strike("ctrl-z ctrl-z");
    assert_eq!(shelf.chapter_goal(), None);
    finish(&mut shelf);
}

#[gpui::test]
fn an_emptied_field_is_no_value_and_large_numbers_are_grouped(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_goals(&folder, cx);
    shelf.choose_command("Writing goals");
    for (typed, goal) in [
        ("2,000", Some(json!(2_000))),
        ("80 000", Some(json!(80_000))),
        ("", None),
        ("300", Some(json!(300))),
        ("0", None),
    ] {
        shelf.type_goal(typed);
        assert_eq!(shelf.chapter_goal(), goal, "{typed}");
    }
    shelf.strike("up up");
    assert_eq!(shelf.chapter_goal(), Some(json!(200)));
    finish(&mut shelf);
}

#[gpui::test]
fn the_project_counts_open_and_closed_chapters(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_goals(&folder, cx);
    assert_eq!(shelf.cx.read(|cx| shelf.project.read(cx).words()), None);
    shelf.choose_command("Writing goals");
    shelf.wait_for("all chapters are counted", |shelf| {
        shelf.has("Project-6 words")
    });
    shelf.point_and_click(PROJECT_FIELD);
    shelf.type_goal("12");
    assert_eq!(shelf.project_goal(), Some(json!(12)));
    assert_eq!(shelf.chapter_goal(), None);
    assert!(shelf.has("Project-6 of 12 words") && shelf.has("Chapter-4 words"));

    shelf.open("Two");
    shelf.strike("ctrl-end");
    shelf.cx.simulate_input(" seven");
    shelf.wait_for_count("the other chapter", |shelf| {
        shelf.has("Project-7 of 12 words") && shelf.has("Chapter-3 words")
    });
    shelf.wait_until_saved();
    finish(&mut shelf);

    let mut again = Shelf::in_main_window(&folder, cx);
    again.open_book(&folder);
    assert_eq!(again.project_goal(), Some(json!(12)));
    again.wait_for("the extension", |shelf| {
        shelf.choose_command("Writing goals");
        shelf.has("Project-7 of 12 words")
    });
    finish(&mut again);
}

#[gpui::test]
fn what_is_typed_counts_when_the_tab_is_left(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_goals(&folder, cx);
    shelf.choose_command("Writing goals");
    shelf.point_and_click(CHAPTER_FIELD);
    shelf.strike("ctrl-a");
    shelf.cx.simulate_input("40");
    shelf.strike("escape");
    assert_eq!(shelf.chapter_goal(), Some(json!(40)));
    finish(&mut shelf);
}

#[gpui::test]
fn turning_an_extension_off_takes_its_parts_away_and_keeps_its_values(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_goals(&folder, cx);
    shelf.choose_command("Writing goals");
    shelf.type_goal("8");
    assert!(shelf.has(TAB));
    shelf.command("app.extensions");
    shelf.point_and_click(ROW);
    shelf.strike("escape");
    assert!(!shelf.has(TAB) && !shelf.has(HEADING) && !shelf.has("status-50% of goal"));
    assert_eq!(shelf.chapter_goal(), Some(json!(8)));
    shelf.command("app.extensions");
    shelf.point_and_click(ROW);
    shelf.strike("escape");
    assert!(shelf.has("status-50% of goal") && shelf.has(TAB));
    finish(&mut shelf);
}

#[gpui::test]
fn an_extension_that_fails_is_stopped_with_a_message(cx: &mut TestAppContext) {
    for (code, is_at_start) in [
        ("while true do end", true),
        ("error('no')", true),
        (
            "odist.status(function() return 'here' end) \
             odist.command('show', 'Go now', function() while true do end end)",
            false,
        ),
    ] {
        let folder = TestFolder::new();
        let mut shelf = with_extension(&folder, &package(code), cx);
        if !is_at_start {
            shelf.strike("escape");
            assert!(shelf.has("status-here") && shelf.offers_command());
            shelf.choose_command("Go now");
        }
        shelf.wait_for("the message", |shelf| shelf.has("OK"));
        shelf.point_and_click("OK");
        assert!(!shelf.has("status-here") && !shelf.has("OK"), "{code}");
        assert!(!shelf.offers_command(), "{code}");
        finish(&mut shelf);
    }
}
