use crate::menus::finish;
use crate::shelf::{Shelf, TestFolder};
use gpui::{TestAppContext, px};
use odist_core::edit::WordGoal;
use std::time::Duration;

const GOALS: &str = "workspace.goals";
const PROJECT_GOAL: &str = "workspace.projectGoal";
const PAUSE: Duration = Duration::from_secs(1);
const HEADING: &str = "settings-heading-Goals";

fn in_a_project(folder: &TestFolder, cx: &mut TestAppContext) -> Shelf {
    folder.write("One", "one two three four");
    folder.write("Two", "five six");
    let mut shelf = Shelf::in_main_window(folder, cx);
    shelf.open_book(folder);
    shelf.wait_for("the count", |shelf| shelf.has("4 words"));
    shelf
}

impl Shelf {
    fn wait_for_count(&mut self, what: &str, is_reached: impl FnMut(&mut Self) -> bool) {
        self.cx.executor().advance_clock(PAUSE);
        self.wait_for(what, is_reached);
    }

    fn type_goal(&mut self, digits: &str) {
        self.strike("ctrl-a");
        self.cx.simulate_input(digits);
        self.strike("enter");
    }

    fn chapter_goal(&mut self) -> Option<u32> {
        let goal = self.on_page(|page| WordGoal::of(page.document()));
        goal.map(WordGoal::words)
    }

    fn project_goal(&mut self) -> Option<u32> {
        let goal = self.cx.read(|cx| self.project.read(cx).word_goal());
        goal.map(WordGoal::words)
    }

    fn part_reached(&mut self, all: &'static str, reached: &'static str) -> f32 {
        let all = self.area(all).unwrap().size.width;
        let reached = self.area(reached).map_or(px(0.0), |area| area.size.width);
        reached / all
    }
}

#[gpui::test]
fn a_chapter_has_a_goal_that_the_status_bar_shows(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_project(&folder, cx);
    shelf.command(GOALS);
    assert!(shelf.has(HEADING) && shelf.has("chapter-4 words"));
    assert!(!shelf.has("chapter-progress"));
    shelf.type_goal("8");
    assert_eq!(shelf.chapter_goal(), Some(8));
    shelf.wait_for_count("the goal", |shelf| shelf.has("4 of 8 words"));
    assert!(shelf.has("chapter-4 of 8 words"));
    let part = shelf.part_reached("chapter-progress", "chapter-reached");
    assert!((part - 0.5).abs() < 0.02, "{part}");

    shelf.strike("escape");
    assert!(shelf.has(HEADING) && shelf.is_text_focused());
    shelf.cx.simulate_input("zero ");
    shelf.wait_for_count("the new count", |shelf| shelf.has("5 of 8 words"));
    shelf.strike("ctrl-z ctrl-z");
    assert_eq!(shelf.chapter_goal(), None);

    shelf.command(GOALS);
    assert!(!shelf.has(HEADING));
    finish(&mut shelf);
}

#[gpui::test]
fn an_emptied_field_is_no_goal_and_large_goals_are_grouped(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_project(&folder, cx);
    shelf.command(GOALS);
    for (typed, goal) in [
        ("2,000", Some(2_000)),
        ("80 000", Some(80_000)),
        ("", None),
        ("300", Some(300)),
        ("0", None),
    ] {
        shelf.strike("ctrl-a backspace");
        shelf.type_goal(typed);
        assert_eq!(shelf.chapter_goal(), goal, "{typed}");
    }
    shelf.strike("up up");
    assert_eq!(shelf.chapter_goal(), Some(200));
    shelf.wait_for_count("the goal", |shelf| shelf.has("4 of 200 words"));
    finish(&mut shelf);
}

#[gpui::test]
fn the_project_counts_open_and_closed_chapters(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_project(&folder, cx);
    assert_eq!(shelf.cx.read(|cx| shelf.project.read(cx).words()), None);
    shelf.command(PROJECT_GOAL);
    shelf.wait_for("all chapters are counted", |shelf| {
        shelf.has("project-6 words")
    });
    shelf.type_goal("12");
    assert_eq!(
        (shelf.project_goal(), shelf.chapter_goal()),
        (Some(12), None)
    );
    assert!(shelf.has("project-6 of 12 words") && shelf.has("chapter-4 words"));
    let part = shelf.part_reached("project-progress", "project-reached");
    assert!((part - 0.5).abs() < 0.02, "{part}");

    shelf.strike("escape");
    shelf.cx.simulate_input("zero ");
    shelf.wait_for_count("the new count", |shelf| shelf.has("project-7 of 12 words"));
    shelf.open("Two");
    shelf.strike("ctrl-end");
    shelf.cx.simulate_input(" seven");
    shelf.wait_for_count("the other chapter", |shelf| {
        shelf.has("project-8 of 12 words")
    });
    shelf.wait_until_saved();
    finish(&mut shelf);

    let mut again = Shelf::in_main_window(&folder, cx);
    again.open_book(&folder);
    assert_eq!(again.project_goal(), Some(12));
    again.command(PROJECT_GOAL);
    again.wait_for("the count", |shelf| shelf.has("project-8 of 12 words"));
    again.type_goal("");
    again.strike("ctrl-a backspace enter");
    assert_eq!(again.project_goal(), None);
    finish(&mut again);
}
