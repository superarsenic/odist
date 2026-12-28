use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use gpui::{TestAppContext, px, size, white};
use odist_app::theme::{PALETTES, PageColors, Theme};

fn theme(shelf: &mut Shelf) -> Theme {
    shelf.cx.run_until_parked();
    shelf.cx.read(Theme::of)
}

fn pages(shelf: &mut Shelf) -> PageColors {
    theme(shelf).page_colors(true)
}

fn go_dark(shelf: &mut Shelf) {
    if !theme(shelf).is_dark {
        shelf.strike("ctrl-shift-d");
    }
}

#[gpui::test]
fn pages_can_be_white_while_the_rest_of_the_dark_theme_stays_dark(cx: &mut TestAppContext) {
    const BUTTON: &str = "tool-view.whitePages.toggle";
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.cx.simulate_resize(size(px(1300.0), px(900.0)));
    go_dark(&mut shelf);
    let dark = theme(&mut shelf);
    shelf.point_and_click(BUTTON);
    assert_eq!(pages(&mut shelf).paper, white());
    assert_eq!(theme(&mut shelf).desk, dark.desk);
    shelf.strike("ctrl-alt-shift-p");
    assert_eq!(theme(&mut shelf), dark);
    shelf.strike("ctrl-alt-shift-p ctrl-alt-l");
    assert!(!shelf.has(BUTTON));
    shelf.strike("ctrl-alt-shift-p");
    assert_eq!(pages(&mut shelf).paper, white());
    shelf.strike("ctrl-alt-l");
    assert!(shelf.has(BUTTON));
    shelf.strike("ctrl-shift-d");
    assert!(!shelf.has(BUTTON));
    shelf.strike("ctrl-shift-d");
    finish(&mut shelf);
    let mut again = Shelf::in_main_window(&folder, cx);
    again.open_book(&folder);
    assert_eq!(pages(&mut again).paper, white());
    finish(&mut again);
}

#[gpui::test]
fn the_palette_says_whether_dark_pages_are_on(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    go_dark(&mut shelf);
    for (state, other) in [("state-On", "state-Off"), ("state-Off", "state-On")] {
        shelf.strike("ctrl-shift-p");
        shelf.cx.simulate_input("Dark pages");
        shelf.cx.run_until_parked();
        assert!(shelf.has(state) && !shelf.has(other), "{state}");
        shelf.strike("enter");
    }
    assert_ne!(pages(&mut shelf).paper, white());
    finish(&mut shelf);
}

#[gpui::test]
fn a_colour_scheme_is_chosen_from_the_palette_of_commands_and_kept(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    go_dark(&mut shelf);
    let nord = PALETTES.iter().find(|known| known.id == "nord").unwrap();
    let nord = Theme::new(nord, true, false);
    assert_ne!(theme(&mut shelf), nord);
    shelf.strike("ctrl-shift-p");
    shelf.cx.simulate_input("Colour scheme: Nord");
    shelf.strike("enter");
    assert_eq!(theme(&mut shelf), nord);
    finish(&mut shelf);
    let mut again = Shelf::in_main_window(&folder, cx);
    again.open_book(&folder);
    assert_eq!(theme(&mut again), nord);
    finish(&mut again);
}

#[gpui::test]
fn the_icon_stands_before_the_menus(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    let icon = shelf.area("app-icon").unwrap();
    assert!(icon.right() <= shelf.area("menu-File").unwrap().left());
    shelf.command("view.metallicColors.toggle");
    assert_eq!(shelf.area("app-icon"), Some(icon));
    finish(&mut shelf);
}
