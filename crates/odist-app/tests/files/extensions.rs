use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use gpui::{TestAppContext, px, size};

const STAT_BLOCKS: &str = include_str!("../../../../extensions/stat-blocks.odist-extension");
const ROW: &str = "extension-odist.stat-blocks";
const REMOVE: &str = "remove-odist.stat-blocks";
const INSERT: &str = "editor.extensionBlock.insert";
const REMOVE_BLOCK: &str = "editor.extensionBlock.remove";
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

impl Shelf {
    fn install_stat_blocks(&mut self, folder: &TestFolder) {
        self.command("app.extensions");
        self.will_choose(folder.beside("stat blocks.odist-extension", STAT_BLOCKS));
        self.point_and_click(INSTALL);
        self.strike("escape");
    }

    fn offers_blocks(&mut self) -> bool {
        self.cx.run_until_parked();
        let project = self.project.clone();
        self.cx
            .read(|cx| !project.read(cx).extension_blocks().is_empty())
    }
}

#[gpui::test]
fn a_stat_block_is_filled_in_a_chapter_and_stays_without_its_extension(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.cx.simulate_resize(size(px(1300.0), px(850.0)));
    assert!(!shelf.offers_blocks());
    shelf.command(REMOVE_BLOCK);
    shelf.strike("escape");
    assert_eq!(shelf.written(), "text");
    shelf.install_stat_blocks(&folder);
    assert!(shelf.offers_blocks());
    shelf.command(INSERT);
    shelf.strike("enter");
    shelf.write("Goblin");
    let filled = shelf.written();
    assert!(
        filled.contains("Goblin") && filled.contains("Armour"),
        "{filled:?}"
    );
    shelf.command("app.extensions");
    shelf.point_and_click(REMOVE);
    shelf.strike("escape");
    assert!(!shelf.offers_blocks());
    assert_eq!(shelf.written(), filled);
    shelf.write(" boss");
    assert!(shelf.written().contains("Goblin boss"));
    shelf.command(REMOVE_BLOCK);
    assert_eq!(shelf.written().trim(), "text");
    finish(&mut shelf);
}
