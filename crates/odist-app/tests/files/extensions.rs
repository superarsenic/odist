use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use gpui::{TestAppContext, px, size};

const STAT_BLOCKS: &str = r#"{"format": "odist-extension", "formatVersion": 1,
    "id": "odist.stat-blocks", "name": "Stat blocks", "version": "1.0",
    "author": "Odist", "licence": "CC0-1.0"}"#;
const ROW: &str = "extension-odist.stat-blocks";
const REMOVE: &str = "remove-odist.stat-blocks";
const INSTALL: &str = "Install from a file…";

impl Shelf {
    fn is_extension_on(&mut self) -> bool {
        self.cx.read(|cx| {
            let settings = self.project.read(cx).settings().unwrap();
            settings.is_extension_on("odist.stat-blocks")
        })
    }
}

#[gpui::test]
fn an_extension_is_installed_switched_and_removed_on_its_page(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.cx.simulate_resize(size(px(1300.0), px(850.0)));
    shelf.command("app.extensions");
    shelf.will_choose(folder.beside("stat blocks.odist-extension", STAT_BLOCKS));
    shelf.point_and_click(INSTALL);
    assert!(shelf.has(ROW) && shelf.is_extension_on());
    shelf.point_and_click(ROW);
    assert!(!shelf.is_extension_on());
    shelf.strike("escape");
    shelf.command("app.extensions");
    assert!(shelf.has(ROW) && !shelf.is_extension_on());
    shelf.point_and_click(REMOVE);
    assert!(!shelf.has(ROW) && shelf.is_extension_on());
    shelf.will_choose(folder.beside("stat blocks.odist-extension", STAT_BLOCKS));
    shelf.cx.simulate_keystrokes("space");
    shelf.release("space");
    assert!(
        shelf.has(ROW),
        "the keyboard was not at the button any more"
    );
    shelf.strike("escape");
    finish(&mut shelf);
}

#[gpui::test]
fn a_file_that_is_no_extension_is_refused_on_the_page(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.command("app.extensions");
    shelf.will_choose(folder.beside("notes.txt", "text"));
    shelf.point_and_click(INSTALL);
    assert!(shelf.has("extension-refused") && !shelf.has(ROW));
    shelf.will_choose(folder.beside("stat blocks.odist-extension", STAT_BLOCKS));
    shelf.point_and_click(INSTALL);
    assert!(shelf.has(ROW) && !shelf.has("extension-refused"));
    shelf.strike("escape");
    finish(&mut shelf);
}
