use crate::menus::{finish, in_a_chapter};
use crate::shelf::{Shelf, TestFolder};
use gpui::{TestAppContext, px, size};
use odist_core::style::{BlockType, FieldContent};

const STAT_BLOCKS: &str =
    include_str!("../../../odist-workspace/tests/samples/stat-blocks.odist-extension");
const ROW: &str = "extension-odist.stat-blocks";
const REMOVE: &str = "remove-odist.stat-blocks";
const INSERT: &str = "editor.extensionBlock.insert";
const REMOVE_BLOCK: &str = "editor.extensionBlock.remove";
const INSTALL: &str = "Install from a file…";

const ENABLE: &str = "Enable community extensions…";
const DISABLE: &str = "Disable community extensions";
const WARNING: &str = "community-warning";

impl Shelf {
    fn uses_community(&mut self) -> bool {
        self.cx.read(|cx| {
            let settings = self.project.read(cx).settings().unwrap();
            settings.uses_community_extensions()
        })
    }

    pub fn enable_community(&mut self) {
        self.point_and_click(ENABLE);
        self.point_and_click("I understand");
        self.point_and_click("Enable");
        assert!(self.uses_community());
    }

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
    shelf.enable_community();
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
fn community_extensions_are_enabled_only_after_the_warning_is_understood(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.cx.simulate_resize(size(px(1300.0), px(850.0)));
    shelf.command("app.extensions");
    assert!(shelf.has(ENABLE) && !shelf.has(INSTALL));
    shelf.point_and_click(ENABLE);
    assert!(shelf.has(WARNING) && !shelf.has("preferences-dialog"));
    shelf.point_and_click("Enable");
    assert!(shelf.has(WARNING) && !shelf.uses_community());
    shelf.point_and_click("I understand");
    shelf.point_and_click("I understand");
    shelf.point_and_click("Enable");
    assert!(shelf.has(WARNING) && !shelf.uses_community());
    shelf.point_and_click("I understand");
    shelf.strike("escape");
    assert!(shelf.has(ENABLE) && !shelf.uses_community());

    shelf.point_and_click(ENABLE);
    for keys in ["space", "tab tab space"] {
        assert!(!shelf.uses_community());
        shelf.strike(keys);
        shelf.release("space");
    }
    assert!(shelf.uses_community() && !shelf.has(WARNING));
    assert!(shelf.has(INSTALL) && shelf.has(DISABLE));
    shelf.strike("escape");
    finish(&mut shelf);
}

#[gpui::test]
fn disabling_community_extensions_stops_all_and_keeps_their_files(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.cx.simulate_resize(size(px(1300.0), px(850.0)));
    shelf.install_stat_blocks(&folder);
    assert!(shelf.offers_blocks());
    shelf.command("app.extensions");
    shelf.point_and_click(DISABLE);
    assert!(!shelf.uses_community() && !shelf.offers_blocks());
    assert!(shelf.has(ROW) && !shelf.has(INSTALL));
    shelf.point_and_click(ROW);
    assert!(shelf.is_extension_on() && !shelf.offers_blocks());
    shelf.enable_community();
    assert!(shelf.offers_blocks());
    shelf.strike("escape");
    finish(&mut shelf);
}

#[gpui::test]
fn a_file_that_is_no_extension_is_refused_on_the_page(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.command("app.extensions");
    shelf.enable_community();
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
        self.enable_community();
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
    shelf.strike("down down down");
    shelf.write("15");
    for value in ["7", "30", "8", "14"] {
        shelf.strike("tab");
        shelf.write(value);
    }
    let filled = shelf.written();
    let place = |text: &str| filled.find(text).unwrap();
    assert!(place("Speed") < place("30") && place("30") < place("STR"));
    assert!(place("CHA") < place("14"), "{filled:?}");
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
    assert!(shelf.written().contains("14 boss"));
    shelf.command(REMOVE_BLOCK);
    assert_eq!(shelf.written().trim(), "text");
    finish(&mut shelf);
}

impl Shelf {
    fn search_in_palette(&mut self, text: &str) {
        self.strike("ctrl-shift-p");
        self.cx.simulate_input(text);
        self.cx.run_until_parked();
    }
}

const BLOCK_BUTTON: &str = "tool-editor.extensionBlock.insert";
const BOX_BUTTON: &str = "tool-editor.callout.choose";
const TABLE_BUTTON: &str = "tool-editor.table.insertSized";

#[gpui::test]
fn the_button_for_blocks_stands_beside_the_one_for_boxes(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.cx.simulate_resize(size(px(1900.0), px(850.0)));
    assert!(shelf.has(BOX_BUTTON) && !shelf.has(BLOCK_BUTTON));
    shelf.install_stat_blocks(&folder);
    let [boxes, blocks, tables] =
        [BOX_BUTTON, BLOCK_BUTTON, TABLE_BUTTON].map(|button| shelf.area(button).unwrap());
    assert!(boxes.right() < blocks.left() && blocks.right() < tables.left());
    assert_eq!(boxes.top(), blocks.top());
    shelf.point_and_click(BLOCK_BUTTON);
    shelf.strike("enter");
    assert!(shelf.written().contains("Armour"));
    shelf.point_and_click(BLOCK_BUTTON);
    shelf.cx.simulate_input("Remove");
    shelf.strike("enter");
    assert_eq!(shelf.written().trim(), "text");
    shelf.command("app.extensions");
    shelf.point_and_click(ROW);
    shelf.strike("escape");
    assert!(!shelf.has(BLOCK_BUTTON));
    finish(&mut shelf);
}

#[gpui::test]
fn every_block_is_a_command_of_its_own_in_the_palette(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.cx.simulate_resize(size(px(1300.0), px(850.0)));
    shelf.search_in_palette("Stat block");
    shelf.strike("enter escape");
    assert_eq!(shelf.written(), "text");
    shelf.install_stat_blocks(&folder);
    shelf.search_in_palette("Stat block");
    shelf.strike("enter");
    assert!(shelf.written().contains("Armour"));
    shelf.command(REMOVE_BLOCK);

    shelf.command("app.extensions");
    shelf.point_and_click(ROW);
    shelf.strike("escape");
    shelf.search_in_palette("Stat block");
    shelf.strike("enter escape");
    assert_eq!(shelf.written().trim(), "text");

    shelf.command(EDIT_STYLES);
    shelf.point_and_click("New");
    shelf.type_over("block-name", "Tavern");
    shelf.type_over("Title of field 1", "Owner");
    shelf.strike("escape");
    let tavern = shelf.own_blocks()[0].id.clone();
    shelf.search_in_palette("Tavern");
    shelf.strike("enter");
    shelf.cx.run_until_parked();
    let shown = shelf.cx.read(|cx| {
        let chapter = shelf.project.read(cx).current().unwrap().read(cx);
        chapter.view().read(cx).page().block_type()
    });
    assert_eq!(shown, Some(tavern));
    finish(&mut shelf);
}

const EDIT_STYLES: &str = "editor.extensionBlock.styles";
const DIALOG: &str = "block-styles-dialog";

impl Shelf {
    fn own_blocks(&mut self) -> Vec<BlockType> {
        self.cx.run_until_parked();
        let project = self.project.clone();
        self.cx.read(|cx| {
            let blocks = &project.read(cx).styles().blocks;
            blocks.iter().cloned().collect()
        })
    }

    fn type_over(&mut self, field: &'static str, text: &str) {
        self.point_and_click(field);
        self.strike("ctrl-a");
        self.cx.simulate_input(text);
        self.strike("enter");
    }
}

#[gpui::test]
fn an_own_block_style_is_made_without_any_extension(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.cx.simulate_resize(size(px(1300.0), px(850.0)));
    shelf.command(EDIT_STYLES);
    assert!(shelf.has(DIALOG));
    shelf.point_and_click("New");
    shelf.type_over("block-name", "Tavern");
    shelf.type_over("Title of field 1", "Owner");
    shelf.point_and_click("Add a field");
    shelf.type_over("Title of field 2", "Rumour");
    shelf.point_and_click("Up field 2");
    let blocks = shelf.own_blocks();
    let titles: Vec<&str> = blocks[0].fields.iter().map(|field| &*field.title).collect();
    assert_eq!(
        (&*blocks[0].name, titles),
        ("Tavern", vec!["Rumour", "Owner"])
    );
    shelf.point_and_click("Remove field 1");
    assert_eq!(shelf.own_blocks()[0].fields.len(), 1);
    shelf.strike("escape");
    assert!(!shelf.has(DIALOG));
    shelf.command(INSERT);
    shelf.strike("enter");
    shelf.write("Old Marta");
    assert!(shelf.written().contains("Old Marta"));
    shelf.command(EDIT_STYLES);
    shelf.point_and_click("Delete");
    assert!(shelf.own_blocks().is_empty());
    shelf.point_and_click("Undo changes");
    assert_eq!(shelf.own_blocks().len(), 1);
    shelf.strike("escape");
    finish(&mut shelf);
}

#[gpui::test]
fn the_stat_block_is_the_example_for_an_own_style(cx: &mut TestAppContext) {
    let folder = TestFolder::new();
    let mut shelf = in_a_chapter(&folder, cx);
    shelf.cx.simulate_resize(size(px(1300.0), px(850.0)));
    shelf.install_stat_blocks(&folder);
    shelf.command(INSERT);
    shelf.strike("enter");
    shelf.write("Goblin");
    shelf.strike("down down down");
    shelf.write("15");
    shelf.command(EDIT_STYLES);
    shelf.point_and_click("Remove field 1");
    assert!(shelf.own_blocks().is_empty(), "the example was changed");
    shelf.point_and_click("New");
    shelf.type_over("block-name", "Creature");
    shelf.type_over("Values of field 3", "Luck, Armour");
    let own = shelf.own_blocks();
    let values = FieldContent::Values(vec!["Luck".into(), "Armour".into()]);
    assert_eq!(own[0].fields[2].content, values);
    assert_eq!(own[0].fields.len(), 6);
    shelf.strike("escape");
    shelf.command(INSERT);
    shelf.cx.simulate_input("Creature");
    shelf.strike("enter");
    let restyled = shelf.written();
    let place = |text: &str| restyled.find(text).unwrap();
    assert!(place("Goblin") < place("Luck") && place("Luck") < place("Armour"));
    assert!(place("Armour") < place("15"), "{restyled:?}");
    assert!(!restyled.contains("Speed"), "{restyled:?}");
    shelf.strike("ctrl-z");
    assert!(shelf.written().contains("Speed"));
    finish(&mut shelf);
}
