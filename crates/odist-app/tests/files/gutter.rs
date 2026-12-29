use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use gpui::{Modifiers, TestAppContext, px, size};
use odist_app::editor::Aids;
use odist_layout::Arrangement;
use odist_store::PROJECT_FILE_NAME;
use std::time::Duration;

const OPTIONS: &str = "tool-editorOptions";
const VIM_MODE: &str = "ctrl-alt-shift-v";
const NUMBERS: &str = "option-view.lineNumbers.toggle";
const BARS: &str = "option-view.paragraphBars.toggle";

fn gutter(shelf: &mut Shelf) -> Aids {
    shelf.cx.run_until_parked();
    shelf.worn::<Aids>()
}

#[gpui::test]
fn line_numbers_are_hidden_at_first_and_a_change_is_kept(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    let at_first = gutter(&mut shelf);
    assert!(!at_first.shows_numbers && at_first.shows_bars && !at_first.counts_from_caret);
    shelf.command("view.lineNumbers.toggle");
    assert!(gutter(&mut shelf).shows_numbers);
    finish(&mut shelf);
    let mut again = Shelf::in_main_window(&folder, cx);
    again.open_book(&folder);
    assert!(gutter(&mut again).shows_numbers);
    again.command("view.lineNumbers.toggle");
    assert_eq!(gutter(&mut again), at_first);
    finish(&mut again);
}

#[gpui::test]
fn table_guides_are_turned_on_and_off(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    assert!(!gutter(&mut shelf).shows_table_guides);
    for is_shown in [true, false] {
        shelf.strike("ctrl-shift-p");
        shelf.cx.simulate_input("table guides");
        shelf.strike("enter");
        assert_eq!(gutter(&mut shelf).shows_table_guides, is_shown);
    }
    finish(&mut shelf);
}

#[gpui::test]
fn the_options_menu_stays_open_and_keeps_its_place(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.strike(VIM_MODE);
    shelf.point_and_click(OPTIONS);
    shelf.point_and_click(NUMBERS);
    assert!(shelf.has(NUMBERS));
    assert!(!gutter(&mut shelf).shows_numbers);
    shelf.point_and_click(BARS);
    assert!(gutter(&mut shelf).shows_bars);
    shelf.point_and_click(NUMBERS);
    assert!(gutter(&mut shelf).shows_numbers);
    shelf.strike("down enter");
    assert!(!gutter(&mut shelf).shows_bars);
    shelf.strike("enter");
    assert!(gutter(&mut shelf).shows_bars);
    shelf.strike("escape");
    assert!(!shelf.has(NUMBERS));
    shelf.strike("i x");
    assert_eq!(shelf.written(), "xtext");
    finish(&mut shelf);
}

#[gpui::test]
fn a_hint_goes_away_when_its_menu_or_list_opens(cx: &mut TestAppContext) {
    const PATIENCE: Duration = Duration::from_secs(2);
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.cx.simulate_resize(size(px(1300.0), px(900.0)));
    shelf.strike(VIM_MODE);
    for tool in [OPTIONS, "tool-styles", "tool-text-colors"] {
        let place = shelf.area(tool).unwrap().center();
        let modifiers = Modifiers::none();
        shelf.cx.simulate_mouse_move(place, None, modifiers);
        shelf.cx.executor().advance_clock(PATIENCE);
        assert!(shelf.has("hint"), "{tool}");
        shelf.cx.simulate_click(place, modifiers);
        shelf.cx.simulate_mouse_move(place, None, modifiers);
        shelf.cx.executor().advance_clock(PATIENCE);
        assert!(!shelf.has("hint"), "{tool}");
        shelf.strike("escape");
    }
    finish(&mut shelf);
}

#[gpui::test]
fn facing_pages_are_chosen_and_kept_without_changing_the_project(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    let arrangement = |shelf: &mut Shelf| gutter(shelf).arrangement();
    assert_eq!(arrangement(&mut shelf), Arrangement::OnePerRow);
    shelf.command("view.facingPages.toggle");
    let first_is_alone = true;
    assert_eq!(
        arrangement(&mut shelf),
        Arrangement::Facing { first_is_alone }
    );
    shelf.command("view.firstPageAlone.toggle");
    let first_is_alone = false;
    let in_pairs = Arrangement::Facing { first_is_alone };
    assert_eq!(arrangement(&mut shelf), in_pairs);
    assert!(!folder.book().join(PROJECT_FILE_NAME).exists());
    finish(&mut shelf);
    let mut again = Shelf::in_main_window(&folder, cx);
    again.open_book(&folder);
    assert_eq!(arrangement(&mut again), in_pairs);
    finish(&mut again);
}

#[gpui::test]
fn vim_mode_brings_line_numbers_until_they_are_chosen(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.strike(VIM_MODE);
    assert!(gutter(&mut shelf).shows_numbers);
    shelf.command("view.lineNumbers.toggle");
    assert!(!gutter(&mut shelf).shows_numbers);
    shelf.strike(VIM_MODE);
    shelf.strike(VIM_MODE);
    assert!(!gutter(&mut shelf).shows_numbers);
    finish(&mut shelf);
}
