use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use gpui::TestAppContext;

#[gpui::test]
fn a_chapter_that_is_opened_again_can_undo_and_redo_its_last_steps(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.strike("x");
    shelf.strike("enter");
    let written = shelf.written();
    finish(&mut shelf);

    let mut again = Shelf::in_main_window(&folder, cx);
    again.open_book(&folder);
    assert_eq!(again.written(), written);
    again.strike("ctrl-z ctrl-z");
    assert_eq!(again.written(), "text");
    again.strike("ctrl-y ctrl-y");
    assert_eq!(again.written(), written);
    finish(&mut again);
}
