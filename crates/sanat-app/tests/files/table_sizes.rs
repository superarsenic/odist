use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use gpui::{Modifiers, TestAppContext, point, px};

fn size_of_table(shelf: &mut Shelf) -> Option<(usize, usize)> {
    shelf.view(|view, _, _| {
        let page = view.page();
        let table = page.document().table_around(page.selection())?;
        Some((table.column_count(), table.row_count()))
    })
}

fn ask(shelf: &mut Shelf, command: &str) {
    shelf.strike("ctrl-shift-p");
    shelf.cx.simulate_input(command);
    shelf.strike("enter");
}

#[gpui::test]
fn arrows_choose_the_size_of_a_new_table(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    ask(&mut shelf, "table with a chosen size");
    assert!(shelf.has("size-picker"));
    shelf.strike("right up enter");
    assert!(!shelf.has("size-picker"));
    assert_eq!(size_of_table(&mut shelf), Some((4, 2)));
    shelf.strike("x");
    assert!(shelf.written().contains('x'));
    finish(&mut shelf);
}

#[gpui::test]
fn a_size_never_falls_below_one_and_escape_changes_nothing(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    ask(&mut shelf, "table with a chosen size");
    shelf.strike("escape");
    assert!(!shelf.has("size-picker"));
    assert_eq!(size_of_table(&mut shelf), None);
    ask(&mut shelf, "table with a chosen size");
    shelf.strike("up up up up left left left left enter");
    assert_eq!(size_of_table(&mut shelf), Some((1, 1)));
    finish(&mut shelf);
}

#[gpui::test]
fn a_click_inserts_a_table_and_a_cell_is_split_by_keys(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    ask(&mut shelf, "table with a chosen size");
    shelf.point_and_click("size-2x5");
    assert_eq!(size_of_table(&mut shelf), Some((2, 5)));
    ask(&mut shelf, "split cell into rows");
    assert!(shelf.has("size-picker"));
    shelf.strike("down enter");
    assert_eq!(size_of_table(&mut shelf), Some((3, 6)));
    finish(&mut shelf);
}

#[gpui::test]
fn the_size_follows_the_mouse_only_once_it_moves(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    ask(&mut shelf, "table with a chosen size");
    let over = shelf.area("size-4x2").unwrap().center();
    let none = Modifiers::none();
    shelf.cx.simulate_mouse_move(over, None, none);
    shelf.strike("enter");
    assert_eq!(size_of_table(&mut shelf), Some((3, 3)));
    shelf.strike("ctrl-z");
    ask(&mut shelf, "table with a chosen size");
    shelf.cx.simulate_mouse_move(over, None, none);
    let beside = over + point(px(2.0), px(2.0));
    shelf.cx.simulate_mouse_move(beside, None, none);
    shelf.strike("enter");
    assert_eq!(size_of_table(&mut shelf), Some((4, 2)));
    finish(&mut shelf);
}
