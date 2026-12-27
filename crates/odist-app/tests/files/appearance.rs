use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use gpui::{TestAppContext, px, size};
use odist_app::theme::{ACCENTS, Theme};
use odist_workspace::{Switch, WindowBackground};

const OPEN: &str = "ctrl-alt-,";
const TOOLBAR: &str = "toolbar";

fn in_a_wide_window(folder: &TestFolder, cx: &mut TestAppContext) -> Shelf {
    let shelf = in_a_chapter(folder, cx);
    shelf.cx.simulate_resize(size(px(1300.0), px(900.0)));
    shelf
}

fn theme(shelf: &mut Shelf) -> Theme {
    shelf.cx.run_until_parked();
    shelf.cx.read(Theme::of)
}

fn run(shelf: &mut Shelf, name: &str) {
    shelf.strike("ctrl-shift-p");
    shelf.cx.simulate_input(name);
    shelf.strike("enter");
}

#[gpui::test]
fn accent_style_and_background_are_chosen_with_the_mouse_and_kept(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_wide_window(&folder, cx);
    let before = theme(&mut shelf);
    shelf.strike(OPEN);
    for choice in [
        "preference-Purple",
        "preference-Round",
        "preference-Translucent",
    ] {
        shelf.point_and_click(choice);
    }
    let chosen = theme(&mut shelf);
    assert_ne!(chosen.accent, before.accent);
    assert!(chosen.radius > before.radius);
    assert_eq!(chosen.window, WindowBackground::Translucent);
    assert!(chosen.bar.a < 1.0 && chosen.popup.a == 1.0);
    shelf.strike("escape");
    finish(&mut shelf);
    let mut again = Shelf::in_main_window(&folder, cx);
    again.open_book(&folder);
    assert_eq!(theme(&mut again), chosen);
    run(&mut again, "Accent: Like the scheme");
    run(&mut again, "Interface style: Standard");
    run(&mut again, "Background: Solid");
    assert_eq!(theme(&mut again), before);
    finish(&mut again);
}

#[gpui::test]
fn a_row_of_choices_is_walked_by_keyboard(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_wide_window(&folder, cx);
    let before = theme(&mut shelf);
    shelf.strike(OPEN);
    shelf.point_and_click("preference-Like the scheme");
    shelf.strike("right");
    let blue = theme(&mut shelf);
    assert_ne!(blue.accent, before.accent);
    shelf.strike("right left left left");
    assert_eq!(theme(&mut shelf), before);
    let steps = vec!["right"; ACCENTS.len() + 1].join(" ");
    shelf.strike(&steps);
    let last = theme(&mut shelf);
    shelf.point_and_click("preference-Purple");
    assert_eq!(theme(&mut shelf), last);
    shelf.strike("escape");
    finish(&mut shelf);
}

#[gpui::test]
fn a_background_this_computer_cannot_draw_is_neither_offered_nor_worn(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_wide_window(&folder, cx);
    run(&mut shelf, "Background: Tinted");
    assert_eq!(theme(&mut shelf).window, WindowBackground::Tinted);
    shelf.has_tint.set(false);
    run(&mut shelf, "Interface style: Blocky");
    assert_eq!(theme(&mut shelf).window, WindowBackground::Solid);
    shelf.strike(OPEN);
    shelf.point_and_click("preference-Tinted");
    assert_eq!(theme(&mut shelf).window, WindowBackground::Solid);
    shelf.point_and_click("preference-Solid");
    shelf.strike("right");
    assert_eq!(theme(&mut shelf).window, WindowBackground::Translucent);
    shelf.strike("escape");
    finish(&mut shelf);
}

#[gpui::test]
fn the_text_stays_in_its_place_when_the_bars_become_translucent(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_wide_window(&folder, cx);
    if !shelf.has("sidebar") {
        shelf.strike("ctrl-shift-f");
    }
    assert!(shelf.has("sidebar"));
    let before = shelf.cx.debug_bounds("scroll-bar");
    run(&mut shelf, "Background: Translucent");
    assert_eq!(shelf.cx.debug_bounds("scroll-bar"), before);
    finish(&mut shelf);
}

#[gpui::test]
fn the_toolbar_can_be_hidden_and_its_lists_still_open(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_wide_window(&folder, cx);
    assert!(shelf.has(TOOLBAR));
    shelf.point_and_click("menu-View");
    shelf.point_and_click("option-view.toolbar.toggle");
    assert!(!shelf.has(TOOLBAR) && !shelf.is_turned_on(Switch::Toolbar));
    run(&mut shelf, "Font…");
    assert!(shelf.has("chooser"));
    shelf.strike("escape");
    assert!(!shelf.has("chooser") && shelf.is_text_focused());
    run(&mut shelf, "Toolbar");
    assert!(shelf.has(TOOLBAR));
    finish(&mut shelf);
}
