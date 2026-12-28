use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use gpui::{TestAppContext, px, size};
use odist_core::edit::{self, ChangeKind};

const REVIEW: &str = "app.extensions.review";
const TRACK: &str = "editor.change.track";
const SHOW: &str = "editor.change.show";
const FIRST_ROW: &str = "change-row-1";
const SECOND_ROW: &str = "change-row-2";

fn tracked(folder: &TestFolder, cx: &mut TestAppContext) -> Shelf {
    let mut shelf = in_a_chapter(folder, cx);
    shelf.cx.simulate_resize(size(px(1500.0), px(900.0)));
    shelf.command(REVIEW);
    shelf.command(TRACK);
    shelf
}

fn changes(shelf: &mut Shelf) -> Vec<(ChangeKind, String)> {
    shelf.view(|view, _, _| {
        let changes = view.page().tracked_changes();
        let changes = changes
            .iter()
            .map(|change| (change.kind, change.text.clone()));
        changes.collect()
    })
}

fn inserted(text: &str) -> (ChangeKind, String) {
    (ChangeKind::Insertion, text.to_owned())
}

fn deleted(text: &str) -> (ChangeKind, String) {
    (ChangeKind::Deletion, text.to_owned())
}

fn shows_accepted(shelf: &mut Shelf) -> bool {
    shelf.view(|view, _, _| view.page().shows_accepted())
}

fn laid_out(shelf: &mut Shelf) -> String {
    shelf.view(|view, _, _| {
        let document = view.page().layout().document();
        let blocks = document.body_blocks();
        blocks
            .filter_map(|block| Some(block.text()?.as_str().to_owned()))
            .collect()
    })
}

#[gpui::test]
fn writing_is_tracked_only_after_it_is_turned_on(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.command(TRACK);
    shelf.strike("escape end");
    shelf.cx.simulate_input(" one");
    assert!(!shelf.view(|view, _, _| view.page().tracks_changes()));
    shelf.command(REVIEW);
    shelf.cx.simulate_input(" two");
    assert!(changes(&mut shelf).is_empty(), "the chapter does not track");
    shelf.command(TRACK);
    shelf.cx.simulate_input(" three");
    shelf.strike("home ctrl-delete");
    assert_eq!(changes(&mut shelf), [deleted("text"), inserted(" three")]);
    assert_eq!(shelf.written(), "text one two three");
    finish(&mut shelf);
}

#[gpui::test]
fn a_change_is_accepted_or_rejected_at_the_caret_or_all_at_once(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = tracked(&folder, cx);
    shelf.strike("end");
    shelf.cx.simulate_input(" new");
    shelf.command("editor.change.reject");
    assert_eq!(shelf.written(), "text");
    shelf.cx.simulate_input(" new");
    shelf.command("editor.change.accept");
    assert!(changes(&mut shelf).is_empty());
    assert_eq!(shelf.written(), "text new");

    shelf.strike("ctrl-a");
    shelf.cx.simulate_input("other");
    assert_eq!(changes(&mut shelf).len(), 2);
    shelf.command("editor.change.rejectAll");
    assert_eq!(shelf.written(), "text new");
    shelf.strike("ctrl-z");
    shelf.command("editor.change.acceptAll");
    assert_eq!(shelf.written(), "other");
    assert!(changes(&mut shelf).is_empty());
    finish(&mut shelf);
}

#[gpui::test]
fn the_comments_tab_lists_changes_and_resolves_them(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = tracked(&folder, cx);
    shelf.strike("end");
    shelf.cx.simulate_input(" new");
    shelf.strike("home ctrl-delete");
    shelf.command("editor.comment.list");
    assert_eq!(shelf.tab(), "Comments");
    let tracks = |shelf: &mut Shelf| shelf.view(|view, _, _| view.page().tracks_changes());
    let button = shelf.area("action-editor.comment.add").unwrap();
    let switch = shelf.area("switch-Track changes").unwrap();
    assert!((button.center().y - switch.center().y).abs() <= px(1.0));
    shelf.point_and_click("switch-Track changes");
    assert!(!tracks(&mut shelf));
    shelf.point_and_click("switch-Track changes");
    assert!(tracks(&mut shelf));
    assert!(shelf.has(FIRST_ROW) && shelf.has(SECOND_ROW));
    shelf.point_and_click(SECOND_ROW);
    shelf.point_and_click("action-editor.change.accept");
    assert_eq!(changes(&mut shelf), [deleted("text")]);
    shelf.point_and_click(FIRST_ROW);
    shelf.point_and_click("action-editor.change.reject");
    assert!(changes(&mut shelf).is_empty() && !shelf.has(FIRST_ROW));
    assert_eq!(shelf.written(), "text new");
    finish(&mut shelf);
}

#[gpui::test]
fn the_accepted_text_is_shown_until_escape_a_click_or_writing(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = tracked(&folder, cx);
    shelf.strike("end");
    shelf.cx.simulate_input(" new");
    shelf.strike("home ctrl-delete");
    let is_whole = |shelf: &mut Shelf| laid_out(shelf) == "text new" && !shows_accepted(shelf);
    for leave in ["escape", "right", "ctrl-z"] {
        shelf.command(SHOW);
        assert!(shows_accepted(&mut shelf), "{leave}");
        assert_eq!(laid_out(&mut shelf), " new");
        assert_eq!(shelf.written(), "text new", "the chapter was changed");
        shelf.strike(leave);
        assert!(is_whole(&mut shelf), "{leave}");
    }
    shelf.strike("ctrl-y");
    shelf.command(SHOW);
    shelf.command(SHOW);
    assert!(is_whole(&mut shelf));
    shelf.command(SHOW);
    shelf.cx.simulate_input("X");
    assert!(!shows_accepted(&mut shelf));
    assert_eq!(laid_out(&mut shelf), shelf.written());
    finish(&mut shelf);
}

#[gpui::test]
fn a_second_view_tracks_and_shows_the_same_changes(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = tracked(&folder, cx);
    shelf.command("view.split.right");
    shelf.strike("end");
    shelf.cx.simulate_input(" new");
    assert_eq!(changes(&mut shelf), [inserted(" new")]);
    finish(&mut shelf);
}

#[gpui::test]
fn a_chapter_keeps_its_changes_and_offers_review_when_it_is_off(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = tracked(&folder, cx);
    shelf.strike("end");
    shelf.cx.simulate_input(" new");
    shelf.command(REVIEW);
    assert_eq!(changes(&mut shelf), [inserted(" new")]);
    shelf.cx.simulate_input(" untracked");
    let accepted = shelf.view(|view, _, _| {
        let document = edit::accepted(view.page().document());
        document
            .first_block()
            .unwrap()
            .text()
            .unwrap()
            .as_str()
            .to_owned()
    });
    assert_eq!(accepted, "text new untracked");
    finish(&mut shelf);

    let mut again = Shelf::in_main_window(&folder, cx);
    again.open_book(&folder);
    again.cx.simulate_resize(size(px(1500.0), px(900.0)));
    again.cx.run_until_parked();
    assert!(again.has("review-offer"));
    assert_eq!(changes(&mut again).len(), 1);
    finish(&mut again);
}

#[gpui::test]
fn an_export_says_that_changes_are_accepted(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = tracked(&folder, cx);
    shelf.command("workspace.exportChapter");
    shelf.wait_for("the preview", |shelf| shelf.has("export-1 page"));
    assert!(!shelf.has("export-changes"));
    shelf.strike("escape end");
    shelf.cx.simulate_input(" new");
    shelf.command("workspace.exportChapter");
    shelf.wait_for("the notice", |shelf| shelf.has("export-changes"));
    shelf.point_and_click("export-format-Word");
    shelf.wait_for("no notice", |shelf| !shelf.has("export-changes"));
    shelf.strike("escape");
    finish(&mut shelf);
}
