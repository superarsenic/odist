use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use gpui::{TestAppContext, px, size};
use odist_core::edit::Comment;
use odist_workspace::Switch;

const REVIEW: &str = "app.extensions.review";
const FIRST: &str = "comment-1";
const SECOND: &str = "comment-2";
const NEW: &str = "new-comment";
const FIELD: &str = "comment-field";
const REVISE: &str = "comment-New revision";
const WIDE: f32 = 1500.0;
const NARROW: f32 = 860.0;

fn in_a_wide_window(folder: &TestFolder, cx: &mut TestAppContext) -> Shelf {
    let mut shelf = in_a_chapter(folder, cx);
    shelf.cx.simulate_resize(size(px(WIDE), px(900.0)));
    shelf.command(REVIEW);
    shelf.strike("end");
    shelf.cx.simulate_input(" of the chapter");
    shelf.strike("ctrl-shift-left");
    shelf
}

fn comments(shelf: &mut Shelf) -> Vec<Comment> {
    shelf.cx.run_until_parked();
    shelf.cx.read(|cx| {
        let chapter = shelf.project.read(cx).current().unwrap().read(cx);
        chapter.view().read(cx).page().comments().to_vec()
    })
}

fn texts(shelf: &mut Shelf) -> Vec<String> {
    let comments = comments(shelf).into_iter();
    comments.map(|comment| comment.remark.text).collect()
}

fn remark(shelf: &mut Shelf, text: &str) {
    shelf.command("editor.comment.add");
    shelf.cx.run_until_parked();
    shelf.cx.simulate_input(text);
    shelf.strike("enter");
}

#[gpui::test]
fn a_comment_is_written_beside_the_page_without_changing_the_text(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_wide_window(&folder, cx);
    shelf.strike("ctrl-alt-n");
    assert!(shelf.has(NEW) && shelf.has(FIELD));
    shelf.cx.simulate_input("Which one?");
    shelf.strike("shift-enter");
    shelf.cx.simulate_input("The first?");
    shelf.strike("ctrl-b ctrl-enter");
    assert_eq!(texts(&mut shelf), ["Which one?\nThe first?"]);
    let comment = comments(&mut shelf).remove(0);
    assert_eq!((comment.start.offset.0, comment.end.offset.0), (12, 19));
    assert_eq!(shelf.written(), "text of the chapter");
    assert!(shelf.has(FIRST) && !shelf.has(NEW));

    shelf.strike("end");
    shelf.cx.simulate_input("!");
    assert_eq!(shelf.written(), "text of the chapter!");
    shelf.strike("ctrl-z ctrl-z");
    assert!(texts(&mut shelf).is_empty() && !shelf.has(FIRST));
    finish(&mut shelf);
}

#[gpui::test]
fn a_comment_is_answered_changed_resolved_and_deleted(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_wide_window(&folder, cx);
    remark(&mut shelf, "Why?");
    shelf.point_and_click("comment-Answer");
    shelf.cx.simulate_input("Because");
    shelf.point_and_click("comment-Answer");
    assert_eq!(comments(&mut shelf)[0].replies[0].text, "Because");

    shelf.command("editor.comment.change");
    shelf.cx.run_until_parked();
    shelf.strike("ctrl-a");
    shelf.cx.simulate_input("Why so?");
    shelf.strike("enter");
    assert_eq!(texts(&mut shelf), ["Why so?"]);

    shelf.point_and_click("comment-Resolve");
    assert!(comments(&mut shelf)[0].is_resolved && !shelf.has(FIRST));
    shelf.command("view.resolvedComments.toggle");
    assert!(shelf.has(FIRST));
    shelf.point_and_click("comment-Open again");
    assert!(!comments(&mut shelf)[0].is_resolved);
    shelf.command("editor.comment.delete");
    assert!(texts(&mut shelf).is_empty() && !shelf.has(FIRST));
    finish(&mut shelf);
}

#[gpui::test]
fn escape_gives_up_a_comment_and_nothing_empty_is_kept(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_wide_window(&folder, cx);
    shelf.command("editor.comment.add");
    assert!(shelf.has(NEW));
    shelf.strike("enter");
    assert!(shelf.has(NEW), "an empty comment was kept");
    shelf.cx.simulate_input("half");
    shelf.strike("escape");
    assert!(!shelf.has(NEW));
    shelf.cx.simulate_input("book");
    assert_eq!(shelf.written(), "text of the book");
    assert!(texts(&mut shelf).is_empty());
    finish(&mut shelf);
}

#[gpui::test]
fn a_comment_begun_is_kept_when_another_one_is_chosen(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_wide_window(&folder, cx);
    remark(&mut shelf, "last word");
    shelf.strike("home ctrl-shift-right");
    shelf.command("editor.comment.add");
    shelf.cx.run_until_parked();
    shelf.cx.simulate_input("half");
    shelf.point_and_click(FIRST);
    assert!(shelf.has(NEW), "the begun comment is lost");
    shelf.cx.simulate_input(" done");
    shelf.strike("enter");
    assert_eq!(texts(&mut shelf), ["half done", "last word"]);

    shelf.command("editor.comment.add");
    shelf.cx.run_until_parked();
    shelf.point_and_click(SECOND);
    assert!(!shelf.has(NEW));
    finish(&mut shelf);
}

#[gpui::test]
fn cards_stand_beside_each_other_without_overlap_and_can_be_hidden(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_wide_window(&folder, cx);
    remark(&mut shelf, "last word");
    shelf.strike("home ctrl-shift-right");
    remark(&mut shelf, "first word");
    assert_eq!(texts(&mut shelf), ["first word", "last word"]);
    let (first, second) = (shelf.area(FIRST).unwrap(), shelf.area(SECOND).unwrap());
    assert!(first.bottom() <= second.top(), "the cards overlap");
    assert_eq!(first.left(), second.left());
    assert!(first.right() <= px(WIDE));

    shelf.command("view.comments.toggle");
    assert!(!shelf.is_turned_on(Switch::Comments));
    assert!(!shelf.has(FIRST) && !shelf.has(SECOND));
    finish(&mut shelf);
}

#[gpui::test]
fn the_keyboard_goes_from_one_comment_to_the_next(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_wide_window(&folder, cx);
    remark(&mut shelf, "last word");
    shelf.strike("home ctrl-shift-right");
    remark(&mut shelf, "first word");
    let mut caret_after = |keys: &str| {
        shelf.strike(keys);
        shelf.cx.run_until_parked();
        shelf.cx.read(|cx| {
            let chapter = shelf.project.read(cx).current().unwrap().read(cx);
            chapter.view().read(cx).page().selection().caret.offset.0
        })
    };
    assert_eq!(caret_after("ctrl-alt-pagedown"), 12);
    assert_eq!(caret_after("ctrl-alt-pagedown"), 0);
    assert_eq!(caret_after("ctrl-alt-pageup"), 12);
    shelf.strike("ctrl-alt-enter");
    shelf.cx.simulate_input("Yes");
    shelf.strike("enter");
    let answered = comments(&mut shelf);
    assert_eq!(answered[1].replies[0].text, "Yes");
    assert!(answered[0].replies.is_empty());
    finish(&mut shelf);
}

#[gpui::test]
fn in_a_narrow_window_a_comment_opens_at_its_words(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_wide_window(&folder, cx);
    remark(&mut shelf, "last word");
    shelf.cx.simulate_resize(size(px(NARROW), px(900.0)));
    assert!(shelf.has(FIRST));
    shelf.strike("home");
    assert!(!shelf.has(FIRST));
    shelf.strike("end");
    assert!(shelf.has(FIRST));
    shelf.strike("escape");
    assert!(!shelf.has(FIRST));
    shelf.strike("home end");
    assert!(shelf.has(FIRST));
    finish(&mut shelf);
}

#[gpui::test]
fn a_comment_bears_the_name_of_its_author(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_wide_window(&folder, cx);
    shelf.act(|project, _, _| project.settings().unwrap().set_author_name("Ada"));
    shelf.command("view.comments.toggle");
    shelf.command("view.comments.toggle");
    remark(&mut shelf, "Mine");
    assert_eq!(comments(&mut shelf)[0].remark.author_name, "Ada");
    finish(&mut shelf);
}

#[gpui::test]
fn comments_belong_to_an_extension_that_is_off_at_first(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_wide_window(&folder, cx);
    remark(&mut shelf, "Why?");
    assert!(shelf.has(FIRST));
    shelf.command(REVIEW);
    assert!(!shelf.is_turned_on(Switch::ReviewExtension));
    assert!(!shelf.has(FIRST));
    shelf.strike("ctrl-alt-n");
    assert!(!shelf.has(NEW));
    shelf.command("app.preferences");
    shelf.point_and_click("preferences-Editing");
    assert!(shelf.has("preference-Paragraph bars"));
    assert!(!shelf.has("preference-Resolved comments"));
    shelf.strike("escape");
    assert_eq!(texts(&mut shelf), ["Why?"]);
    shelf.command(REVIEW);
    assert!(shelf.has(FIRST));
    shelf.command("app.preferences");
    shelf.point_and_click("preferences-Editing");
    assert!(shelf.has("preference-Resolved comments"));
    shelf.strike("escape");
    finish(&mut shelf);
}

const OFFER: &str = "review-offer";

fn opened_again(folder: &TestFolder, cx: &mut TestAppContext) -> Shelf {
    let mut shelf = Shelf::in_main_window(folder, cx);
    shelf.open_book(folder);
    shelf.cx.simulate_resize(size(px(WIDE), px(900.0)));
    shelf.cx.run_until_parked();
    shelf
}

#[gpui::test]
fn a_chapter_with_comments_says_so_while_review_is_off(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_wide_window(&folder, cx);
    remark(&mut shelf, "Why?");
    shelf.command(REVIEW);
    assert!(!shelf.has(OFFER), "whoever turns it off knows");
    finish(&mut shelf);

    let mut shelf = opened_again(&folder, cx);
    assert!(shelf.has(OFFER) && !shelf.has(FIRST));
    shelf.cx.simulate_input("x");
    assert!(
        shelf.written().contains('x'),
        "the text could not be written"
    );
    shelf.point_and_click("Not now");
    assert!(!shelf.has(OFFER) && !shelf.is_turned_on(Switch::ReviewExtension));
    finish(&mut shelf);

    let mut shelf = opened_again(&folder, cx);
    shelf.point_and_click("Turn on Review");
    assert!(shelf.is_turned_on(Switch::ReviewExtension));
    assert!(!shelf.has(OFFER) && shelf.has(FIRST));
    shelf.command(REVIEW);
    assert!(!shelf.has(OFFER));
    finish(&mut shelf);
}

#[gpui::test]
fn only_open_comments_are_worth_a_word(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_wide_window(&folder, cx);
    remark(&mut shelf, "Why?");
    shelf.point_and_click("comment-Resolve");
    assert!(comments(&mut shelf)[0].is_resolved);
    shelf.command(REVIEW);
    finish(&mut shelf);
    let mut shelf = opened_again(&folder, cx);
    assert!(!shelf.has(OFFER));
    finish(&mut shelf);
}

const FIRST_ROW: &str = "comment-row-1";
const SECOND_ROW: &str = "comment-row-2";

fn caret(shelf: &mut Shelf) -> u32 {
    shelf.view(|view, _, _| view.page().selection().caret.offset.0)
}

#[gpui::test]
fn the_comments_tab_lists_open_and_resolved_ones_and_leads_to_the_words(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_wide_window(&folder, cx);
    shelf.command("editor.comment.list");
    assert_eq!(shelf.tab(), "Comments");
    assert!(!shelf.has(FIRST_ROW));
    shelf.press_and_release_enter();
    assert!(shelf.has(NEW), "the button had no focus");
    shelf.cx.simulate_input("last word");
    shelf.strike("enter");
    shelf.strike("home ctrl-shift-right");
    remark(&mut shelf, "first word");
    assert!(shelf.has(FIRST_ROW) && shelf.has(SECOND_ROW));

    shelf.point_and_click(SECOND_ROW);
    assert_eq!(caret(&mut shelf), 12);
    shelf.point_and_click(FIRST_ROW);
    assert_eq!(caret(&mut shelf), 0);
    shelf.command("editor.comment.resolve");
    assert!(shelf.has(SECOND_ROW), "the resolved comment is gone");
    shelf.point_and_click(FIRST_ROW);
    assert_eq!(caret(&mut shelf), 12, "resolved ones do not come last");
    shelf.point_and_click(SECOND_ROW);
    assert_eq!(caret(&mut shelf), 0);
    assert!(shelf.is_text_focused());
    shelf.command(REVIEW);
    assert!(!shelf.has("tool-settingsComments"));
    assert_eq!(shelf.tab(), "Page");
    finish(&mut shelf);
}

#[gpui::test]
fn the_list_of_comments_is_walked_with_the_arrows_and_stays_open(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_wide_window(&folder, cx);
    shelf.cx.simulate_resize(size(px(WIDE), px(420.0)));
    for number in 1..=12 {
        remark(&mut shelf, &format!("remark {number}"));
    }
    shelf.strike("home");
    shelf.command("editor.comment.list");
    shelf.strike("end");
    let form = shelf.area("settings-form").unwrap();
    let last = shelf.area("comment-row-12").unwrap();
    assert!(last.top() >= form.top() && last.bottom() <= form.bottom() + px(1.0));
    shelf.strike("home");
    let first = shelf.area(FIRST_ROW).unwrap();
    assert!(first.top() >= form.top(), "{first:?} {form:?} {last:?}");
    shelf.strike("down");
    shelf.press_and_release_enter();
    assert_eq!(caret(&mut shelf), 12);
    shelf.strike("shift-end");
    assert_eq!(shelf.tab(), "Comments");
    finish(&mut shelf);
}

#[gpui::test]
fn in_the_comments_tab_a_comment_is_written_answered_and_resolved(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_wide_window(&folder, cx);
    remark(&mut shelf, "Why?");
    shelf.command("editor.comment.list");
    assert!(shelf.has(FIRST_ROW) && !shelf.has(FIRST));
    let is_in_panel = |shelf: &mut Shelf, name: &'static str| {
        let (panel, part) = (shelf.area("settings").unwrap(), shelf.area(name).unwrap());
        part.left() >= panel.left() && part.right() <= panel.right()
    };
    assert!(is_in_panel(&mut shelf, "comment-Answer"));
    shelf.point_and_click("comment-Answer");
    assert!(is_in_panel(&mut shelf, FIELD));
    shelf.cx.simulate_input("Because");
    shelf.strike("shift-enter up down home end");
    shelf.cx.simulate_input("of this");
    shelf.strike("enter");
    let answered = comments(&mut shelf).remove(0);
    assert_eq!(answered.replies[0].text, "Because\nof this");
    assert!(shelf.is_text_focused());

    shelf.point_and_click("comment-Resolve");
    assert!(comments(&mut shelf)[0].is_resolved && shelf.has(FIRST_ROW));
    shelf.point_and_click("comment-Open again");
    assert!(!comments(&mut shelf)[0].is_resolved);

    shelf.strike("home ctrl-shift-right");
    shelf.command("editor.comment.add");
    assert!(is_in_panel(&mut shelf, NEW));
    shelf.cx.simulate_input("half");
    shelf.strike("escape");
    assert!(!shelf.has(NEW) && shelf.has(FIRST_ROW));
    remark(&mut shelf, "first word");
    assert_eq!(texts(&mut shelf), ["first word", "Why?"]);
    assert!(!shelf.has(FIRST) && !shelf.has(SECOND));
    finish(&mut shelf);
}

#[gpui::test]
fn the_cards_return_when_the_comments_tab_is_left(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_wide_window(&folder, cx);
    remark(&mut shelf, "Why?");
    shelf.command("editor.comment.list");
    assert!(!shelf.has(FIRST));
    shelf.point_and_click("tool-settingsText");
    assert!(shelf.has(FIRST));
    shelf.point_and_click("tool-settingsComments");
    shelf.point_and_click("comment-Answer");
    shelf.cx.simulate_input("half");
    assert!(!shelf.has(FIRST));
    shelf.command("view.pageSetup.toggle");
    assert!(shelf.has(FIRST) && shelf.has(FIELD), "the answer is lost");
    finish(&mut shelf);
}

#[gpui::test]
fn a_new_comment_and_the_one_at_the_cursor_come_into_sight_in_the_tab(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_wide_window(&folder, cx);
    shelf.cx.simulate_resize(size(px(WIDE), px(420.0)));
    for number in 1..=8 {
        remark(&mut shelf, &format!("remark {number}"));
    }
    shelf.strike("home ctrl-shift-right");
    remark(&mut shelf, "first word");
    shelf.command("editor.comment.list");
    let is_seen = |shelf: &mut Shelf, name: &'static str| {
        shelf.cx.run_until_parked();
        let (form, part) = (
            shelf.area("settings-form").unwrap(),
            shelf.area(name).unwrap(),
        );
        part.top() >= form.top() && part.bottom() <= form.bottom() + px(1.0)
    };
    assert!(is_seen(&mut shelf, "comment-Resolve"));
    shelf.command("editor.comment.previous");
    assert!(is_seen(&mut shelf, "comment-Resolve"));
    shelf.command("editor.comment.answer");
    assert!(is_seen(&mut shelf, FIELD));
    shelf.strike("escape");
    shelf.command("editor.comment.add");
    assert!(is_seen(&mut shelf, NEW));
    shelf.strike("escape");
    finish(&mut shelf);
}

#[gpui::test]
fn a_comment_starts_another_wording_and_stays_with_both(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_wide_window(&folder, cx);
    remark(&mut shelf, "Too dull");
    assert!(!shelf.has(REVISE));
    shelf.command("editor.comment.revise");
    shelf.strike("escape");
    let parts =
        shelf.view(|view, _, _| odist_core::edit::revised_parts(view.page().document()).len());
    assert_eq!(parts, 0, "revisions are off");
    assert!(shelf.has(FIRST) && shelf.has("comment-Resolve"));
    shelf.command("app.extensions.revisions");
    shelf.point_and_click(REVISE);
    assert!(shelf.has("revisions-1"));
    shelf.cx.simulate_input("book");
    assert_eq!(shelf.written(), "text of the book");
    assert_eq!(texts(&mut shelf), ["Too dull"]);

    shelf.point_and_click("revisions-1");
    shelf.point_and_click("revision-Revision 1");
    shelf.point_and_click("Show on the page");
    shelf.strike("escape");
    assert_eq!(shelf.written(), "text of the chapter");
    let comment = comments(&mut shelf).remove(0);
    assert_eq!((comment.start.offset.0, comment.end.offset.0), (12, 19));
    assert!(shelf.has(FIRST) && !comment.is_resolved);
    finish(&mut shelf);

    let mut again = opened_again(&folder, cx);
    assert_eq!(texts(&mut again), ["Too dull"]);
    finish(&mut again);
}

#[gpui::test]
fn a_comment_in_the_tab_starts_another_wording_from_the_keyboard(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_wide_window(&folder, cx);
    shelf.command("app.extensions.revisions");
    remark(&mut shelf, "Too dull");
    shelf.command("editor.comment.list");
    assert!(shelf.has(REVISE));
    shelf.command("editor.comment.revise");
    shelf.cx.simulate_input("book");
    assert_eq!(shelf.written(), "text of the book");
    assert_eq!(texts(&mut shelf), ["Too dull"]);
    finish(&mut shelf);
}
