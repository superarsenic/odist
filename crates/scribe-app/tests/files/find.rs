use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use crate::vim::in_vim;
use gpui::TestAppContext;
use scribe_core::{Position, Selection};

const BAR: &str = "find-bar";
const ESCAPE: &str = "\u{1b}";

type Place = (usize, u32);

impl Shelf {
    fn selected(&mut self) -> (Place, Place) {
        let selection = self.selection();
        self.view(|view, _, _| {
            let document = view.page().document();
            let place = |position: Position| {
                let block = document.block_index(position.node).unwrap();
                (block, position.offset.0)
            };
            (place(selection.anchor), place(selection.caret))
        })
    }

    fn marked(&mut self, block: usize) -> usize {
        self.view(|view, _, _| {
            let node = view.page().document().block_at(block).unwrap().id;
            view.matches_in(node).len()
        })
    }

    fn has_text_focus(&mut self) -> bool {
        self.view(|view, window, cx| gpui::Focusable::focus_handle(view, cx).is_focused(window))
    }

    fn is_at(&mut self, offset: u32) -> bool {
        self.selected() == ((0, offset), (0, offset))
    }
}

fn with_text(folder: &TestFolder, cx: &mut TestAppContext, text: &str) -> Shelf {
    let mut shelf = in_a_chapter(folder, cx);
    shelf.strike("ctrl-a");
    shelf.insert(text);
    shelf
}

fn vim_with_text(folder: &TestFolder, cx: &mut TestAppContext, text: &str) -> Shelf {
    let mut shelf = in_vim(folder, cx);
    shelf.feed("i");
    shelf.insert(text);
    shelf.feed("\u{1b}gg0");
    shelf
}

#[gpui::test]
fn the_find_bar_marks_counts_and_steps_through_matches(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_text(&folder, cx, "a cat and a Cat\nconcat");
    shelf.strike("ctrl-f");
    assert!(shelf.has(BAR));
    shelf.feed("cat");
    assert!(shelf.has("find-1 of 3"));
    assert_eq!(shelf.selected(), ((0, 2), (0, 5)));
    assert_eq!((shelf.marked(0), shelf.marked(1)), (2, 1));
    shelf.strike("enter");
    assert_eq!(shelf.selected(), ((0, 12), (0, 15)));
    shelf.strike("f3");
    assert_eq!(shelf.selected(), ((1, 3), (1, 6)));
    assert!(shelf.has("find-3 of 3"));
    shelf.strike("f3");
    assert_eq!(shelf.selected(), ((0, 2), (0, 5)));
    shelf.strike("shift-enter");
    assert_eq!(shelf.selected(), ((1, 3), (1, 6)));

    shelf.strike("alt-c");
    assert_eq!((shelf.marked(0), shelf.marked(1)), (1, 1));
    shelf.strike("alt-w");
    assert_eq!((shelf.marked(0), shelf.marked(1)), (1, 0));
    shelf.strike("alt-r");
    shelf.feed("(");
    assert!(shelf.has("find-Invalid expression"));

    shelf.strike("escape");
    assert!(!shelf.has(BAR));
    assert!(shelf.has_text_focus());
    assert_eq!((shelf.marked(0), shelf.marked(1)), (0, 0));
    assert_eq!(shelf.block(0), "a cat and a Cat");
    finish(&mut shelf);
}

#[gpui::test]
fn the_buttons_of_the_find_bar_do_what_the_keys_do(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_text(&folder, cx, "cat Cat cat");
    shelf.strike("ctrl-home ctrl-f");
    shelf.feed("cat");
    shelf.point_and_click("tool-editor.findNext");
    assert!(shelf.has("find-2 of 3"));
    shelf.point_and_click("tool-editor.findPrevious");
    assert!(shelf.has("find-1 of 3"));
    shelf.point_and_click("tool-editor.find.matchCase");
    assert_eq!(shelf.marked(0), 2);
    shelf.point_and_click("tool-editor.find.close");
    assert!(!shelf.has(BAR));
    assert!(shelf.has_text_focus());
    finish(&mut shelf);
}

#[gpui::test]
fn replacing_changes_one_match_or_all_in_one_undo_step(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_text(&folder, cx, "cat cat\ncat");
    shelf.strike("ctrl-home ctrl-h");
    shelf.feed("cat");
    shelf.strike("tab");
    shelf.feed("catfish\n");
    assert_eq!(shelf.block(0), "catfish cat");
    assert!(shelf.has("find-2 of 3"));
    shelf.strike("alt-a");
    assert_eq!(shelf.block(0), "catfishfish catfish");
    assert_eq!(shelf.block(1), "catfish");
    assert!(shelf.has("find-3 replaced"));
    shelf.strike("escape ctrl-z");
    assert_eq!(shelf.block(0), "catfish cat");
    assert_eq!(shelf.block(1), "cat");
    finish(&mut shelf);
}

#[gpui::test]
fn groups_of_an_expression_can_be_put_into_the_replacement(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = with_text(&folder, cx, "ada lovelace");
    shelf.strike("ctrl-home ctrl-h alt-r");
    shelf.feed(r"(\w+) (\w+)");
    shelf.point_and_click("replace-field");
    shelf.feed("$3");
    shelf.strike("alt-a");
    assert!(shelf.has("find-Unknown group in replacement"));
    assert_eq!(shelf.block(0), "ada lovelace");
    shelf.strike("backspace");
    shelf.feed("2, $1");
    shelf.strike("alt-a");
    assert_eq!(shelf.block(0), "lovelace, ada");
    finish(&mut shelf);
}

#[gpui::test]
fn find_starts_from_the_selection_and_follows_text_and_chapter(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    folder.write("Two", "one word");
    let mut shelf = with_text(&folder, cx, "word other word");
    shelf.strike("ctrl-home ctrl-shift-right shift-left ctrl-f");
    assert!(shelf.has("find-1 of 2"));
    shelf.view(|view, window, cx| {
        view.with_page(window, cx, |page| {
            let selection = page.selection();
            let end = Position::new(selection.caret.node, 15);
            page.select(Selection::at(end));
        });
    });
    shelf.insert(" word");
    assert!(shelf.has("find-3 found"));
    shelf.open("Two");
    assert_eq!(shelf.marked(0), 1);
    assert!(shelf.has(BAR));
    finish(&mut shelf);
}

#[gpui::test]
fn a_match_is_never_left_behind_the_bar(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let lines = "line\n".repeat(300);
    let mut shelf = with_text(&folder, cx, &format!("{lines}needle\n{lines}"));
    shelf.strike("ctrl-end ctrl-h");
    shelf.feed("needle");
    shelf.strike("shift-enter");
    let place = shelf.selection().caret;
    let bottom_of_bar = shelf.area(BAR).unwrap().bottom();
    let top_of_match = shelf.view(|view, _, cx| {
        let caret = view.step(cx, |page| page.layout_mut().caret_rectangle(place).unwrap());
        view.in_window(caret).top()
    });
    assert!(top_of_match >= bottom_of_bar);
    finish(&mut shelf);
}

#[gpui::test]
fn the_vim_leader_opens_find_and_escape_returns_to_a_caret(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = vim_with_text(&folder, cx, "one two");
    shelf.feed(" /two");
    assert_eq!(shelf.selected(), ((0, 4), (0, 7)));
    shelf.feed(ESCAPE);
    assert!(shelf.is_at(4));
    shelf.feed("x");
    assert_eq!(shelf.block(0), "one wo");
    finish(&mut shelf);
}

#[gpui::test]
fn vim_searches_jump_on_enter_and_repeat_in_their_direction(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = vim_with_text(&folder, cx, "cat one cat two cat");
    shelf.feed("n");
    assert!(shelf.has("No previous search"));
    assert!(shelf.is_at(0));
    shelf.feed("/cat\n");
    assert!(!shelf.has(BAR));
    assert!(shelf.is_at(8));
    for (keys, offset) in [("n", 16), ("n", 0), ("N", 16), ("2N", 0)] {
        shelf.feed(keys);
        assert!(shelf.is_at(offset), "{keys} {offset}");
    }
    shelf.feed("w?cat\n");
    assert!(shelf.is_at(0));
    for (keys, offset) in [("n", 16), ("n", 8), ("N", 16)] {
        shelf.feed(keys);
        assert!(shelf.is_at(offset), "{keys} {offset}");
    }
    shelf.feed("/dog\n");
    assert!(!shelf.has(BAR));
    assert!(shelf.has("Not found: dog"));
    assert!(shelf.is_at(16));
    shelf.feed("n");
    assert!(shelf.has("Not found: dog"));
    assert_eq!(shelf.block(0), "cat one cat two cat");
    finish(&mut shelf);
}

#[gpui::test]
fn vim_matches_stay_marked_until_noh_and_escape_cancels(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let filler = "filler text\n".repeat(200);
    let text = format!("start cat one cat\n{filler}a dog and a cat");
    let mut shelf = vim_with_text(&folder, cx, &text);
    shelf.feed("/cat\n");
    assert!(shelf.is_at(6));
    assert_eq!(shelf.marked(0), 2);
    let before = shelf.scrolled();
    shelf.feed("/dog");
    assert_eq!(shelf.caret().0, 201);
    assert!(shelf.scrolled() > before);
    shelf.feed(ESCAPE);
    assert!(shelf.is_at(6));
    assert!((shelf.scrolled() - before).abs() < 0.5);
    assert_eq!(shelf.marked(0), 2);
    shelf.feed("n");
    assert!(shelf.is_at(14));
    shelf.feed("0x");
    assert_eq!(shelf.marked(0), 2);
    shelf.feed(":noh\n");
    assert_eq!(shelf.marked(0), 0);
    shelf.feed("/");
    shelf.strike("backspace enter");
    assert!(shelf.is_at(5));
    assert_eq!(shelf.marked(0), 2);
    finish(&mut shelf);
}

#[gpui::test]
fn vim_star_finds_whole_words_without_changing_later_searches(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = vim_with_text(&folder, cx, "cat cats cat concat cat");
    shelf.feed("ll*");
    assert!(shelf.is_at(9));
    assert_eq!(shelf.marked(0), 3);
    for (keys, offset) in [("n", 20), ("*", 0), ("l#", 20), ("n", 9)] {
        shelf.feed(keys);
        assert!(shelf.is_at(offset), "{keys} {offset}");
    }
    shelf.feed("/con\u{1b}");
    assert!(shelf.is_at(9));
    shelf.feed("n");
    assert!(shelf.is_at(0));
    assert_eq!(shelf.marked(0), 3);
    shelf.feed("/cat\n");
    assert!(shelf.is_at(4));
    assert_eq!(shelf.marked(0), 5);
    finish(&mut shelf);
}

#[gpui::test]
fn vim_substitute_is_one_undo_step_and_can_be_searched_again(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = vim_with_text(&folder, cx, "storm and Storm\nstorm");
    shelf.feed(":%s/storm/gale/gI\n");
    assert!(shelf.has("2 replaced"));
    assert_eq!(shelf.block(0), "gale and Storm");
    assert_eq!(shelf.block(1), "gale");
    shelf.feed("u");
    assert_eq!(shelf.block(0), "storm and Storm");
    assert_eq!(shelf.block(1), "storm");
    shelf.feed("gg0n");
    assert_eq!(shelf.caret(), (1, 0));
    finish(&mut shelf);
}
