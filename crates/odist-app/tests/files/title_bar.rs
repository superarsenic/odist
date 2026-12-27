use crate::menus::{finish, in_a_chapter};
use crate::shelf::TestFolder;
use gpui::TestAppContext;

#[gpui::test]
fn the_title_bar_stays_when_every_other_bar_is_hidden(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    for keys in ["ctrl-shift-m", "ctrl-shift-b"] {
        assert!(shelf.has("window-title"));
        shelf.strike(keys);
    }
    assert!(!shelf.has("menu-File") && !shelf.has("Saved"));
    assert!(shelf.has("window-title") && shelf.has("commands"));
    shelf.strike("ctrl-shift-m ctrl-shift-b");
    finish(&mut shelf);
}
